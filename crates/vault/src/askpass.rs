//! `SSH_ASKPASS` broker (Unix): hands one stored password to system OpenSSH without putting it in argv, in the
//! environment, or typing it into the PTY. This is the askpass *adapter* of the auth broker; it is not the broker.
//!
//! # Status and P0 rules (Fable DES-005 B2-B4, §2)
//!
//! - **Do NOT set `SSH_ASKPASS_REQUIRE=force` until the in-pane auth broker handles every prompt kind** (password,
//!   key passphrase, keyboard-interactive/2FA, the first-use host-key question, security-key notices). With `force`
//!   every prompt goes to the helper and ssh never falls back to the terminal, so an unhandled kind just fails.
//!   Until then the app may build and test this path, but must not enable it for users.
//! - Pass `-o PreferredAuthentications=publickey,password,keyboard-interactive` for sessions with a password
//!   credential (ssh tries keyboard-interactive before `password` by default, and only the `password` method's
//!   client-generated prompt is ever answered).
//! - **Never release to jump hops or keyboard-interactive prompts in P0.** Structurally: the peer's parent pid must be
//!   the `ssh` the pane spawned (a jump hop's `ssh` is a grandchild), and only the exact
//!   `"{user}@{host}'s password: "` prompt is answered.
//! - Only for the pane's interactive `ssh`: never set these variables for the Files slave (`BatchMode=yes`) or for
//!   local shell tabs.
//! - The app should also pass `-o StrictHostKeyChecking=ask`, require `ssh -V` ≥ 8.5, and pre-flight `ssh -G` so the
//!   resolved host/user are inside the credential's scope (DES-005 B2 points 3-5); those checks live in the app.
//!
//! # Wiring
//!
//! 1. Release the secret: `CredentialStore::release_for_host(id, host)` (scope from the keychain record; refuses
//!    rejected credentials). Apply the app-level presence gate if `require_presence`.
//! 2. [`Server::bind`] with the private socket directory (mode 0700, owned by us: the app's
//!    `connect::control_dir()`), [`Expected`] `{user, host}` (the names ssh will print in its prompt, i.e. after
//!    `HostName`/`HostKeyAlias` resolution), and the secret. This creates a uniquely named socket (mode 0600) and a
//!    random 256-bit [`Token`].
//! 3. Spawn `ssh` with the variables from [`Server::child_env`]:
//!    `SSH_ASKPASS=<absolute helper path>`, `SSH_ASKPASS_REQUIRE=force` (see the rule above),
//!    `MYXTERM_ASKPASS_SOCK=<socket path>`, `MYXTERM_ASKPASS_TOKEN=<64 hex>`.
//! 4. On a worker thread, loop `server.serve_one(remaining, ssh_child.id())` until ssh exits, the tab closes or the
//!    connect timeout passes; stop it from another thread with [`Server::canceller`]. Each call accepts one helper
//!    connection and returns an [`Event`]:
//!    - [`Event::Released`]: the secret was sent. It is sent **at most once per server**; the secret is wiped right
//!      after and the token is spent.
//!    - [`Event::Rejected`]: the expected password prompt came again after the release, i.e. the server rejected the
//!      stored password. The helper gets `Declined` (never a resend); the app calls
//!      `CredentialStore::mark_rejected(id)` and shows the "Stored password was rejected" card.
//!    - [`Event::Declined`]: wrong token, wrong parent process, or another prompt; nothing was sent.
//!    - [`Event::Cancelled`]: [`Canceller::cancel`] was called.
//!
//!    The server closes itself after [`MAX_CONNECTIONS`] connections. Dropping it removes the socket.
//! 5. ssh runs the helper as `helper "<prompt>"` with stdout on a pipe. Prefer a small separate helper binary; if
//!    the app re-executes itself, the very first lines of `main` (before any window, GPU, config or logging work)
//!    must be:
//!    ```ignore
//!    if let Some(code) = myxterm_vault::askpass::helper_main() { std::process::exit(code) }
//!    ```
//!    [`helper_main`] acts only when both `MYXTERM_ASKPASS_*` variables are set and there is exactly one argument.
//!    It prints the secret plus `\n` and returns 0; returns 1 when declined or on error; returns 2, without
//!    contacting the broker, for prompts that are not password prompts ([`looks_like_password_prompt`]): those
//!    belong to the broker's cards.
//!
//! # Peer checks, in order (any failure: nothing is sent)
//!
//! 1. Peer effective uid equals ours (`getpeereid` / `SO_PEERCRED`).
//! 2. Peer pid from the socket (`LOCAL_PEERPID` / `SO_PEERCRED`).
//! 3. The peer's parent pid equals `expected_parent_pid` (macOS: `/bin/ps -o ppid= -p <pid>` with a cleared
//!    environment, since `sysctl(KERN_PROC)` / `proc_pidinfo` need `unsafe` or a bindgen-built crate; Linux:
//!    `/proc/<pid>/stat`). The helper is blocked on the socket while this runs, so its pid can't be reused.
//! 4. Token matches (constant time), not yet spent by a release.
//! 5. Prompt is exactly the expected password prompt.
//!
//! TODO (DES-005 §2.3 step 3): verify the peer's executable path is the MyXterm helper. Not implemented.
//!
//! # Why the token in the child environment is acceptable
//!
//! The token is a nonce, not the secret. A same-uid process can read it (`ps eww`), which is why it is not the only
//! check: the parent-pid check ties the request to the `ssh` the pane spawned, the release happens at most once, the
//! server lives only for one connection attempt, and the socket sits in a 0700 directory. A same-uid attacker that
//! wins the race against ssh's own helper still gets nothing unless its process is a child of that `ssh`.
//!
//! Caveats: OpenSSH reads at most 1023 bytes from the helper, so longer secrets (and secrets with NUL, CR or LF) are
//! refused by [`Server::bind`]. `%C` ControlMaster sharing means a second tab to the same user@host:port reuses the
//! master and asks nothing. Never add `MYXTERM_*` to `SendEnv`.

use crate::Secret;
use nix::poll::{PollFd, PollFlags, PollTimeout, poll};
use std::ffi::OsString;
use std::io::{Read, Write};
use std::os::fd::AsFd;
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};
use subtle::ConstantTimeEq;
use zeroize::{Zeroize, Zeroizing};

pub const ENV_SOCK: &str = "MYXTERM_ASKPASS_SOCK";
pub const ENV_TOKEN: &str = "MYXTERM_ASKPASS_TOKEN";
/// Longest prompt accepted on the wire.
pub const MAX_PROMPT: usize = 4096;
/// Longest secret the broker serves: OpenSSH's askpass reader keeps at most 1023 bytes.
pub const MAX_SECRET: usize = 1023;
/// A server closes itself after this many helper connections (ssh asks at most a few times per connection).
pub const MAX_CONNECTIONS: u32 = 8;
const MAX_FIELD: usize = 255;
/// Wire magic; the last byte is the protocol version.
const MAGIC: &[u8; 4] = b"MXA\x01";
const TOKEN_LEN: usize = 32;
/// Per-connection handshake limit (the client is a local helper; it has no reason to be slow).
const IO_TIMEOUT: Duration = Duration::from_secs(2);
/// macOS `sun_path` is 104 bytes including the NUL (Linux: 108).
const MAX_SOCKET_PATH: usize = 103;

#[derive(Debug)]
pub enum Error {
    Io(std::io::Error),
    /// The socket directory is not a 0700 directory owned by us (or is a symlink).
    InsecureDir(String),
    /// The socket path would exceed the platform's `sun_path` limit.
    PathTooLong(PathBuf),
    /// The secret can't be served through askpass (empty, too long, or contains NUL/CR/LF).
    InvalidSecret(&'static str),
    /// The expected user/host is empty, too long, or contains control characters.
    InvalidExpected(&'static str),
    /// No connection within the timeout.
    Timeout,
    /// The connecting process runs as another user (the connection was dropped, nothing sent).
    PeerUid {
        expected: u32,
        got: u32,
    },
    /// Malformed or oversized message.
    Protocol(&'static str),
    /// The server is closed (cancelled, exhausted, or its socket is gone).
    Closed,
    /// `MYXTERM_ASKPASS_SOCK` / `MYXTERM_ASKPASS_TOKEN` missing or malformed (helper side).
    Env(&'static str),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::Io(e) => write!(f, "askpass: {e}"),
            Error::InsecureDir(m) => write!(f, "askpass: insecure socket directory: {m}"),
            Error::PathTooLong(p) => write!(f, "askpass: socket path too long: {}", p.display()),
            Error::InvalidSecret(m) => write!(f, "askpass: {m}"),
            Error::InvalidExpected(m) => write!(f, "askpass: {m}"),
            Error::Timeout => f.write_str("askpass: no request before the timeout"),
            Error::PeerUid { expected, got } => {
                write!(f, "askpass: peer uid {got} is not ours ({expected})")
            }
            Error::Protocol(m) => write!(f, "askpass: protocol error: {m}"),
            Error::Closed => f.write_str("askpass: the broker for this connection is closed"),
            Error::Env(m) => write!(f, "askpass: {m}"),
        }
    }
}

impl std::error::Error for Error {}

impl From<std::io::Error> for Error {
    fn from(e: std::io::Error) -> Self {
        Error::Io(e)
    }
}

pub type Result<T> = std::result::Result<T, Error>;

/// The single prompt the broker answers: `"{user}@{host}'s password: "`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Expected {
    pub user: String,
    pub host: String,
}

impl Expected {
    pub fn new(user: &str, host: &str) -> Expected {
        Expected {
            user: user.to_string(),
            host: host.to_string(),
        }
    }

    /// The exact OpenSSH password prompt for this user and host.
    pub fn prompt(&self) -> String {
        format!("{}@{}'s password: ", self.user, self.host)
    }

    /// Exact match (user byte-exact, host ASCII case-insensitive); trailing whitespace is optional.
    pub fn matches(&self, prompt: &str) -> bool {
        let p = prompt.trim_end_matches(|c: char| c.is_ascii_whitespace());
        p.strip_suffix("'s password:")
            .and_then(|rest| rest.strip_prefix(self.user.as_str()))
            .and_then(|rest| rest.strip_prefix('@'))
            .is_some_and(|host| host.eq_ignore_ascii_case(&self.host))
    }

    fn validate(&self) -> Result<()> {
        let ok =
            |s: &str| !s.is_empty() && s.len() <= MAX_FIELD && !s.chars().any(char::is_control);
        if !ok(&self.user) {
            return Err(Error::InvalidExpected(
                "user must be 1-255 bytes without control characters",
            ));
        }
        if !ok(&self.host) || self.host.contains('@') {
            return Err(Error::InvalidExpected(
                "host must be 1-255 bytes without control characters or '@'",
            ));
        }
        Ok(())
    }
}

/// Whether `prompt` has the shape of an OpenSSH `password`-method prompt (`…@…'s password:`). The helper uses this
/// to leave host-key confirmations, passphrase, keyboard-interactive and 2FA prompts to the broker's cards.
pub fn looks_like_password_prompt(prompt: &str) -> bool {
    prompt
        .trim_end_matches(|c: char| c.is_ascii_whitespace())
        .strip_suffix("'s password:")
        .is_some_and(|rest| rest.contains('@'))
}

/// 256-bit token for one connection attempt. Zeroized on drop; `Debug` is redacted; spent by the first release.
pub struct Token([u8; TOKEN_LEN]);

impl Token {
    fn random() -> Result<Token> {
        let mut t = [0u8; TOKEN_LEN];
        getrandom::fill(&mut t)
            .map_err(|e| Error::Io(std::io::Error::other(format!("getrandom: {e}"))))?;
        Ok(Token(t))
    }

    /// Lowercase hex, 64 characters (the value of `MYXTERM_ASKPASS_TOKEN`).
    pub fn to_hex(&self) -> Zeroizing<String> {
        const HEX: &[u8; 16] = b"0123456789abcdef";
        let mut s = Zeroizing::new(String::with_capacity(TOKEN_LEN * 2));
        for b in self.0 {
            s.push(HEX[(b >> 4) as usize] as char);
            s.push(HEX[(b & 15) as usize] as char);
        }
        s
    }

    pub fn from_hex(s: &str) -> Option<Token> {
        let s = s.as_bytes();
        if s.len() != TOKEN_LEN * 2 {
            return None;
        }
        let nibble = |c: u8| match c {
            b'0'..=b'9' => Some(c - b'0'),
            b'a'..=b'f' => Some(c - b'a' + 10),
            b'A'..=b'F' => Some(c - b'A' + 10),
            _ => None,
        };
        let mut t = Token([0u8; TOKEN_LEN]);
        for (i, pair) in s.as_chunks::<2>().0.iter().enumerate() {
            t.0[i] = (nibble(pair[0])? << 4) | nibble(pair[1])?;
        }
        Some(t)
    }
}

impl Drop for Token {
    fn drop(&mut self) {
        self.0.zeroize();
    }
}

impl std::fmt::Debug for Token {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Token(***)")
    }
}

/// The broker's reply to the helper.
#[derive(Debug)]
pub enum Answer {
    Secret(Secret),
    Declined,
}

/// Why a request got nothing (for the app's log; never shown to the remote side).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeclineReason {
    BadToken,
    /// The peer is not a direct child of the expected `ssh` (e.g. a jump hop), or its parent couldn't be read.
    WrongParent,
    /// Not the expected `user@host` password prompt.
    PromptMismatch,
}

/// What [`Server::serve_one`] did with one helper connection.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Event {
    /// The secret was sent (first and only time).
    Released,
    /// The expected password prompt came again after the release: the server rejected the stored secret. Nothing
    /// was resent; the app should `mark_rejected` the credential and show the card.
    Rejected,
    Declined(DeclineReason),
    Cancelled,
}

/// Stops a [`Server`] blocked in [`Server::serve_one`] from another thread.
#[derive(Debug, Clone)]
pub struct Canceller {
    path: PathBuf,
    flag: Arc<AtomicBool>,
}

impl Canceller {
    pub fn cancel(&self) {
        self.flag.store(true, Ordering::SeqCst);
        // Wake the poll; the server sees the flag and closes. Ignore errors (already closed).
        let _ = UnixStream::connect(&self.path);
    }
}

/// The askpass server for one connection attempt. Dropping it removes the socket.
pub struct Server {
    listener: UnixListener,
    path: PathBuf,
    expected: Expected,
    /// `None` once released (wiped).
    secret: Option<Secret>,
    token: Token,
    connections: u32,
    closed: bool,
    cancel: Arc<AtomicBool>,
}

impl std::fmt::Debug for Server {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Server")
            .field("path", &self.path)
            .field("expected", &self.expected)
            .field("released", &self.released())
            .finish_non_exhaustive()
    }
}

fn check_private_dir(dir: &Path) -> Result<()> {
    let m = std::fs::symlink_metadata(dir)?;
    let uid = nix::unistd::geteuid().as_raw();
    if !m.file_type().is_dir() {
        return Err(Error::InsecureDir(format!(
            "{} is not a directory",
            dir.display()
        )));
    }
    if m.uid() != uid {
        return Err(Error::InsecureDir(format!(
            "{} is owned by uid {}, not {uid}",
            dir.display(),
            m.uid()
        )));
    }
    if m.mode() & 0o077 != 0 {
        return Err(Error::InsecureDir(format!(
            "{} has mode {:o}; it must be 0700",
            dir.display(),
            m.mode() & 0o777
        )));
    }
    Ok(())
}

/// `(effective uid, pid)` of the process on the other end of `stream`.
fn peer_identity(stream: &UnixStream) -> Result<(u32, u32)> {
    #[cfg(target_os = "macos")]
    {
        use nix::sys::socket::{getsockopt, sockopt::LocalPeerPid};
        let (uid, _gid) = nix::unistd::getpeereid(stream).map_err(std::io::Error::from)?;
        let pid = getsockopt(stream, LocalPeerPid).map_err(std::io::Error::from)?;
        Ok((
            uid.as_raw(),
            u32::try_from(pid).map_err(|_| Error::Protocol("bad peer pid"))?,
        ))
    }
    #[cfg(any(target_os = "linux", target_os = "android"))]
    {
        use nix::sys::socket::{getsockopt, sockopt::PeerCredentials};
        let cred = getsockopt(stream, PeerCredentials).map_err(std::io::Error::from)?;
        Ok((
            cred.uid(),
            u32::try_from(cred.pid()).map_err(|_| Error::Protocol("bad peer pid"))?,
        ))
    }
    #[cfg(not(any(target_os = "macos", target_os = "linux", target_os = "android")))]
    {
        let _ = stream;
        Err(Error::Protocol(
            "peer credential check unsupported on this OS",
        ))
    }
}

/// Parent pid of a live process, without `unsafe`. `None` if it can't be determined (fail closed).
fn parent_pid(pid: u32) -> Option<u32> {
    #[cfg(target_os = "macos")]
    {
        // Structured args, absolute path to the SIP-protected system binary, empty environment.
        let out = std::process::Command::new("/bin/ps")
            .args(["-o", "ppid=", "-p", &pid.to_string()])
            .env_clear()
            .stdin(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .output()
            .ok()?;
        if !out.status.success() || out.stdout.len() > 64 {
            return None;
        }
        std::str::from_utf8(&out.stdout).ok()?.trim().parse().ok()
    }
    #[cfg(any(target_os = "linux", target_os = "android"))]
    {
        // /proc/<pid>/stat: "pid (comm) state ppid ..."; comm may contain spaces and ')', so split at the last ')'.
        let mut stat = String::new();
        std::fs::File::open(format!("/proc/{pid}/stat"))
            .ok()?
            .take(4096)
            .read_to_string(&mut stat)
            .ok()?;
        let rest = &stat[stat.rfind(')')? + 1..];
        rest.split_whitespace().nth(1)?.parse().ok()
    }
    #[cfg(not(any(target_os = "macos", target_os = "linux", target_os = "android")))]
    {
        let _ = pid;
        None
    }
}

impl Server {
    /// Creates the socket in `dir` (must be a 0700 directory owned by the current effective uid, not a symlink)
    /// and the token. The secret is held (zeroized on drop) until it is released once or the server is dropped.
    pub fn bind(dir: &Path, expected: Expected, secret: Secret) -> Result<(Server, Token)> {
        expected.validate()?;
        if secret.is_empty() {
            return Err(Error::InvalidSecret("the secret is empty"));
        }
        if secret.len() > MAX_SECRET {
            return Err(Error::InvalidSecret(
                "the secret is longer than OpenSSH's 1023-byte askpass limit",
            ));
        }
        if secret
            .expose()
            .iter()
            .any(|b| matches!(b, 0 | b'\r' | b'\n'))
        {
            return Err(Error::InvalidSecret(
                "the secret contains NUL, CR or LF, which OpenSSH's askpass reader can't pass",
            ));
        }
        check_private_dir(dir)?;
        let mut name = [0u8; 8];
        getrandom::fill(&mut name)
            .map_err(|e| Error::Io(std::io::Error::other(format!("getrandom: {e}"))))?;
        let name: String = name.iter().map(|b| format!("{b:02x}")).collect();
        let path = dir.join(format!("ap-{name}.sock"));
        if path.as_os_str().len() > MAX_SOCKET_PATH {
            return Err(Error::PathTooLong(path));
        }
        // bind fails if the name exists (no clobbering); the 0700 directory keeps others out before the chmod.
        let listener = UnixListener::bind(&path)?;
        if let Err(e) = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)) {
            let _ = std::fs::remove_file(&path);
            return Err(e.into());
        }
        let token = Token::random()?;
        let returned = Token(token.0);
        Ok((
            Server {
                listener,
                path,
                expected,
                secret: Some(secret),
                token,
                connections: 0,
                closed: false,
                cancel: Arc::new(AtomicBool::new(false)),
            },
            returned,
        ))
    }

    pub fn socket_path(&self) -> &Path {
        &self.path
    }

    /// Whether the secret has been released (it is then wiped and never sent again).
    pub fn released(&self) -> bool {
        self.secret.is_none()
    }

    pub fn canceller(&self) -> Canceller {
        Canceller {
            path: self.path.clone(),
            flag: self.cancel.clone(),
        }
    }

    /// The four environment variables for the pane's `ssh` child. `askpass_program` must be an absolute path.
    /// See the module docs before setting `SSH_ASKPASS_REQUIRE=force` for users. The token string is not zeroized
    /// once handed to `Command::env`; it is a nonce, not the secret.
    pub fn child_env(
        &self,
        token: &Token,
        askpass_program: &Path,
    ) -> [(&'static str, OsString); 4] {
        [
            ("SSH_ASKPASS", askpass_program.as_os_str().to_owned()),
            ("SSH_ASKPASS_REQUIRE", OsString::from("force")),
            (ENV_SOCK, self.path.as_os_str().to_owned()),
            (ENV_TOKEN, OsString::from(token.to_hex().as_str())),
        ]
    }

    fn close(&mut self) {
        self.closed = true;
        self.secret = None;
        let _ = std::fs::remove_file(&self.path);
    }

    /// Waits up to `timeout` for one helper connection and answers it. `expected_parent_pid` is the pid of the
    /// `ssh` child the pane spawned; only its direct children can receive the secret.
    pub fn serve_one(&mut self, timeout: Duration, expected_parent_pid: u32) -> Result<Event> {
        if self.closed {
            return Err(Error::Closed);
        }
        let deadline = Instant::now() + timeout;
        loop {
            if self.cancel.load(Ordering::SeqCst) {
                self.close();
                return Ok(Event::Cancelled);
            }
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                return Err(Error::Timeout);
            }
            // Round up so a sub-millisecond remainder doesn't become a busy 0 ms poll; cap at one hour.
            let ms = (remaining.as_millis() + 1).min(3_600_000) as u32;
            let pt = PollTimeout::try_from(ms).unwrap_or(PollTimeout::MAX);
            let mut fds = [PollFd::new(self.listener.as_fd(), PollFlags::POLLIN)];
            match poll(&mut fds, pt) {
                Ok(0) => continue,
                Ok(_) => break,
                Err(nix::errno::Errno::EINTR) => continue,
                Err(e) => return Err(Error::Io(e.into())),
            }
        }
        let (mut stream, _) = self.listener.accept()?;
        if self.cancel.load(Ordering::SeqCst) {
            self.close();
            return Ok(Event::Cancelled);
        }
        self.connections += 1;
        if self.connections >= MAX_CONNECTIONS {
            // This is the last one; nobody can connect after it.
            self.closed = true;
            let _ = std::fs::remove_file(&self.path);
        }

        let uid = nix::unistd::geteuid().as_raw();
        let (peer_uid, peer_pid) = peer_identity(&stream)?;
        if peer_uid != uid {
            return Err(Error::PeerUid {
                expected: uid,
                got: peer_uid,
            });
        }
        stream.set_read_timeout(Some(IO_TIMEOUT))?;
        stream.set_write_timeout(Some(IO_TIMEOUT))?;

        let mut head = Zeroizing::new([0u8; 4 + TOKEN_LEN + 2]);
        stream.read_exact(&mut head[..])?;
        if &head[..4] != MAGIC {
            return Err(Error::Protocol("bad magic or version"));
        }
        let len = u16::from_be_bytes([head[4 + TOKEN_LEN], head[5 + TOKEN_LEN]]) as usize;
        if len > MAX_PROMPT {
            return Err(Error::Protocol("prompt too long"));
        }
        let mut prompt = vec![0u8; len];
        stream.read_exact(&mut prompt)?;

        // The helper is blocked waiting for our reply, so `peer_pid` can't be reused while we look it up.
        let parent_ok = parent_pid(peer_pid) == Some(expected_parent_pid);
        let token_ok: bool = head[4..4 + TOKEN_LEN].ct_eq(&self.token.0).into();
        let prompt_ok = std::str::from_utf8(&prompt).is_ok_and(|p| self.expected.matches(p));
        let event = if !token_ok {
            Event::Declined(DeclineReason::BadToken)
        } else if !parent_ok {
            Event::Declined(DeclineReason::WrongParent)
        } else if !prompt_ok {
            Event::Declined(DeclineReason::PromptMismatch)
        } else if self.secret.is_none() {
            Event::Rejected
        } else {
            Event::Released
        };

        let mut reply = Zeroizing::new(Vec::with_capacity(7 + MAX_SECRET));
        reply.extend_from_slice(MAGIC);
        match (&event, &self.secret) {
            (Event::Released, Some(secret)) => {
                reply.push(1);
                reply.extend_from_slice(&(secret.len() as u16).to_be_bytes());
                reply.extend_from_slice(secret.expose());
            }
            _ => {
                reply.push(0);
                reply.extend_from_slice(&0u16.to_be_bytes());
            }
        }
        if event == Event::Released {
            // At most once: wipe the secret before even writing, so a failed write can't lead to a retry.
            self.secret = None;
        }
        stream.write_all(&reply)?;
        stream.flush()?;
        Ok(event)
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
    }
}

/// Sends `token` and `prompt` to the broker at `socket` and returns its answer.
pub fn client(socket: &Path, token: &Token, prompt: &str) -> Result<Answer> {
    if prompt.len() > MAX_PROMPT {
        return Err(Error::Protocol("prompt too long"));
    }
    let mut stream = UnixStream::connect(socket)?;
    stream.set_read_timeout(Some(IO_TIMEOUT))?;
    stream.set_write_timeout(Some(IO_TIMEOUT))?;
    let mut req = Zeroizing::new(Vec::with_capacity(4 + TOKEN_LEN + 2 + prompt.len()));
    req.extend_from_slice(MAGIC);
    req.extend_from_slice(&token.0);
    req.extend_from_slice(&(prompt.len() as u16).to_be_bytes());
    req.extend_from_slice(prompt.as_bytes());
    stream.write_all(&req)?;
    stream.flush()?;

    let mut head = [0u8; 7];
    stream.read_exact(&mut head)?;
    if &head[..4] != MAGIC {
        return Err(Error::Protocol("bad magic or version"));
    }
    let len = u16::from_be_bytes([head[5], head[6]]) as usize;
    match head[4] {
        0 if len == 0 => Ok(Answer::Declined),
        1 if (1..=MAX_SECRET).contains(&len) => {
            // Read straight into zeroizing memory.
            let mut secret = Secret::new(vec![0u8; len]);
            stream.read_exact(secret.expose_mut())?;
            Ok(Answer::Secret(secret))
        }
        _ => Err(Error::Protocol("bad reply")),
    }
}

/// Helper side: reads `MYXTERM_ASKPASS_SOCK` / `MYXTERM_ASKPASS_TOKEN` and asks the broker.
pub fn client_from_env(prompt: &str) -> Result<Answer> {
    let sock = std::env::var_os(ENV_SOCK).ok_or(Error::Env("MYXTERM_ASKPASS_SOCK is not set"))?;
    let token =
        std::env::var(ENV_TOKEN).map_err(|_| Error::Env("MYXTERM_ASKPASS_TOKEN is not set"))?;
    let token = Token::from_hex(&token).ok_or(Error::Env("MYXTERM_ASKPASS_TOKEN is malformed"))?;
    client(Path::new(&sock), &token, prompt)
}

/// Exit codes of [`run_helper`] / [`helper_main`].
pub const EXIT_ANSWERED: i32 = 0;
pub const EXIT_DECLINED: i32 = 1;
pub const EXIT_NOT_PASSWORD_PROMPT: i32 = 2;

/// Answers one ssh prompt: writes the secret and `\n` to `out` (exit 0), or returns 1 (declined/error) or 2 (not a
/// password prompt; the broker was not contacted). Errors go to stderr without any secret.
pub fn run_helper(prompt: &str, out: &mut dyn Write) -> i32 {
    if !looks_like_password_prompt(prompt) {
        return EXIT_NOT_PASSWORD_PROMPT;
    }
    match client_from_env(prompt) {
        Ok(Answer::Secret(secret)) => {
            let ok = out
                .write_all(secret.expose())
                .and_then(|()| out.write_all(b"\n"))
                .and_then(|()| out.flush());
            if ok.is_ok() {
                EXIT_ANSWERED
            } else {
                EXIT_DECLINED
            }
        }
        Ok(Answer::Declined) => EXIT_DECLINED,
        Err(e) => {
            eprintln!("myxterm: {e}");
            EXIT_DECLINED
        }
    }
}

/// Entry point for the helper's `main`: `Some(exit code)` when this process was started by ssh as the askpass
/// helper (both `MYXTERM_ASKPASS_*` variables set and exactly one argument), else `None`.
pub fn helper_main() -> Option<i32> {
    std::env::var_os(ENV_SOCK)?;
    std::env::var_os(ENV_TOKEN)?;
    let mut args = std::env::args_os().skip(1);
    let prompt = args.next()?;
    if args.next().is_some() {
        return None;
    }
    let prompt = prompt.to_string_lossy();
    let stdout = std::io::stdout();
    let mut lock = stdout.lock();
    Some(run_helper(&prompt, &mut lock))
}

#[cfg(test)]
mod tests {
    use super::*;

    const PROMPT: &str = "admin@fw1.lab.example's password: ";

    fn private_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("mxv{}{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("mkdir");
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700)).expect("chmod");
        dir
    }

    fn server(dir: &Path) -> (Server, Token) {
        let (server, token) = Server::bind(
            dir,
            Expected::new("admin", "fw1.lab.example"),
            Secret::from_slice(b"pa55-w0rd"),
        )
        .expect("bind");
        let mode = std::fs::metadata(server.socket_path())
            .expect("meta")
            .permissions()
            .mode();
        assert_eq!(mode & 0o777, 0o600);
        (server, token)
    }

    /// The test's client runs in this process, so the "ssh" whose child it must be is our own parent.
    fn our_parent() -> u32 {
        std::os::unix::process::parent_id()
    }

    /// Serves `n` connections on a thread; returns the socket path and the events.
    fn spawn(
        mut server: Server,
        n: usize,
        parent: u32,
    ) -> (PathBuf, std::thread::JoinHandle<Vec<Result<Event>>>) {
        let path = server.socket_path().to_path_buf();
        let h = std::thread::spawn(move || {
            (0..n)
                .map(|_| server.serve_one(Duration::from_secs(10), parent))
                .collect()
        });
        (path, h)
    }

    #[test]
    fn right_token_and_prompt_get_the_secret_exactly_once() {
        let dir = private_dir("ok");
        let (srv, token) = server(&dir);
        let (path, h) = spawn(srv, 2, our_parent());
        match client(&path, &token, PROMPT).expect("client") {
            Answer::Secret(s) => assert_eq!(s.expose(), b"pa55-w0rd"),
            Answer::Declined => panic!("declined"),
        }
        // ssh asks again: the stored password was rejected. Never resent.
        assert!(matches!(
            client(&path, &token, PROMPT).expect("client"),
            Answer::Declined
        ));
        let events: Vec<_> = h
            .join()
            .expect("join")
            .into_iter()
            .map(|e| e.expect("serve"))
            .collect();
        assert_eq!(events, [Event::Released, Event::Rejected]);
        assert!(!path.exists(), "dropping the server removes the socket");
    }

    #[test]
    fn socket_is_removed_when_the_server_goes_away() {
        let dir = private_dir("drop");
        let (srv, token) = server(&dir);
        let path = srv.socket_path().to_path_buf();
        assert!(path.exists());
        drop(srv);
        assert!(!path.exists());
        assert!(matches!(client(&path, &token, PROMPT), Err(Error::Io(_))));
    }

    #[test]
    fn wrong_token_is_declined() {
        let dir = private_dir("tok");
        let (srv, _token) = server(&dir);
        let (path, h) = spawn(srv, 1, our_parent());
        let wrong = Token::from_hex(&"ab".repeat(32)).expect("hex");
        assert!(matches!(
            client(&path, &wrong, PROMPT).expect("client"),
            Answer::Declined
        ));
        assert_eq!(
            h.join().expect("join").remove(0).expect("serve"),
            Event::Declined(DeclineReason::BadToken)
        );
    }

    #[test]
    fn jump_host_prompt_is_declined_and_keeps_the_secret() {
        let dir = private_dir("jump");
        let (srv, token) = server(&dir);
        let (path, h) = spawn(srv, 2, our_parent());
        assert!(matches!(
            client(&path, &token, "jump@bastion.example's password: ").expect("client"),
            Answer::Declined
        ));
        // The real prompt afterwards still gets it (the decline spent nothing).
        assert!(matches!(
            client(&path, &token, PROMPT).expect("client"),
            Answer::Secret(_)
        ));
        let events: Vec<_> = h
            .join()
            .expect("join")
            .into_iter()
            .map(|e| e.expect("serve"))
            .collect();
        assert_eq!(
            events,
            [
                Event::Declined(DeclineReason::PromptMismatch),
                Event::Released
            ]
        );
    }

    #[test]
    fn a_peer_that_is_not_a_child_of_the_expected_ssh_gets_nothing() {
        let dir = private_dir("ppid");
        let (srv, token) = server(&dir);
        // Our parent is not pid u32::MAX - 1, so this models a jump hop (grandchild) asking with the right token.
        let (path, h) = spawn(srv, 1, u32::MAX - 1);
        assert!(matches!(
            client(&path, &token, PROMPT).expect("client"),
            Answer::Declined
        ));
        assert_eq!(
            h.join().expect("join").remove(0).expect("serve"),
            Event::Declined(DeclineReason::WrongParent)
        );
    }

    #[test]
    fn parent_pid_lookup_matches_std() {
        assert_eq!(parent_pid(std::process::id()), Some(our_parent()));
    }

    #[test]
    fn timeout_and_cancel() {
        let dir = private_dir("to");
        let (mut srv, _token) = server(&dir);
        let start = Instant::now();
        assert!(matches!(
            srv.serve_one(Duration::from_millis(100), our_parent()),
            Err(Error::Timeout)
        ));
        assert!(start.elapsed() < Duration::from_secs(5));

        let cancel = srv.canceller();
        let path = srv.socket_path().to_path_buf();
        let h = std::thread::spawn(move || {
            let r = srv.serve_one(Duration::from_secs(30), our_parent());
            (r, srv.serve_one(Duration::from_secs(1), our_parent()))
        });
        std::thread::sleep(Duration::from_millis(50));
        cancel.cancel();
        let (first, second) = h.join().expect("join");
        assert_eq!(first.expect("serve"), Event::Cancelled);
        assert!(matches!(second, Err(Error::Closed)));
        assert!(!path.exists());
    }

    #[test]
    fn the_server_closes_after_max_connections() {
        let dir = private_dir("max");
        let (srv, token) = server(&dir);
        let (path, h) = spawn(srv, MAX_CONNECTIONS as usize + 1, our_parent());
        for _ in 0..MAX_CONNECTIONS {
            let _ = client(&path, &token, "nope: ");
        }
        let events = h.join().expect("join");
        assert!(matches!(events.last(), Some(Err(Error::Closed))));
        assert!(!path.exists());
    }

    #[test]
    fn prompt_matching() {
        let e = Expected::new("admin", "fw1.lab.example");
        assert!(e.matches("admin@fw1.lab.example's password: "));
        assert!(e.matches("admin@fw1.lab.example's password:"));
        assert!(e.matches("admin@FW1.lab.example's password:  \n"));
        assert!(!e.matches("Admin@fw1.lab.example's password: "));
        assert!(!e.matches("admin@fw1.lab.example.evil's password: "));
        assert!(!e.matches("xadmin@fw1.lab.example's password: "));
        assert!(!e.matches("(admin@fw1.lab.example) Password: "));
        assert!(!e.matches("Password: "));
        assert!(!e.matches("Enter passphrase for key '/x': "));
        assert_eq!(e.prompt(), "admin@fw1.lab.example's password: ");
        let ad = Expected::new("ops@corp", "sw1");
        assert!(ad.matches("ops@corp@sw1's password: "));
    }

    #[test]
    fn insecure_or_missing_dir_is_refused() {
        let dir = private_dir("perm");
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o755)).expect("chmod");
        let r = Server::bind(&dir, Expected::new("a", "h"), Secret::from_slice(b"x"));
        assert!(matches!(r, Err(Error::InsecureDir(_))));
        let link = dir.with_extension("lnk");
        let _ = std::fs::remove_file(&link);
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700)).expect("chmod");
        std::os::unix::fs::symlink(&dir, &link).expect("symlink");
        let r = Server::bind(&link, Expected::new("a", "h"), Secret::from_slice(b"x"));
        assert!(matches!(r, Err(Error::InsecureDir(_))));
        let _ = std::fs::remove_file(&link);
        assert!(matches!(
            Server::bind(
                &dir.join("nope"),
                Expected::new("a", "h"),
                Secret::from_slice(b"x")
            ),
            Err(Error::Io(_))
        ));
    }

    #[test]
    fn unservable_secrets_and_expectations_are_refused() {
        let dir = private_dir("bad");
        let e = || Expected::new("a", "h");
        for s in [
            Vec::new(),
            vec![b'x'; MAX_SECRET + 1],
            b"a\nb".to_vec(),
            b"a\0b".to_vec(),
        ] {
            assert!(matches!(
                Server::bind(&dir, e(), Secret::new(s)),
                Err(Error::InvalidSecret(_))
            ));
        }
        for (u, h) in [("", "h"), ("a", ""), ("a\n", "h"), ("a", "h@x")] {
            assert!(matches!(
                Server::bind(&dir, Expected::new(u, h), Secret::from_slice(b"x")),
                Err(Error::InvalidExpected(_))
            ));
        }
    }

    #[test]
    fn token_hex_round_trip_and_redaction() {
        let t = Token::from_hex(&"0f".repeat(32)).expect("hex");
        assert_eq!(t.to_hex().as_str(), "0f".repeat(32));
        assert_eq!(format!("{t:?}"), "Token(***)");
        assert!(Token::from_hex("abc").is_none());
        assert!(Token::from_hex(&"zz".repeat(32)).is_none());
    }

    #[test]
    fn helper_leaves_non_password_prompts_to_the_broker() {
        let mut out = Vec::new();
        for p in [
            "Are you sure you want to continue connecting (yes/no/[fingerprint])? ",
            "Verification code: ",
            "(admin@fw1) Password: ",
            "Enter passphrase for key '/Users/x/.ssh/id_ed25519': ",
        ] {
            assert_eq!(run_helper(p, &mut out), EXIT_NOT_PASSWORD_PROMPT, "{p}");
        }
        assert!(out.is_empty());
        assert!(looks_like_password_prompt("root@10.0.0.1's password: "));
    }

    #[test]
    fn child_env_names_the_four_variables() {
        let dir = private_dir("env");
        let (srv, token) = server(&dir);
        let env = srv.child_env(
            &token,
            Path::new("/Applications/MyXterm.app/Contents/MacOS/myxterm-askpass"),
        );
        let names: Vec<_> = env.iter().map(|(k, _)| *k).collect();
        assert_eq!(
            names,
            ["SSH_ASKPASS", "SSH_ASKPASS_REQUIRE", ENV_SOCK, ENV_TOKEN]
        );
        assert_eq!(env[1].1, "force");
        assert_eq!(env[3].1.len(), 64);
        assert_eq!(env[2].1, srv.socket_path().as_os_str());
    }
}
