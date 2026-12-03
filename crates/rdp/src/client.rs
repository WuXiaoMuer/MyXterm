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
use std::io::{BufReader, Read, Write};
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

/// Where the helper is: next to the running executable. Debug builds also honour `MYXTERM_RDP_ENGINE` (development);
/// release builds never do, so no environment variable can choose the program that receives a password.
pub fn engine_path() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    resolve_engine(
        std::env::var_os("MYXTERM_RDP_ENGINE"),
        &exe,
        cfg!(debug_assertions),
    )
}

fn resolve_engine(
    over: Option<std::ffi::OsString>,
    exe: &Path,
    allow_override: bool,
) -> Option<PathBuf> {
    if allow_override && let Some(p) = over {
        let p = PathBuf::from(p);
        return p.is_file().then_some(p);
    }
    let p = exe.parent()?.join(ENGINE_NAME);
    p.is_file().then_some(p)
}

/// The only environment variables the helper inherits (it gets nothing else from the app's environment). Windows
/// sockets need the system root; the rest is locale/time zone for messages and certificate validity. Names compare
/// case-insensitively on Windows (`windir` and `WINDIR` are the same variable there).
///
/// Deliberately **not** passed: `SSL_CERT_FILE` / `SSL_CERT_DIR` (and anything else a TLS stack reads). On Linux the
/// platform verifier would otherwise trust whatever CA file the app's environment names; the helper uses the system
/// trust store and MyXterm's pins only, so no environment variable can widen what a certificate is trusted for.
const ENV_ALLOW: &[&str] = &["SYSTEMROOT", "WINDIR", "TZ", "LANG", "LC_ALL"];

fn child_env(
    vars: impl Iterator<Item = (std::ffi::OsString, std::ffi::OsString)>,
    case_insensitive: bool,
) -> Vec<(std::ffi::OsString, std::ffi::OsString)> {
    vars.filter(|(k, _)| {
        let Some(k) = k.to_str() else {
            return false;
        };
        ENV_ALLOW.iter().any(|a| {
            if case_insensitive {
                k.eq_ignore_ascii_case(a)
            } else {
                k == *a
            }
        })
    })
    .collect()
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
}

pub struct Client {
    input: SyncSender<Zeroizing<Vec<u8>>>,
    shared: Arc<Mutex<Shared>>,
    pending: Arc<AtomicBool>,
    child: Arc<Mutex<Option<Child>>>,
    closing: Arc<AtomicBool>,
    pid: u32,
}

impl std::fmt::Debug for Client {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("rdp::Client")
    }
}

/// Queues an update for the UI. A full queue is not a reason to lose state (a dropped `Connected` or `Failed`
/// would leave the card wrong): it ends the session instead (`false`).
fn push(shared: &Mutex<Shared>, u: Update) -> bool {
    let mut s = shared.lock().unwrap_or_else(|p| p.into_inner());
    if s.events.len() >= EVENT_QUEUE {
        return false;
    }
    s.events.push_back(u);
    true
}

/// The final update always fits: it replaces whatever is left if the queue is full.
fn push_final(shared: &Mutex<Shared>, u: Update) {
    let mut s = shared.lock().unwrap_or_else(|p| p.into_inner());
    if s.events.len() >= EVENT_QUEUE {
        s.events.pop_back();
    }
    s.events.push_back(u);
}

/// Helper text shown in MyXterm's own cards: control and bidi characters escaped, length capped.
fn clean(s: &str) -> String {
    const CAP: usize = 300;
    let mut out = myxterm_tlstrust::escape(s.as_bytes());
    if out.chars().count() > CAP {
        out = out.chars().take(CAP).collect::<String>() + "…";
    }
    out
}

fn clean_cert(c: &mut myxterm_tlstrust::CertInfo) {
    c.subject = clean(&c.subject);
    c.issuer = clean(&c.issuer);
    c.error = clean(&c.error);
    for n in &mut c.sans {
        *n = clean(n);
    }
}

/// Escapes and caps every string the helper sends before the UI sees it (the helper relays server text).
fn sanitize(ev: Event) -> Event {
    match ev {
        Event::Failed {
            kind,
            phase,
            message,
        } => Event::Failed {
            kind,
            phase,
            message: clean(&message),
        },
        Event::Closed { reason } => Event::Closed {
            reason: clean(&reason),
        },
        Event::CertUntrusted(mut c) => {
            clean_cert(&mut c);
            Event::CertUntrusted(c)
        }
        Event::CertChanged {
            pinned,
            mut presented,
        } => {
            clean_cert(&mut presented);
            Event::CertChanged { pinned, presented }
        }
        other => other,
    }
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
            // A panic message from the protocol code can carry server bytes or the user name: not into the app's log.
            .stderr(Stdio::null())
            .env_clear()
            .envs(child_env(std::env::vars_os(), cfg!(windows)))
            .spawn()?;
        // Windows: the helper dies with the job when the app's handle closes, also if the app is killed.
        #[cfg(windows)]
        let job = {
            use std::os::windows::io::AsRawHandle;
            let mut info = win32job::ExtendedLimitInfo::new();
            info.limit_kill_on_job_close();
            match win32job::Job::create_with_limit_info(&info)
                .and_then(|j| j.assign_process(child.as_raw_handle() as isize).map(|()| j))
            {
                Ok(j) => Some(j),
                Err(e) => {
                    let _ = child.kill();
                    return Err(std::io::Error::other(format!(
                        "couldn't contain the RDP engine in a job object: {e}"
                    )));
                }
            }
        };
        // Elsewhere the helper exits on stdin EOF (and, on Linux, with PR_SET_PDEATHSIG set by itself).
        let pid = child.id();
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
                    // output but keeps running is killed after the grace period; one that broke the protocol is
                    // killed at once.
                    let grace = if result.is_err() {
                        Duration::ZERO
                    } else {
                        EXIT_GRACE
                    };
                    let status = reap(&child, grace);
                    // The job (Windows) closes only now, after the helper is gone.
                    #[cfg(windows)]
                    drop(job);
                    let why = match (result, closing.load(Ordering::Acquire)) {
                        (_, true) => None,
                        (Err(e), false) => Some(format!("the RDP engine stopped: {e}")),
                        (Ok(()), false) => match status {
                            Some(s) if s.success() => None,
                            Some(s) => Some(format!("the RDP engine exited unexpectedly ({s})")),
                            None => Some("the RDP engine exited unexpectedly".into()),
                        },
                    };
                    push_final(&shared, Update::Exited(why));
                    wake();
                })?;
        }
        Ok(Client {
            input: tx,
            shared,
            pending,
            child,
            closing,
            pid,
        })
    }

    /// The helper's process id (tests: checking it exits).
    pub fn pid(&self) -> u32 {
        self.pid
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

    /// Queues one encoded command if there is room (see [`Outbox`]): never blocks, never drops.
    pub fn try_send_frame(&self, frame: Frame) -> TrySend {
        match self.input.try_send(frame) {
            Ok(()) => TrySend::Sent,
            Err(TrySendError::Full(back)) => TrySend::Full(back),
            Err(TrySendError::Disconnected(_)) => TrySend::Gone,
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

/// Writes each frame straight to the pipe, unbuffered: a `Password` frame is never copied into a buffer that isn't
/// wiped (each frame is a zeroizing `Vec`, dropped right after the write).
fn writer(mut stdin: ChildStdin, rx: Receiver<Zeroizing<Vec<u8>>>) {
    while let Ok(frame) = rx.recv() {
        if stdin.write_all(&frame).is_err() {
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
        let ev = sanitize(Event::decode(tag, &scratch[..len])?);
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
            // A new desktop starts black: nothing of another session's picture is ever shown under it.
            Event::Connected { width, height, .. } | Event::Redirected { width, height } => {
                let mut s = shared.lock().unwrap_or_else(|p| p.into_inner());
                if let Err(e) = s.fb.resize(*width, *height) {
                    return Err(std::io::Error::other(e.to_string()));
                }
            }
            // The same desktop at a new size keeps its picture until the server repaints (RC1 S11.04).
            Event::DesktopSize { width, height } => {
                let mut s = shared.lock().unwrap_or_else(|p| p.into_inner());
                if let Err(e) = s.fb.resize_keeping(*width, *height) {
                    return Err(std::io::Error::other(e.to_string()));
                }
            }
            Event::FrameEnd => {
                wake();
                continue;
            }
            _ => {}
        }
        if !push(shared, Update::Event(ev)) {
            return Err(std::io::Error::other(
                "the RDP engine sent more messages than the app can take",
            ));
        }
        wake();
    }
    Ok(())
}

/// One encoded command on its way to the helper (wiped when dropped: it may be text the user typed).
pub type Frame = Zeroizing<Vec<u8>>;

/// The result of offering one frame to the helper's input queue.
pub enum TrySend {
    Sent,
    /// The queue is full: the frame comes back.
    Full(Frame),
    /// The helper is gone.
    Gone,
}

/// What [`Outbox::flush`] left.
#[derive(Debug, PartialEq, Eq)]
pub enum Flush {
    /// Everything went out.
    Empty,
    /// The queue filled up: the rest waits (try again shortly).
    Blocked,
    /// The helper is gone: the backlog was discarded.
    Gone,
}

/// The pane's input backlog in front of the helper's bounded queue: when the queue is full, input waits here in
/// order instead of being dropped (a long text commit, a burst of keys on a slow link). Bounded too: past
/// [`Outbox::MAX`] frames a whole new batch is refused (never part of one, so no key is left pressed) and counted.
#[derive(Default)]
pub struct Outbox {
    queue: VecDeque<Frame>,
    refused: usize,
}

impl Outbox {
    /// About 32,000 typed characters (two frames each).
    pub const MAX: usize = 65_536;

    /// Appends one batch (the commands of one input event). False when it was refused (backlog full).
    pub fn push_batch(&mut self, frames: Vec<Frame>) -> bool {
        if self.queue.len() + frames.len() > Self::MAX {
            self.refused += frames.len();
            return false;
        }
        self.queue.extend(frames);
        true
    }

    /// Hands frames to `send` in order until it is full or the backlog is empty.
    pub fn flush(&mut self, mut send: impl FnMut(Frame) -> TrySend) -> Flush {
        while let Some(f) = self.queue.pop_front() {
            match send(f) {
                TrySend::Sent => {}
                TrySend::Full(back) => {
                    self.queue.push_front(back);
                    return Flush::Blocked;
                }
                TrySend::Gone => {
                    self.queue.clear();
                    return Flush::Gone;
                }
            }
        }
        Flush::Empty
    }

    pub fn len(&self) -> usize {
        self.queue.len()
    }

    pub fn is_empty(&self) -> bool {
        self.queue.is_empty()
    }

    pub fn clear(&mut self) {
        self.queue.clear();
    }

    /// Frames refused since the last call (for a notice).
    pub fn take_refused(&mut self) -> usize {
        std::mem::take(&mut self.refused)
    }
}

#[cfg(test)]
mod tests {
    use super::{Flush, Frame, Outbox, TrySend};

    fn frame(n: u8) -> Frame {
        zeroize::Zeroizing::new(vec![n])
    }

    #[test]
    fn a_full_queue_keeps_input_in_order_and_drops_nothing() {
        let mut out = Outbox::default();
        // 1,500 typed characters = 3,000 frames; the helper queue takes 512 at a time.
        let batch: Vec<Frame> = (0..3000u32).map(|i| frame((i % 251) as u8)).collect();
        assert!(out.push_batch(batch));
        let mut delivered: Vec<u8> = Vec::new();
        let mut room = 512;
        let mut rounds = 0;
        loop {
            let r = out.flush(|f| {
                if room == 0 {
                    return TrySend::Full(f);
                }
                room -= 1;
                delivered.push(f[0]);
                TrySend::Sent
            });
            rounds += 1;
            if r == Flush::Empty {
                break;
            }
            assert_eq!(r, Flush::Blocked);
            room = 512; // the writer drained the queue
        }
        assert_eq!(delivered.len(), 3000);
        assert!(
            delivered
                .iter()
                .enumerate()
                .all(|(i, b)| *b == (i % 251) as u8),
            "in order"
        );
        assert_eq!(rounds, 6);
        assert_eq!(out.take_refused(), 0);
    }

    #[test]
    fn the_backlog_is_bounded_by_whole_batches_and_cleared_when_the_helper_is_gone() {
        let mut out = Outbox::default();
        assert!(out.push_batch((0..Outbox::MAX - 1).map(|_| frame(1)).collect()));
        // A key press + release never splits: the whole batch is refused and counted.
        assert!(!out.push_batch(vec![frame(2), frame(3)]));
        assert_eq!(out.len(), Outbox::MAX - 1);
        assert_eq!(out.take_refused(), 2);
        assert_eq!(out.flush(|_| TrySend::Gone), Flush::Gone);
        assert!(out.is_empty());
    }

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

    /// RC1 S11.04: a server resize (`DesktopSize`) keeps the last picture until the repaint; a handover to another
    /// server (`Redirected`) starts black.
    #[test]
    fn a_desktop_resize_keeps_the_picture_and_a_handover_clears_it() {
        let s = shared();
        let lit = |r: Rect| (r, vec![9u8; usize::from(r.w) * usize::from(r.h) * 4]);
        let mut bytes = stream(
            &[Event::Connected {
                width: 8,
                height: 4,
                nla: true,
            }],
            &[lit(Rect {
                x: 0,
                y: 0,
                w: 8,
                h: 4,
            })],
        );
        // Several resizes in a row, smaller then larger, with no repaint in between.
        for (w, h) in [(6u16, 2u16), (10, 6), (8, 4)] {
            bytes.extend_from_slice(
                &Event::DesktopSize {
                    width: w,
                    height: h,
                }
                .encode(),
            );
        }
        bytes.extend_from_slice(&Event::FrameEnd.encode());
        reader(&bytes[..], &s, &|| {}).unwrap();
        {
            let g = s.lock().unwrap();
            assert_eq!((g.fb.width(), g.fb.height()), (8, 4));
            let stride = g.fb.stride();
            // Rows 0-1, columns 0-5 survived every step; what was black at some step stays black.
            for y in 0..2 {
                assert!(
                    g.fb.data()[y * stride..y * stride + 24]
                        .iter()
                        .all(|b| *b == 9)
                );
                assert!(
                    g.fb.data()[y * stride + 24..(y + 1) * stride]
                        .iter()
                        .all(|b| *b == 0)
                );
            }
            assert!(g.fb.data()[2 * stride..].iter().all(|b| *b == 0));
        }
        let mut more = Event::HelloAck { version: VERSION }.encode().to_vec();
        more.extend_from_slice(
            &Event::Redirected {
                width: 8,
                height: 4,
            }
            .encode(),
        );
        more.extend_from_slice(&Event::FrameEnd.encode());
        reader(&more[..], &s, &|| {}).unwrap();
        assert!(s.lock().unwrap().fb.data().iter().all(|b| *b == 0));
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
    fn a_full_event_queue_ends_the_session_instead_of_losing_state() {
        let s = shared();
        for i in 0..EVENT_QUEUE {
            assert!(push(
                &s,
                Update::Event(Event::Closed {
                    reason: i.to_string(),
                }),
            ));
        }
        assert!(
            !push(&s, Update::Event(Event::FrameEnd)),
            "refused, not dropped"
        );
        assert_eq!(s.lock().unwrap().events.len(), EVENT_QUEUE);
        // The reader turns a flood into an error (the session ends).
        let s = shared();
        let mut bytes = Event::HelloAck { version: VERSION }.encode().to_vec();
        for _ in 0..(EVENT_QUEUE + 1) {
            bytes.extend_from_slice(&Event::Stage(crate::Stage::Tls).encode());
        }
        assert!(reader(&bytes[..], &s, &|| {}).is_err());
        // The final "exited" update still fits.
        push_final(&s, Update::Exited(None));
        assert_eq!(s.lock().unwrap().events.back(), Some(&Update::Exited(None)));
    }

    #[test]
    fn release_builds_ignore_the_engine_override() {
        let dir = std::env::temp_dir().join(format!("myxterm-engine-path-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let exe = dir.join("myxterm");
        let rogue = dir.join("rogue");
        std::fs::write(&rogue, b"x").unwrap();
        // Override not allowed (release): only the sibling counts, and there is none.
        assert_eq!(
            resolve_engine(Some(rogue.clone().into_os_string()), &exe, false),
            None
        );
        std::fs::write(dir.join(ENGINE_NAME), b"x").unwrap();
        assert_eq!(
            resolve_engine(Some(rogue.clone().into_os_string()), &exe, false),
            Some(dir.join(ENGINE_NAME))
        );
        // Debug builds may point elsewhere (development).
        assert_eq!(
            resolve_engine(Some(rogue.clone().into_os_string()), &exe, true),
            Some(rogue)
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_helper_gets_only_allow_listed_environment() {
        let vars = [
            ("HOME", "/home/u"),
            ("SSH_AUTH_SOCK", "/tmp/agent"),
            ("MYXTERM_RDP_TEST_PASSWORD", "x"),
            ("AWS_SECRET_ACCESS_KEY", "y"),
            ("SYSTEMROOT", "C:\\Windows"),
            ("TZ", "UTC"),
        ]
        .map(|(k, v)| (k.into(), v.into()));
        let kept: Vec<String> = child_env(vars.clone().into_iter(), false)
            .into_iter()
            .map(|(k, _)| k.to_string_lossy().into_owned())
            .collect();
        assert_eq!(kept, vec!["SYSTEMROOT", "TZ"]);
        // The TLS stack's trust overrides never reach the helper.
        let tls = [
            ("SSL_CERT_FILE", "/tmp/evil-ca.pem"),
            ("SSL_CERT_DIR", "/tmp/evil"),
        ]
        .map(|(k, v)| (k.into(), v.into()));
        assert!(child_env(tls.into_iter(), false).is_empty());
    }

    #[test]
    fn windows_names_match_whatever_their_case() {
        let vars = [
            ("windir", "C:\\Windows"),
            ("SystemRoot", "C:\\Windows"),
            ("Path", "x"),
        ]
        .map(|(k, v)| (k.into(), v.into()));
        let kept: Vec<String> = child_env(vars.clone().into_iter(), true)
            .into_iter()
            .map(|(k, _)| k.to_string_lossy().into_owned())
            .collect();
        assert_eq!(kept, vec!["windir", "SystemRoot"]);
        // Case-sensitive elsewhere.
        assert!(child_env(vars.into_iter(), false).is_empty());
    }

    #[test]
    fn helper_text_is_escaped_and_capped_before_the_ui() {
        let ev = sanitize(Event::Failed {
            kind: crate::FailKind::Protocol,
            phase: crate::FailPhase::Session,
            message: format!("evil\u{202e}txt\n{}", "a".repeat(5000)),
        });
        match ev {
            Event::Failed { message, .. } => {
                assert!(!message.contains('\u{202e}') && !message.contains('\n'));
                assert!(message.chars().count() <= 301, "{}", message.len());
            }
            other => panic!("{other:?}"),
        }
    }
}
