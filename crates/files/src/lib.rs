//! Files panel engine (SFTP-001/003, v0.3 transport).
//!
//! The terminal's `ssh` runs as an OpenSSH *master* (ControlMaster) with a private control socket. This engine opens the
//! SFTP subsystem **through that existing connection** (`ssh -s … sftp` with `ControlMaster=no` and `BatchMode=yes`), so it
//! can never ask for a password or MFA code a second time (pain point 2, REG-008), and speaks the SFTP protocol with
//! `russh-sftp` over the child's stdio. Everything runs on a dedicated thread with its own Tokio runtime: a slow or broken
//! SFTP server can never block the terminal or the UI (REG-001/002), and a missing subsystem is reported within a timeout
//! (REG-059). The russh transport (M06) replaces the `ssh` child without changing this API.

#![forbid(unsafe_code)]

use russh_sftp::client::SftpSession;
use std::path::{Path, PathBuf};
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
}

#[derive(Debug)]
enum Request {
    List {
        path: String,
        generation: u64,
    },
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

/// Handle owned by the UI. Dropping it stops the worker and its `ssh` child.
pub struct Files {
    tx: mpsc::UnboundedSender<Request>,
    next_id: std::sync::atomic::AtomicU64,
}

const SFTP_INIT_TIMEOUT: Duration = Duration::from_secs(5);
const MASTER_WAIT: Duration = Duration::from_secs(120);
const CHUNK: usize = 256 * 1024;

impl Files {
    pub fn start(remote: Remote, notify: impl Fn(Event) + Send + Sync + 'static) -> Files {
        let (tx, rx) = mpsc::unbounded_channel();
        std::thread::Builder::new()
            .name(format!("files {}", remote.label))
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
                rt.block_on(worker(remote, rx, &notify));
            })
            .ok();
        Files {
            tx,
            next_id: std::sync::atomic::AtomicU64::new(1),
        }
    }

    pub fn list(&self, path: impl Into<String>, generation: u64) {
        let _ = self.tx.send(Request::List {
            path: path.into(),
            generation,
        });
    }

    pub fn download(&self, remote: impl Into<String>, local_dir: PathBuf) -> u64 {
        let id = self
            .next_id
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let _ = self.tx.send(Request::Download {
            id,
            remote: remote.into(),
            local_dir,
        });
        id
    }

    pub fn upload(&self, local: PathBuf, remote_dir: impl Into<String>) -> u64 {
        let id = self
            .next_id
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let _ = self.tx.send(Request::Upload {
            id,
            local,
            remote_dir: remote_dir.into(),
        });
        id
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

async fn worker(
    remote: Remote,
    mut rx: mpsc::UnboundedReceiver<Request>,
    notify: &(dyn Fn(Event) + Send + Sync),
) {
    // 1. Wait for the terminal's connection to be signed in (the user may be typing a password or OTP right now).
    let started = std::time::Instant::now();
    let mut announced = false;
    while !master_ready(&remote).await {
        if !announced {
            notify(Event::Waiting);
            announced = true;
        }
        if started.elapsed() > MASTER_WAIT {
            notify(Event::Unavailable {
                reason: "the terminal's SSH connection isn't signed in (or has ended)".into(),
            });
            return;
        }
        if rx.is_closed() {
            return;
        }
        tokio::time::sleep(Duration::from_millis(500)).await;
    }

    // 2. Open the SFTP subsystem through the master connection.
    let mut child = match ssh(&remote, &["-T", "-s"])
        .arg("sftp")
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .spawn()
    {
        Ok(c) => c,
        Err(e) => {
            notify(Event::Unavailable {
                reason: format!("couldn't start ssh: {e}"),
            });
            return;
        }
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

    // 3. Serve requests until the UI drops the handle.
    while let Some(req) = rx.recv().await {
        match req {
            Request::List { path, generation } => match list(&sftp, &path).await {
                Ok((path, entries)) => notify(Event::Listing {
                    generation,
                    path,
                    entries,
                }),
                Err(message) => notify(Event::Error {
                    generation,
                    message,
                }),
            },
            Request::Download {
                id,
                remote,
                local_dir,
            } => {
                let name = basename(&remote);
                match download(&sftp, &remote, &local_dir, id, notify).await {
                    Ok((path, bytes)) => notify(Event::TransferDone {
                        id,
                        name,
                        local_or_remote: path.display().to_string(),
                        bytes,
                    }),
                    Err(message) => notify(Event::TransferFailed { id, name, message }),
                }
            }
            Request::Upload {
                id,
                local,
                remote_dir,
            } => {
                let name = local
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default();
                match upload(&sftp, &local, &remote_dir, id, notify).await {
                    Ok((path, bytes)) => notify(Event::TransferDone {
                        id,
                        name,
                        local_or_remote: path,
                        bytes,
                    }),
                    Err(message) => notify(Event::TransferFailed { id, name, message }),
                }
            }
        }
    }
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

async fn list(sftp: &SftpSession, path: &str) -> Result<(String, Vec<FileEntry>), String> {
    let path = sftp
        .canonicalize(path)
        .await
        .map(|s| s.to_string())
        .map_err(|e| format!("{path}: {e}"))?;
    let dir = sftp
        .read_dir(path.clone())
        .await
        .map_err(|e| format!("{path}: {e}"))?;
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
) -> Result<(PathBuf, u64), String> {
    let name = basename(remote);
    if name.is_empty() || name == "." || name == ".." {
        return Err("invalid file name".into());
    }
    let total = sftp
        .metadata(remote)
        .await
        .map_err(|e| e.to_string())?
        .size
        .unwrap_or(0);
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
    let result: Result<(), String> = async {
        loop {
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
            return Err(format!(
                "size mismatch: got {done} bytes, server reports {total}"
            ));
        }
        Ok(())
    }
    .await;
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
) -> Result<(String, u64), String> {
    let name = local
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .ok_or("not a file")?;
    let target = join_remote(remote_dir, &name).ok_or("invalid file name")?;
    if sftp.try_exists(target.clone()).await.unwrap_or(false) {
        return Err(format!(
            "{target} already exists on the server; not overwritten"
        ));
    }
    let part =
        join_remote(remote_dir, &format!(".{name}.myxterm-part")).ok_or("invalid file name")?;
    let total = tokio::fs::metadata(local)
        .await
        .map_err(|e| e.to_string())?
        .len();
    let mut src = tokio::fs::File::open(local)
        .await
        .map_err(|e| e.to_string())?;
    let mut dst = sftp.create(part.clone()).await.map_err(|e| e.to_string())?;
    let mut buf = vec![0u8; CHUNK];
    let mut done = 0u64;
    let mut last = std::time::Instant::now();
    let result: Result<(), String> = async {
        loop {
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
            return Err(format!(
                "size mismatch on the server: {size} of {total} bytes"
            ));
        }
        Ok(())
    }
    .await;
    if let Err(e) = result {
        let _ = sftp.remove_file(part).await;
        return Err(e);
    }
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
}
