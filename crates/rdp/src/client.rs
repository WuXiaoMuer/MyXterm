//! One RDP session = one `myxterm-rdp-engine` child process (RDP_EMBED_R1 B1, Q2).
//!
//! - The helper gets no arguments but `--engine` and no environment secrets; the request (password included)
//!   goes over its stdin after start, then our copy is zeroized.
//! - Two threads per session: a writer that drains a bounded input queue into the helper's stdin (so a stalled
//!   helper never blocks the UI thread; input beyond the bound is dropped), and a reader that decodes the helper's
//!   stdout straight into the shared [`Framebuffer`] (one reused scratch buffer, no allocation per rect).
//! - The helper exits when its stdin closes, so it can't outlive this app. Dropping the [`Client`] asks it to
//!   disconnect, closes stdin and kills it if it hasn't exited after a grace period. A crash of the helper
//!   (any cause: panic, abort, stack overflow, kill -9) ends only this session: the reader sees EOF and reports
//!   [`Update::Exited`].
//! - The UI is woken through `notify`, at most once until it calls [`Client::poll`] (coalesced).

use crate::framebuffer::{Framebuffer, Rect};
use crate::proto::{self, Command, ConnectRequest, Event, VERSION};
use std::collections::VecDeque;
use std::io::{BufReader, BufWriter, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command as Process, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, SyncSender, TrySendError, sync_channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use zeroize::Zeroizing;

/// The helper's file name next to the app's executable.
pub const ENGINE_NAME: &str = if cfg!(windows) {
    "myxterm-rdp-engine.exe"
} else {
    "myxterm-rdp-engine"
};

/// Where the helper is: `MYXTERM_RDP_ENGINE` (development and tests), else next to the running executable.
pub fn engine_path() -> Option<PathBuf> {
    if let Some(p) = std::env::var_os("MYXTERM_RDP_ENGINE") {
        let p = PathBuf::from(p);
        return p.is_file().then_some(p);
    }
    let exe = std::env::current_exe().ok()?;
    let p = exe.parent()?.join(ENGINE_NAME);
    p.is_file().then_some(p)
}

/// Bound of the input queue (keys, mouse moves). Mouse moves beyond it are dropped, never queued without limit.
const INPUT_QUEUE: usize = 512;
/// Bound of the event queue for the UI (rect data never goes here: it is in the framebuffer).
const EVENT_QUEUE: usize = 256;
/// How long a dropped client waits for the helper to exit before killing it.
const EXIT_GRACE: Duration = Duration::from_secs(2);

/// What the UI gets from [`Client::poll`].
#[derive(Debug, PartialEq, Eq)]
pub enum Update {
    Event(Event),
    /// The helper exited. `None` = clean exit after a close; `Some` = why it went away unexpectedly.
    Exited(Option<String>),
}

struct Shared {
    fb: Framebuffer,
    events: VecDeque<Update>,
    /// Events dropped because the UI did not keep up (bounded queue).
    dropped: u64,
}

pub struct Client {
    input: SyncSender<Zeroizing<Vec<u8>>>,
    shared: Arc<Mutex<Shared>>,
    pending: Arc<AtomicBool>,
    child: Arc<Mutex<Option<Child>>>,
    closing: Arc<AtomicBool>,
}

impl std::fmt::Debug for Client {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("rdp::Client")
    }
}

fn push(shared: &Mutex<Shared>, u: Update) {
    let mut s = shared.lock().unwrap_or_else(|p| p.into_inner());
    if s.events.len() >= EVENT_QUEUE {
        s.events.pop_front();
        s.dropped += 1;
    }
    s.events.push_back(u);
}

impl Client {
    /// Starts the helper at `engine` and asks it to connect. `notify` is called (from the reader thread) when there
    /// is something new to [`Client::poll`]; it is not called again until the UI has polled.
    pub fn spawn(
        engine: &Path,
        request: ConnectRequest,
        notify: Box<dyn Fn() + Send + Sync>,
    ) -> std::io::Result<Client> {
        let mut child = Process::new(engine)
            .arg("--engine")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            // The helper logs nothing with remote content or secrets; its stderr is the app's.
            .stderr(Stdio::inherit())
            .env_remove("MYXTERM_RDP_TEST_PASSWORD")
            .spawn()?;
        let stdin = child
            .stdin
            .take()
            .ok_or_else(|| std::io::Error::other("no helper stdin"))?;
        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| std::io::Error::other("no helper stdout"))?;
        let (tx, rx) = sync_channel::<Zeroizing<Vec<u8>>>(INPUT_QUEUE);
        // Hello and Connect go first, through the same queue (ordering), before any input.
        tx.send(Command::Hello { version: VERSION }.encode())
            .map_err(|_| std::io::Error::other("input queue closed"))?;
        tx.send(Command::Connect(Box::new(request)).encode())
            .map_err(|_| std::io::Error::other("input queue closed"))?;
        std::thread::Builder::new()
            .name("rdp-input".into())
            .spawn(move || writer(stdin, rx))?;

        let shared = Arc::new(Mutex::new(Shared {
            fb: Framebuffer::default(),
            events: VecDeque::new(),
            dropped: 0,
        }));
        let pending = Arc::new(AtomicBool::new(false));
        let closing = Arc::new(AtomicBool::new(false));
        let child = Arc::new(Mutex::new(Some(child)));
        {
            let shared = shared.clone();
            let pending = pending.clone();
            let closing = closing.clone();
            let child = child.clone();
            std::thread::Builder::new()
                .name("rdp-frames".into())
                .spawn(move || {
                    let wake = || {
                        if !pending.swap(true, Ordering::AcqRel) {
                            notify();
                        }
                    };
                    let result =
                        reader(BufReader::with_capacity(256 << 10, stdout), &shared, &wake);
                    // Reap the process so it is not left a zombie; report how it ended. A helper that closed its
                    // output but keeps running is killed after the grace period.
                    let status = reap(&child, EXIT_GRACE);
                    let why = match (result, closing.load(Ordering::Acquire)) {
                        (_, true) => None,
                        (Err(e), false) => Some(format!("the RDP engine stopped: {e}")),
                        (Ok(()), false) => match status {
                            Some(s) if s.success() => None,
                            Some(s) => Some(format!("the RDP engine exited unexpectedly ({s})")),
                            None => Some("the RDP engine exited unexpectedly".into()),
                        },
                    };
                    push(&shared, Update::Exited(why));
                    wake();
                })?;
        }
        Ok(Client {
            input: tx,
            shared,
            pending,
            child,
            closing,
        })
    }

    /// Queues input for the helper. Never blocks: when the queue is full the event is dropped.
    pub fn send(&self, c: &Command) -> bool {
        match self.input.try_send(c.encode()) {
            Ok(()) => true,
            Err(TrySendError::Full(_)) | Err(TrySendError::Disconnected(_)) => false,
        }
    }

    pub fn send_all(&self, cmds: &[Command]) {
        for c in cmds {
            self.send(c);
        }
    }

    /// Takes everything that arrived since the last poll and re-arms the wake-up.
    pub fn poll(&self, out: &mut Vec<Update>) {
        self.pending.store(false, Ordering::Release);
        let mut s = self.shared.lock().unwrap_or_else(|p| p.into_inner());
        out.extend(s.events.drain(..));
    }

    /// Runs `f` with the framebuffer locked (the UI copies damaged tiles out of it).
    pub fn with_framebuffer<R>(&self, f: impl FnOnce(&mut Framebuffer) -> R) -> R {
        let mut s = self.shared.lock().unwrap_or_else(|p| p.into_inner());
        f(&mut s.fb)
    }

    /// Asks the helper to disconnect cleanly; it exits afterwards.
    pub fn disconnect(&self) {
        self.closing.store(true, Ordering::Release);
        let _ = self.input.try_send(Command::Disconnect.encode());
    }

    /// Kills the helper at once (it is untrusted and may be stuck).
    pub fn kill(&self) {
        self.closing.store(true, Ordering::Release);
        if let Some(c) = self
            .child
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .as_mut()
        {
            let _ = c.kill();
        }
    }
}

impl Drop for Client {
    fn drop(&mut self) {
        self.disconnect();
        // Closing the queue ends the writer, which closes stdin: the helper exits on EOF. Kill after the grace
        // period in case it doesn't (a deadlocked decoder must not outlive its tab).
        let child = self.child.clone();
        let _ = std::thread::Builder::new()
            .name("rdp-reap".into())
            .spawn(move || {
                let _ = reap(&child, EXIT_GRACE);
            });
    }
}

/// Waits up to `grace` for the helper to exit (the lock is held only for each check), then kills it.
fn reap(child: &Mutex<Option<Child>>, grace: Duration) -> Option<std::process::ExitStatus> {
    let deadline = Instant::now() + grace;
    loop {
        {
            let mut g = child.lock().unwrap_or_else(|p| p.into_inner());
            let c = g.as_mut()?;
            match c.try_wait() {
                Ok(Some(s)) => return Some(s),
                Ok(None) if Instant::now() < deadline => {}
                _ => {
                    let _ = c.kill();
                    return c.wait().ok();
                }
            }
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn writer(stdin: ChildStdin, rx: Receiver<Zeroizing<Vec<u8>>>) {
    let mut out = BufWriter::new(stdin);
    while let Ok(first) = rx.recv() {
        if out.write_all(&first).is_err() {
            return;
        }
        // Batch whatever else is already queued into one flush.
        while let Ok(more) = rx.try_recv() {
            if out.write_all(&more).is_err() {
                return;
            }
        }
        if out.flush().is_err() {
            return;
        }
    }
    // Queue closed (client dropped): stdin closes here and the helper exits.
}

/// Decodes the helper's output until EOF. Rects go straight into the framebuffer after validation.
fn reader(mut r: impl Read, shared: &Mutex<Shared>, wake: &dyn Fn()) -> std::io::Result<()> {
    let mut scratch: Vec<u8> = Vec::new();
    let mut hello = false;
    while let Some((tag, len)) = proto::read_header(&mut r)? {
        if tag == proto::tag::RECT {
            if len < 8 {
                return Err(proto::DecodeError("short rect").into());
            }
            let mut head = [0u8; 8];
            r.read_exact(&mut head)?;
            let rect = Rect {
                x: u16::from_le_bytes([head[0], head[1]]),
                y: u16::from_le_bytes([head[2], head[3]]),
                w: u16::from_le_bytes([head[4], head[5]]),
                h: u16::from_le_bytes([head[6], head[7]]),
            };
            let n = len - 8;
            if n != usize::from(rect.w) * usize::from(rect.h) * 4 {
                return Err(proto::DecodeError("rect length").into());
            }
            // Grows to the largest strip once, then reused (no allocation per rect).
            if scratch.len() < n {
                scratch.resize(n, 0);
            }
            r.read_exact(&mut scratch[..n])?;
            let mut s = shared.lock().unwrap_or_else(|p| p.into_inner());
            // An out-of-bounds rect from the (untrusted) helper is dropped, not trusted.
            let _ = s.fb.write_rect(rect, &scratch[..n]);
            continue;
        }
        if scratch.len() < len {
            scratch.resize(len, 0);
        }
        r.read_exact(&mut scratch[..len])?;
        let ev = Event::decode(tag, &scratch[..len])?;
        match &ev {
            Event::HelloAck { version } => {
                if *version != VERSION {
                    return Err(std::io::Error::other(format!(
                        "RDP engine protocol {version}, app expects {VERSION}: reinstall MyXterm"
                    )));
                }
                hello = true;
                continue;
            }
            _ if !hello => return Err(proto::DecodeError("no hello").into()),
            Event::Connected { width, height, .. } | Event::DesktopSize { width, height } => {
                let mut s = shared.lock().unwrap_or_else(|p| p.into_inner());
                if let Err(e) = s.fb.resize(*width, *height) {
                    return Err(std::io::Error::other(e.to_string()));
                }
            }
            Event::FrameEnd => {
                wake();
                continue;
            }
            _ => {}
        }
        push(shared, Update::Event(ev));
        wake();
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stream(events: &[Event], rects: &[(Rect, Vec<u8>)]) -> Vec<u8> {
        let mut out = Vec::new();
        out.extend_from_slice(&Event::HelloAck { version: VERSION }.encode());
        for e in events {
            out.extend_from_slice(&e.encode());
        }
        for (r, px) in rects {
            proto::write_rect(&mut out, r.x, r.y, r.w, r.h, px, usize::from(r.w) * 4).unwrap();
        }
        out.extend_from_slice(&Event::FrameEnd.encode());
        out
    }

    fn shared() -> Mutex<Shared> {
        Mutex::new(Shared {
            fb: Framebuffer::default(),
            events: VecDeque::new(),
            dropped: 0,
        })
    }

    #[test]
    fn reader_puts_rects_into_the_framebuffer() {
        let s = shared();
        let bytes = stream(
            &[Event::Connected {
                width: 8,
                height: 4,
                nla: true,
            }],
            &[(
                Rect {
                    x: 2,
                    y: 1,
                    w: 2,
                    h: 2,
                },
                vec![7u8; 16],
            )],
        );
        let wakes = std::sync::atomic::AtomicUsize::new(0);
        reader(&bytes[..], &s, &|| {
            wakes.fetch_add(1, Ordering::Relaxed);
        })
        .unwrap();
        let mut g = s.lock().unwrap();
        assert_eq!((g.fb.width(), g.fb.height()), (8, 4));
        let stride = g.fb.stride();
        assert_eq!(&g.fb.data()[stride + 8..stride + 16], &[7; 8]);
        assert_eq!(g.fb.data()[0], 0);
        assert!(!g.fb.take_damage().is_empty());
        assert!(matches!(
            g.events.front(),
            Some(Update::Event(Event::Connected { .. }))
        ));
        assert!(wakes.load(Ordering::Relaxed) >= 2);
    }

    #[test]
    fn hostile_helper_output_is_contained() {
        // Rect outside the desktop: dropped, the framebuffer untouched.
        let s = shared();
        let bytes = stream(
            &[Event::Connected {
                width: 4,
                height: 4,
                nla: true,
            }],
            &[(
                Rect {
                    x: 3,
                    y: 3,
                    w: 2,
                    h: 2,
                },
                vec![9u8; 16],
            )],
        );
        reader(&bytes[..], &s, &|| {}).unwrap();
        assert!(s.lock().unwrap().fb.data().iter().all(|b| *b == 0));

        // Oversized desktop: the session ends with an error instead of allocating.
        let s = shared();
        let bytes = stream(
            &[Event::Connected {
                width: 8192,
                height: 8192,
                nla: true,
            }],
            &[],
        );
        assert!(reader(&bytes[..], &s, &|| {}).is_err());

        // Rect whose declared size doesn't match its payload.
        let s = shared();
        let mut bytes = Event::HelloAck { version: VERSION }.encode().to_vec();
        bytes.extend_from_slice(&13u32.to_le_bytes());
        bytes.push(proto::tag::RECT);
        bytes.extend_from_slice(&[0, 0, 0, 0, 100, 0, 100, 0, 1, 2, 3, 4]);
        assert!(reader(&bytes[..], &s, &|| {}).is_err());

        // Anything before the hello, or a different protocol version.
        let s = shared();
        let bytes = Event::FrameEnd.encode();
        assert!(reader(&bytes[..], &s, &|| {}).is_err());
        let bytes = Event::HelloAck { version: 99 }.encode();
        assert!(reader(&bytes[..], &s, &|| {}).is_err());
    }

    #[test]
    fn event_queue_is_bounded() {
        let s = shared();
        for i in 0..(EVENT_QUEUE + 10) {
            push(
                &s,
                Update::Event(Event::Closed {
                    reason: i.to_string(),
                }),
            );
        }
        let g = s.lock().unwrap();
        assert_eq!(g.events.len(), EVENT_QUEUE);
        assert_eq!(g.dropped, 10);
    }

    #[test]
    fn engine_path_override_must_exist() {
        // Only the negative case: setting the variable to a real file would race other tests in this process.
        if std::env::var_os("MYXTERM_RDP_ENGINE").is_none() {
            let p = engine_path();
            assert!(p.is_none_or(|p| p.ends_with(ENGINE_NAME)));
        }
    }
}
