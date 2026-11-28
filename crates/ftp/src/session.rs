//! A logged-in FTP/FTPS session and its operations.

use crate::command::{Encoding, Verb};
use crate::control::Control;
use crate::error::Error;
use crate::feat::{Caps, Features};
use crate::listing::{
    Entry, ListSource, Listing, RemoteName, Timestamp, parse_mlst_reply, parse_time14,
};
use crate::passive::{parse_epsv, parse_pasv, pasv_target};
use crate::reply::{MAX_LINE, Reply};
use crate::tls::TlsContext;
use crate::{ANONYMOUS_PASSWORD, Config, Credentials, Security};
use rustls::pki_types::CertificateDer;
use std::fmt;
use std::net::{SocketAddr, SocketAddrV4};
use std::time::Duration;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio::time::{Instant, timeout, timeout_at};
use tokio_rustls::client::TlsStream;

/// Transfer buffer: one chunk in memory per transfer, never the whole file.
const CHUNK: usize = 256 * 1024;
/// Resolved addresses tried per connect.
const MAX_ADDRS: usize = 8;

/// Result of a completed RETR or STOR.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Transfer {
    pub bytes: u64,
    /// For TLS data connections: whether the server ended the download with a TLS close_notify. `false` means the
    /// stream ended at TCP level only (common on FTP servers); the integrity layer must then rely on the size
    /// check. `None` for uploads and plain FTP.
    pub tls_clean_close: Option<bool>,
}

pub struct Session {
    ctrl: Control,
    tls: Option<TlsContext>,
    control_cert: Option<CertificateDer<'static>>,
    features: Features,
    host: String,
    port: u16,
    use_pasv_address: bool,
    connect_timeout: Duration,
    data_timeout: Duration,
    epsv_refused: bool,
    last_pasv_reported: Option<SocketAddrV4>,
    poisoned: bool,
}

impl fmt::Debug for Session {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Session")
            .field("host", &self.host)
            .field("port", &self.port)
            .field("peer", &self.ctrl.peer())
            .field("encrypted", &self.ctrl.is_tls())
            .field("tls_version", &self.ctrl.tls_version())
            .field("encoding", &self.ctrl.encoding())
            .field("features", &self.features)
            .field("poisoned", &self.poisoned)
            .finish_non_exhaustive()
    }
}

fn absolute(path: &[u8]) -> Result<&[u8], Error> {
    if path.first() == Some(&b'/') {
        Ok(path)
    } else {
        Err(Error::RelativePath)
    }
}

/// `dir` + `/` + `name` as raw bytes (for building absolute paths from listing entries).
pub fn join(dir: &[u8], name: &RemoteName) -> Vec<u8> {
    let mut p = dir.to_vec();
    if p.last() != Some(&b'/') {
        p.push(b'/');
    }
    p.extend_from_slice(name.raw());
    p
}

fn rejected(verb: Verb, reply: &Reply) -> Error {
    Error::Rejected {
        verb: verb.name(),
        reply: reply.text(),
    }
}

async fn connect_tcp(host: &str, port: u16, per_addr: Duration) -> Result<TcpStream, Error> {
    let host = host
        .strip_prefix('[')
        .and_then(|h| h.strip_suffix(']'))
        .unwrap_or(host);
    let addrs: Vec<SocketAddr> = timeout(per_addr, tokio::net::lookup_host((host, port)))
        .await
        .map_err(|_| Error::Timeout("resolving the host name"))?
        .map_err(|_| Error::Connect(format!("{host} port {port} (name not resolved)")))?
        .take(MAX_ADDRS)
        .collect();
    let mut last = None;
    for addr in addrs {
        match timeout(per_addr, TcpStream::connect(addr)).await {
            Ok(Ok(s)) => return Ok(s),
            Ok(Err(e)) => last = Some(e),
            Err(_) => last = Some(std::io::ErrorKind::TimedOut.into()),
        }
    }
    Err(Error::Connect(match last {
        Some(e) => format!("{host} port {port}: {e}"),
        None => format!("{host} port {port} (no address)"),
    }))
}

/// OS keepalive on the control socket instead of a NOOP timer (M12).
fn configure_control_socket(tcp: &TcpStream, keepalive: Duration) -> Result<(), Error> {
    tcp.set_nodelay(true)?;
    let ka = socket2::TcpKeepalive::new().with_time(keepalive);
    socket2::SockRef::from(tcp).set_tcp_keepalive(&ka)?;
    Ok(())
}

enum DataStream {
    Plain(TcpStream),
    Tls {
        stream: Box<TlsStream<TcpStream>>,
        clean_eof: bool,
    },
}

impl DataStream {
    /// Reads some bytes; `Ok(0)` at the end. A TLS stream that ends without close_notify also ends with `Ok(0)`
    /// and records it.
    async fn read_some(&mut self, buf: &mut [u8], idle: Duration) -> Result<usize, Error> {
        let read = async {
            match self {
                DataStream::Plain(s) => s.read(buf).await,
                DataStream::Tls { stream, clean_eof } => match stream.read(buf).await {
                    Err(e) if e.kind() == std::io::ErrorKind::UnexpectedEof => {
                        *clean_eof = false;
                        Ok(0)
                    }
                    r => r,
                },
            }
        };
        Ok(timeout(idle, read)
            .await
            .map_err(|_| Error::Timeout("waiting for data"))??)
    }

    async fn write_all(&mut self, buf: &[u8], idle: Duration) -> Result<(), Error> {
        let write = async {
            match self {
                DataStream::Plain(s) => s.write_all(buf).await,
                DataStream::Tls { stream, .. } => stream.write_all(buf).await,
            }
        };
        Ok(timeout(idle, write)
            .await
            .map_err(|_| Error::Timeout("sending data"))??)
    }

    /// Ends an upload: TLS close_notify (so the server can tell a complete file from a cut one), then FIN.
    async fn finish(&mut self, idle: Duration) -> Result<(), Error> {
        let shut = async {
            match self {
                DataStream::Plain(s) => s.shutdown().await,
                DataStream::Tls { stream, .. } => stream.shutdown().await,
            }
        };
        Ok(timeout(idle, shut)
            .await
            .map_err(|_| Error::Timeout("closing the data connection"))??)
    }

    /// After an upload's `finish`: read until the server closes its side. Closing a socket with unread bytes (a
    /// TLS 1.3 session ticket, say) sends a TCP reset, which can make the server's kernel drop the tail of the
    /// upload before the server has read it. Bounded in bytes and time; errors here don't matter.
    async fn drain(&mut self, limit: Duration) {
        let mut buf = [0u8; 4096];
        let mut total = 0usize;
        let end = Instant::now() + limit;
        while total < 1 << 20 {
            match timeout_at(end, self.read_some(&mut buf, limit)).await {
                Ok(Ok(n)) if n > 0 => total += n,
                _ => return,
            }
        }
    }

    fn clean_eof(&self) -> Option<bool> {
        match self {
            DataStream::Plain(_) => None,
            DataStream::Tls { clean_eof, .. } => Some(*clean_eof),
        }
    }
}

impl Session {
    /// Connects, protects (FTPS) and logs in. On any refusal in TLS mode the connection fails; nothing is retried
    /// in clear text.
    pub async fn connect(config: &Config, creds: &Credentials) -> Result<Session, Error> {
        let tcp = connect_tcp(&config.host, config.port, config.connect_timeout).await?;
        configure_control_socket(&tcp, config.tcp_keepalive)?;
        let mut ctrl = Control::new(tcp, config.reply_timeout)?;

        let mut greeting = ctrl.read_reply().await?;
        for _ in 0..3 {
            if greeting.code() != 120 {
                break;
            }
            greeting = ctrl.read_reply().await?;
        }
        if greeting.code() != 220 {
            return Err(Error::Unexpected {
                verb: "greeting",
                reply: greeting.text(),
            });
        }

        let tls = match config.security {
            Security::ExplicitTls => {
                let ctx = TlsContext::new(&config.host, &config.trust, config.pinned_cert)?;
                let r = ctrl.command(Verb::Auth, Some(b"TLS".as_slice())).await?;
                if r.code() != 234 {
                    return Err(Error::TlsRefused(r.text()));
                }
                ctrl.upgrade(&ctx, config.connect_timeout).await?;
                Some(ctx)
            }
            Security::Unencrypted => None,
        };
        let control_cert = ctrl.peer_certificate();
        if tls.is_some() && control_cert.is_none() {
            return Err(Error::Tls("the server presented no certificate".into()));
        }

        let mut s = Session {
            ctrl,
            tls,
            control_cert,
            features: Features::default(),
            host: config.host.clone(),
            port: config.port,
            use_pasv_address: config.use_pasv_address,
            connect_timeout: config.connect_timeout,
            data_timeout: config.data_timeout,
            epsv_refused: false,
            last_pasv_reported: None,
            poisoned: false,
        };

        // PBSZ/PROT before USER where the server allows it, so a server that would leave files in clear text is
        // refused before the password is sent; servers that want a login first get them right after it.
        let mut protected = false;
        if s.tls.is_some() {
            protected = s.protect(true).await?;
        }
        s.login(creds).await?;
        if s.tls.is_some() && !protected {
            s.protect(false).await?;
        }

        let feat = s.ctrl.command(Verb::Feat, None).await?;
        s.features = Features::parse(&feat);
        if s.features.utf8 {
            // RFC 2640 servers use UTF-8 once they list UTF8; some (IIS) also want this. Its answer doesn't matter.
            s.ctrl
                .command(Verb::Opts, Some(b"UTF8 ON".as_slice()))
                .await?;
            s.ctrl.set_encoding(Encoding::Utf8);
        }
        // Binary mode only (text mode is XFER-103, later).
        let r = s.ctrl.command(Verb::Type, Some(b"I".as_slice())).await?;
        if !r.is_ok() {
            return Err(rejected(Verb::Type, &r));
        }
        Ok(s)
    }

    /// `PBSZ 0` + `PROT P`. Before login, "log in first" (530/503) returns `Ok(false)` so it is retried after login;
    /// any other refusal is final.
    async fn protect(&mut self, before_login: bool) -> Result<bool, Error> {
        for (verb, arg) in [(Verb::Pbsz, &b"0"[..]), (Verb::Prot, &b"P"[..])] {
            let r = self.ctrl.command(verb, Some(arg)).await?;
            if r.is_ok() {
                continue;
            }
            if before_login && matches!(r.code(), 530 | 503) {
                return Ok(false);
            }
            return Err(Error::ProtRefused(r.text()));
        }
        Ok(true)
    }

    async fn login(&mut self, creds: &Credentials) -> Result<(), Error> {
        let (user, pass, account): (&[u8], &[u8], Option<&[u8]>) = match creds {
            Credentials::Anonymous => (b"anonymous", ANONYMOUS_PASSWORD.as_bytes(), None),
            Credentials::User {
                user,
                password,
                account,
            } => (
                user.as_bytes(),
                password.expose(),
                account.as_ref().map(|a| a.expose()),
            ),
        };
        let r = self.ctrl.command(Verb::User, Some(user)).await?;
        let r = match r.code() {
            230 => return Ok(()),
            331 => {
                let r = self.ctrl.command(Verb::Pass, Some(pass)).await?;
                match r.code() {
                    230 | 202 => return Ok(()),
                    332 => r,
                    _ => return Err(Error::LoginFailed(r.text_scrubbed(Some(pass)))),
                }
            }
            332 => r,
            _ => return Err(Error::LoginFailed(r.text())),
        };
        // 332: the server wants an account.
        let Some(acct) = account else {
            return Err(Error::LoginFailed(r.text_scrubbed(Some(pass))));
        };
        let r = self.ctrl.command(Verb::Acct, Some(acct)).await?;
        if r.is_ok() {
            Ok(())
        } else {
            Err(Error::LoginFailed(r.text_scrubbed(Some(acct))))
        }
    }

    pub fn features(&self) -> &Features {
        &self.features
    }

    pub fn caps(&self) -> Caps {
        self.features.caps()
    }

    pub fn is_encrypted(&self) -> bool {
        self.ctrl.is_tls()
    }

    /// "TLSv1_3" / "TLSv1_2", for the identity strip and the test record (R1 acceptance 17).
    pub fn tls_version(&self) -> Option<String> {
        self.ctrl.tls_version().map(|v| format!("{v:?}"))
    }

    pub fn encoding(&self) -> Encoding {
        self.ctrl.encoding()
    }

    pub fn peer(&self) -> SocketAddr {
        self.ctrl.peer()
    }

    /// The address the last PASV reply named (whether or not it was used), so the UI can show it (B3).
    pub fn last_pasv_reported(&self) -> Option<SocketAddrV4> {
        self.last_pasv_reported
    }

    /// The control connection's certificate (DER), for the identity strip.
    pub fn server_certificate(&self) -> Option<&[u8]> {
        self.control_cert.as_deref()
    }

    fn begin(&mut self) -> Result<(), Error> {
        if self.poisoned {
            return Err(Error::Poisoned);
        }
        // Stays set if the operation's future is dropped before `end`.
        self.poisoned = true;
        Ok(())
    }

    fn end<T>(&mut self, r: Result<T, Error>) -> Result<T, Error> {
        self.poisoned = matches!(&r, Err(e) if e.breaks_session());
        r
    }

    async fn simple(&mut self, verb: Verb, path: &[u8]) -> Result<Reply, Error> {
        let r = self.ctrl.command(verb, Some(absolute(path)?)).await?;
        if r.is_ok() {
            Ok(r)
        } else {
            Err(rejected(verb, &r))
        }
    }

    /// Current directory (raw bytes).
    pub async fn pwd(&mut self) -> Result<Vec<u8>, Error> {
        self.begin()?;
        let r = async {
            let r = self.ctrl.command(Verb::Pwd, None).await?;
            if r.code() != 257 {
                return Err(rejected(Verb::Pwd, &r));
            }
            parse_quoted(r.first_line()).ok_or(Error::Protocol("malformed PWD reply"))
        }
        .await;
        self.end(r)
    }

    pub async fn cwd(&mut self, path: &[u8]) -> Result<(), Error> {
        self.begin()?;
        let r = self.simple(Verb::Cwd, path).await.map(drop);
        self.end(r)
    }

    pub async fn mkd(&mut self, path: &[u8]) -> Result<(), Error> {
        self.begin()?;
        let r = self.simple(Verb::Mkd, path).await.map(drop);
        self.end(r)
    }

    pub async fn rmd(&mut self, path: &[u8]) -> Result<(), Error> {
        self.begin()?;
        let r = self.simple(Verb::Rmd, path).await.map(drop);
        self.end(r)
    }

    pub async fn dele(&mut self, path: &[u8]) -> Result<(), Error> {
        self.begin()?;
        let r = self.simple(Verb::Dele, path).await.map(drop);
        self.end(r)
    }

    /// `RNFR from` + `RNTO to`. Whether an existing `to` is overwritten depends on the server: the integrity layer
    /// probes first (R1 Q1 `CheckedRename`).
    pub async fn rename(&mut self, from: &[u8], to: &[u8]) -> Result<(), Error> {
        self.begin()?;
        let r = async {
            let (from, to) = (absolute(from)?, absolute(to)?);
            // Check both before sending either, so a bad `to` never leaves a pending RNFR.
            crate::command::check_argument(to, self.ctrl.encoding()).map_err(|reason| {
                Error::UnsafeArgument {
                    verb: "RNTO",
                    reason,
                }
            })?;
            let r = self.ctrl.command(Verb::Rnfr, Some(from)).await?;
            if r.code() != 350 {
                return Err(rejected(Verb::Rnfr, &r));
            }
            let r = self.ctrl.command(Verb::Rnto, Some(to)).await?;
            if r.is_ok() {
                Ok(())
            } else {
                Err(rejected(Verb::Rnto, &r))
            }
        }
        .await;
        self.end(r)
    }

    pub async fn size(&mut self, path: &[u8]) -> Result<u64, Error> {
        self.begin()?;
        let r = async {
            let r = self.ctrl.command(Verb::Size, Some(absolute(path)?)).await?;
            if r.code() != 213 {
                return Err(rejected(Verb::Size, &r));
            }
            let t = r.first_line().trim_ascii();
            std::str::from_utf8(t)
                .ok()
                .filter(|s| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit()))
                .and_then(|s| s.parse().ok())
                .ok_or(Error::Protocol("malformed SIZE reply"))
        }
        .await;
        self.end(r)
    }

    /// Exact modification time (UTC).
    pub async fn mdtm(&mut self, path: &[u8]) -> Result<Timestamp, Error> {
        self.begin()?;
        let r = async {
            let r = self.ctrl.command(Verb::Mdtm, Some(absolute(path)?)).await?;
            if r.code() != 213 {
                return Err(rejected(Verb::Mdtm, &r));
            }
            parse_time14(r.first_line().trim_ascii()).ok_or(Error::Protocol("malformed MDTM reply"))
        }
        .await;
        self.end(r)
    }

    /// Facts of one path (the per-file probe conflict decisions use, R1 M7).
    pub async fn mlst(&mut self, path: &[u8]) -> Result<Entry, Error> {
        self.begin()?;
        let r = async {
            if !self.features.mlsd {
                return Err(Error::Unsupported("MLST"));
            }
            let path = absolute(path)?;
            let r = self.ctrl.command(Verb::Mlst, Some(path)).await?;
            if r.code() != 250 {
                return Err(rejected(Verb::Mlst, &r));
            }
            let name = path
                .rsplit(|&b| b == b'/')
                .find(|c| !c.is_empty())
                .unwrap_or(b"/".as_slice());
            parse_mlst_reply(&r, name).ok_or(Error::Protocol("malformed MLST reply"))
        }
        .await;
        self.end(r)
    }

    /// Lists `dir` (absolute). `MLSD <dir>` when the server has it, else `CWD <dir>` + bare `LIST` (B2).
    pub async fn list(&mut self, dir: &[u8]) -> Result<Listing, Error> {
        self.begin()?;
        let r = self.list_inner(dir).await;
        self.end(r)
    }

    async fn list_inner(&mut self, dir: &[u8]) -> Result<Listing, Error> {
        let dir = absolute(dir)?;
        let (source, mut data) = if self.features.mlsd {
            (
                ListSource::Mlsd,
                self.start_transfer(Verb::Mlsd, Some(dir)).await?,
            )
        } else {
            crate::command::check_argument(dir, self.ctrl.encoding()).map_err(|reason| {
                Error::UnsafeArgument {
                    verb: "CWD",
                    reason,
                }
            })?;
            let r = self.ctrl.command(Verb::Cwd, Some(dir)).await?;
            if !r.is_ok() {
                return Err(rejected(Verb::Cwd, &r));
            }
            (
                ListSource::List,
                self.start_transfer(Verb::List, None).await?,
            )
        };
        let verb = if source == ListSource::Mlsd {
            Verb::Mlsd
        } else {
            Verb::List
        };
        let mut listing = Listing::new(source);
        let complete = read_lines(&mut data, &mut listing, self.data_timeout).await?;
        drop(data);
        let r = self.ctrl.read_reply().await?;
        // After an early stop (cap reached) the server reports the aborted transfer; that is expected.
        if complete && !r.is_ok() {
            return Err(rejected(verb, &r));
        }
        Ok(listing)
    }

    /// Downloads `path` into `out`, streamed.
    pub async fn retr<W: AsyncWrite + Unpin + ?Sized>(
        &mut self,
        path: &[u8],
        out: &mut W,
    ) -> Result<Transfer, Error> {
        self.begin()?;
        let r = async {
            let mut data = self
                .start_transfer(Verb::Retr, Some(absolute(path)?))
                .await?;
            let mut buf = vec![0u8; CHUNK];
            let mut total = 0u64;
            loop {
                let n = data.read_some(&mut buf, self.data_timeout).await?;
                if n == 0 {
                    break;
                }
                out.write_all(&buf[..n]).await?;
                total += n as u64;
            }
            out.flush().await?;
            let clean = data.clean_eof();
            drop(data);
            let r = self.ctrl.read_reply().await?;
            if !r.is_ok() {
                return Err(rejected(Verb::Retr, &r));
            }
            Ok(Transfer {
                bytes: total,
                tls_clean_close: clean,
            })
        }
        .await;
        self.end(r)
    }

    /// Uploads `input` to `path`, streamed. Writes straight to `path`: temp names and commit are the integrity
    /// layer's job (R1 Q1, B6).
    pub async fn stor<R: AsyncRead + Unpin + ?Sized>(
        &mut self,
        path: &[u8],
        input: &mut R,
    ) -> Result<Transfer, Error> {
        self.begin()?;
        let r = async {
            let mut data = self
                .start_transfer(Verb::Stor, Some(absolute(path)?))
                .await?;
            let mut buf = vec![0u8; CHUNK];
            let mut total = 0u64;
            loop {
                let n = input.read(&mut buf).await?;
                if n == 0 {
                    break;
                }
                data.write_all(&buf[..n], self.data_timeout).await?;
                total += n as u64;
            }
            data.finish(self.data_timeout).await?;
            data.drain(self.data_timeout.min(Duration::from_secs(10)))
                .await;
            drop(data);
            let r = self.ctrl.read_reply().await?;
            if !r.is_ok() {
                return Err(rejected(Verb::Stor, &r));
            }
            Ok(Transfer {
                bytes: total,
                tls_clean_close: None,
            })
        }
        .await;
        self.end(r)
    }

    /// Opens the passive data connection, sends `verb`, waits for the 1xx and, on FTPS, runs the TLS handshake
    /// with the control connection's config (session reuse) and checks the certificate is the same.
    async fn start_transfer(
        &mut self,
        verb: Verb,
        arg: Option<&[u8]>,
    ) -> Result<DataStream, Error> {
        if let Some(a) = arg {
            // Refuse a bad argument before any EPSV/PASV is sent.
            crate::command::check_argument(a, self.ctrl.encoding()).map_err(|reason| {
                Error::UnsafeArgument {
                    verb: verb.name(),
                    reason,
                }
            })?;
        }
        let tcp = self.open_passive().await?;
        let r = self.ctrl.command(verb, arg).await?;
        if !r.is_preliminary() {
            if r.is_ok() {
                return Err(Error::Unexpected {
                    verb: verb.name(),
                    reply: r.text(),
                });
            }
            return Err(rejected(verb, &r));
        }
        let Some(tls) = &self.tls else {
            return Ok(DataStream::Plain(tcp));
        };
        let hs = tls.connector.connect(tls.name.clone(), tcp);
        let stream = timeout(self.connect_timeout, hs)
            .await
            .map_err(|_| Error::Timeout("in the data connection's TLS handshake"))?
            .map_err(|e| tls.handshake_error(e))?;
        let cert = stream
            .get_ref()
            .1
            .peer_certificates()
            .and_then(|c| c.first());
        if cert.is_none() || cert != self.control_cert.as_ref() {
            return Err(Error::DataCertMismatch);
        }
        Ok(DataStream::Tls {
            stream: Box::new(stream),
            clean_eof: true,
        })
    }

    async fn open_passive(&mut self) -> Result<TcpStream, Error> {
        let peer = self.ctrl.peer();
        let mut target = None;
        if peer.is_ipv6() || !self.epsv_refused {
            let r = self.ctrl.command(Verb::Epsv, None).await?;
            if r.code() == 229 {
                target = Some(SocketAddr::new(peer.ip(), parse_epsv(&r)?));
            } else if peer.is_ipv6() {
                return Err(Error::EpsvRequired(r.text()));
            } else if r.is_permanent_error() {
                self.epsv_refused = true;
            } else {
                return Err(rejected(Verb::Epsv, &r));
            }
        }
        let target = match target {
            Some(t) => t,
            None => {
                let r = self.ctrl.command(Verb::Pasv, None).await?;
                if r.code() != 227 {
                    return Err(rejected(Verb::Pasv, &r));
                }
                let reported = parse_pasv(&r)?;
                self.last_pasv_reported = Some(reported);
                pasv_target(peer, reported, self.use_pasv_address)
            }
        };
        let deadline = Instant::now() + self.connect_timeout;
        timeout_at(deadline, TcpStream::connect(target))
            .await
            .map_err(|_| Error::Timeout("opening the data connection"))?
            .map_err(|e| Error::Connect(format!("data connection to {target}: {e}")))
    }

    /// Sends QUIT and closes. Errors are ignored: the session ends either way.
    pub async fn quit(mut self) {
        if !self.poisoned {
            let _ = self.ctrl.command(Verb::Quit, None).await;
        }
    }
}

/// Reads listing lines from `data` into `listing`. Returns false if it stopped early at a cap.
async fn read_lines(
    data: &mut DataStream,
    listing: &mut Listing,
    idle: Duration,
) -> Result<bool, Error> {
    let mut line: Vec<u8> = Vec::with_capacity(512);
    let mut chunk = vec![0u8; 64 * 1024];
    let mut skipping = false;
    loop {
        let n = data.read_some(&mut chunk, idle).await?;
        if n == 0 {
            if !line.is_empty() && !skipping && !listing.push_line(strip_cr(&line)) {
                return Ok(false);
            }
            return Ok(true);
        }
        let mut rest = &chunk[..n];
        while let Some(i) = rest.iter().position(|&b| b == b'\n') {
            let head = &rest[..i];
            rest = &rest[i + 1..];
            if skipping {
                skipping = false;
            } else if line.len() + head.len() > MAX_LINE + 1 {
                if !listing.overlong_line() {
                    return Ok(false);
                }
            } else {
                line.extend_from_slice(head);
                if !listing.push_line(strip_cr(&line)) {
                    return Ok(false);
                }
            }
            line.clear();
        }
        if !skipping {
            if line.len() + rest.len() > MAX_LINE + 1 {
                line.clear();
                skipping = true;
                if !listing.overlong_line() {
                    return Ok(false);
                }
            } else {
                line.extend_from_slice(rest);
            }
        }
    }
}

fn strip_cr(line: &[u8]) -> &[u8] {
    line.strip_suffix(b"\r").unwrap_or(line)
}

/// `257 "/a ""quoted"" dir" is current` → `/a "quoted" dir`.
fn parse_quoted(text: &[u8]) -> Option<Vec<u8>> {
    let start = text.iter().position(|&b| b == b'"')? + 1;
    let mut out = Vec::new();
    let mut i = start;
    while i < text.len() {
        if text[i] == b'"' {
            if text.get(i + 1) == Some(&b'"') {
                out.push(b'"');
                i += 2;
                continue;
            }
            return Some(out);
        }
        out.push(text[i]);
        i += 1;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pwd_quoting() {
        assert_eq!(
            parse_quoted(b"\"/home/u\" is the current directory").unwrap(),
            b"/home/u"
        );
        assert_eq!(parse_quoted(b"\"/a \"\"b\"\"\" ok").unwrap(), b"/a \"b\"");
        assert!(parse_quoted(b"\"/unterminated").is_none());
        assert!(parse_quoted(b"no quotes").is_none());
    }

    #[test]
    fn paths_must_be_absolute() {
        assert!(absolute(b"/x").is_ok());
        assert!(matches!(absolute(b"x"), Err(Error::RelativePath)));
        assert!(matches!(absolute(b""), Err(Error::RelativePath)));
        assert_eq!(join(b"/a", &RemoteName::from_bytes(b"b")), b"/a/b");
        assert_eq!(join(b"/", &RemoteName::from_bytes(b"b")), b"/b");
    }
}
