//! The control connection: the only owner of the control socket (FTP_COMMANDER_R1 B1).
//!
//! The socket is a private field of [`Control`]; nothing outside this module can reach it. [`Control::send`] is the
//! one function that writes to it, and it only accepts a [`Line`], which only [`Line::build`] can make. A source
//! test below checks that this stays true.

use crate::command::{Encoding, Line, Verb};
use crate::error::Error;
use crate::reply::{MAX_LINE, Reply, ReplyParser};
use crate::tls::TlsContext;
use rustls::pki_types::CertificateDer;
use std::net::SocketAddr;
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio::time::{Instant, timeout_at};
use tokio_rustls::client::TlsStream;

enum Socket {
    Plain(TcpStream),
    Tls(Box<TlsStream<TcpStream>>),
    /// Between a failed upgrade and the end of the session.
    Gone,
}

pub(crate) struct Control {
    socket: Socket,
    /// Bytes read but not yet consumed as lines. Never more than `MAX_LINE` + one read.
    buf: Vec<u8>,
    encoding: Encoding,
    reply_timeout: Duration,
    peer: SocketAddr,
}

impl Control {
    pub(crate) fn new(tcp: TcpStream, reply_timeout: Duration) -> Result<Control, Error> {
        let peer = tcp.peer_addr()?;
        Ok(Control {
            socket: Socket::Plain(tcp),
            buf: Vec::with_capacity(1024),
            encoding: Encoding::Raw,
            reply_timeout,
            peer,
        })
    }

    pub(crate) fn peer(&self) -> SocketAddr {
        self.peer
    }

    pub(crate) fn encoding(&self) -> Encoding {
        self.encoding
    }

    pub(crate) fn set_encoding(&mut self, enc: Encoding) {
        self.encoding = enc;
    }

    /// The one writer of the control socket.
    pub(crate) async fn send(&mut self, line: &Line) -> Result<(), Error> {
        let deadline = Instant::now() + self.reply_timeout;
        let bytes = line.as_bytes();
        let write = async {
            match &mut self.socket {
                Socket::Plain(s) => s.write_all(bytes).await,
                Socket::Tls(s) => s.write_all(bytes).await,
                Socket::Gone => Err(std::io::ErrorKind::NotConnected.into()),
            }
        };
        timeout_at(deadline, write)
            .await
            .map_err(|_| Error::Timeout("sending a command"))??;
        if let Socket::Tls(s) = &mut self.socket {
            timeout_at(deadline, s.flush())
                .await
                .map_err(|_| Error::Timeout("sending a command"))??;
        }
        Ok(())
    }

    /// Builds `verb arg` with this connection's encoding, sends it and reads the reply.
    pub(crate) async fn command(&mut self, verb: Verb, arg: Option<&[u8]>) -> Result<Reply, Error> {
        let line = Line::build(verb, arg, self.encoding)?;
        debug_assert_eq!(line.verb(), verb);
        self.send(&line).await?;
        self.read_reply().await
    }

    /// Reads one complete reply within the reply timeout.
    pub(crate) async fn read_reply(&mut self) -> Result<Reply, Error> {
        let deadline = Instant::now() + self.reply_timeout;
        let mut parser = ReplyParser::default();
        loop {
            while let Some(line) = self.take_line()? {
                if let Some(reply) = parser.push(&line)? {
                    return Ok(reply);
                }
            }
            let mut chunk = [0u8; 2048];
            let read = async {
                match &mut self.socket {
                    Socket::Plain(s) => s.read(&mut chunk).await,
                    Socket::Tls(s) => s.read(&mut chunk).await,
                    Socket::Gone => Err(std::io::ErrorKind::NotConnected.into()),
                }
            };
            let n = timeout_at(deadline, read)
                .await
                .map_err(|_| Error::Timeout("waiting for the server's reply"))??;
            if n == 0 {
                return Err(Error::Io(std::io::Error::new(
                    std::io::ErrorKind::UnexpectedEof,
                    "the server closed the control connection",
                )));
            }
            self.buf.extend_from_slice(&chunk[..n]);
        }
    }

    /// Next complete line from the buffer (CR LF or bare LF), or `None` if more bytes are needed.
    fn take_line(&mut self) -> Result<Option<Vec<u8>>, Error> {
        match self.buf.iter().position(|&b| b == b'\n') {
            Some(i) => {
                if i > MAX_LINE + 1 {
                    return Err(Error::LineTooLong);
                }
                let mut line: Vec<u8> = self.buf.drain(..=i).collect();
                line.pop();
                if line.last() == Some(&b'\r') {
                    line.pop();
                }
                Ok(Some(line))
            }
            None if self.buf.len() > MAX_LINE + 1 => Err(Error::LineTooLong),
            None => Ok(None),
        }
    }

    /// `AUTH TLS` succeeded: run the TLS handshake on the control socket. Bytes the server sent after its 234 reply
    /// and before the handshake would be unauthenticated plaintext "replies", so their presence is an error.
    pub(crate) async fn upgrade(
        &mut self,
        tls: &TlsContext,
        handshake_timeout: Duration,
    ) -> Result<(), Error> {
        if !self.buf.is_empty() {
            return Err(Error::Protocol(
                "the server sent data between AUTH TLS and the TLS handshake",
            ));
        }
        let Socket::Plain(tcp) = std::mem::replace(&mut self.socket, Socket::Gone) else {
            return Err(Error::Protocol(
                "the control connection is already encrypted",
            ));
        };
        let hs = tls.connector.connect(tls.name.clone(), tcp);
        let stream = tokio::time::timeout(handshake_timeout, hs)
            .await
            .map_err(|_| Error::Timeout("in the TLS handshake"))?
            .map_err(|e| tls.handshake_error(e))?;
        self.socket = Socket::Tls(Box::new(stream));
        Ok(())
    }

    pub(crate) fn is_tls(&self) -> bool {
        matches!(self.socket, Socket::Tls(_))
    }

    /// The server's end-entity certificate on the control connection.
    pub(crate) fn peer_certificate(&self) -> Option<CertificateDer<'static>> {
        match &self.socket {
            Socket::Tls(s) => s
                .get_ref()
                .1
                .peer_certificates()
                .and_then(|c| c.first())
                .cloned(),
            _ => None,
        }
    }

    pub(crate) fn tls_version(&self) -> Option<rustls::ProtocolVersion> {
        match &self.socket {
            Socket::Tls(s) => s.get_ref().1.protocol_version(),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    /// Every source file of the crate, for the "one writer" checks.
    const SOURCES: &[(&str, &str)] = &[
        ("lib.rs", include_str!("lib.rs")),
        ("command.rs", include_str!("command.rs")),
        ("control.rs", include_str!("control.rs")),
        ("error.rs", include_str!("error.rs")),
        ("feat.rs", include_str!("feat.rs")),
        ("listing.rs", include_str!("listing.rs")),
        ("passive.rs", include_str!("passive.rs")),
        ("reply.rs", include_str!("reply.rs")),
        ("session.rs", include_str!("session.rs")),
        ("tls.rs", include_str!("tls.rs")),
    ];

    fn production(src: &str) -> &str {
        src.split("#[cfg(test)]").next().unwrap()
    }

    #[test]
    fn the_source_list_is_complete() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut on_disk: Vec<String> = std::fs::read_dir(dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .filter(|n| n.ends_with(".rs"))
            .collect();
        on_disk.sort();
        let mut listed: Vec<String> = SOURCES.iter().map(|(n, _)| n.to_string()).collect();
        listed.sort();
        assert_eq!(
            on_disk, listed,
            "add new source files to SOURCES so the writer checks cover them"
        );
    }

    /// B1: nothing but `Control::send` writes to the control socket, and only `Line::build` makes lines.
    #[test]
    fn the_control_socket_has_one_writer() {
        let control = production(include_str!("control.rs"));
        // Two arms of one match (plain and TLS socket) inside `send`; nothing else writes in this module.
        assert_eq!(control.matches(".write_all(").count(), 2);
        let send = control.find("pub(crate) async fn send(").unwrap();
        let next_fn = control[send + 10..].find("pub(crate) ").unwrap() + send + 10;
        assert_eq!(
            control[send..next_fn].matches(".write_all(").count(),
            2,
            "both writes are inside send()"
        );
        for (name, src) in SOURCES {
            let src = production(src);
            assert!(
                !src.contains(".poll_write(") && !src.contains(".write_vectored("),
                "{name}"
            );
            if *name != "control.rs" {
                assert!(
                    !src.contains("Socket::"),
                    "{name} must not touch the control socket"
                );
            }
            if *name != "command.rs" {
                assert!(
                    !src.contains("Line {"),
                    "{name} must not construct a Line directly"
                );
            }
        }
        // `command` is the only other sender in this module, and it goes through `Line::build`.
        assert_eq!(control.matches("self.send(").count(), 1);
        assert_eq!(control.matches("Line::build(").count(), 1);
    }
}
