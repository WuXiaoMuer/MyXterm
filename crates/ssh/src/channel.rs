//! Session channels: interactive shell with a PTY, exec with structured argv, the SFTP subsystem, and the byte stream used
//! by forwards and jump hops.
//!
//! **Flow control (SSH_ENGINE_R1 B1, ADR-0004).** russh re-opens the peer's window as soon as data arrives and then hands
//! it to a bounded per-channel queue; if that queue is full, its session loop waits, and with it every other channel,
//! keepalives and disconnect. So every channel here has a *pump* task that always drains russh's queue into an engine
//! queue capped in **bytes** (`ConnectConfig::channel_byte_cap`). A consumer that falls that far behind gets its channel
//! closed with [`ChannelCloseReason::Overflow`]; the transport and the other channels keep running. Once a channel has
//! overflowed or its reader is gone, the pump discards its data until the channel closes.
//! Consumer-driven window adjustment (the real fix) needs a russh change and is tracked in ADR-0004.

use crate::error::{Error, Result};
use bytes::Bytes;
use russh::client::Msg;
use russh::{Channel, ChannelMsg, ChannelWriteHalf};
use std::collections::VecDeque;
use std::io;
use std::pin::Pin;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll};
use std::time::Duration;
use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};
use tokio::runtime::Handle as Runtime;
use tokio::sync::mpsc;

/// Bytes accounted per queued event on top of its payload, so many tiny events are bounded too.
const EVENT_OVERHEAD: usize = 64;
/// Data accepted before a channel request's reply (F13).
const MAX_PENDING_BYTES: usize = 256 * 1024;
/// A close sent from `Drop` gives up after this long.
const DROP_CLOSE_TIMEOUT: Duration = Duration::from_secs(5);

/// Something that arrived on a channel. `recv` returning `None` means the channel is closed; see
/// [`ChannelReader::close_reason`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ChannelEvent {
    /// Stdout (for a PTY shell: everything the terminal shows).
    Data(Bytes),
    /// Stderr (extended data type 1).
    Stderr(Bytes),
    ExitStatus(u32),
    ExitSignal {
        signal: String,
        core_dumped: bool,
    },
    /// The remote will send no more data.
    Eof,
}

impl ChannelEvent {
    fn cost(&self) -> usize {
        EVENT_OVERHEAD
            + match self {
                ChannelEvent::Data(d) | ChannelEvent::Stderr(d) => d.len(),
                _ => 0,
            }
    }
}

/// Why a channel ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChannelCloseReason {
    /// The server closed it, or the transport ended.
    Closed,
    /// Our consumer fell more than `cap` bytes behind; we closed the channel (only this channel).
    Overflow { cap: usize },
}

/// PTY parameters for [`crate::Connection::open_shell`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pty {
    pub term: String,
    pub cols: u32,
    pub rows: u32,
}

impl Pty {
    pub fn new(term: impl Into<String>, cols: u32, rows: u32) -> Pty {
        Pty {
            term: term.into(),
            cols,
            rows,
        }
    }
}

fn to_event(msg: ChannelMsg) -> Option<ChannelEvent> {
    match msg {
        ChannelMsg::Data { data } => Some(ChannelEvent::Data(data)),
        ChannelMsg::ExtendedData { data, ext: 1 } => Some(ChannelEvent::Stderr(data)),
        ChannelMsg::Eof => Some(ChannelEvent::Eof),
        ChannelMsg::ExitStatus { exit_status } => Some(ChannelEvent::ExitStatus(exit_status)),
        ChannelMsg::ExitSignal {
            signal_name,
            core_dumped,
            ..
        } => Some(ChannelEvent::ExitSignal {
            signal: format!("{signal_name:?}"),
            core_dumped,
        }),
        _ => None,
    }
}

// ---------------------------------------------------------------------------------------------------------------------
// The pump.

struct Inbox {
    rx: mpsc::UnboundedReceiver<ChannelEvent>,
    bytes: Arc<AtomicUsize>,
    reason: Arc<Mutex<Option<ChannelCloseReason>>>,
}

impl Inbox {
    fn took(&self, ev: &ChannelEvent) {
        self.bytes.fetch_sub(ev.cost(), Ordering::AcqRel);
    }
    fn reason(&self) -> Option<ChannelCloseReason> {
        self.reason.lock().ok().and_then(|r| *r)
    }
}

/// Splits a channel into a pumped inbox and a shared write half. The pump task runs on `rt` and ends when the channel
/// (or the transport) closes.
fn pump(
    ch: Channel<Msg>,
    pending: VecDeque<ChannelEvent>,
    cap: usize,
    rt: &Runtime,
) -> (Inbox, Arc<ChannelWriteHalf<Msg>>) {
    pump_with(ch, pending, Arc::new(AtomicUsize::new(cap)), None, rt)
}

/// Runs when a pump ends (the channel or the transport closed).
pub(crate) type OnEnd = Box<dyn FnOnce() + Send>;

/// [`pump`] with a byte cap the owner may change later (X11 channels: small until authenticated) and a hook that runs
/// when the channel ends.
fn pump_with(
    ch: Channel<Msg>,
    pending: VecDeque<ChannelEvent>,
    cap: Arc<AtomicUsize>,
    on_end: Option<OnEnd>,
    rt: &Runtime,
) -> (Inbox, Arc<ChannelWriteHalf<Msg>>) {
    let (mut read, write) = ch.split();
    let write = Arc::new(write);
    let (etx, erx) = mpsc::unbounded_channel();
    let bytes = Arc::new(AtomicUsize::new(0));
    let reason = Arc::new(Mutex::new(None));
    for ev in pending {
        bytes.fetch_add(ev.cost(), Ordering::AcqRel);
        let _ = etx.send(ev);
    }
    let (bytes2, reason2, w2, rt2) = (bytes.clone(), reason.clone(), write.clone(), rt.clone());
    rt.spawn(async move {
        let mut on_end = on_end;
        let mut etx = Some(etx);
        while let Some(msg) = read.wait().await {
            if matches!(msg, ChannelMsg::Close) {
                break;
            }
            let Some(ev) = to_event(msg) else { continue };
            let Some(tx) = etx.as_ref() else {
                continue; // overflowed or reader gone: keep draining so the transport never waits on us
            };
            let n = ev.cost();
            let cap = cap.load(Ordering::Acquire);
            if bytes2.load(Ordering::Acquire) + n > cap {
                if let Ok(mut r) = reason2.lock() {
                    *r = Some(ChannelCloseReason::Overflow { cap });
                }
                etx = None;
                // The channel is finished for its owner now, even if the server never answers our CLOSE (X11_R2 F3).
                if let Some(f) = on_end.take() {
                    f();
                }
                // Close from a separate task: this one must keep draining while the close message is queued.
                let w = w2.clone();
                rt2.spawn(async move {
                    let _ = tokio::time::timeout(DROP_CLOSE_TIMEOUT, w.close()).await;
                });
                continue;
            }
            bytes2.fetch_add(n, Ordering::AcqRel);
            if tx.send(ev).is_err() {
                etx = None;
            }
        }
        if let Ok(mut r) = reason2.lock()
            && r.is_none()
        {
            *r = Some(ChannelCloseReason::Closed);
        }
        if let Some(f) = on_end.take() {
            f();
        }
    });
    (
        Inbox {
            rx: erx,
            bytes,
            reason,
        },
        write,
    )
}

fn spawn_close(rt: &Runtime, tx: Arc<ChannelWriteHalf<Msg>>) {
    rt.spawn(async move {
        let _ = tokio::time::timeout(DROP_CLOSE_TIMEOUT, tx.close()).await;
    });
}

// ---------------------------------------------------------------------------------------------------------------------
// Reader / writer.

/// The receiving side of a channel.
pub struct ChannelReader {
    inbox: Inbox,
    /// Something whose life ends with this reader (the shell's X11 grant, X11_R1 M6).
    _keep: Option<Box<dyn Send + Sync>>,
}

impl ChannelReader {
    /// Next event, or `None` once the channel is closed.
    pub async fn recv(&mut self) -> Option<ChannelEvent> {
        let ev = self.inbox.rx.recv().await?;
        self.inbox.took(&ev);
        Some(ev)
    }

    /// Why the channel ended (set once `recv` has returned `None`).
    pub fn close_reason(&self) -> Option<ChannelCloseReason> {
        self.inbox.reason()
    }
}

/// The sending side of a channel. Dropping it closes the channel (also from a thread without a tokio runtime).
pub struct ChannelWriter {
    tx: Option<Arc<ChannelWriteHalf<Msg>>>,
    rt: Runtime,
}

impl ChannelWriter {
    fn tx(&self) -> Result<&ChannelWriteHalf<Msg>> {
        self.tx.as_deref().ok_or(Error::Closed)
    }

    /// Sends bytes, waiting for the peer's window (backpressure).
    pub async fn write(&self, data: &[u8]) -> Result<()> {
        self.tx()?
            .data(data)
            .await
            .map_err(|e| Error::Channel(e.to_string()))
    }

    /// Tells the server the terminal size changed (meaningful only with a PTY).
    pub async fn resize(&self, cols: u32, rows: u32) -> Result<()> {
        self.tx()?
            .window_change(cols, rows, 0, 0)
            .await
            .map_err(|e| Error::Channel(e.to_string()))
    }

    /// Half-closes: no more input from us.
    pub async fn eof(&self) -> Result<()> {
        self.tx()?
            .eof()
            .await
            .map_err(|e| Error::Channel(e.to_string()))
    }

    pub async fn close(mut self) -> Result<()> {
        if let Some(tx) = self.tx.take() {
            tx.close()
                .await
                .map_err(|e| Error::Channel(e.to_string()))?;
        }
        Ok(())
    }
}

impl Drop for ChannelWriter {
    fn drop(&mut self) {
        if let Some(tx) = self.tx.take() {
            spawn_close(&self.rt, tx);
        }
    }
}

pub(crate) fn open_halves(
    ch: Channel<Msg>,
    pending: VecDeque<ChannelEvent>,
    cap: usize,
    rt: &Runtime,
) -> (ChannelReader, ChannelWriter) {
    open_halves_with(ch, pending, cap, None, rt)
}

/// [`open_halves`] with a hook run when the channel ends and an object kept alive as long as the reader.
pub(crate) fn open_halves_with(
    ch: Channel<Msg>,
    pending: VecDeque<ChannelEvent>,
    cap: usize,
    end: Option<(OnEnd, Box<dyn Send + Sync>)>,
    rt: &Runtime,
) -> (ChannelReader, ChannelWriter) {
    let (on_end, keep) = match end {
        Some((f, k)) => (Some(f), Some(k)),
        None => (None, None),
    };
    let (inbox, tx) = pump_with(ch, pending, Arc::new(AtomicUsize::new(cap)), on_end, rt);
    (
        ChannelReader { inbox, _keep: keep },
        ChannelWriter {
            tx: Some(tx),
            rt: rt.clone(),
        },
    )
}

/// An interactive shell on a PTY.
pub struct Shell {
    pub reader: ChannelReader,
    pub writer: ChannelWriter,
}

impl Shell {
    pub async fn recv(&mut self) -> Option<ChannelEvent> {
        self.reader.recv().await
    }
    pub async fn write(&self, data: &[u8]) -> Result<()> {
        self.writer.write(data).await
    }
    pub async fn resize(&self, cols: u32, rows: u32) -> Result<()> {
        self.writer.resize(cols, rows).await
    }
    /// Separate halves so reading and writing can live in different tasks.
    pub fn split(self) -> (ChannelReader, ChannelWriter) {
        (self.reader, self.writer)
    }
}

/// A running remote command.
pub struct Exec {
    pub reader: ChannelReader,
    pub writer: ChannelWriter,
}

impl Exec {
    pub async fn recv(&mut self) -> Option<ChannelEvent> {
        self.reader.recv().await
    }
}

// ---------------------------------------------------------------------------------------------------------------------
// Byte stream (SFTP, forwards, jump hops).

/// A channel as `AsyncRead + AsyncWrite` over the same pump, so a stalled reader closes only this channel. Stderr is
/// ignored; EOF and close read as end of stream. Dropping it closes the channel.
pub struct ChannelStream {
    inbox: Inbox,
    current: Option<Bytes>,
    eof: bool,
    writer: Pin<Box<dyn AsyncWrite + Send + Sync>>,
    tx: Option<Arc<ChannelWriteHalf<Msg>>>,
    rt: Runtime,
}

impl ChannelStream {
    pub(crate) fn new(ch: Channel<Msg>, cap: usize, rt: &Runtime) -> ChannelStream {
        ChannelStream::with_pending(ch, VecDeque::new(), cap, rt)
    }

    /// A stream whose first events arrived while a request reply was awaited (exec output that came early).
    pub(crate) fn with_pending(
        ch: Channel<Msg>,
        pending: VecDeque<ChannelEvent>,
        cap: usize,
        rt: &Runtime,
    ) -> ChannelStream {
        let (inbox, tx) = pump(ch, pending, cap, rt);
        let writer = Box::pin(tx.make_writer());
        ChannelStream {
            inbox,
            current: None,
            eof: false,
            writer,
            tx: Some(tx),
            rt: rt.clone(),
        }
    }

    /// A stream whose byte cap the caller can change while it runs (X11: small until the cookie is checked).
    pub(crate) fn with_cap(ch: Channel<Msg>, cap: Arc<AtomicUsize>, rt: &Runtime) -> ChannelStream {
        let (inbox, tx) = pump_with(ch, VecDeque::new(), cap, None, rt);
        let writer = Box::pin(tx.make_writer());
        ChannelStream {
            inbox,
            current: None,
            eof: false,
            writer,
            tx: Some(tx),
            rt: rt.clone(),
        }
    }

    /// Why the channel ended, once reads return end of stream.
    pub fn close_reason(&self) -> Option<ChannelCloseReason> {
        self.inbox.reason()
    }
}

impl AsyncRead for ChannelStream {
    fn poll_read(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        let this = &mut *self;
        loop {
            if let Some(cur) = this.current.as_mut() {
                let n = cur.len().min(buf.remaining());
                buf.put_slice(&cur.split_to(n));
                if cur.is_empty() {
                    this.current = None;
                }
                return Poll::Ready(Ok(()));
            }
            if this.eof {
                return Poll::Ready(Ok(()));
            }
            match this.inbox.rx.poll_recv(cx) {
                Poll::Pending => return Poll::Pending,
                Poll::Ready(None) => {
                    this.eof = true;
                    if let Some(ChannelCloseReason::Overflow { cap }) = this.inbox.reason() {
                        return Poll::Ready(Err(io::Error::other(format!(
                            "channel closed: reader fell more than {cap} bytes behind"
                        ))));
                    }
                }
                Poll::Ready(Some(ev)) => {
                    this.inbox.took(&ev);
                    match ev {
                        ChannelEvent::Data(d) if !d.is_empty() => this.current = Some(d),
                        ChannelEvent::Eof => this.eof = true,
                        _ => {}
                    }
                }
            }
        }
    }
}

impl AsyncWrite for ChannelStream {
    fn poll_write(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &[u8],
    ) -> Poll<io::Result<usize>> {
        self.writer.as_mut().poll_write(cx, buf)
    }
    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        self.writer.as_mut().poll_flush(cx)
    }
    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        self.writer.as_mut().poll_shutdown(cx)
    }
}

impl Drop for ChannelStream {
    fn drop(&mut self) {
        if let Some(tx) = self.tx.take() {
            spawn_close(&self.rt, tx);
        }
    }
}

// ---------------------------------------------------------------------------------------------------------------------

/// Collected output of [`crate::Connection::exec_output`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExecOutput {
    pub stdout: Vec<u8>,
    pub stderr: Vec<u8>,
    pub exit_status: Option<u32>,
    /// Output exceeded the limit; the channel was closed early.
    pub truncated: bool,
}

/// Quotes argv for the remote POSIX shell. SSH `exec` carries one command string that the server hands to the user's
/// shell, so structured arguments are turned into a string where every argument is literal: words made only of
/// `[A-Za-z0-9_@%+:,./-]` pass as-is, everything else is single-quoted (`'` becomes `'\''`). `=` is quoted too, so a
/// first word like `A=1` can't become an assignment (F14). NUL is rejected.
/// Non-POSIX remote shells (Windows `cmd.exe`, network-device CLIs) do not follow these rules.
pub fn shell_quote<S: AsRef<str>>(argv: &[S]) -> Result<String> {
    if argv.is_empty() {
        return Err(Error::Config("empty argv".into()));
    }
    let mut out = String::new();
    for (i, arg) in argv.iter().enumerate() {
        let arg = arg.as_ref();
        if arg.contains('\0') {
            return Err(Error::Config("argument contains NUL".into()));
        }
        if i > 0 {
            out.push(' ');
        }
        let safe = !arg.is_empty()
            && arg
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"_@%+:,./-".contains(&b));
        if safe {
            out.push_str(arg);
        } else {
            out.push('\'');
            out.push_str(&arg.replace('\'', r"'\''"));
            out.push('\'');
        }
    }
    Ok(out)
}

/// Waits for the reply to a `want_reply` channel request. Events that arrive first are kept for the reader (bounded).
pub(crate) async fn wait_reply(
    ch: &mut Channel<Msg>,
    pending: &mut VecDeque<ChannelEvent>,
    what: &'static str,
    timeout: Duration,
) -> Result<()> {
    let fut = async {
        let mut bytes = pending.iter().map(ChannelEvent::cost).sum::<usize>();
        loop {
            match ch.wait().await {
                Some(ChannelMsg::Success) => return Ok(()),
                Some(ChannelMsg::Failure) => return Err(Error::RequestRefused(what)),
                None | Some(ChannelMsg::Close) => {
                    return Err(Error::Channel(format!("closed before the {what} reply")));
                }
                Some(other) => {
                    if let Some(ev) = to_event(other) {
                        bytes += ev.cost();
                        if bytes > MAX_PENDING_BYTES {
                            return Err(Error::Channel("too much data before the reply".into()));
                        }
                        pending.push_back(ev);
                    }
                }
            }
        }
    };
    tokio::time::timeout(timeout, fut)
        .await
        .map_err(|_| Error::Channel(format!("no reply to the {what} request within {timeout:?}")))?
}

pub(crate) async fn collect(mut exec: Exec, max_bytes: usize) -> ExecOutput {
    let mut out = ExecOutput {
        stdout: Vec::new(),
        stderr: Vec::new(),
        exit_status: None,
        truncated: false,
    };
    while let Some(ev) = exec.recv().await {
        match ev {
            ChannelEvent::Data(d) | ChannelEvent::Stderr(d)
                if out.stdout.len() + out.stderr.len() + d.len() > max_bytes =>
            {
                out.truncated = true;
                let _ = exec.writer.close().await;
                return out;
            }
            ChannelEvent::Data(d) => out.stdout.extend_from_slice(&d),
            ChannelEvent::Stderr(d) => out.stderr.extend_from_slice(&d),
            ChannelEvent::ExitStatus(s) => out.exit_status = Some(s),
            ChannelEvent::ExitSignal { .. } | ChannelEvent::Eof => {}
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quoting() {
        assert_eq!(shell_quote(&["uname", "-a"]).unwrap(), "uname -a");
        assert_eq!(
            shell_quote(&["echo", "a b", "it's", "$(rm -rf /)", "`x`", ""]).unwrap(),
            r"echo 'a b' 'it'\''s' '$(rm -rf /)' '`x`' ''"
        );
        assert_eq!(
            shell_quote(&["ls", "/tmp/x.y,z@h:1"]).unwrap(),
            "ls /tmp/x.y,z@h:1"
        );
        assert_eq!(shell_quote(&["A=1", "env"]).unwrap(), "'A=1' env");
        assert!(shell_quote::<&str>(&[]).is_err());
        assert!(shell_quote(&["a\0b"]).is_err());
        assert_eq!(shell_quote(&["a\nb"]).unwrap(), "'a\nb'");
    }
}
