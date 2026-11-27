//! Files panel engine (SFTP-001/003, v0.3 transport).
//!
//! The terminal's `ssh` runs as an OpenSSH *master* (ControlMaster) with a private control socket. This engine opens the
//! SFTP subsystem **through that existing connection** (`ssh -s … sftp` with `ControlMaster=no` and `BatchMode=yes`), so it
//! can never ask for a password or MFA code a second time (pain point 2, REG-008), and speaks the SFTP protocol with
//! `russh-sftp` over the child's stdio. Everything runs on a dedicated thread with its own Tokio runtime: a slow or broken
//! SFTP server can never block the terminal or the UI (REG-001/002), and a missing subsystem is reported within a timeout
//! (REG-059). The russh transport (M06) replaces the `ssh` child without changing this API.
//!
//! Browsing and transfers are served concurrently on that thread: listings never wait behind a large download, and
//! transfers run one at a time from a bounded FIFO queue. Every transfer is cancellable and never leaves a partial file.

#![forbid(unsafe_code)]

use russh_sftp::client::SftpSession;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::sync::mpsc;

/// How to reach the remote through the terminal's master connection.
#[derive(Debug, Clone)]
pub struct Remote {
    /// `ssh` options identical to the terminal's (ControlPath, -p, -J, -l …), so `%C` resolves to the same socket.
    pub options: Vec<String>,
    /// `[user@]host`.
    pub destination: String,
    /// Human label for messages, e.g. `tester@127.0.0.1:2201`.
    pub label: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileEntry {
    pub name: String,
    pub is_dir: bool,
    pub is_symlink: bool,
    pub size: u64,
    pub mtime: Option<u32>,
    pub permissions: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    /// Waiting for the terminal to finish signing in.
    Waiting,
    /// SFTP is up; `home` is the remote start directory.
    Ready { home: String },
    /// A listing for request `generation` (stale generations are ignored by the UI: REG-004).
    Listing {
        generation: u64,
        path: String,
        entries: Vec<FileEntry>,
    },
    /// A request failed; the panel stays usable.
    Error { generation: u64, message: String },
    /// The requested path exists but is not a folder (e.g. a symlink to a file); the UI decides what to do with it.
    NotADirectory {
        generation: u64,
        path: String,
        size: u64,
    },
    /// SFTP can't be used on this connection (no subsystem, connection gone). The terminal is unaffected.
    Unavailable { reason: String },
    TransferProgress {
        id: u64,
        name: String,
        done: u64,
        total: u64,
    },
    /// Only sent after verification passed and the temporary file was moved into place (XFER-002).
    TransferDone {
        id: u64,
        name: String,
        local_or_remote: String,
        bytes: u64,
        verified: Verified,
        commit: Commit,
    },
    TransferFailed {
        id: u64,
        name: String,
        message: String,
    },
    /// Cancelled by the user; any partial file was removed.
    TransferCancelled { id: u64, name: String },
    /// A file operation (new folder, …) failed. The current listing stays valid; a fresh one follows.
    OperationFailed { message: String },
}

/// What was checked before a transfer was reported as done (XFER-002).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Verified {
    /// The SHA-256 of the local file equals the server's (`sha256sum` / `shasum -a 256` through the same connection).
    Sha256(String),
    /// Size matched, and the modification time too where the server reports one ("size verified"). No checksum was
    /// computed; `checksum_unavailable` says why when one was asked for (pure-SFTP server, no exec, …).
    Size {
        checksum_unavailable: Option<String>,
    },
}

impl Verified {
    /// Short label for the transfer strip.
    pub fn label(&self) -> &'static str {
        match self {
            Verified::Sha256(_) => "SHA-256 verified",
            Verified::Size { .. } => "size verified",
        }
    }
}

/// How the finished temporary file was moved into place.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Commit {
    /// Remote, onto a free name: plain SFTP rename (OpenSSH's server refuses to clobber a file that appeared meanwhile).
    Rename,
    /// Remote, replacing a file: `posix-rename@openssh.com`, atomic.
    PosixRename,
    /// Remote, replacing a file on a server without posix-rename: the old file is renamed aside, the new one is renamed
    /// in, then the old one is deleted. Not atomic (a reader may briefly see no file); if the second step fails the old
    /// file is put back.
    ReplaceFallback,
    /// Local: atomic rename over the old file, or a hard link onto a free name (never clobbers).
    Local,
}

#[derive(Debug)]
enum Request {
    List {
        path: String,
        generation: u64,
    },
    MakeDir {
        dir: String,
        name: String,
        generation: u64,
    },
    Transfer(TransferRequest),
    #[cfg(test)]
    KillTransport,
}

#[derive(Debug)]
enum TransferRequest {
    Download {
        id: u64,
        remote: String,
        local_dir: PathBuf,
    },
    Upload {
        id: u64,
        local: PathBuf,
        remote_dir: String,
    },
}

impl TransferRequest {
    fn id(&self) -> u64 {
        match self {
            TransferRequest::Download { id, .. } | TransferRequest::Upload { id, .. } => *id,
        }
    }

    fn name(&self) -> String {
        match self {
            TransferRequest::Download { remote, .. } => basename(remote),
            TransferRequest::Upload { local, .. } => local
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default(),
        }
    }
}

/// Shared between the UI handle and the worker: transfers that are queued or running, and whether the user cancelled
/// them. Entries are removed when a transfer ends, so this is bounded by the transfer queue.
#[derive(Default)]
struct Control {
    transfers: Mutex<HashMap<u64, bool>>,
    closed: AtomicBool,
    /// Verify transfers with SHA-256 on both sides (off: size + mtime only).
    checksum: AtomicBool,
}

impl Control {
    fn register(&self, id: u64) {
        if let Ok(mut t) = self.transfers.lock() {
            t.insert(id, false);
        }
    }

    fn cancel(&self, id: u64) {
        if let Ok(mut t) = self.transfers.lock()
            && let Some(flag) = t.get_mut(&id)
        {
            *flag = true;
        }
    }

    /// True once the user cancelled `id` or dropped the handle: the transfer stops before its next chunk.
    fn stopped(&self, id: u64) -> bool {
        self.closed.load(Ordering::Relaxed)
            || self
                .transfers
                .lock()
                .map(|t| t.get(&id).copied().unwrap_or(false))
                .unwrap_or(true)
    }

    fn finish(&self, id: u64) {
        if let Ok(mut t) = self.transfers.lock() {
            t.remove(&id);
        }
    }
}

/// How the worker reaches an SFTP server.
enum Transport {
    /// Through the terminal's OpenSSH master connection (production).
    Ssh(Remote),
    /// A local `sftp-server` binary on stdio (unit tests only: no SSH, no network).
    #[cfg(test)]
    Local(PathBuf),
}

/// Engine switches; production uses [`Options::default`]. Tests turn features off to simulate older servers.
#[derive(Debug, Clone, Copy)]
struct Options {
    /// Use `posix-rename@openssh.com` when the server offers it.
    posix_rename: bool,
}

impl Default for Options {
    fn default() -> Options {
        Options { posix_rename: true }
    }
}

/// Handle owned by the UI. Dropping it stops the worker, any running transfer (its partial file is removed) and the
/// `ssh` child.
pub struct Files {
    tx: mpsc::UnboundedSender<Request>,
    next_id: AtomicU64,
    control: Arc<Control>,
}

const SFTP_INIT_TIMEOUT: Duration = Duration::from_secs(5);
const MASTER_WAIT: Duration = Duration::from_secs(120);
const CHUNK: usize = 256 * 1024;
/// Hard cap on queued transfers (bounded queues, CLAUDE.md §4). More are reported as failed, never dropped silently.
pub const MAX_QUEUED_TRANSFERS: usize = 1000;

/// Why a transfer stopped early.
#[derive(Debug)]
enum Stop {
    Cancelled,
    Failed(String),
}

impl From<String> for Stop {
    fn from(s: String) -> Stop {
        Stop::Failed(s)
    }
}

impl From<&str> for Stop {
    fn from(s: &str) -> Stop {
        Stop::Failed(s.to_string())
    }
}

impl Files {
    pub fn start(remote: Remote, notify: impl Fn(Event) + Send + Sync + 'static) -> Files {
        let label = remote.label.clone();
        Files::spawn(Transport::Ssh(remote), label, Options::default(), notify)
    }

    fn spawn(
        transport: Transport,
        label: String,
        options: Options,
        notify: impl Fn(Event) + Send + Sync + 'static,
    ) -> Files {
        let (tx, rx) = mpsc::unbounded_channel();
        let control = Arc::new(Control::default());
        let worker_control = control.clone();
        std::thread::Builder::new()
            .name(format!("files {label}"))
            .spawn(move || {
                let rt = match tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()
                {
                    Ok(rt) => rt,
                    Err(e) => {
                        notify(Event::Unavailable {
                            reason: format!("runtime: {e}"),
                        });
                        return;
                    }
                };
                rt.block_on(worker(transport, options, rx, &notify, &worker_control));
            })
            .ok();
        Files {
            tx,
            next_id: AtomicU64::new(1),
            control,
        }
    }

    pub fn list(&self, path: impl Into<String>, generation: u64) {
        let _ = self.tx.send(Request::List {
            path: path.into(),
            generation,
        });
    }

    /// Creates folder `name` (a single name, never a path or `..`) in `dir`, then sends a fresh `Listing` of `dir`
    /// for `generation`. A failure is reported as `OperationFailed`; the listing still follows.
    pub fn mkdir(&self, dir: impl Into<String>, name: impl Into<String>, generation: u64) {
        let _ = self.tx.send(Request::MakeDir {
            dir: dir.into(),
            name: name.into(),
            generation,
        });
    }

    fn next_id(&self) -> u64 {
        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        self.control.register(id);
        id
    }

    pub fn download(&self, remote: impl Into<String>, local_dir: PathBuf) -> u64 {
        let id = self.next_id();
        let _ = self.tx.send(Request::Transfer(TransferRequest::Download {
            id,
            remote: remote.into(),
            local_dir,
        }));
        id
    }

    pub fn upload(&self, local: PathBuf, remote_dir: impl Into<String>) -> u64 {
        let id = self.next_id();
        let _ = self.tx.send(Request::Transfer(TransferRequest::Upload {
            id,
            local,
            remote_dir: remote_dir.into(),
        }));
        id
    }

    /// Cancels a queued or running transfer: it ends with `TransferCancelled` and leaves no partial file. A transfer
    /// that already finished is unaffected.
    pub fn cancel(&self, id: u64) {
        self.control.cancel(id);
    }

    /// Also verify transfers by SHA-256 on both sides (the remote side runs `sha256sum`/`shasum -a 256` through the
    /// terminal's connection; servers that only allow SFTP fall back to size + mtime, labelled "size verified").
    /// Applies to transfers that start after the call.
    pub fn set_checksum(&self, on: bool) {
        self.control.checksum.store(on, Ordering::Relaxed);
    }

    #[cfg(test)]
    fn kill_transport(&self) {
        let _ = self.tx.send(Request::KillTransport);
    }
}

impl Drop for Files {
    fn drop(&mut self) {
        self.control.closed.store(true, Ordering::Relaxed);
    }
}

fn ssh(remote: &Remote, extra: &[&str]) -> tokio::process::Command {
    let mut c = tokio::process::Command::new("/usr/bin/ssh");
    c.args(&remote.options)
        // Never authenticate here: reuse the terminal's master or fail. No second prompt, ever.
        .args(["-o", "ControlMaster=no", "-o", "BatchMode=yes"])
        .args(extra)
        .arg("--")
        .arg(&remote.destination)
        .kill_on_drop(true);
    c
}

async fn master_ready(remote: &Remote) -> bool {
    let mut c = ssh(remote, &["-O", "check"]);
    c.stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    matches!(c.status().await, Ok(s) if s.success())
}

/// Waits for the master (SSH transport) and spawns the child that speaks SFTP on its stdio.
async fn open_transport(
    transport: &Transport,
    rx: &mpsc::UnboundedReceiver<Request>,
    notify: &(dyn Fn(Event) + Send + Sync),
) -> Option<tokio::process::Child> {
    let mut cmd = match transport {
        Transport::Ssh(remote) => {
            // 1. Wait for the terminal's connection to be signed in (the user may be typing a password or OTP now).
            let started = std::time::Instant::now();
            let mut announced = false;
            while !master_ready(remote).await {
                if !announced {
                    notify(Event::Waiting);
                    announced = true;
                }
                if started.elapsed() > MASTER_WAIT {
                    notify(Event::Unavailable {
                        reason: "the terminal's SSH connection isn't signed in (or has ended)"
                            .into(),
                    });
                    return None;
                }
                if rx.is_closed() {
                    return None;
                }
                tokio::time::sleep(Duration::from_millis(500)).await;
            }
            // 2. Open the SFTP subsystem through the master connection.
            let mut c = ssh(remote, &["-T", "-s"]);
            c.arg("sftp");
            c
        }
        #[cfg(test)]
        Transport::Local(server) => {
            let mut c = tokio::process::Command::new(server);
            c.kill_on_drop(true);
            c
        }
    };
    match cmd
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .spawn()
    {
        Ok(c) => Some(c),
        Err(e) => {
            notify(Event::Unavailable {
                reason: format!("couldn't start ssh: {e}"),
            });
            None
        }
    }
}

async fn worker(
    transport: Transport,
    options: Options,
    mut rx: mpsc::UnboundedReceiver<Request>,
    notify: &(dyn Fn(Event) + Send + Sync),
    control: &Control,
) {
    let Some(mut child) = open_transport(&transport, &rx, notify).await else {
        return;
    };
    let (Some(stdin), Some(stdout)) = (child.stdin.take(), child.stdout.take()) else {
        notify(Event::Unavailable {
            reason: "no stdio from ssh".into(),
        });
        return;
    };
    let stream = tokio::io::join(stdout, stdin);
    let sftp = match tokio::time::timeout(SFTP_INIT_TIMEOUT, SftpSession::new(stream)).await {
        Ok(Ok(s)) => s,
        Ok(Err(e)) => {
            notify(Event::Unavailable {
                reason: format!("this server doesn't offer SFTP ({e}); the terminal keeps working"),
            });
            return;
        }
        Err(_) => {
            notify(Event::Unavailable {
                reason:
                    "SFTP didn't answer within 5 s (no SFTP subsystem?); the terminal keeps working"
                        .into(),
            });
            return;
        }
    };
    sftp.set_timeout(30);
    let home = sftp
        .canonicalize(".")
        .await
        .map(|s| s.to_string())
        .unwrap_or_else(|_| "/".into());
    notify(Event::Ready { home });

    // 3. Serve requests until the UI drops the handle or the connection ends. Transfers run in their own FIFO loop on
    // the same task, so browsing never waits behind a large download.
    let (queue_tx, mut queue_rx) = mpsc::channel::<TransferRequest>(MAX_QUEUED_TRANSFERS);
    let ended = std::cell::Cell::new(false);
    let requests = async {
        loop {
            let req = tokio::select! {
                req = rx.recv() => req,
                status = child.wait() => {
                    let reason = match status {
                        Ok(s) if s.success() => "the SSH connection ended".to_string(),
                        Ok(s) => format!("the SSH connection ended ({s})"),
                        Err(e) => format!("the SSH connection ended ({e})"),
                    };
                    ended.set(true);
                    notify(Event::Unavailable { reason });
                    break;
                }
            };
            let Some(req) = req else { break };
            match req {
                Request::List { path, generation } => {
                    notify(list_event(&sftp, &path, generation).await);
                }
                Request::MakeDir {
                    dir,
                    name,
                    generation,
                } => {
                    if let Err(message) = make_dir(&sftp, &dir, &name).await {
                        notify(Event::OperationFailed { message });
                    }
                    notify(list_event(&sftp, &dir, generation).await);
                }
                Request::Transfer(t) => {
                    if let Err(e) = queue_tx.try_send(t) {
                        let t = match e {
                            mpsc::error::TrySendError::Full(t)
                            | mpsc::error::TrySendError::Closed(t) => t,
                        };
                        control.finish(t.id());
                        notify(Event::TransferFailed {
                            id: t.id(),
                            name: t.name(),
                            message: format!(
                                "more than {MAX_QUEUED_TRANSFERS} transfers queued; try again when some finish"
                            ),
                        });
                    }
                }
                #[cfg(test)]
                Request::KillTransport => {
                    let _ = child.start_kill();
                }
            }
        }
        drop(queue_tx);
    };
    let ctx = Ctx {
        sftp: &sftp,
        transport: &transport,
        options,
        notify,
        control,
        exec_unavailable: std::cell::RefCell::new(None),
    };
    let transfers = async {
        while let Some(t) = queue_rx.recv().await {
            let (id, name) = (t.id(), t.name());
            let result = if ended.get() {
                Err(Stop::Failed("the SSH connection ended".into()))
            } else if control.stopped(id) {
                Err(Stop::Cancelled)
            } else {
                match t {
                    TransferRequest::Download {
                        remote, local_dir, ..
                    } => download(&ctx, &remote, &local_dir, id, &name).await,
                    TransferRequest::Upload {
                        local, remote_dir, ..
                    } => upload(&ctx, &local, &remote_dir, id, &name).await,
                }
            };
            control.finish(id);
            notify(match result {
                Ok(done) => Event::TransferDone {
                    id,
                    name,
                    local_or_remote: done.at,
                    bytes: done.bytes,
                    verified: done.verified,
                    commit: done.commit,
                },
                Err(Stop::Cancelled) => Event::TransferCancelled { id, name },
                Err(Stop::Failed(message)) => Event::TransferFailed { id, name, message },
            });
        }
    };
    tokio::join!(requests, transfers);
    let _ = sftp.close().await;
    let _ = child.kill().await;
}

/// Remote paths are POSIX; names from the server are untrusted (no '/', no "." / "..").
pub fn join_remote(dir: &str, name: &str) -> Option<String> {
    if name.is_empty() || name == "." || name == ".." || name.contains('/') || name.contains('\0') {
        return None;
    }
    Some(if dir.ends_with('/') {
        format!("{dir}{name}")
    } else {
        format!("{dir}/{name}")
    })
}

/// Parent of a POSIX path (`/a/b` → `/a`, `/a` → `/`).
pub fn parent_remote(path: &str) -> String {
    let trimmed = path.trim_end_matches('/');
    match trimmed.rfind('/') {
        Some(0) | None => "/".into(),
        Some(i) => trimmed[..i].to_string(),
    }
}

fn basename(path: &str) -> String {
    path.trim_end_matches('/')
        .rsplit('/')
        .next()
        .unwrap_or("")
        .to_string()
}

enum ListError {
    NotADirectory { path: String, size: u64 },
    Other(String),
}

async fn list_event(sftp: &SftpSession, path: &str, generation: u64) -> Event {
    match list(sftp, path).await {
        Ok((path, entries)) => Event::Listing {
            generation,
            path,
            entries,
        },
        Err(ListError::NotADirectory { path, size }) => Event::NotADirectory {
            generation,
            path,
            size,
        },
        Err(ListError::Other(message)) => Event::Error {
            generation,
            message,
        },
    }
}

async fn list(sftp: &SftpSession, path: &str) -> Result<(String, Vec<FileEntry>), ListError> {
    let path = sftp
        .canonicalize(path)
        .await
        .map(|s| s.to_string())
        .map_err(|e| ListError::Other(format!("{path}: {e}")))?;
    let dir = match sftp.read_dir(path.clone()).await {
        Ok(d) => d,
        Err(e) => {
            // Only on failure: one stat to tell "a file" from "no access" (no extra round trip on the happy path).
            return Err(match sftp.metadata(path.clone()).await {
                Ok(m) if !m.is_dir() => ListError::NotADirectory {
                    size: m.size.unwrap_or(0),
                    path,
                },
                _ => ListError::Other(format!("{path}: {e}")),
            });
        }
    };
    let mut entries: Vec<FileEntry> = dir
        .filter_map(|e| {
            let name = e.file_name().to_string();
            if name == "." || name == ".." || name.contains('/') {
                return None;
            }
            let m = e.metadata();
            let is_symlink = m.is_symlink();
            Some(FileEntry {
                is_dir: m.is_dir(),
                is_symlink,
                size: m.size.unwrap_or(0),
                mtime: m.mtime,
                permissions: m.permissions,
                name,
            })
        })
        .collect();
    sort_entries(&mut entries);
    Ok((path, entries))
}

async fn make_dir(sftp: &SftpSession, dir: &str, name: &str) -> Result<(), String> {
    let name = name.trim();
    let target =
        join_remote(dir, name).ok_or_else(|| format!("“{name}” isn't a valid folder name"))?;
    if sftp.try_exists(target.clone()).await.unwrap_or(false) {
        return Err(format!("{target} already exists"));
    }
    sftp.create_dir(target.clone())
        .await
        .map_err(|e| format!("couldn't create {target}: {e}"))
}

/// Directories first, then case-insensitive by name.
pub fn sort_entries(entries: &mut [FileEntry]) {
    entries.sort_by(|a, b| {
        b.is_dir
            .cmp(&a.is_dir)
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
}

/// Everything a transfer needs, shared by the transfer loop.
struct Ctx<'a> {
    sftp: &'a SftpSession,
    transport: &'a Transport,
    options: Options,
    notify: &'a (dyn Fn(Event) + Send + Sync),
    control: &'a Control,
    /// Set once the server showed it can't run the checksum command (pure SFTP, restricted shell …), so later
    /// transfers don't try again; the reason is shown with "size verified".
    exec_unavailable: std::cell::RefCell<Option<String>>,
}

/// A finished, verified transfer.
struct Done {
    at: String,
    bytes: u64,
    verified: Verified,
    commit: Commit,
}

/// Suffix of the temporary file a transfer writes before it is moved into place.
pub const PART_SUFFIX: &str = ".myxterm-part";

/// A file name from the server, made safe for the local file system: never a path, never `.`/`..`; on Windows the
/// characters Windows forbids are replaced and reserved device names get a `_` prefix (REG-016, REG-023).
pub fn local_name(remote_name: &str) -> Option<String> {
    if remote_name.is_empty()
        || remote_name == "."
        || remote_name == ".."
        || remote_name.contains('/')
        || remote_name.contains('\0')
    {
        return None;
    }
    if !cfg!(windows) {
        return Some(remote_name.to_string());
    }
    windows_safe_name(remote_name)
}

/// The Windows rules of [`local_name`], testable on every platform.
fn windows_safe_name(name: &str) -> Option<String> {
    let mut s: String = name
        .chars()
        .map(|ch| match ch {
            '<' | '>' | ':' | '"' | '\\' | '|' | '?' | '*' => '_',
            c if (c as u32) < 32 => '_',
            c => c,
        })
        .collect();
    // Windows drops trailing dots and spaces, which would silently change the name.
    let keep = s.trim_end_matches(['.', ' ']).len();
    if keep < s.len() {
        let n = s.len() - keep;
        s.truncate(keep);
        s.extend(std::iter::repeat_n('_', n));
    }
    let stem = s.split('.').next().unwrap_or("").to_ascii_uppercase();
    const RESERVED: [&str; 22] = [
        "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8",
        "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
    ];
    if RESERVED.contains(&stem.as_str()) {
        s.insert(0, '_');
    }
    (!s.is_empty() && s != "." && s != "..").then_some(s)
}

/// `name`, or `name (1)`, `name (2)`… so a download never overwrites an existing local file.
pub fn unique_local(dir: &Path, name: &str) -> PathBuf {
    let candidate = dir.join(name);
    if std::fs::symlink_metadata(&candidate).is_err() {
        return candidate;
    }
    (1..10_000)
        .map(|i| dir.join(numbered(name, i)))
        .find(|p| std::fs::symlink_metadata(p).is_err())
        .unwrap_or(candidate)
}

/// `report.txt` → `report (3).txt`; `.bashrc` → `.bashrc (3)`; `archive` → `archive (3)`.
pub fn numbered(name: &str, i: u32) -> String {
    match name.rsplit_once('.') {
        Some((stem, ext)) if !stem.is_empty() => format!("{stem} ({i}).{ext}"),
        _ => format!("{name} ({i})"),
    }
}

fn mtime_secs(m: &std::fs::Metadata) -> Option<u32> {
    m.modified()
        .ok()?
        .duration_since(std::time::UNIX_EPOCH)
        .ok()
        .and_then(|d| u32::try_from(d.as_secs()).ok())
}

fn is_regular(m: &russh_sftp::client::fs::Metadata) -> bool {
    m.permissions.is_some_and(|p| p & 0o170000 == 0o100000)
}

/// Copies `src` to `dst` in chunks, checking for cancel before every chunk and reporting progress at most every
/// 200 ms. Feeds `hasher` with exactly the bytes written.
async fn pump<R, W>(
    ctx: &Ctx<'_>,
    src: &mut R,
    dst: &mut W,
    id: u64,
    name: &str,
    total: u64,
    mut hasher: Option<&mut sha2::Sha256>,
) -> Result<u64, Stop>
where
    R: tokio::io::AsyncRead + Unpin,
    W: tokio::io::AsyncWrite + Unpin,
{
    use sha2::Digest;
    let mut buf = vec![0u8; CHUNK];
    let mut done = 0u64;
    let mut last = std::time::Instant::now();
    loop {
        if ctx.control.stopped(id) {
            return Err(Stop::Cancelled);
        }
        let n = src.read(&mut buf).await.map_err(|e| e.to_string())?;
        if n == 0 {
            return Ok(done);
        }
        dst.write_all(&buf[..n]).await.map_err(|e| e.to_string())?;
        if let Some(h) = hasher.as_deref_mut() {
            h.update(&buf[..n]);
        }
        done += n as u64;
        if last.elapsed() > Duration::from_millis(200) {
            (ctx.notify)(Event::TransferProgress {
                id,
                name: name.to_string(),
                done,
                total,
            });
            last = std::time::Instant::now();
        }
    }
}

fn hex(bytes: &[u8]) -> String {
    use std::fmt::Write;
    bytes.iter().fold(String::with_capacity(64), |mut s, b| {
        let _ = write!(s, "{b:02x}");
        s
    })
}

/// SHA-256 of a local file, streamed in chunks (never loaded whole), cancellable.
async fn hash_local(ctx: &Ctx<'_>, path: &Path, id: u64) -> Result<String, Stop> {
    use sha2::Digest;
    let mut f = tokio::fs::File::open(path)
        .await
        .map_err(|e| format!("{}: {e}", path.display()))?;
    let mut h = sha2::Sha256::new();
    let mut buf = vec![0u8; CHUNK];
    loop {
        if ctx.control.stopped(id) {
            return Err(Stop::Cancelled);
        }
        let n = f.read(&mut buf).await.map_err(|e| e.to_string())?;
        if n == 0 {
            return Ok(hex(&h.finalize()));
        }
        h.update(&buf[..n]);
    }
}

/// The remote checksum command. It is a constant: the path is sent on stdin, never put into the command line, so no
/// quoting of untrusted names is needed and every login shell (sh, bash, zsh, fish, csh) passes it through unchanged
/// (no `'`, `\`, `!` inside).
const HASH_SCRIPT: &str =
    r#"IFS= read -r p && { sha256sum -- "$p" 2>/dev/null || shasum -a 256 -- "$p"; }"#;

/// SHA-256 of a remote file, computed on the server through the terminal's connection. `Ok(Err(reason))` means the
/// server can't do it (the caller falls back to size verification); `Err` means cancelled.
async fn hash_remote(
    ctx: &Ctx<'_>,
    path: &str,
    size: u64,
    id: u64,
) -> Result<Result<String, String>, Stop> {
    if let Some(reason) = ctx.exec_unavailable.borrow().clone() {
        return Ok(Err(reason));
    }
    if path.contains('\n') || path.contains('\0') {
        return Ok(Err("the name contains a line break".into()));
    }
    let mut cmd = match ctx.transport {
        Transport::Ssh(remote) => {
            let mut c = ssh(remote, &["-T"]);
            c.arg(format!("sh -c '{HASH_SCRIPT}'"));
            c
        }
        #[cfg(test)]
        Transport::Local(_) => {
            let mut c = tokio::process::Command::new("/bin/sh");
            c.arg("-c").arg(HASH_SCRIPT).kill_on_drop(true);
            c
        }
    };
    cmd.stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null());
    let mut child = match cmd.spawn() {
        Ok(c) => c,
        Err(e) => return Ok(Err(format!("couldn't run the checksum command: {e}"))),
    };
    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(format!("{path}\n").as_bytes()).await;
    }
    let Some(stdout) = child.stdout.take() else {
        return Ok(Err("no output from the checksum command".into()));
    };
    // Generous for big files (the server reads the whole file), bounded so a stuck server can't hold the queue forever.
    let deadline = Duration::from_secs(30 + size / 50_000_000).min(Duration::from_secs(1800));
    let run = async {
        let mut out = Vec::with_capacity(160);
        let _ = stdout.take(4096).read_to_end(&mut out).await;
        let _ = child.wait().await;
        out
    };
    let cancelled = async {
        while !ctx.control.stopped(id) {
            tokio::time::sleep(Duration::from_millis(200)).await;
        }
    };
    let out = tokio::select! {
        out = run => out,
        _ = cancelled => return Err(Stop::Cancelled),
        _ = tokio::time::sleep(deadline) => return Ok(Err("the checksum command timed out".into())),
    };
    match parse_sha256(&out) {
        Some(h) => Ok(Ok(h)),
        None => {
            let reason = "the server can't run sha256sum or shasum (SFTP only?)".to_string();
            *ctx.exec_unavailable.borrow_mut() = Some(reason.clone());
            Ok(Err(reason))
        }
    }
}

/// The hash from `sha256sum`/`shasum` output: the first word, 64 hex digits.
fn parse_sha256(out: &[u8]) -> Option<String> {
    let text = std::str::from_utf8(out.get(..out.len().min(256))?).ok()?;
    let word = text.split_whitespace().next()?;
    let word = word.strip_prefix('\\').unwrap_or(word);
    (word.len() == 64 && word.bytes().all(|b| b.is_ascii_hexdigit()))
        .then(|| word.to_ascii_lowercase())
}

/// Checksum step shared by both directions: `local` is the local hash (when checksums are on), `remote` the remote
/// file to hash. A mismatch is a failure, never a success.
async fn verify_checksum(
    ctx: &Ctx<'_>,
    local: Option<String>,
    remote: &str,
    size: u64,
    id: u64,
) -> Result<Verified, Stop> {
    let Some(local) = local else {
        return Ok(Verified::Size {
            checksum_unavailable: None,
        });
    };
    match hash_remote(ctx, remote, size, id).await? {
        Ok(theirs) if theirs == local => Ok(Verified::Sha256(local)),
        Ok(theirs) => Err(Stop::Failed(format!(
            "checksum mismatch: local {local}, server {theirs}; the transfer is not trusted"
        ))),
        Err(reason) => Ok(Verified::Size {
            checksum_unavailable: Some(reason),
        }),
    }
}

/// Creates a temporary file exclusively (never follows or truncates someone else's file). A leftover regular file from
/// a crashed earlier transfer is removed first; anything else at that name (a symlink, a folder) is left alone.
async fn create_local_part(part: &Path) -> Result<tokio::fs::File, String> {
    for attempt in 0..2 {
        match tokio::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(part)
            .await
        {
            Ok(f) => return Ok(f),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists && attempt == 0 => {
                match tokio::fs::symlink_metadata(part).await {
                    Ok(m) if m.file_type().is_file() => {
                        tokio::fs::remove_file(part)
                            .await
                            .map_err(|e| format!("{}: {e}", part.display()))?;
                    }
                    _ => {
                        return Err(format!(
                            "{} exists and isn't a leftover temporary file; not touched",
                            part.display()
                        ));
                    }
                }
            }
            Err(e) => return Err(format!("{}: {e}", part.display())),
        }
    }
    Err(format!("{}: couldn't create", part.display()))
}

/// Remote counterpart of [`create_local_part`] (`CREATE | EXCLUDE`: O_EXCL on the server).
async fn create_remote_part(
    sftp: &SftpSession,
    part: &str,
) -> Result<russh_sftp::client::fs::File, String> {
    use russh_sftp::protocol::OpenFlags;
    let flags = OpenFlags::WRITE | OpenFlags::CREATE | OpenFlags::EXCLUDE | OpenFlags::TRUNCATE;
    for attempt in 0..2 {
        match sftp.open_with_flags(part, flags).await {
            Ok(f) => return Ok(f),
            Err(e) => match sftp.symlink_metadata(part).await {
                Ok(m) if attempt == 0 && is_regular(&m) => {
                    sftp.remove_file(part)
                        .await
                        .map_err(|e| format!("{part}: {e}"))?;
                }
                Ok(_) => {
                    return Err(format!(
                        "{part} exists and isn't a leftover temporary file; not touched"
                    ));
                }
                Err(_) => return Err(format!("couldn't create {part}: {e}")),
            },
        }
    }
    Err(format!("couldn't create {part}"))
}

/// Moves a finished local temporary file into place. `replace` = the user chose to overwrite `final_path`: an atomic
/// rename. Otherwise a hard link onto the free name, which fails rather than clobber a file that appeared meanwhile
/// (with a checked rename for file systems without hard links). The folder entry is synced afterwards (Unix).
async fn commit_local(part: &Path, final_path: &Path, replace: bool) -> Result<(), String> {
    let appeared = || {
        format!(
            "{} appeared while downloading; it was not overwritten",
            final_path.display()
        )
    };
    if replace {
        tokio::fs::rename(part, final_path)
            .await
            .map_err(|e| format!("{}: {e}", final_path.display()))?;
    } else {
        match tokio::fs::hard_link(part, final_path).await {
            Ok(()) => {
                let _ = tokio::fs::remove_file(part).await;
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => return Err(appeared()),
            Err(_) => {
                if tokio::fs::symlink_metadata(final_path).await.is_ok() {
                    return Err(appeared());
                }
                tokio::fs::rename(part, final_path)
                    .await
                    .map_err(|e| format!("{}: {e}", final_path.display()))?;
            }
        }
    }
    #[cfg(unix)]
    if let Some(dir) = final_path.parent()
        && let Ok(d) = tokio::fs::File::open(dir).await
    {
        let _ = d.sync_all().await;
    }
    Ok(())
}

/// Moves a finished remote temporary file into place (see [`Commit`]).
async fn commit_remote(
    ctx: &Ctx<'_>,
    part: &str,
    target: &str,
    replace: bool,
) -> Result<Commit, String> {
    let sftp = ctx.sftp;
    if !replace {
        sftp.rename(part, target)
            .await
            .map_err(|e| format!("couldn't move the upload into place at {target}: {e}"))?;
        return Ok(Commit::Rename);
    }
    if ctx.options.posix_rename {
        match sftp.posix_rename(part, target).await {
            Ok(true) => return Ok(Commit::PosixRename),
            Ok(false) => {}
            Err(e) => return Err(format!("couldn't replace {target}: {e}")),
        }
    }
    // No posix-rename: move the old file aside, rename the new one in, then delete the old one.
    let aside = format!("{target}.myxterm-old");
    if let Ok(m) = sftp.symlink_metadata(aside.as_str()).await {
        if !is_regular(&m) {
            return Err(format!(
                "{aside} exists and isn't a regular file; not touched"
            ));
        }
        sftp.remove_file(aside.as_str())
            .await
            .map_err(|e| format!("{aside}: {e}"))?;
    }
    sftp.rename(target, aside.as_str())
        .await
        .map_err(|e| format!("couldn't move {target} aside: {e}"))?;
    match sftp.rename(part, target).await {
        Ok(()) => {
            let _ = sftp.remove_file(aside.as_str()).await;
            Ok(Commit::ReplaceFallback)
        }
        Err(e) => {
            let _ = sftp.rename(aside.as_str(), target).await;
            Err(format!(
                "couldn't replace {target}: {e}; the old file was kept"
            ))
        }
    }
}

async fn download(
    ctx: &Ctx<'_>,
    remote: &str,
    local_dir: &Path,
    id: u64,
    name: &str,
) -> Result<Done, Stop> {
    let sftp = ctx.sftp;
    let local = local_name(name).ok_or("invalid file name")?;
    let meta = sftp.metadata(remote).await.map_err(|e| e.to_string())?;
    if meta.is_dir() {
        return Err("folders can't be downloaded yet; open it and download its files".into());
    }
    let total = meta.size.unwrap_or(0);
    let final_path = unique_local(local_dir, &local);
    let replace = false;
    let part = final_path.with_file_name(format!(
        "{}{PART_SUFFIX}",
        final_path
            .file_name()
            .map(|n| n.to_string_lossy())
            .unwrap_or_default()
    ));
    let mut src = sftp.open(remote).await.map_err(|e| e.to_string())?;
    let mut dst = create_local_part(&part).await?;
    let result: Result<Verified, Stop> = async {
        let done = pump(ctx, &mut src, &mut dst, id, name, total, None).await?;
        dst.flush().await.map_err(|e| e.to_string())?;
        if done != total {
            return Err(format!("size mismatch: got {done} bytes, server reports {total}").into());
        }
        // Keep the server's modification time, then make the data durable before it is renamed into place.
        let file = dst
            .try_clone()
            .await
            .map_err(|e| e.to_string())?
            .into_std()
            .await;
        let mtime = meta.mtime;
        tokio::task::spawn_blocking(move || {
            if let Some(m) = mtime {
                let _ = file.set_modified(std::time::UNIX_EPOCH + Duration::from_secs(m.into()));
            }
            file.sync_all()
        })
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| e.to_string())?;
        // The file must not have changed on the server while it was read.
        let after = sftp.metadata(remote).await.map_err(|e| e.to_string())?;
        if after.size.unwrap_or(0) != total || after.mtime != meta.mtime {
            return Err("the file changed on the server during the download; try again".into());
        }
        let local_hash = if ctx.control.checksum.load(Ordering::Relaxed) {
            Some(hash_local(ctx, &part, id).await?)
        } else {
            None
        };
        verify_checksum(ctx, local_hash, remote, total, id).await
    }
    .await;
    drop(dst);
    let verified = match result {
        Ok(v) => v,
        Err(e) => {
            let _ = tokio::fs::remove_file(&part).await;
            return Err(e);
        }
    };
    if let Err(e) = commit_local(&part, &final_path, replace).await {
        let _ = tokio::fs::remove_file(&part).await;
        return Err(e.into());
    }
    Ok(Done {
        at: final_path.display().to_string(),
        bytes: total,
        verified,
        commit: Commit::Local,
    })
}

async fn upload(
    ctx: &Ctx<'_>,
    local: &Path,
    remote_dir: &str,
    id: u64,
    name: &str,
) -> Result<Done, Stop> {
    use sha2::Digest;
    let sftp = ctx.sftp;
    let target = join_remote(remote_dir, name).ok_or("invalid file name")?;
    let meta = tokio::fs::metadata(local)
        .await
        .map_err(|e| e.to_string())?;
    if meta.is_dir() {
        return Err("folders can't be uploaded yet; drop the files inside it".into());
    }
    if sftp.symlink_metadata(target.as_str()).await.is_ok() {
        return Err(format!("{target} already exists on the server; not overwritten").into());
    }
    let replace = false;
    let part = format!("{target}{PART_SUFFIX}");
    let total = meta.len();
    let mut src = tokio::fs::File::open(local)
        .await
        .map_err(|e| e.to_string())?;
    let mut dst = create_remote_part(sftp, &part).await?;
    let result: Result<(Verified, Commit), Stop> = async {
        let mut hasher = ctx
            .control
            .checksum
            .load(Ordering::Relaxed)
            .then(sha2::Sha256::new);
        let done = pump(ctx, &mut src, &mut dst, id, name, total, hasher.as_mut()).await?;
        dst.flush().await.map_err(|e| e.to_string())?;
        let _ = dst.sync_all().await; // fsync@openssh.com where offered
        dst.shutdown().await.map_err(|e| e.to_string())?;
        if done != total {
            return Err(format!(
                "the local file changed size during the upload ({done} of {total} bytes)"
            )
            .into());
        }
        // Keep the local modification time (also what "newer only" compares).
        let mtime = mtime_secs(&meta);
        let mut times = russh_sftp::client::fs::Metadata::empty();
        times.mtime = mtime;
        times.atime = mtime;
        let times_set = mtime.is_some() && sftp.set_metadata(part.as_str(), times).await.is_ok();
        let m = sftp
            .metadata(part.as_str())
            .await
            .map_err(|e| e.to_string())?;
        let size = m.size.unwrap_or(0);
        if size != total {
            return Err(format!("size mismatch on the server: {size} of {total} bytes").into());
        }
        if times_set && m.mtime.is_some() && m.mtime != mtime {
            return Err(
                "the server didn't keep the modification time; the upload is not trusted".into(),
            );
        }
        let local_hash = hasher.map(|h| hex(&h.finalize()));
        let verified = verify_checksum(ctx, local_hash, &part, total, id).await?;
        let commit = commit_remote(ctx, &part, &target, replace).await?;
        Ok((verified, commit))
    }
    .await;
    match result {
        Ok((verified, commit)) => Ok(Done {
            at: target,
            bytes: total,
            verified,
            commit,
        }),
        Err(e) => {
            let _ = dst.shutdown().await;
            drop(dst);
            let _ = sftp.remove_file(part).await;
            Err(e)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn remote_path_helpers_reject_traversal() {
        assert_eq!(
            join_remote("/home/a", "f.txt").as_deref(),
            Some("/home/a/f.txt")
        );
        assert_eq!(join_remote("/", "etc").as_deref(), Some("/etc"));
        assert_eq!(join_remote("/x", "../../etc/passwd"), None);
        assert_eq!(join_remote("/x", ".."), None);
        assert_eq!(join_remote("/x", "a\0b"), None);
        assert_eq!(parent_remote("/a/b/c"), "/a/b");
        assert_eq!(parent_remote("/a"), "/");
        assert_eq!(parent_remote("/"), "/");
        assert_eq!(basename("/a/b.txt"), "b.txt");
    }

    #[test]
    fn directories_sort_first() {
        let e = |name: &str, is_dir| FileEntry {
            name: name.into(),
            is_dir,
            is_symlink: false,
            size: 0,
            mtime: None,
            permissions: None,
        };
        let mut v = vec![
            e("b.txt", false),
            e("Zeta", true),
            e("a.txt", false),
            e("alpha", true),
        ];
        sort_entries(&mut v);
        let names: Vec<&str> = v.iter().map(|x| x.name.as_str()).collect();
        assert_eq!(names, vec!["alpha", "Zeta", "a.txt", "b.txt"]);
    }

    #[test]
    fn downloads_never_overwrite() {
        let dir = std::env::temp_dir().join(format!("myxterm-files-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("mkdir");
        std::fs::write(dir.join("report.txt"), "x").expect("write");
        std::fs::write(dir.join("report (1).txt"), "x").expect("write");
        assert_eq!(unique_local(&dir, "report.txt"), dir.join("report (2).txt"));
        assert_eq!(unique_local(&dir, "new.log"), dir.join("new.log"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn cancel_only_affects_known_transfers() {
        let c = Control::default();
        c.register(1);
        assert!(!c.stopped(1));
        c.cancel(1);
        assert!(c.stopped(1));
        c.finish(1);
        c.cancel(1); // already finished: no entry is created, so the map stays bounded
        assert!(c.transfers.lock().expect("lock").is_empty());
        c.register(2);
        c.closed.store(true, Ordering::Relaxed);
        assert!(c.stopped(2), "dropping the handle stops running transfers");
    }

    // ---- Engine tests against the system's own `sftp-server` on stdio: no SSH, no network, no fixtures. ----

    fn sftp_server() -> Option<PathBuf> {
        [
            "/usr/libexec/sftp-server",
            "/usr/lib/openssh/sftp-server",
            "/usr/lib/ssh/sftp-server",
            "/usr/libexec/openssh/sftp-server",
        ]
        .iter()
        .map(PathBuf::from)
        .find(|p| p.exists())
    }

    struct Harness {
        files: Files,
        rx: std::sync::mpsc::Receiver<Event>,
        dir: PathBuf,
    }

    impl Harness {
        fn start(tag: &str) -> Option<Harness> {
            Harness::with(tag, Options::default())
        }

        fn with(tag: &str, options: Options) -> Option<Harness> {
            let Some(server) = sftp_server() else {
                eprintln!("no sftp-server on this machine; engine test skipped");
                return None;
            };
            let dir = std::env::temp_dir().join(format!("mx-files-{tag}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(dir.join("remote")).expect("mkdir");
            std::fs::create_dir_all(dir.join("local")).expect("mkdir");
            let dir = dir.canonicalize().expect("canonical");
            let (tx, rx) = std::sync::mpsc::channel();
            let files = Files::spawn(Transport::Local(server), tag.into(), options, move |e| {
                let _ = tx.send(e);
            });
            let h = Harness { files, rx, dir };
            assert!(matches!(h.next(), Event::Ready { .. }));
            Some(h)
        }

        fn remote(&self) -> String {
            self.dir.join("remote").display().to_string()
        }

        fn local(&self) -> PathBuf {
            self.dir.join("local")
        }

        /// The next event that isn't progress.
        fn next(&self) -> Event {
            loop {
                let e = self
                    .rx
                    .recv_timeout(Duration::from_secs(20))
                    .expect("event in time");
                if !matches!(e, Event::TransferProgress { .. }) {
                    return e;
                }
            }
        }
    }

    impl Drop for Harness {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.dir);
        }
    }

    #[test]
    fn mkdir_lists_again_and_refuses_bad_names() {
        let Some(h) = Harness::start("mkdir") else {
            return;
        };
        h.files.mkdir(h.remote(), "logs", 7);
        let Event::Listing {
            generation,
            entries,
            ..
        } = h.next()
        else {
            panic!("expected a listing after mkdir")
        };
        assert_eq!(generation, 7);
        assert!(entries.iter().any(|e| e.name == "logs" && e.is_dir));
        assert!(h.dir.join("remote/logs").is_dir());

        for bad in ["..", "a/b", "", "logs"] {
            h.files.mkdir(h.remote(), bad, 8);
            assert!(
                matches!(h.next(), Event::OperationFailed { .. }),
                "{bad:?} must be refused"
            );
            assert!(matches!(h.next(), Event::Listing { generation: 8, .. }));
        }
        assert!(!h.dir.join("a").exists(), "no traversal outside the folder");
    }

    #[test]
    fn listing_a_file_reports_not_a_directory() {
        let Some(h) = Harness::start("notdir") else {
            return;
        };
        std::fs::write(h.dir.join("remote/notes.txt"), b"12345").expect("write");
        h.files.list(format!("{}/notes.txt", h.remote()), 3);
        match h.next() {
            Event::NotADirectory {
                generation, size, ..
            } => assert_eq!((generation, size), (3, 5)),
            other => panic!("expected NotADirectory, got {other:?}"),
        }
        h.files.list(format!("{}/missing", h.remote()), 4);
        assert!(matches!(h.next(), Event::Error { generation: 4, .. }));
    }

    #[test]
    fn transfers_round_trip_and_cancel_without_leftovers() {
        let Some(h) = Harness::start("xfer") else {
            return;
        };
        // Upload, then download it back.
        let src = h.dir.join("hello.txt");
        std::fs::write(&src, b"hello from myxterm").expect("write");
        let up = h.files.upload(src.clone(), h.remote());
        match h.next() {
            Event::TransferDone { id, bytes, .. } => assert_eq!((id, bytes), (up, 18)),
            other => panic!("expected upload done, got {other:?}"),
        }
        let down = h
            .files
            .download(format!("{}/hello.txt", h.remote()), h.local());
        match h.next() {
            Event::TransferDone {
                id,
                local_or_remote,
                ..
            } => {
                assert_eq!(id, down);
                assert_eq!(
                    std::fs::read(local_or_remote).expect("read"),
                    b"hello from myxterm"
                );
            }
            other => panic!("expected download done, got {other:?}"),
        }

        // A big transfer and a queued one, both cancelled at once: neither completes, no partial file remains.
        let big = h.dir.join("big.bin");
        std::fs::write(&big, vec![7u8; 48 << 20]).expect("write");
        let a = h.files.upload(big.clone(), h.remote());
        let b = h
            .files
            .download(format!("{}/hello.txt", h.remote()), h.local());
        h.files.cancel(a);
        h.files.cancel(b);
        let mut cancelled = Vec::new();
        for _ in 0..2 {
            match h.next() {
                Event::TransferCancelled { id, .. } => cancelled.push(id),
                other => panic!("expected cancellation, got {other:?}"),
            }
        }
        assert_eq!(cancelled, vec![a, b]);
        let leftovers: Vec<_> = std::fs::read_dir(h.dir.join("remote"))
            .expect("ls")
            .chain(std::fs::read_dir(h.local()).expect("ls"))
            .filter_map(Result::ok)
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|n| n.contains("myxterm-part") || n == "big.bin" || n == "hello (1).txt")
            .collect();
        assert!(leftovers.is_empty(), "left behind: {leftovers:?}");

        // Folders are refused with a clear message, never half-uploaded.
        let folder = h.dir.join("folder");
        std::fs::create_dir_all(&folder).expect("mkdir");
        h.files.upload(folder, h.remote());
        assert!(matches!(h.next(), Event::TransferFailed { .. }));

        // Browsing still works while a transfer is queued behind nothing: a listing answers.
        h.files.list(h.remote(), 9);
        assert!(matches!(h.next(), Event::Listing { generation: 9, .. }));
    }

    #[test]
    fn browsing_does_not_wait_behind_a_running_transfer() {
        let Some(h) = Harness::start("concurrent") else {
            return;
        };
        let big = h.dir.join("sparse.bin");
        std::fs::File::create(&big)
            .and_then(|f| f.set_len(256 << 20))
            .expect("sparse file");
        let id = h.files.upload(big, h.remote());
        h.files.list(h.remote(), 11);
        assert!(
            matches!(h.next(), Event::Listing { generation: 11, .. }),
            "the listing answers before the 256 MiB upload ends"
        );
        h.files.cancel(id);
        assert!(matches!(h.next(), Event::TransferCancelled { .. }));
    }

    #[test]
    fn connection_loss_is_reported_as_unavailable() {
        let Some(h) = Harness::start("drop") else {
            return;
        };
        h.files.kill_transport();
        match h.next() {
            Event::Unavailable { reason } => assert!(reason.contains("ended"), "{reason}"),
            other => panic!("expected Unavailable, got {other:?}"),
        }
    }

    // ---- XFER-002: temp + rename, verification, no partial files ----

    impl Harness {
        /// Temporary and set-aside files left anywhere in the fixture.
        fn leftovers(&self) -> Vec<String> {
            std::fs::read_dir(self.dir.join("remote"))
                .expect("ls")
                .chain(std::fs::read_dir(self.local()).expect("ls"))
                .filter_map(Result::ok)
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .filter(|n| n.ends_with(PART_SUFFIX) || n.ends_with(".myxterm-old"))
                .collect()
        }

        fn done(&self) -> (String, Verified, Commit) {
            match self.next() {
                Event::TransferDone {
                    local_or_remote,
                    verified,
                    commit,
                    ..
                } => (local_or_remote, verified, commit),
                other => panic!("expected TransferDone, got {other:?}"),
            }
        }
    }

    fn sha256_hex(data: &[u8]) -> String {
        use sha2::Digest;
        hex(&sha2::Sha256::digest(data))
    }

    #[test]
    fn transfers_write_a_temp_file_then_rename_and_keep_mtime() {
        let Some(h) = Harness::start("temp") else {
            return;
        };
        let src = h.dir.join("data.bin");
        let data: Vec<u8> = (0..(3 * CHUNK as u32 + 17))
            .map(|i| (i % 251) as u8)
            .collect();
        std::fs::write(&src, &data).expect("write");
        let old = std::time::UNIX_EPOCH + Duration::from_secs(1_600_000_000);
        std::fs::File::options()
            .write(true)
            .open(&src)
            .and_then(|f| f.set_modified(old))
            .expect("mtime");

        h.files.upload(src, h.remote());
        let (at, verified, commit) = h.done();
        assert_eq!(at, format!("{}/data.bin", h.remote()));
        assert_eq!(commit, Commit::Rename, "a free name is a plain rename");
        assert_eq!(
            verified,
            Verified::Size {
                checksum_unavailable: None
            }
        );
        let remote = h.dir.join("remote/data.bin");
        assert_eq!(std::fs::read(&remote).expect("read"), data);
        let m = std::fs::metadata(&remote).expect("stat");
        assert_eq!(m.modified().expect("mtime"), old, "upload keeps the mtime");

        h.files
            .download(format!("{}/data.bin", h.remote()), h.local());
        let (at, _, commit) = h.done();
        assert_eq!(commit, Commit::Local);
        assert_eq!(std::fs::read(&at).expect("read"), data);
        assert_eq!(
            std::fs::metadata(&at)
                .and_then(|m| m.modified())
                .expect("mtime"),
            old,
            "download keeps the server's mtime"
        );
        assert!(h.leftovers().is_empty(), "left behind: {:?}", h.leftovers());
    }

    #[test]
    fn checksums_verify_both_directions_including_empty_and_odd_names() {
        let Some(h) = Harness::start("sha") else {
            return;
        };
        h.files.set_checksum(true);
        for (name, data) in [
            ("empty", Vec::new()),
            ("one byte", vec![0x42]),
            ("it's $(echo x) `ok` \"q\" ü.bin", vec![9u8; 70_000]),
        ] {
            let src = h.dir.join(name);
            std::fs::write(&src, &data).expect("write");
            h.files.upload(src, h.remote());
            let (_, verified, _) = h.done();
            assert_eq!(
                verified,
                Verified::Sha256(sha256_hex(&data)),
                "upload {name:?}"
            );
            h.files
                .download(format!("{}/{name}", h.remote()), h.local());
            let (at, verified, _) = h.done();
            assert_eq!(
                verified,
                Verified::Sha256(sha256_hex(&data)),
                "download {name:?}"
            );
            assert_eq!(std::fs::read(at).expect("read"), data);
        }
        assert!(h.leftovers().is_empty());
        assert!(
            !h.dir.join("x").exists(),
            "the name was never run as a command"
        );
    }

    #[test]
    fn a_leftover_temp_file_is_replaced_but_a_symlink_is_never_followed() {
        let Some(h) = Harness::start("stale") else {
            return;
        };
        let src = h.dir.join("a.txt");
        std::fs::write(&src, b"new").expect("write");
        // A crash left a partial upload behind: it is replaced, never appended to.
        std::fs::write(
            h.dir.join(format!("remote/a.txt{PART_SUFFIX}")),
            b"old partial junk",
        )
        .expect("write");
        h.files.upload(src.clone(), h.remote());
        h.done();
        assert_eq!(
            std::fs::read(h.dir.join("remote/a.txt")).expect("read"),
            b"new"
        );

        // A symlink at the temporary name could redirect the write: refused, its target untouched.
        let victim = h.dir.join("victim");
        std::fs::write(&victim, b"precious").expect("write");
        let src = h.dir.join("b.txt");
        std::fs::write(&src, b"attack").expect("write");
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(&victim, h.dir.join(format!("remote/b.txt{PART_SUFFIX}")))
                .expect("symlink");
            h.files.upload(src, h.remote());
            assert!(matches!(h.next(), Event::TransferFailed { .. }));
            assert_eq!(std::fs::read(&victim).expect("read"), b"precious");
            assert!(!h.dir.join("remote/b.txt").exists());
        }
    }

    #[test]
    fn local_commit_never_clobbers_a_file_that_appeared() {
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("rt");
        let dir = std::env::temp_dir().join(format!("mx-commit-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("mkdir");
        let part = dir.join(format!("f{PART_SUFFIX}"));
        let target = dir.join("f");
        std::fs::write(&part, b"downloaded").expect("write");
        std::fs::write(&target, b"someone else's").expect("write");
        let r = rt.block_on(commit_local(&part, &target, false));
        assert!(r.is_err(), "must not clobber");
        assert_eq!(std::fs::read(&target).expect("read"), b"someone else's");
        // With the user's explicit overwrite it is an atomic replace.
        rt.block_on(commit_local(&part, &target, true))
            .expect("replace");
        assert_eq!(std::fs::read(&target).expect("read"), b"downloaded");
        assert!(!part.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn checksum_output_parsing_and_the_script_needs_no_quoting() {
        let h = "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855";
        assert_eq!(
            parse_sha256(format!("{h}  /x/y\n").as_bytes()).as_deref(),
            Some(h)
        );
        assert_eq!(
            parse_sha256(format!("\\{}  /x\\ny\n", h.to_uppercase()).as_bytes()).as_deref(),
            Some(h)
        );
        assert_eq!(parse_sha256(b"sha256sum: not found\n"), None);
        assert_eq!(
            parse_sha256(b"\x00\x00\x00\x05\x02"),
            None,
            "sftp-server noise"
        );
        assert_eq!(parse_sha256(b""), None);
        for bad in ['\'', '\\', '!', '\n'] {
            assert!(!HASH_SCRIPT.contains(bad), "{bad:?} would need quoting");
        }
    }

    #[test]
    fn local_names_are_safe_on_every_platform() {
        assert_eq!(local_name("report.txt").as_deref(), Some("report.txt"));
        assert_eq!(local_name(".."), None);
        assert_eq!(local_name("a/b"), None);
        assert_eq!(local_name(""), None);
        assert_eq!(windows_safe_name("a:b?.txt").as_deref(), Some("a_b_.txt"));
        assert_eq!(windows_safe_name("..\\evil").as_deref(), Some(".._evil"));
        assert_eq!(windows_safe_name("CON").as_deref(), Some("_CON"));
        assert_eq!(windows_safe_name("lpt1.log").as_deref(), Some("_lpt1.log"));
        assert_eq!(
            windows_safe_name("trailing. ").as_deref(),
            Some("trailing__")
        );
        assert_eq!(numbered("report.txt", 2), "report (2).txt");
        assert_eq!(numbered(".bashrc", 1), ".bashrc (1)");
        assert_eq!(numbered("archive", 3), "archive (3)");
    }
}
