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
    /// Only sent after the size check passed and the file was renamed into place.
    TransferDone {
        id: u64,
        name: String,
        local_or_remote: String,
        bytes: u64,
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
        Files::spawn(Transport::Ssh(remote), label, notify)
    }

    fn spawn(
        transport: Transport,
        label: String,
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
                rt.block_on(worker(transport, rx, &notify, &worker_control));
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
        // Never inherit a Bitwarden session key from MyXterm's launch environment (VAULT-102 F10).
        .env_remove("BW_SESSION")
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
                    } => download(&sftp, &remote, &local_dir, id, notify, control)
                        .await
                        .map(|(p, b)| (p.display().to_string(), b)),
                    TransferRequest::Upload {
                        local, remote_dir, ..
                    } => upload(&sftp, &local, &remote_dir, id, notify, control).await,
                }
            };
            control.finish(id);
            notify(match result {
                Ok((local_or_remote, bytes)) => Event::TransferDone {
                    id,
                    name,
                    local_or_remote,
                    bytes,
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

/// `name`, or `name (1)`, `name (2)`… so a download never overwrites an existing local file.
pub fn unique_local(dir: &Path, name: &str) -> PathBuf {
    let candidate = dir.join(name);
    if !candidate.exists() {
        return candidate;
    }
    let (stem, ext) = match name.rsplit_once('.') {
        Some((s, e)) if !s.is_empty() => (s.to_string(), format!(".{e}")),
        _ => (name.to_string(), String::new()),
    };
    (1..10_000)
        .map(|i| dir.join(format!("{stem} ({i}){ext}")))
        .find(|p| !p.exists())
        .unwrap_or(candidate)
}

async fn download(
    sftp: &SftpSession,
    remote: &str,
    local_dir: &Path,
    id: u64,
    notify: &(dyn Fn(Event) + Send + Sync),
    control: &Control,
) -> Result<(PathBuf, u64), Stop> {
    let name = basename(remote);
    if name.is_empty() || name == "." || name == ".." {
        return Err("invalid file name".into());
    }
    let meta = sftp.metadata(remote).await.map_err(|e| e.to_string())?;
    if meta.is_dir() {
        return Err("folders can't be downloaded yet; open it and download its files".into());
    }
    let total = meta.size.unwrap_or(0);
    let mut src = sftp.open(remote).await.map_err(|e| e.to_string())?;
    let final_path = unique_local(local_dir, &name);
    let part = final_path.with_file_name(format!(
        ".{}.myxterm-part",
        final_path
            .file_name()
            .map(|n| n.to_string_lossy())
            .unwrap_or_default()
    ));
    let mut dst = tokio::fs::File::create(&part)
        .await
        .map_err(|e| format!("{}: {e}", part.display()))?;
    let mut buf = vec![0u8; CHUNK];
    let mut done = 0u64;
    let mut last = std::time::Instant::now();
    let result: Result<(), Stop> = async {
        loop {
            if control.stopped(id) {
                return Err(Stop::Cancelled);
            }
            let n = src.read(&mut buf).await.map_err(|e| e.to_string())?;
            if n == 0 {
                break;
            }
            dst.write_all(&buf[..n]).await.map_err(|e| e.to_string())?;
            done += n as u64;
            if last.elapsed() > Duration::from_millis(200) {
                notify(Event::TransferProgress {
                    id,
                    name: name.clone(),
                    done,
                    total,
                });
                last = std::time::Instant::now();
            }
        }
        dst.flush().await.map_err(|e| e.to_string())?;
        dst.sync_all().await.map_err(|e| e.to_string())?;
        if done != total {
            return Err(format!("size mismatch: got {done} bytes, server reports {total}").into());
        }
        Ok(())
    }
    .await;
    drop(dst);
    if let Err(e) = result {
        let _ = tokio::fs::remove_file(&part).await;
        return Err(e);
    }
    tokio::fs::rename(&part, &final_path)
        .await
        .map_err(|e| e.to_string())?;
    Ok((final_path, done))
}

async fn upload(
    sftp: &SftpSession,
    local: &Path,
    remote_dir: &str,
    id: u64,
    notify: &(dyn Fn(Event) + Send + Sync),
    control: &Control,
) -> Result<(String, u64), Stop> {
    let name = local
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .ok_or("not a file")?;
    let target = join_remote(remote_dir, &name).ok_or("invalid file name")?;
    let meta = tokio::fs::metadata(local)
        .await
        .map_err(|e| e.to_string())?;
    if meta.is_dir() {
        return Err("folders can't be uploaded yet; drop the files inside it".into());
    }
    if sftp.try_exists(target.clone()).await.unwrap_or(false) {
        return Err(format!("{target} already exists on the server; not overwritten").into());
    }
    let part =
        join_remote(remote_dir, &format!(".{name}.myxterm-part")).ok_or("invalid file name")?;
    let total = meta.len();
    let mut src = tokio::fs::File::open(local)
        .await
        .map_err(|e| e.to_string())?;
    let mut dst = sftp.create(part.clone()).await.map_err(|e| e.to_string())?;
    let mut buf = vec![0u8; CHUNK];
    let mut done = 0u64;
    let mut last = std::time::Instant::now();
    let result: Result<(), Stop> = async {
        loop {
            if control.stopped(id) {
                return Err(Stop::Cancelled);
            }
            let n = src.read(&mut buf).await.map_err(|e| e.to_string())?;
            if n == 0 {
                break;
            }
            dst.write_all(&buf[..n]).await.map_err(|e| e.to_string())?;
            done += n as u64;
            if last.elapsed() > Duration::from_millis(200) {
                notify(Event::TransferProgress {
                    id,
                    name: name.clone(),
                    done,
                    total,
                });
                last = std::time::Instant::now();
            }
        }
        dst.flush().await.map_err(|e| e.to_string())?;
        dst.shutdown().await.map_err(|e| e.to_string())?;
        let size = sftp
            .metadata(part.clone())
            .await
            .map_err(|e| e.to_string())?
            .size
            .unwrap_or(0);
        if size != total {
            return Err(format!("size mismatch on the server: {size} of {total} bytes").into());
        }
        Ok(())
    }
    .await;
    if let Err(e) = result {
        let _ = dst.shutdown().await;
        drop(dst);
        let _ = sftp.remove_file(part).await;
        return Err(e);
    }
    drop(dst);
    sftp.rename(part, target.clone())
        .await
        .map_err(|e| e.to_string())?;
    Ok((target, done))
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
            let files = Files::spawn(Transport::Local(server), tag.into(), move |e| {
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
}
