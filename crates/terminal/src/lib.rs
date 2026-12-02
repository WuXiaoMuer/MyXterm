//! MyXterm terminal sessions.
//!
//! A [`Session`] owns one child process on a PTY ([`Session::spawn`]) or one byte stream such as a serial port or a
//! telnet socket ([`Session::spawn_stream`]), plus the VT engine that interprets its output. The UI never touches the
//! engine directly: it sends input/resize/scroll/selection requests and reads a [`Snapshot`] of the visible screen.
//! That boundary lets the interim engine (`alacritty_terminal`, ADR-0002) be replaced by our compact grid (ADR-0001)
//! without touching the UI.

// The PTY tap's one unsafe forwarding lives in its own crate (`myxterm-pty-tap`), so this crate forbids unsafe.
#![forbid(unsafe_code)]

pub mod export;
mod feed;
mod filter;
pub mod links;
pub mod marks;
mod osc7;
pub mod osc_filter;
mod palette;
mod rowcache;
mod search;
mod stream;
mod tee;

pub use feed::Feeder;
pub use filter::{OutputFilter, RawWriter};
pub use links::{LinkAction, LinkTable, Why};
pub use marks::{ExitStatus, RowMark};
pub use osc7::{
    CwdSlot, MAX_OSC7_LEN, Osc7Scanner, Osc7Watcher, WorkingDir, parse_osc7, parse_osc7_into,
    same_host,
};
pub use palette::{Palette, contrast_ratio, relative_luminance};
pub use rowcache::RowCache;
pub use search::{
    FindStatus, GridPoint, MAX_MATCHES, MAX_QUERY_LEN, SearchError, SearchMatch, SearchOptions,
    SearchResults, build_pattern,
};
pub use stream::{INPUT_QUEUE, NoControl, READ_BUFFER, Stream, StreamControl, StreamSpec};
pub use tee::{InputLock, OutputSink};

use alacritty_terminal::event::{Event, EventListener, WindowSize};
use alacritty_terminal::event_loop::{EventLoop, EventLoopSender, Msg};
use alacritty_terminal::grid::{Dimensions, Scroll};
use alacritty_terminal::index::{Column, Line, Point, Side};
use alacritty_terminal::selection::{Selection, SelectionRange, SelectionType};
use alacritty_terminal::sync::FairMutex;
use alacritty_terminal::term::cell::{Flags, Hyperlink};
use alacritty_terminal::term::color::Colors;
use alacritty_terminal::term::search::Match;
use alacritty_terminal::term::{Config, Term, TermDamage, TermMode};
use alacritty_terminal::tty;
use std::borrow::Cow;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

/// What to run in the session. Arguments are passed as a vector, never through a shell (ENGINEERING_RULES §5).
#[derive(Debug, Clone, Default)]
pub struct Command {
    /// `None` = the user's login shell.
    pub program: Option<String>,
    pub args: Vec<String>,
    pub working_directory: Option<PathBuf>,
    pub env: Vec<(String, String)>,
}

/// Grid size in cells plus the cell size in pixels (some apps query it).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Size {
    pub cols: u16,
    pub rows: u16,
    pub cell_width: u16,
    pub cell_height: u16,
}

impl Size {
    fn window_size(self) -> WindowSize {
        WindowSize {
            num_lines: self.rows.max(1),
            num_cols: self.cols.max(2),
            cell_width: self.cell_width.max(1),
            cell_height: self.cell_height.max(1),
        }
    }
}

impl Dimensions for Size {
    fn total_lines(&self) -> usize {
        usize::from(self.rows.max(1))
    }
    fn screen_lines(&self) -> usize {
        usize::from(self.rows.max(1))
    }
    fn columns(&self) -> usize {
        usize::from(self.cols.max(2))
    }
}

/// Notifications from the session's I/O thread. Delivered through the callback given to [`Session::spawn`];
/// the callback must be cheap and non-blocking (it runs on the PTY thread).
///
/// Every kind is edge-triggered (F-PERF-3, F-COR-2): after one is sent, no other of the same kind follows until the
/// UI took it ([`Session::snapshot_into`] for `Damage`, [`Session::take_title`], [`Session::take_bell`],
/// [`Session::take_clipboard_request`], [`Session::take_cwd`]). So however fast a remote program floods titles or
/// output, at most one notice of each kind is in flight: an unbounded channel behind the callback stays bounded.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Notice {
    /// New output arrived; the UI should redraw. Not sent again until the UI took a frame
    /// ([`Session::snapshot_into`]), so a tab that isn't drawn wakes the UI once, not per chunk.
    Damage,
    /// The window title changed (OSC 0/2); read the latest with [`Session::take_title`]. Intermediate titles of a
    /// burst are dropped.
    Title,
    /// A remote program asked to set the clipboard (OSC 52); read it with [`Session::take_clipboard_request`].
    Clipboard,
    /// The shell reported a new working directory with OSC 7; read it with [`Session::take_cwd`] (validated: see
    /// [`parse_osc7`]). Reports are coalesced: at most one of these is pending until it is taken. The host is what the
    /// shell claims; whoever acts on it must check it against the bound host ([`same_host`]). PTY sessions on Unix only.
    Cwd,
    /// BEL; coalesced until [`Session::take_bell`].
    Bell,
    /// The child exited (or the PTY closed); for a stream backend, the stream ended or failed to open
    /// ([`Session::exit_reason`] says why).
    Exited,
}

type Notify = Arc<dyn Fn(Notice) + Send + Sync>;

/// Where the terminal's own replies (DSR, DA, …) go: the PTY event loop or a stream backend's input queue.
enum ReplySink {
    Pty(EventLoopSender),
    Stream(std::sync::mpsc::SyncSender<stream::Out>),
}

/// Longest window title kept, in characters: a remote program can't make the tab strip carry megabytes (F-COR-2).
pub const MAX_TITLE_CHARS: usize = 256;

/// A remote program's OSC 52 clipboard write, held for the UI to judge ([`Session::take_clipboard_request`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClipboardRequest {
    pub text: String,
    /// When the terminal received it (so the UI can check it came right after typing, not long before).
    pub at: Instant,
}

/// Latest-only slots and edge flags behind [`Notice`]s. Writers fill the slot, then set the flag and send a notice
/// only on its false → true edge; readers clear the flag first, then take the slot (RENDERER_DAMAGE_R1 S7).
#[derive(Default)]
struct Pending {
    damage: AtomicBool,
    title: AtomicBool,
    title_text: Mutex<Option<String>>,
    bell: AtomicBool,
    clipboard: AtomicBool,
    clipboard_request: Mutex<Option<ClipboardRequest>>,
}

impl Pending {
    /// Sets `flag`; true on the false → true edge (send the notice).
    fn raise(flag: &AtomicBool) -> bool {
        !flag.swap(true, Ordering::AcqRel)
    }
}

/// Cuts `t` to [`MAX_TITLE_CHARS`] characters.
fn clip_title(mut t: String) -> String {
    if let Some((i, _)) = t.char_indices().nth(MAX_TITLE_CHARS) {
        t.truncate(i);
    }
    t
}

#[derive(Clone)]
struct Listener {
    notify: Notify,
    sender: Arc<OnceLock<ReplySink>>,
    pending: Arc<Pending>,
    /// Set on every output wakeup; tells an active find that its match count may be stale.
    output: Arc<AtomicBool>,
    /// How the child exited (PTY sessions): "exit code 255", "killed by signal 9".
    exit: Arc<Mutex<Option<String>>>,
    /// While set, the terminal's own replies are dropped too ([`Session::input_lock`]).
    input_lock: InputLock,
    /// While a protocol owns the wire (ZMODEM), the terminal's own replies are dropped too.
    gate: Arc<filter::WireGate>,
}

/// "exit code N" or "killed by signal N" for a child's exit status.
fn describe_exit(status: std::process::ExitStatus) -> String {
    if let Some(code) = status.code() {
        return format!("exit code {code}");
    }
    #[cfg(unix)]
    {
        use std::os::unix::process::ExitStatusExt;
        if let Some(sig) = status.signal() {
            return format!("killed by signal {sig}");
        }
    }
    "exited".into()
}

impl Listener {
    fn title(&self, t: String) {
        *self
            .pending
            .title_text
            .lock()
            .unwrap_or_else(|e| e.into_inner()) = Some(t);
        if Pending::raise(&self.pending.title) {
            (self.notify)(Notice::Title)
        }
    }
}

impl EventListener for Listener {
    fn send_event(&self, event: Event) {
        match event {
            Event::Wakeup => {
                self.output.store(true, Ordering::Relaxed);
                if Pending::raise(&self.pending.damage) {
                    (self.notify)(Notice::Damage)
                }
            }
            Event::Title(t) => self.title(clip_title(t)),
            Event::ResetTitle => self.title(String::new()),
            Event::Bell => {
                if Pending::raise(&self.pending.bell) {
                    (self.notify)(Notice::Bell)
                }
            }
            Event::ChildExit(status) => {
                if let Ok(mut e) = self.exit.lock() {
                    *e = Some(describe_exit(status));
                }
                (self.notify)(Notice::Exited)
            }
            Event::Exit => (self.notify)(Notice::Exited),
            // Replies the terminal must send back to the application (DSR, DA, …).
            Event::PtyWrite(t) if tee::locked(&self.input_lock) || self.gate.blocks(t.len()) => {}
            Event::PtyWrite(text) => match self.sender.get() {
                Some(ReplySink::Pty(s)) => {
                    let _ = s.send(Msg::Input(Cow::Owned(text.into_bytes())));
                }
                Some(ReplySink::Stream(s)) => {
                    let _ = s.try_send(stream::Out::Bytes(Cow::Owned(text.into_bytes())));
                }
                None => {}
            },
            // OSC 52 clipboard *writes* from remote programs are held for the UI to confirm; they're never applied silently.
            // Its own notice, not gated by Damage: a tab that isn't drawn still has its request judged at once
            // (RENDERER_DAMAGE_R1 M1).
            Event::ClipboardStore(_, text) => {
                *self
                    .pending
                    .clipboard_request
                    .lock()
                    .unwrap_or_else(|e| e.into_inner()) = Some(ClipboardRequest {
                    text,
                    at: Instant::now(),
                });
                if Pending::raise(&self.pending.clipboard) {
                    (self.notify)(Notice::Clipboard)
                }
            }
            // OSC 52 *reads*, colour queries and size queries are deliberately not answered (REG-014: no data leaks to remote output).
            _ => {}
        }
    }
}

/// One styled run of text on a line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Run {
    /// Length in UTF-8 bytes of the line's `text`.
    pub len: usize,
    pub fg: u32,
    pub bg: Option<u32>,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub selected: bool,
    /// The cells carry an OSC 8 hyperlink (TERM-008).
    pub link: bool,
    /// They belong to the link under the pointer or keyboard focus ([`Session::set_link_hover`]).
    pub link_hover: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SnapshotLine {
    pub text: String,
    pub runs: Vec<Run>,
    /// OSC 133 marks on this row (TERM-010): prompt row, recorded exit status.
    pub mark: RowMark,
    /// Version of this row's content ([`Session::snapshot_into`]): within one [`Snapshot`], the same `version` means
    /// the same text, runs and mark, so a renderer may keep what it drew for it (per snapshot: two snapshots resolved
    /// with different palettes share versions but not colours). Never reused by another session; 0 = never filled.
    pub version: u64,
}

impl SnapshotLine {
    /// Same text, runs and mark (the version is not compared).
    pub fn same_content(&self, other: &SnapshotLine) -> bool {
        self.text == other.text && self.runs == other.runs && self.mark == other.mark
    }
}

/// Identifies one OSC 8 link (same `id` + target = same link) for hover highlighting.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LinkKey(Hyperlink);

/// The OSC 8 link under a cell.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LinkHit {
    pub key: LinkKey,
    /// The real target, validated again (never the text on screen).
    pub uri: String,
    /// The text the link is drawn under on that row (for the "text names another host" check).
    pub text: String,
    pub row: u16,
    pub start_col: u16,
    pub end_col: u16,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cursor {
    pub col: u16,
    pub row: u16,
    pub visible: bool,
}

/// Everything the UI needs to draw one frame of one terminal.
#[derive(Debug, Clone, Default)]
pub struct Snapshot {
    pub lines: Vec<SnapshotLine>,
    pub cursor: Option<Cursor>,
    pub cols: u16,
    pub rows: u16,
    /// Lines scrolled back from the live bottom (0 = live).
    pub display_offset: usize,
    pub history: usize,
    pub app_cursor: bool,
    pub bracketed_paste: bool,
    pub alt_screen: bool,
    /// The palette `lines` were resolved with ([`Session::snapshot_into`]).
    palette: Option<Palette>,
    /// A spare row for "did this damaged row really change?"; keeps its buffers.
    scratch: SnapshotLine,
}

/// See [`Session::capture_source`].
#[derive(Clone)]
pub struct CaptureSource(Arc<FairMutex<Term<Listener>>>);

impl CaptureSource {
    /// Copies the scrollback or the visible screen (see [`export::capture`]).
    pub fn capture(&self, scope: export::Scope, palette: &Palette) -> export::Capture {
        export::capture(&self.0, scope, palette)
    }
}

/// Feeds the PTY tap's chunks to the output filter (in-band transfers, XFER-101) first, on the raw bytes; what it
/// leaves goes to the output tee (session logging) and the OSC 7 watcher, then (unless the legacy switch is set) is
/// parsed through the [`Feeder`] (OSC filter + parser, TERM-008 / TERM-010). While a transfer runs neither the tee nor
/// the OSC filter nor any parser sees its protocol bytes; when it ends they resume with the bytes after it.
#[cfg(unix)]
struct PtyObserver {
    filter: filter::FilterReader,
    osc7: Osc7Watcher,
    tee: tee::TeeReader,
    feed: Option<PtyFeed>,
    /// Reports the end of the session when an observer panics.
    listener: Listener,
    /// The output tee or the OSC 7 watcher panicked (a bug): this session was reported as ended and its output is
    /// discarded from then on. A session log that silently stopped would be worse than a tab that says it ended.
    dead: bool,
}

/// The tap's parsing side: our filter + parser on alacritty's terminal (design review OSC8_OSC133_R1 P2).
#[cfg(unix)]
struct PtyFeed {
    feeder: Arc<Mutex<Feeder>>,
    term: Arc<FairMutex<Term<Listener>>>,
    listener: Listener,
    /// A panic in the feeder (a bug) hands parsing back to alacritty for the rest of the session: one tab may show
    /// garbage, none crashes.
    broken: bool,
}

#[cfg(unix)]
impl myxterm_pty_tap::Observer for PtyObserver {
    fn observe(&mut self, bytes: &mut [u8]) -> myxterm_pty_tap::Verdict {
        use myxterm_pty_tap::Verdict;
        let keep = self.filter.filter(bytes);
        if keep == 0 {
            return Verdict::Taken;
        }
        if self.dead {
            return Verdict::Taken;
        }
        let rest = &bytes[..keep];
        // This runs on the session's own I/O thread: a panic here must end this session visibly, not kill the
        // thread and leave a tab that looks alive.
        let observed = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            self.tee.observe(rest);
            self.osc7.observe(rest);
        }));
        if observed.is_err() {
            self.dead = true;
            if let Ok(mut e) = self.listener.exit.lock() {
                *e = Some(stream::ENGINE_ERROR.to_string());
            }
            self.listener.send_event(Event::Exit);
            return Verdict::Taken;
        }
        let Some(f) = self.feed.as_mut().filter(|f| !f.broken) else {
            return Verdict::Pass(keep);
        };
        let ok = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let mut feeder = f.feeder.lock().unwrap_or_else(|e| e.into_inner());
            // Data lock only: alacritty holds this thread's lease (see myxterm-pty-tap).
            let mut t = f.term.lock_unfair();
            feeder.feed(&mut *t, rest);
        }));
        if ok.is_err() {
            f.broken = true;
        }
        Verdict::Parsed
    }

    fn consumed(&mut self) {
        // One redraw wake-up per read call, after the terminal lock is released (also when everything went into a
        // synchronized update: the UI then arms the flush timer, see `Session::sync_deadline`).
        if let Some(f) = &self.feed {
            f.listener.send_event(Event::Wakeup);
        }
    }
}

/// Set `MYXTERM_PTY_PARSER=alacritty` to let alacritty parse local PTY output again (no OSC 8 filter, no OSC 133
/// marks): the fallback switch for one release (design review OSC8_OSC133_R1 S10).
#[cfg(unix)]
fn own_pty_parser() -> bool {
    std::env::var_os("MYXTERM_PTY_PARSER").is_none_or(|v| v != "alacritty")
}

/// The PTY as the event loop sees it: on Unix wrapped so OSC 7 reports and the output tee see every chunk
/// (`myxterm-pty-tap`).
#[cfg(unix)]
type LoopPty = myxterm_pty_tap::TapPty<PtyObserver>;
#[cfg(not(unix))]
type LoopPty = tty::Pty;

type PtyThread = std::thread::JoinHandle<(
    EventLoop<LoopPty, Listener>,
    alacritty_terminal::event_loop::State,
)>;

/// The session's I/O: alacritty's PTY event loop, or a stream backend's reader/writer threads.
enum Io {
    Pty {
        sender: EventLoopSender,
        /// The event loop's thread. It hands the PTY back when it ends, so the PTY (and the hang-up of the child) is
        /// dropped only once this handle is gone too: [`Session::shut_down`] lets go of it.
        io: Mutex<Option<PtyThread>>,
    },
    Stream(stream::Handle),
}

pub struct Session {
    term: Arc<FairMutex<Term<Listener>>>,
    io: Io,
    size: Size,
    /// Edge flags and latest-only slots behind the notices (title, bell, clipboard, damage).
    pending: Arc<Pending>,
    /// Row versions shared by every [`Snapshot`] taken with [`Session::snapshot_into`] (RENDERER_DAMAGE_R1 M4).
    /// Lock order: `term`, then `frame`, then `find`.
    frame: Mutex<FrameState>,
    /// Set by the feeder when an OSC 133 mark is written into a cell (outside alacritty's damage tracking).
    marks_written: Arc<AtomicBool>,
    /// Find-bar search state (TERM-006). Lock order: `term`, then `find`.
    find: Mutex<Option<search::Find>>,
    output_since_find: Arc<AtomicBool>,
    /// Latest OSC 7 report (TERM-011); stays empty for stream sessions and on Windows.
    cwd: Arc<CwdSlot>,
    /// The child's exit status, once it exited (PTY sessions).
    exit: Arc<Mutex<Option<String>>>,
    /// Received-output observer mailbox (TERM-014); `None` where output can't be observed (Windows PTY).
    tee: Option<Arc<tee::Tee>>,
    input_lock: InputLock,
    /// The PTY child's process id (PTY sessions on Unix).
    child_pid: Option<u32>,
    /// Output filter mailbox (in-band transfers, XFER-101); `None` where output can't be filtered (Windows PTY).
    filter: Option<Arc<filter::FilterSlot>>,
    gate: Arc<filter::WireGate>,
    /// The PTY tap's feeder (local PTYs on Unix), for flushing a synchronized update from the UI.
    feeder: Option<Arc<Mutex<Feeder>>>,
    /// OSC 8 targets behind the filter's handles; `None` where output isn't filtered (Windows local shells).
    links: Option<Arc<LinkTable>>,
    /// The link under the pointer / keyboard focus, drawn underlined.
    hover: Mutex<Option<LinkKey>>,
}

/// Lines of scrollback per session for the interim engine. `alacritty_terminal` stores ~24 bytes × columns per line,
/// so 10k lines ≈ 28 MiB at 120 columns: over the 25 MB per-100k-line budget by design; ADR-0001's grid fixes it.
pub const SCROLLBACK_LINES: usize = 10_000;

impl Session {
    /// Starts `cmd` on a new PTY. `notify` is called from the I/O thread.
    pub fn spawn(
        cmd: &Command,
        size: Size,
        notify: impl Fn(Notice) + Send + Sync + 'static,
    ) -> std::io::Result<Session> {
        Session::spawn_seeded(cmd, size, &[], notify)
    }

    /// [`Session::spawn`] with `prelude` drawn into the new terminal before any of the child's output (the earlier
    /// session's transcript after a reconnect, see [`reconnect_prelude`]). The prelude is parsed locally and never
    /// sent to the child.
    pub fn spawn_seeded(
        cmd: &Command,
        size: Size,
        prelude: &[u8],
        notify: impl Fn(Notice) + Send + Sync + 'static,
    ) -> std::io::Result<Session> {
        let notify: Notify = Arc::new(notify);
        let sender_cell = Arc::new(OnceLock::new());
        let pending = Arc::new(Pending::default());
        let marks_written = Arc::new(AtomicBool::new(false));
        let output_since_find = Arc::new(AtomicBool::new(false));
        let exit = Arc::new(Mutex::new(None));
        let input_lock = InputLock::default();
        let gate = Arc::new(filter::WireGate::default());
        let listener = Listener {
            notify,
            sender: sender_cell.clone(),
            pending: pending.clone(),
            output: output_since_find.clone(),
            exit: exit.clone(),
            input_lock: input_lock.clone(),
            gate: gate.clone(),
        };

        let mut env: HashMap<String, String> = cmd.env.iter().cloned().collect();
        env.entry("TERM".into())
            .or_insert_with(|| "xterm-256color".into());
        env.entry("COLORTERM".into())
            .or_insert_with(|| "truecolor".into());
        env.entry("TERM_PROGRAM".into())
            .or_insert_with(|| "MyXterm".into());
        env.entry("TERM_PROGRAM_VERSION".into())
            .or_insert_with(|| env!("CARGO_PKG_VERSION").into());
        // A Bitwarden session key in MyXterm's launch environment is never inherited by shells or ssh (VAULT-102
        // F10; the PTY layer can only override, so it is blanked). Same list as myxterm_vault::external::CHILD_ENV_BLANK.
        env.insert("BW_SESSION".into(), String::new());
        let options = tty::Options {
            shell: cmd
                .program
                .as_ref()
                .map(|p| tty::Shell::new(p.clone(), cmd.args.clone())),
            working_directory: cmd.working_directory.clone(),
            drain_on_exit: true,
            env,
            #[cfg(target_os = "windows")]
            escape_args: true,
        };
        let pty = tty::new(&options, size.window_size(), 0)?;
        #[cfg(unix)]
        let child_pid = Some(pty.child().id());
        #[cfg(not(unix))]
        let child_pid = None;
        let config = Config {
            scrolling_history: SCROLLBACK_LINES,
            ..Config::default()
        };
        let term = Arc::new(FairMutex::new(Term::new(config, &size, listener.clone())));
        // Before the event loop starts: the child's first output lands after the prelude.
        seed(&term, prelude);
        let cwd = CwdSlot::new();
        #[cfg(unix)]
        let tee = Arc::new(tee::Tee::default());
        #[cfg(unix)]
        let filter_slot = Arc::new(filter::FilterSlot::default());
        #[cfg(unix)]
        let (feeder, links) = if own_pty_parser() {
            let links = Arc::new(LinkTable::new());
            let mut feeder = Feeder::new(links.clone());
            feeder.share_marks_flag(marks_written.clone());
            (Some(Arc::new(Mutex::new(feeder))), Some(links))
        } else {
            (None, None)
        };
        #[cfg(not(unix))]
        let (feeder, links): (Option<Arc<Mutex<Feeder>>>, Option<Arc<LinkTable>>) = (None, None);
        #[cfg(unix)]
        let pty = {
            let notify = listener.notify.clone();
            let watcher = Osc7Watcher::new(cwd.clone(), Arc::new(move || notify(Notice::Cwd)));
            let observer = PtyObserver {
                filter: filter::FilterReader::new(filter_slot.clone()),
                osc7: watcher,
                tee: tee::TeeReader::new(tee.clone()),
                feed: feeder.clone().map(|feeder| PtyFeed {
                    feeder,
                    term: term.clone(),
                    listener: listener.clone(),
                    broken: false,
                }),
                listener: listener.clone(),
                dead: false,
            };
            myxterm_pty_tap::TapPty::new(pty, observer)?
        };
        // Windows: the ConPTY reader can't be wrapped (see myxterm-pty-tap), so its output can't be observed yet.
        #[cfg(unix)]
        let (tee, filter_slot) = (Some(tee), Some(filter_slot));
        #[cfg(not(unix))]
        let (tee, filter_slot) = (None, None);
        let event_loop = EventLoop::new(term.clone(), listener, pty, true, false)?;
        let sender = event_loop.channel();
        let _ = sender_cell.set(ReplySink::Pty(sender.clone()));
        let io = event_loop.spawn();
        Ok(Session {
            term,
            io: Io::Pty {
                sender,
                io: Mutex::new(Some(io)),
            },
            size,
            pending,
            frame: Mutex::new(FrameState::default()),
            marks_written,
            find: Mutex::new(None),
            output_since_find,
            cwd,
            exit,
            tee,
            input_lock,
            child_pid,
            filter: filter_slot,
            gate,
            feeder,
            links,
            hover: Mutex::new(None),
        })
    }

    /// Starts a session on a byte stream (serial port, telnet, …). `spec.connect` runs on the session's own I/O
    /// thread, so this returns at once and never blocks the caller; until the stream is open, input is queued
    /// (bounded). A failed connect shows the error in the terminal and reports [`Notice::Exited`].
    pub fn spawn_stream(
        spec: StreamSpec,
        size: Size,
        notify: impl Fn(Notice) + Send + Sync + 'static,
    ) -> std::io::Result<Session> {
        Session::spawn_stream_seeded(spec, size, &[], notify)
    }

    /// [`Session::spawn_stream`] with `prelude` drawn first (see [`Session::spawn_seeded`]).
    pub fn spawn_stream_seeded(
        spec: StreamSpec,
        size: Size,
        prelude: &[u8],
        notify: impl Fn(Notice) + Send + Sync + 'static,
    ) -> std::io::Result<Session> {
        let notify: Notify = Arc::new(notify);
        let sender_cell = Arc::new(OnceLock::new());
        let pending = Arc::new(Pending::default());
        let marks_written = Arc::new(AtomicBool::new(false));
        let output_since_find = Arc::new(AtomicBool::new(false));
        let exit = Arc::new(Mutex::new(None));
        let input_lock = InputLock::default();
        let gate = Arc::new(filter::WireGate::default());
        let listener = Listener {
            notify,
            sender: sender_cell.clone(),
            pending: pending.clone(),
            output: output_since_find.clone(),
            exit: exit.clone(),
            input_lock: input_lock.clone(),
            gate: gate.clone(),
        };
        let config = Config {
            scrolling_history: SCROLLBACK_LINES,
            ..Config::default()
        };
        let term = Arc::new(FairMutex::new(Term::new(config, &size, listener.clone())));
        // Before the stream threads start (they connect first, so the remote's output always comes after it).
        seed(&term, prelude);
        let (tx, rx) = std::sync::mpsc::sync_channel(INPUT_QUEUE);
        let _ = sender_cell.set(ReplySink::Stream(tx.clone()));
        let tee = Arc::new(tee::Tee::default());
        let reader_tee = tee::TeeReader::new(tee.clone());
        let filter_slot = Arc::new(filter::FilterSlot::default());
        let reader_filter = filter::FilterReader::new(filter_slot.clone());
        let links = Arc::new(LinkTable::new());
        let handle = stream::start(
            spec,
            term.clone(),
            listener,
            size,
            tx,
            rx,
            stream::OutputSide {
                filter: reader_filter,
                tee: reader_tee,
                links: links.clone(),
                marks_written: marks_written.clone(),
            },
        )?;
        Ok(Session {
            term,
            io: Io::Stream(handle),
            size,
            pending,
            frame: Mutex::new(FrameState::default()),
            marks_written,
            find: Mutex::new(None),
            output_since_find,
            cwd: CwdSlot::new(),
            exit,
            tee: Some(tee),
            input_lock,
            child_pid: None,
            filter: Some(filter_slot),
            gate,
            feeder: None,
            links: Some(links),
            hover: Mutex::new(None),
        })
    }

    /// Writes user input (keystrokes, paste) to the child or stream. Dropped while the input lock is set.
    pub fn write(&self, bytes: impl Into<Cow<'static, [u8]>>) {
        if tee::locked(&self.input_lock) {
            return;
        }
        let bytes = bytes.into();
        if self.gate.blocks(bytes.len()) {
            return;
        }
        match &self.io {
            Io::Pty { sender, .. } => {
                let _ = sender.send(Msg::Input(bytes));
            }
            Io::Stream(h) => h.write(bytes),
        }
    }

    /// Installs (or with `None` removes) the filter in front of the parser (in-band file transfers, XFER-101). Applies
    /// from the next received chunk; never waits for the I/O thread. `Unsupported` where output can't be filtered
    /// (local shells on Windows).
    pub fn set_output_filter(&self, filter: Option<Box<dyn OutputFilter>>) -> std::io::Result<()> {
        match &self.filter {
            Some(f) => {
                f.set(filter);
                Ok(())
            }
            None => Err(std::io::Error::new(
                std::io::ErrorKind::Unsupported,
                "output of local shells can't be filtered on this platform yet",
            )),
        }
    }

    /// Whether [`Session::set_output_filter`] works for this session.
    pub fn can_filter_output(&self) -> bool {
        self.filter.is_some()
    }

    /// A writer for protocol bytes that bypasses [`RawWriter::own_wire`] (but not the input lock).
    pub fn raw_writer(&self) -> RawWriter {
        let sink = match &self.io {
            Io::Pty { sender, .. } => filter::RawSink::Pty(sender.clone()),
            Io::Stream(h) => filter::RawSink::Stream(h.sender()),
        };
        RawWriter {
            sink: Arc::new(sink),
            gate: self.gate.clone(),
            input_lock: self.input_lock.clone(),
        }
    }

    /// Bytes of input dropped because a protocol owned the wire.
    pub fn dropped_while_transferring(&self) -> u64 {
        self.gate.dropped()
    }

    /// Installs (or with `None` removes) the observer of received output (session logging, TERM-014). It sees each
    /// chunk the VT parser gets from the next chunk on; locally drawn status lines are not passed on. Never waits
    /// for the I/O thread. `Unsupported` where output can't be observed yet (local shells on Windows).
    pub fn set_output_sink(&self, sink: Option<OutputSink>) -> std::io::Result<()> {
        match &self.tee {
            Some(t) => {
                t.set(sink);
                Ok(())
            }
            None => Err(std::io::Error::new(
                std::io::ErrorKind::Unsupported,
                "output of local shells can't be logged on this platform yet",
            )),
        }
    }

    /// Whether [`Session::set_output_sink`] works for this session.
    pub fn can_observe_output(&self) -> bool {
        self.tee.is_some()
    }

    /// The session's input lock: while set, nothing reaches the child or stream (typed input, pastes and the
    /// terminal's own replies alike).
    pub fn input_lock(&self) -> InputLock {
        self.input_lock.clone()
    }

    /// The OSC 7 report that arrived since the last call, if any (after a [`Notice::Cwd`]).
    pub fn take_cwd(&self) -> Option<WorkingDir> {
        self.cwd.take()
    }

    /// Whether this session runs on a byte stream rather than a PTY.
    pub fn is_stream(&self) -> bool {
        matches!(self.io, Io::Stream(_))
    }

    /// Sends a serial BREAK of `duration` after any input already queued. Returns at once; fails on PTY sessions,
    /// on transports without BREAK (reported when the writer runs it) and when the session is closed.
    pub fn send_break(&self, duration: Duration) -> std::io::Result<()> {
        if self.gate.blocks(0) {
            return Err(std::io::Error::new(
                std::io::ErrorKind::ResourceBusy,
                "a file transfer is using the connection",
            ));
        }
        match &self.io {
            Io::Pty { .. } => Err(std::io::Error::new(
                std::io::ErrorKind::Unsupported,
                "BREAK is only available on serial sessions",
            )),
            Io::Stream(h) => h.send_break(duration),
        }
    }

    /// Why the session ended: for a stream, the connect error, device unplugged or closed by the remote end; for a
    /// PTY, the child's exit status ("exit code 255"). `None` while it runs.
    pub fn exit_reason(&self) -> Option<String> {
        match &self.io {
            Io::Pty { .. } => self.exit.lock().ok().and_then(|e| e.clone()),
            Io::Stream(h) => h.exit_reason(),
        }
    }

    /// Plain text of the scrollback and screen (soft-wrapped lines joined), for carrying into a reconnected
    /// session ([`reconnect_prelude`]). Colours and attributes are not kept. On the alternate screen (vim, less)
    /// this is that screen only. Bounded by [`SCROLLBACK_LINES`].
    pub fn transcript(&self) -> String {
        let t = self.term.lock();
        let history = i32::try_from(t.grid().history_size()).unwrap_or(i32::MAX);
        let bottom = i32::try_from(t.screen_lines()).unwrap_or(1) - 1;
        marks::strip(t.bounds_to_string(
            Point::new(Line(-history), Column(0)),
            Point::new(Line(bottom), t.last_column()),
        ))
    }

    /// A handle that copies this terminal's rows from any thread ("Save output to file…"); it keeps the terminal
    /// state alive, not the session.
    pub fn capture_source(&self) -> CaptureSource {
        CaptureSource(self.term.clone())
    }

    /// Bytes of input dropped because a stalled stream let the input queue fill (always 0 for PTY sessions).
    pub fn dropped_input(&self) -> u64 {
        match &self.io {
            Io::Pty { .. } => 0,
            Io::Stream(h) => h.dropped(),
        }
    }

    /// Pastes text, honouring bracketed-paste mode; the paste guard (TERM-009) runs in the UI before this.
    pub fn paste(&self, text: &str) {
        let bracketed = self.term.lock().mode().contains(TermMode::BRACKETED_PASTE);
        // Normalise newlines to CR like a typed Enter; strip ESC so pasted text can't close the bracket early.
        let clean: String = text
            .replace("\r\n", "\r")
            .replace('\n', "\r")
            .chars()
            .filter(|c| *c != '\x1b')
            .collect();
        let bytes = if bracketed {
            format!("\x1b[200~{clean}\x1b[201~")
        } else {
            clean
        };
        self.write(bytes.into_bytes());
    }

    pub fn resize(&mut self, size: Size) {
        if size == self.size || size.cols < 2 || size.rows < 1 {
            return;
        }
        self.size = size;
        self.term.lock().resize(size);
        // Reflow moves every cell: an active find recounts on its next step.
        self.output_since_find.store(true, Ordering::Relaxed);
        match &self.io {
            Io::Pty { sender, .. } => {
                let _ = sender.send(Msg::Resize(size.window_size()));
            }
            Io::Stream(h) => h.resize(size),
        }
    }

    /// The PTY child's process id (`None` for stream sessions and on Windows).
    pub fn child_pid(&self) -> Option<u32> {
        self.child_pid
    }

    pub fn size(&self) -> Size {
        self.size
    }

    /// Scrolls the viewport; positive = up into history.
    pub fn scroll(&self, lines: i32) {
        self.term.lock().scroll_display(Scroll::Delta(lines));
    }

    pub fn scroll_to_bottom(&self) {
        self.term.lock().scroll_display(Scroll::Bottom);
    }

    pub fn clear_scrollback(&self) {
        let mut t = self.term.lock();
        t.grid_mut().clear_history();
        t.scroll_display(Scroll::Bottom);
        drop(t);
        self.output_since_find.store(true, Ordering::Relaxed);
        if let Some(f) = self.find.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
            f.current = None;
        }
    }

    /// Starts a selection at a viewport cell (row 0 = top of the visible screen).
    pub fn selection_start(&self, col: u16, row: u16, kind: SelectKind) {
        let mut t = self.term.lock();
        let p = viewport_point(&t, col, row);
        let ty = match kind {
            SelectKind::Simple => SelectionType::Simple,
            SelectKind::Word => SelectionType::Semantic,
            SelectKind::Line => SelectionType::Lines,
            SelectKind::Block => SelectionType::Block,
        };
        t.selection = Some(Selection::new(ty, p, Side::Left));
    }

    pub fn selection_update(&self, col: u16, row: u16) {
        let mut t = self.term.lock();
        let p = viewport_point(&t, col, row);
        if let Some(sel) = t.selection.as_mut() {
            sel.update(p, Side::Right);
        }
    }

    pub fn selection_clear(&self) {
        self.term.lock().selection = None;
    }

    pub fn selection_text(&self) -> Option<String> {
        self.term
            .lock()
            .selection_to_string()
            .map(marks::strip)
            .filter(|s| !s.is_empty())
    }

    /// Text a remote program asked to put on the clipboard (OSC 52), if any, and when it arrived; the UI decides
    /// whether to apply it (after a [`Notice::Clipboard`]).
    pub fn take_clipboard_request(&self) -> Option<ClipboardRequest> {
        self.pending.clipboard.store(false, Ordering::Release);
        self.pending
            .clipboard_request
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .take()
    }

    /// The latest window title since the last call (after a [`Notice::Title`]); an empty title means "reset to the
    /// default". At most [`MAX_TITLE_CHARS`] characters.
    pub fn take_title(&self) -> Option<String> {
        self.pending.title.store(false, Ordering::Release);
        self.pending
            .title_text
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .take()
    }

    /// Whether a bell rang since the last call (after a [`Notice::Bell`]).
    pub fn take_bell(&self) -> bool {
        self.pending.bell.swap(false, Ordering::AcqRel)
    }

    /// Visible screen as styled lines, resolved against `palette`, in a new [`Snapshot`]. While a find is active, its
    /// matches near the view are painted with `palette.search_match` and the current one with `palette.search_current`
    /// (selection wins over both). Builds every row and allocates; it doesn't take the session's damage, so it can be
    /// called beside a renderer that uses [`Session::snapshot_into`]. Renderers use that instead.
    pub fn snapshot(&self, palette: &Palette) -> Snapshot {
        let mut snap = Snapshot::default();
        let mut t = self.term.lock();
        feed::clamp_display_offset(&mut t);
        let hover = self.hover.lock().unwrap_or_else(|e| e.into_inner());
        let mut find_slot = self.find.lock().unwrap_or_else(|e| e.into_inner());
        let find = find_slot.as_mut().map(|f| {
            f.refresh_visible(&t);
            &*f
        });
        let ctx = RowCtx::new(&t, palette, find, hover.as_ref());
        let rows = t.screen_lines();
        snap.lines.resize_with(rows, SnapshotLine::default);
        for (row, line) in snap.lines.iter_mut().enumerate() {
            ctx.fill(&t, row, line);
        }
        snap.fill_header(&t);
        snap
    }

    /// Brings `snap` up to date with the visible screen, refilling only the rows that changed since `snap` was last
    /// brought up to date, and reusing its buffers: no heap allocation once the buffers have their working size
    /// (F-PERF-1; asserted by `tests/frame_alloc.rs`, except while a find is active). Returns how many rows got new
    /// content (their [`SnapshotLine::version`] changed).
    ///
    /// Which rows changed comes from alacritty's damage plus what it doesn't track: OSC 133 marks, the selection, the
    /// hovered link, find matches, the display offset, the alternate screen, the palette. Row versions are kept in the
    /// session, so several snapshots can be kept up to date from one session (RENDERER_DAMAGE_R1 M4); a new or
    /// resized `snap` is filled completely. Also re-arms [`Notice::Damage`].
    pub fn snapshot_into(&self, palette: &Palette, snap: &mut Snapshot) -> usize {
        // Before the lock: output parsed from here on raises a new Damage notice (no lost wake-up).
        self.pending.damage.store(false, Ordering::Release);
        let mut t = self.term.lock();
        feed::clamp_display_offset(&mut t);
        let mut fs = self.frame.lock().unwrap_or_else(|e| e.into_inner());
        let fs = &mut *fs;
        let rows = t.screen_lines();
        let cols = t.columns();
        if fs.row_gen.len() != rows || fs.cols != cols {
            // One shared version for now; every row is suspect, so each gets its own below.
            fs.row_gen.clear();
            fs.row_gen.resize(rows, next_gen());
            fs.cols = cols;
            fs.suspect.clear();
            fs.suspect.resize(rows, true);
        }
        match t.damage() {
            TermDamage::Full => fs.suspect.fill(true),
            TermDamage::Partial(lines) => {
                for d in lines {
                    if let Some(s) = fs.suspect.get_mut(d.line) {
                        *s = true;
                    }
                }
            }
        }
        t.reset_damage();
        let t = &*t;
        if self.marks_written.swap(false, Ordering::Relaxed) {
            fs.suspect.fill(true);
        }
        let display_offset = t.grid().display_offset();
        let alt_screen = t.mode().contains(TermMode::ALT_SCREEN);
        if display_offset != fs.display_offset || alt_screen != fs.alt_screen {
            fs.display_offset = display_offset;
            fs.alt_screen = alt_screen;
            fs.suspect.fill(true);
        }
        // The selection changes without damage too (erase, resize, region scrolls, RIS): compare ranges (M2).
        let selection = t.selection.as_ref().and_then(|s| s.to_range(t));
        if selection != fs.selection {
            for range in [fs.selection, selection].into_iter().flatten() {
                fs.suspect_rows(range.start.line, range.end.line, display_offset);
            }
            fs.selection = selection;
        }
        let hover = self.hover.lock().unwrap_or_else(|e| e.into_inner());
        if *hover != fs.hover {
            fs.hover.clone_from(&hover);
            fs.suspect.fill(true);
        }
        let mut find_slot = self.find.lock().unwrap_or_else(|e| e.into_inner());
        let find = find_slot.as_mut().map(|f| {
            f.refresh_visible(t);
            &*f
        });
        let (visible, current) = match find {
            Some(f) => (f.visible.as_slice(), f.current.as_ref()),
            None => (&[][..], None),
        };
        if visible != fs.find_visible.as_slice() || current != fs.find_current.as_ref() {
            fs.find_visible.clear();
            fs.find_visible.extend(visible.iter().cloned());
            fs.find_current = current.cloned();
            fs.suspect.fill(true);
        }
        // This snapshot: new, resized or repainted in other colours → every row is filled again.
        if snap.palette.as_ref() != Some(palette) {
            match &mut snap.palette {
                Some(p) => p.clone_from(palette),
                None => snap.palette = Some(palette.clone()),
            }
            fs.suspect.fill(true);
            snap.lines.iter_mut().for_each(|l| l.version = 0);
        }
        if snap.lines.len() != rows || usize::from(snap.cols) != cols {
            snap.lines.resize_with(rows, SnapshotLine::default);
            snap.lines.iter_mut().for_each(|l| l.version = 0);
        }
        let ctx = RowCtx::new(t, palette, find, hover.as_ref());
        let mut changed = 0;
        for (row, line) in snap.lines.iter_mut().enumerate() {
            let (current_gen, suspect) = (fs.row_gen[row], fs.suspect[row]);
            if line.version == current_gen {
                if !suspect {
                    continue;
                }
                // Damaged (alacritty damages the cursor row every frame): refill aside, keep the version if equal.
                ctx.fill(t, row, &mut snap.scratch);
                if snap.scratch.same_content(line) {
                    continue;
                }
                std::mem::swap(line, &mut snap.scratch);
                let g = next_gen();
                fs.row_gen[row] = g;
                line.version = g;
            } else {
                // This snapshot is behind: an undamaged row is still the version the session knows.
                ctx.fill(t, row, line);
                line.version = if suspect {
                    let g = next_gen();
                    fs.row_gen[row] = g;
                    g
                } else {
                    current_gen
                };
            }
            changed += 1;
        }
        fs.suspect.fill(false);
        snap.fill_header(t);
        changed
    }

    /// Scrolls the view so the previous (`older`) or next OSC 133 prompt row is at the top (TERM-010). Returns
    /// whether the view moved.
    pub fn jump_prompt(&self, older: bool) -> bool {
        marks::jump(&mut *self.term.lock(), older)
    }

    /// The output of the last command with OSC 133 marks, as plain text (TERM-010).
    pub fn last_command_output(&self) -> Option<String> {
        marks::last_output(&*self.term.lock())
    }

    /// The OSC 8 link at a viewport cell, its target resolved and validated again (TERM-008). `None` for no link,
    /// an evicted target, or one that fails validation.
    pub fn link_at(&self, col: u16, row: u16) -> Option<LinkHit> {
        let t = self.term.lock();
        let p = viewport_point(&t, col, row);
        let link = t.grid()[p.line][p.column].hyperlink()?;
        let line = &t.grid()[p.line];
        let cols = t.columns();
        let same = |c: usize| line[Column(c)].hyperlink().as_ref() == Some(&link);
        let mut start = p.column.0;
        while start > 0 && same(start - 1) {
            start -= 1;
        }
        let mut end = p.column.0;
        while end + 1 < cols && same(end + 1) {
            end += 1;
        }
        let text = marks::strip((start..=end).map(|c| line[Column(c)].c).collect());
        drop(t);
        let uri = links::resolve(link.uri(), self.links.as_deref())?;
        Some(LinkHit {
            key: LinkKey(link),
            uri,
            text,
            row,
            start_col: u16::try_from(start).unwrap_or(u16::MAX),
            end_col: u16::try_from(end).unwrap_or(u16::MAX),
        })
    }

    /// Every resolvable OSC 8 link on the visible screen, in reading order, one entry per run of cells (keyboard
    /// access to links, TERM-008 acceptance 1). One pass under one lock; bounded by the screen size.
    pub fn visible_links(&self) -> Vec<LinkHit> {
        let mut runs = Vec::new();
        {
            let t = self.term.lock();
            let (rows, cols) = (t.screen_lines(), t.columns());
            for row in 0..rows {
                let p = viewport_point(&t, 0, u16::try_from(row).unwrap_or(u16::MAX));
                let line = &t.grid()[p.line];
                let mut col = 0usize;
                while col < cols {
                    let Some(link) = line[Column(col)].hyperlink() else {
                        col += 1;
                        continue;
                    };
                    let start = col;
                    let mut text = String::new();
                    while col < cols && line[Column(col)].hyperlink().as_ref() == Some(&link) {
                        text.push(line[Column(col)].c);
                        col += 1;
                    }
                    runs.push((row, start, col - 1, link, text));
                }
            }
        }
        runs.into_iter()
            .filter_map(|(row, start, end, link, text)| {
                let uri = links::resolve(link.uri(), self.links.as_deref())?;
                Some(LinkHit {
                    key: LinkKey(link),
                    uri,
                    text: marks::strip(text),
                    row: u16::try_from(row).unwrap_or(u16::MAX),
                    start_col: u16::try_from(start).unwrap_or(u16::MAX),
                    end_col: u16::try_from(end).unwrap_or(u16::MAX),
                })
            })
            .collect()
    }

    /// Underlines the cells of `key`'s link (pointer hover or keyboard focus); `None` clears it.
    pub fn set_link_hover(&self, key: Option<LinkKey>) {
        *self.hover.lock().unwrap_or_else(|e| e.into_inner()) = key;
    }

    /// When an open synchronized update (DEC 2026) in a local PTY session must be flushed: the UI arms a one-shot
    /// timer for it and calls [`Session::flush_sync`] (stream sessions flush on their own reader thread).
    pub fn sync_deadline(&self) -> Option<std::time::Instant> {
        let f = self.feeder.as_ref()?;
        f.lock().unwrap_or_else(|e| e.into_inner()).sync_deadline()
    }

    /// Applies a synchronized update whose deadline passed. Returns whether the screen changed.
    pub fn flush_sync(&self) -> bool {
        let Some(f) = &self.feeder else {
            return false;
        };
        // Lock order feeder → terminal data lock, as on the PTY thread; `lock_unfair` so the PTY thread's lease can't
        // make the two wait on each other.
        let mut feeder = f.lock().unwrap_or_else(|e| e.into_inner());
        let mut t = self.term.lock_unfair();
        feeder.flush_sync(&mut *t, false)
    }

    /// Whether OSC 8 targets go through the filter and link table in this session (false: Windows local shells,
    /// or the legacy parser switch).
    pub fn links_filtered(&self) -> bool {
        self.links.is_some()
    }

    pub fn app_cursor(&self) -> bool {
        self.term.lock().mode().contains(TermMode::APP_CURSOR)
    }

    /// Whether the alternate screen (vim, less, htop) is showing. Cheaper than a snapshot.
    pub fn alt_screen(&self) -> bool {
        self.term.lock().mode().contains(TermMode::ALT_SCREEN)
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Highlight {
    None,
    Match,
    Current,
}

/// Highlight of the cell at `p`. Cells arrive in grid order, so `idx` only moves forward: O(cells + matches) per frame.
fn search_highlight(
    visible: &[alacritty_terminal::term::search::Match],
    current: Option<&alacritty_terminal::term::search::Match>,
    p: Point,
    idx: &mut usize,
) -> Highlight {
    while visible.get(*idx).is_some_and(|m| *m.end() < p) {
        *idx += 1;
    }
    match visible.get(*idx) {
        Some(m) if *m.start() <= p => {
            if current == Some(m) {
                Highlight::Current
            } else {
                Highlight::Match
            }
        }
        _ => Highlight::None,
    }
}

/// Row versions for [`Session::snapshot_into`]: unique across sessions, never 0 (0 = "never filled").
static NEXT_GEN: AtomicU64 = AtomicU64::new(1);

fn next_gen() -> u64 {
    NEXT_GEN.fetch_add(1, Ordering::Relaxed)
}

/// What the session knows about the rows it last handed out (RENDERER_DAMAGE_R1 M4): the current version of each
/// visible row, and the inputs to a row's look that alacritty's damage doesn't cover.
#[derive(Default)]
struct FrameState {
    /// Current content version of each visible row.
    row_gen: Vec<u64>,
    /// Rows that may have changed since the versions were set (scratch for one frame).
    suspect: Vec<bool>,
    cols: usize,
    display_offset: usize,
    alt_screen: bool,
    selection: Option<SelectionRange>,
    hover: Option<LinkKey>,
    find_visible: Vec<Match>,
    find_current: Option<Match>,
}

impl FrameState {
    /// Marks the visible rows between grid lines `top` and `bottom` (inclusive).
    fn suspect_rows(&mut self, top: Line, bottom: Line, display_offset: usize) {
        let offset = i64::try_from(display_offset).unwrap_or(i64::MAX);
        let rows = i64::try_from(self.suspect.len()).unwrap_or(0);
        let first = (i64::from(top.0) + offset).max(0);
        let last = (i64::from(bottom.0) + offset).min(rows - 1);
        for r in first..=last {
            if let Some(s) = usize::try_from(r)
                .ok()
                .and_then(|r| self.suspect.get_mut(r))
            {
                *s = true;
            }
        }
    }
}

/// Everything a row's look depends on besides its cells.
struct RowCtx<'a> {
    palette: &'a Palette,
    colors: &'a Colors,
    selection: Option<SelectionRange>,
    visible: &'a [Match],
    current: Option<&'a Match>,
    hover: Option<&'a LinkKey>,
    display_offset: usize,
    cols: usize,
}

impl<'a> RowCtx<'a> {
    fn new(
        t: &'a Term<Listener>,
        palette: &'a Palette,
        find: Option<&'a search::Find>,
        hover: Option<&'a LinkKey>,
    ) -> RowCtx<'a> {
        let (visible, current) = match find {
            Some(f) => (f.visible.as_slice(), f.current.as_ref()),
            None => (&[][..], None),
        };
        RowCtx {
            palette,
            colors: t.colors(),
            selection: t.selection.as_ref().and_then(|s| s.to_range(t)),
            visible,
            current,
            hover,
            display_offset: t.grid().display_offset(),
            cols: t.columns(),
        }
    }

    /// Fills `line` with visible row `row` (0 = top of the view). Reuses the line's buffers.
    fn fill(&self, t: &Term<Listener>, row: usize, line: &mut SnapshotLine) {
        line.text.clear();
        line.runs.clear();
        line.mark = RowMark::default();
        let palette = self.palette;
        let grid_line = Line(
            i32::try_from(row).unwrap_or(i32::MAX)
                - i32::try_from(self.display_offset).unwrap_or(0),
        );
        let cells = &t.grid()[grid_line];
        // Matches are in grid order: start at the first one that doesn't end before this row.
        let row_start = Point::new(grid_line, Column(0));
        let mut match_idx = self.visible.partition_point(|m| *m.end() < row_start);
        for col in 0..self.cols {
            let cell = &cells[Column(col)];
            // The right half of a wide character is drawn by the character. A leading spacer (the last column, when
            // a wide character wrapped) is kept as the blank it shows: alacritty clears that flag from the next row
            // without damaging this one, so the row must not depend on it.
            if cell.flags.contains(Flags::WIDE_CHAR_SPACER) {
                continue;
            }
            let point = Point::new(grid_line, Column(col));
            let selected = self.selection.is_some_and(|s| s.contains(point));
            let inverse = cell.flags.contains(Flags::INVERSE);
            let mut fg =
                palette.resolve(cell.fg, self.colors, true, cell.flags.contains(Flags::BOLD));
            let mut bg = palette.resolve_bg(cell.bg, self.colors);
            if inverse {
                let b = bg.unwrap_or(palette.background);
                bg = Some(fg);
                fg = b;
            }
            if cell.flags.contains(Flags::DIM) {
                fg = palette::dim(fg);
            }
            if cell.flags.contains(Flags::HIDDEN) {
                fg = bg.unwrap_or(palette.background);
            }
            if !selected {
                match search_highlight(self.visible, self.current, point, &mut match_idx) {
                    Highlight::None => {}
                    Highlight::Match => bg = Some(palette.search_match),
                    Highlight::Current => {
                        bg = Some(palette.search_current);
                        fg = palette.search_current_text;
                    }
                }
            }
            let ch = if cell.c == '\0' { ' ' } else { cell.c };
            let start = line.text.len();
            line.text.push(ch);
            if let Some(extra) = cell.zerowidth() {
                if col == 0 {
                    line.mark = marks::cell_mark(cell);
                }
                // Mark sentinels are never drawn (TERM-010).
                for z in extra.iter().filter(|z| !marks::is_sentinel(**z)) {
                    line.text.push(*z);
                }
            }
            let link = cell.hyperlink();
            let link_hover = match (&link, self.hover) {
                (Some(l), Some(h)) => *l == h.0,
                _ => false,
            };
            let len = line.text.len() - start;
            let run = Run {
                len,
                fg,
                bg,
                bold: cell.flags.contains(Flags::BOLD),
                italic: cell.flags.contains(Flags::ITALIC),
                underline: cell.flags.intersects(Flags::ALL_UNDERLINES),
                selected,
                link: link.is_some(),
                link_hover,
            };
            match line.runs.last_mut() {
                Some(last) if last.same_style(&run) => last.len += run.len,
                _ => line.runs.push(run),
            }
        }
    }
}

impl Run {
    fn same_style(&self, o: &Run) -> bool {
        self.fg == o.fg
            && self.bg == o.bg
            && self.bold == o.bold
            && self.italic == o.italic
            && self.underline == o.underline
            && self.selected == o.selected
            && self.link == o.link
            && self.link_hover == o.link_hover
    }
}

impl Snapshot {
    /// Cursor, size and modes (cheap; every frame).
    fn fill_header(&mut self, t: &Term<Listener>) {
        let content = t.renderable_content();
        let mode = content.mode;
        let display_offset = content.display_offset;
        self.cursor =
            alacritty_terminal::term::point_to_viewport(display_offset, content.cursor.point).map(
                |p| Cursor {
                    col: u16::try_from(p.column.0).unwrap_or(u16::MAX),
                    row: u16::try_from(p.line).unwrap_or(u16::MAX),
                    visible: mode.contains(TermMode::SHOW_CURSOR),
                },
            );
        self.cols = u16::try_from(t.columns()).unwrap_or(u16::MAX);
        self.rows = u16::try_from(t.screen_lines()).unwrap_or(u16::MAX);
        self.display_offset = display_offset;
        self.history = t.grid().history_size();
        self.app_cursor = mode.contains(TermMode::APP_CURSOR);
        self.bracketed_paste = mode.contains(TermMode::BRACKETED_PASTE);
        self.alt_screen = mode.contains(TermMode::ALT_SCREEN);
    }
}

impl Session {
    /// Ends the session now, as dropping it would (a user's Disconnect): the PTY's child is hung up, a stream is
    /// closed. The screen and scrollback stay readable; nothing more is read or written. Safe to call twice.
    pub fn shut_down(&self) {
        match &self.io {
            // Ends the I/O thread; dropping the PTY hangs up the child (no orphans, REG-024).
            Io::Pty { sender, io } => {
                let _ = sender.send(Msg::Shutdown);
                // Detach: the thread returns the PTY as it ends and, with no handle left to collect it, drops it.
                if let Ok(mut io) = io.lock() {
                    drop(io.take());
                }
            }
            // Ends both stream threads; the backend's `close` unblocks a pending read.
            Io::Stream(h) => h.shutdown(),
        }
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        self.shut_down();
    }
}

/// Parses `prelude` into the terminal locally (nothing is written to the child or stream).
fn seed(term: &FairMutex<Term<Listener>>, prelude: &[u8]) {
    if prelude.is_empty() {
        return;
    }
    let mut parser: alacritty_terminal::vte::ansi::Processor = Default::default();
    parser.advance(&mut *term.lock(), prelude);
}

/// Bytes that redraw an earlier session's `transcript` ([`Session::transcript`]) followed by a dim `marker` line,
/// for [`Session::spawn_seeded`]. The transcript is reduced to printable text first: every control character except
/// newline and tab is dropped, so nothing in it can act as an escape sequence or make the terminal answer (no
/// replies reach the new session). Trailing blank lines are dropped; the marker is sanitised the same way.
pub fn reconnect_prelude(transcript: &str, marker: &str) -> Vec<u8> {
    fn clean(s: &str) -> String {
        s.chars()
            .filter(|c| !c.is_control() || matches!(c, '\n' | '\t'))
            .collect()
    }
    let text = clean(transcript);
    let mut lines: Vec<&str> = text.split('\n').map(str::trim_end).collect();
    while lines.last().is_some_and(|l| l.is_empty()) {
        lines.pop();
    }
    let mut out = String::with_capacity(text.len() + lines.len() + marker.len() + 16);
    for l in &lines {
        out.push_str(l);
        out.push_str("\r\n");
    }
    let marker = clean(marker).replace(['\n', '\t'], " ");
    out.push_str("\x1b[2m");
    out.push_str(&marker);
    out.push_str("\x1b[0m\r\n");
    out.into_bytes()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SelectKind {
    Simple,
    Word,
    Line,
    Block,
}

fn viewport_point(t: &Term<Listener>, col: u16, row: u16) -> Point {
    let offset = t.grid().display_offset();
    let max_col = t.columns().saturating_sub(1);
    let max_row = t.screen_lines().saturating_sub(1);
    let vp = Point::new(
        usize::from(row).min(max_row),
        Column(usize::from(col).min(max_col)),
    );
    let line = Line(i32::try_from(vp.line).unwrap_or(0) - i32::try_from(offset).unwrap_or(0));
    // Never above the oldest line, even if output pushed the offset past the history (see feed::clamp_display_offset).
    Point::new(line.max(t.topmost_line()), vp.column)
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::sync::mpsc;
    use std::time::{Duration, Instant};

    fn size() -> Size {
        Size {
            cols: 80,
            rows: 24,
            cell_width: 8,
            cell_height: 16,
        }
    }

    fn wait_for(session: &Session, needle: &str) -> bool {
        let p = Palette::default();
        let deadline = Instant::now() + Duration::from_secs(10);
        while Instant::now() < deadline {
            if session
                .snapshot(&p)
                .lines
                .iter()
                .any(|l| l.text.contains(needle))
            {
                return true;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        false
    }

    #[test]
    fn runs_a_program_and_renders_its_output() {
        let cmd = Command {
            program: Some("/bin/sh".into()),
            args: vec!["-c".into(), "printf 'hello-myxterm'; sleep 2".into()],
            ..Default::default()
        };
        let s = Session::spawn(&cmd, size(), |_| {}).expect("spawn");
        assert!(wait_for(&s, "hello-myxterm"));
    }

    /// VAULT-102 F10: a Bitwarden session key never reaches a shell, even if something put it in the env list.
    #[test]
    fn shells_never_get_a_bitwarden_session_key() {
        let cmd = Command {
            program: Some("/bin/sh".into()),
            args: vec![
                "-c".into(),
                "printf 'bw=[%s]' \"$BW_SESSION\"; sleep 2".into(),
            ],
            env: vec![("BW_SESSION".into(), "leaked-session-key".into())],
            ..Default::default()
        };
        let s = Session::spawn(&cmd, size(), |_| {}).expect("spawn");
        assert!(wait_for(&s, "bw=[]"));
    }

    /// TERM-008 / TERM-010 end to end on a real PTY (Unix: the tap parses) or the engine's own loop (Windows).
    #[cfg(unix)]
    #[test]
    fn a_local_shell_gets_marks_links_and_copyable_output() {
        let script = concat!(
            "printf '\\033]133;A\\007$ \\033]133;B\\007make\\r\\n\\033]133;C\\007built ok\\r\\n';",
            "printf '\\033]133;D;2\\007\\033]133;A\\007$ \\033]133;B\\007';",
            "printf 'see \\033]8;;https://example.com/docs\\033\\\\the docs\\033]8;;\\033\\\\ end';",
            "sleep 3"
        );
        let cmd = Command {
            program: Some("/bin/sh".into()),
            args: vec!["-c".into(), script.into()],
            ..Default::default()
        };
        let s = Session::spawn(&cmd, size(), |_| {}).expect("spawn");
        assert!(wait_for(&s, "end"));
        let snap = s.snapshot(&Palette::default());
        // Marks: the failed command's prompt row carries exit 2; sentinels never reach the text.
        let marked: Vec<_> = snap
            .lines
            .iter()
            .filter(|l| l.mark.prompt)
            .map(|l| (l.text.trim_end().to_string(), l.mark.exit))
            .collect();
        assert_eq!(marked[0], ("$ make".into(), Some(ExitStatus::Code(2))));
        assert_eq!(marked.len(), 2);
        assert!(
            snap.lines
                .iter()
                .all(|l| !l.text.chars().any(marks::is_sentinel))
        );
        assert_eq!(s.last_command_output().as_deref(), Some("built ok"));
        // Links: the target is the real URI, under the visible text; runs flag the linked cells.
        let row = snap
            .lines
            .iter()
            .position(|l| l.text.contains("the docs"))
            .expect("row");
        let col = snap.lines[row].text.find("the docs").expect("col");
        let hit = s.link_at(col as u16, row as u16).expect("link");
        assert_eq!(hit.uri, "https://example.com/docs");
        assert_eq!(hit.text, "the docs");
        assert!(s.link_at(0, row as u16).is_none(), "\"see\" isn't linked");
        assert!(snap.lines[row].runs.iter().any(|r| r.link));
        s.set_link_hover(Some(hit.key.clone()));
        let snap = s.snapshot(&Palette::default());
        assert!(snap.lines[row].runs.iter().any(|r| r.link_hover));
        assert_eq!(s.visible_links().len(), 1);
        // Transcript and copy never carry sentinels.
        assert!(!s.transcript().chars().any(marks::is_sentinel));
    }

    /// R1 M4: a synchronized update left open on a local PTY is flushed by the UI's one-shot timer (here: by hand).
    #[cfg(unix)]
    #[test]
    fn an_open_synchronized_update_is_flushed_after_its_deadline() {
        let cmd = Command {
            program: Some("/bin/sh".into()),
            args: vec![
                "-c".into(),
                "printf 'before\\r\\n\\033[?2026hinside-sync'; sleep 5".into(),
            ],
            ..Default::default()
        };
        let s = Session::spawn(&cmd, size(), |_| {}).expect("spawn");
        assert!(wait_for(&s, "before"));
        let deadline = Instant::now() + Duration::from_secs(5);
        let d = loop {
            if let Some(d) = s.sync_deadline() {
                break d;
            }
            assert!(Instant::now() < deadline, "no sync deadline published");
            std::thread::sleep(Duration::from_millis(10));
        };
        std::thread::sleep(d.saturating_duration_since(Instant::now()) + Duration::from_millis(20));
        assert!(s.flush_sync());
        assert!(wait_for(&s, "inside-sync"));
        assert_eq!(s.sync_deadline(), None);
    }

    /// The same on a stream session (built-in SSH, telnet, serial use this path).
    #[test]
    fn a_stream_session_gets_marks_and_links() {
        let (tx, rx) = mpsc::channel::<Vec<u8>>();
        struct Chan(mpsc::Receiver<Vec<u8>>, Vec<u8>);
        impl std::io::Read for Chan {
            fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
                if self.1.is_empty() {
                    match self.0.recv() {
                        Ok(b) => self.1 = b,
                        Err(_) => return Ok(0),
                    }
                }
                let n = self.1.len().min(buf.len());
                buf[..n].copy_from_slice(&self.1[..n]);
                self.1.drain(..n);
                Ok(n)
            }
        }
        let rx = std::sync::Mutex::new(Some(rx));
        let spec = StreamSpec {
            connecting: None,
            connect: Box::new(move || {
                Ok(Stream {
                    reader: Box::new(Chan(rx.lock().unwrap().take().unwrap(), Vec::new())),
                    writer: Box::new(std::io::sink()),
                    control: Arc::new(NoControl),
                    banner: None,
                })
            }),
        };
        let s = Session::spawn_stream(spec, size(), |_| {}).expect("spawn");
        for chunk in [
            &b"\x1b]133;A\x07$ \x1b]13"[..],
            b"3;B\x07ls\r\n\x1b]133;C\x07a\r\n\x1b]133;D;0\x07\x1b]133;A\x07$ ",
            b"\x1b]8;id=1;ssh://db1\x07db1\x1b]8;;\x07 done",
        ] {
            tx.send(chunk.to_vec()).unwrap();
        }
        assert!(wait_for(&s, "done"));
        let snap = s.snapshot(&Palette::default());
        let prompts = snap.lines.iter().filter(|l| l.mark.prompt).count();
        assert_eq!(prompts, 2);
        assert_eq!(s.last_command_output().as_deref(), Some("a"));
        let row = snap
            .lines
            .iter()
            .position(|l| l.text.contains("db1"))
            .unwrap();
        let col = snap.lines[row].text.find("db1").unwrap();
        assert_eq!(
            s.link_at(col as u16, row as u16).map(|h| h.uri).as_deref(),
            Some("ssh://db1")
        );
        assert!(s.links_filtered());
        assert!(s.jump_prompt(true) || snap.history == 0);
    }

    /// A stand-in for an in-band transfer (XFER-101): everything from `{` to `}` (across chunks) is protocol and taken
    /// out; the rest is compacted to the front, like the ZMODEM engine does at a transfer's end.
    #[derive(Default)]
    struct Fence {
        inside: bool,
    }

    impl OutputFilter for Fence {
        fn filter(&mut self, chunk: &mut [u8]) -> usize {
            let mut keep = 0;
            for i in 0..chunk.len() {
                let b = chunk[i];
                match (self.inside, b) {
                    (false, b'{') => self.inside = true,
                    (true, b'}') => self.inside = false,
                    (true, _) => {}
                    (false, _) => {
                        chunk[keep] = b;
                        keep += 1;
                    }
                }
            }
            keep
        }
    }

    /// Output with a "transfer" in the middle that carries OSC 133 / OSC 8 bytes of its own: none of them may reach
    /// the OSC filter or the grid; the link before it and the prompt after it must.
    const FENCED: &[u8] = b"pre \x1b]8;;http://a.example/\x07L1\x1b]8;;\x07 {\x1b]133;A\x07\x1b]8;;http://evil.example/\x07EVIL\x1b]133;D;1\x07} post\x1b]133;A\x07$ done";

    fn check_fenced(s: &Session) {
        assert!(wait_for(s, "done"));
        let snap = s.snapshot(&Palette::default());
        let all: String = snap.lines.iter().map(|l| l.text.as_str()).collect();
        assert!(!all.contains("EVIL"), "{all}");
        assert!(all.contains("pre L1  post$ done"), "{all}");
        assert_eq!(snap.lines.iter().filter(|l| l.mark.prompt).count(), 1);
        assert!(snap.lines.iter().all(|l| l.mark.exit.is_none()));
        let row = snap
            .lines
            .iter()
            .position(|l| l.text.contains("post"))
            .unwrap();
        let text = &snap.lines[row].text;
        let at = |needle: &str| {
            s.link_at(text.find(needle).unwrap() as u16, row as u16)
                .map(|h| h.uri)
        };
        assert_eq!(at("L1").as_deref(), Some("http://a.example/"));
        assert_eq!(at("post"), None, "a link opened inside the transfer leaked");
    }

    /// XFER-101 + TERM-008/010 on a stream session: the transfer filter sees raw bytes first, the OSC filter only
    /// what it leaves, and both resume after the transfer.
    #[test]
    fn a_stream_transfer_hides_its_bytes_from_the_osc_filter() {
        let (tx, rx) = mpsc::channel::<Vec<u8>>();
        struct Chan(mpsc::Receiver<Vec<u8>>, Vec<u8>);
        impl std::io::Read for Chan {
            fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
                if self.1.is_empty() {
                    match self.0.recv() {
                        Ok(b) => self.1 = b,
                        Err(_) => return Ok(0),
                    }
                }
                let n = self.1.len().min(buf.len());
                buf[..n].copy_from_slice(&self.1[..n]);
                self.1.drain(..n);
                Ok(n)
            }
        }
        let rx = std::sync::Mutex::new(Some(rx));
        let spec = StreamSpec {
            connecting: None,
            connect: Box::new(move || {
                Ok(Stream {
                    reader: Box::new(Chan(rx.lock().unwrap().take().unwrap(), Vec::new())),
                    writer: Box::new(std::io::sink()),
                    control: Arc::new(NoControl),
                    banner: None,
                })
            }),
        };
        let s = Session::spawn_stream(spec, size(), |_| {}).expect("spawn");
        s.set_output_filter(Some(Box::new(Fence::default())))
            .expect("filter");
        // Split everywhere that matters: inside the transfer's own OSCs and right at its edges.
        for chunk in FENCED.chunks(7) {
            tx.send(chunk.to_vec()).unwrap();
        }
        check_fenced(&s);
    }

    /// The same through the PTY tap (local shells on Unix): transfer filter, then the session's own OSC filter.
    #[cfg(unix)]
    #[test]
    fn a_pty_transfer_hides_its_bytes_from_the_osc_filter() {
        let mut script = String::from("read x; printf '");
        for b in FENCED {
            script += &format!("\\{:03o}", b);
        }
        script.push('\'');
        let cmd = Command {
            program: Some("/bin/sh".into()),
            args: vec!["-c".into(), script],
            ..Default::default()
        };
        let s = Session::spawn(&cmd, size(), |_| {}).expect("spawn");
        s.set_output_filter(Some(Box::new(Fence::default())))
            .expect("filter");
        // The filter is in place before the shell prints anything (it waits for this line).
        s.write(b"\r".to_vec());
        check_fenced(&s);
    }

    #[test]
    fn input_reaches_the_child_and_echo_comes_back() {
        let cmd = Command {
            program: Some("/bin/cat".into()),
            ..Default::default()
        };
        let s = Session::spawn(&cmd, size(), |_| {}).expect("spawn");
        s.write(b"typed-text\r".to_vec());
        assert!(wait_for(&s, "typed-text"));
    }

    #[test]
    fn colours_are_resolved_into_runs() {
        let cmd = Command {
            program: Some("/bin/sh".into()),
            args: vec![
                "-c".into(),
                "printf '\\033[31mRED\\033[0m plain'; sleep 2".into(),
            ],
            ..Default::default()
        };
        let s = Session::spawn(&cmd, size(), |_| {}).expect("spawn");
        assert!(wait_for(&s, "RED plain"));
        let p = Palette::default();
        let snap = s.snapshot(&p);
        let line = snap
            .lines
            .iter()
            .find(|l| l.text.contains("RED"))
            .expect("line");
        assert_eq!(line.runs[0].fg, p.ansi[1], "first run is ANSI red");
        assert_ne!(line.runs[1].fg, p.ansi[1], "reset after RED");
    }

    /// A user's Disconnect: the child is hung up at once, the screen stays readable, a second call is harmless.
    #[cfg(unix)]
    #[test]
    fn shut_down_ends_the_child_and_keeps_the_screen() {
        let cmd = Command {
            program: Some("/bin/sh".into()),
            args: vec!["-c".into(), "printf 'pid=%s;' $$; exec sleep 30".into()],
            ..Default::default()
        };
        let s = Session::spawn(&cmd, size(), |_| {}).expect("spawn");
        assert!(wait_for(&s, "pid="));
        let text = s.transcript();
        let pid: String = text
            .split("pid=")
            .nth(1)
            .and_then(|r| r.split(';').next())
            .expect("pid")
            .trim()
            .to_string();
        let alive = |pid: &str| {
            std::process::Command::new("kill")
                .args(["-0", pid])
                .stderr(std::process::Stdio::null())
                .status()
                .is_ok_and(|st| st.success())
        };
        assert!(alive(&pid));
        s.shut_down();
        s.shut_down();
        let deadline = Instant::now() + Duration::from_secs(10);
        while alive(&pid) && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(50));
        }
        assert!(!alive(&pid), "the child is gone after shut_down");
        assert!(s.transcript().contains("pid="), "the screen stays readable");
        s.write(b"ignored".to_vec());
    }

    #[test]
    fn notifies_damage_and_exit() {
        let (tx, rx) = mpsc::channel();
        let cmd = Command {
            program: Some("/bin/sh".into()),
            args: vec!["-c".into(), "printf x".into()],
            ..Default::default()
        };
        let _s = Session::spawn(&cmd, size(), move |n| {
            let _ = tx.send(n);
        })
        .expect("spawn");
        // The child can exit before its output is read (seen on Linux): the engine then reports
        // `Exited` first and drains the PTY into a final `Damage`. Wait for both, in either order.
        let (mut saw_damage, mut saw_exit) = (false, false);
        let deadline = Instant::now() + Duration::from_secs(10);
        while Instant::now() < deadline && !(saw_damage && saw_exit) {
            match rx.recv_timeout(Duration::from_millis(200)) {
                Ok(Notice::Damage) => saw_damage = true,
                Ok(Notice::Exited) => saw_exit = true,
                _ => {}
            }
        }
        assert!(saw_damage, "got a damage notice");
        assert!(saw_exit, "got an exit notice");
    }

    #[test]
    fn osc7_from_the_shell_becomes_a_cwd_notice_and_output_is_unchanged() {
        let (tx, rx) = mpsc::channel();
        let cmd = Command {
            program: Some("/bin/sh".into()),
            args: vec![
                "-c".into(),
                // A bogus report first (traversal), then a real one split across two writes, then visible text.
                "printf '\\033]7;file://h/a/../b\\007'; printf '\\033]7;file://Box1/tmp/my%%20'; \
                 sleep 0.1; printf 'dir\\033\\\\after-osc7'; sleep 2"
                    .into(),
            ],
            ..Default::default()
        };
        let s = Session::spawn(&cmd, size(), move |n| {
            let _ = tx.send(n);
        })
        .expect("spawn");
        let deadline = Instant::now() + Duration::from_secs(10);
        let mut cwds = Vec::new();
        while Instant::now() < deadline && cwds.is_empty() {
            if let Ok(Notice::Cwd) = rx.recv_timeout(Duration::from_millis(200))
                && let Some(wd) = s.take_cwd()
            {
                cwds.push(wd);
            }
        }
        assert_eq!(
            cwds,
            vec![WorkingDir {
                host: "box1".into(),
                path: "/tmp/my dir".into()
            }]
        );
        assert!(
            wait_for(&s, "after-osc7"),
            "the VT parser still sees the bytes"
        );
        let snap = s.snapshot(&Palette::default());
        assert!(
            !snap.lines.iter().any(|l| l.text.contains("file://")),
            "OSC 7 is not printed"
        );
    }

    /// TERM-014 / REG-029: a password typed at a prompt that turned echo off never reaches the output tee (which is
    /// all session logging sees); the prompt and what follows do.
    #[test]
    fn a_no_echo_password_never_reaches_the_output_tee() {
        let cmd = Command {
            program: Some("/bin/sh".into()),
            args: vec![
                "-c".into(),
                "stty -echo; printf 'Password: '; read pw; stty echo; printf '\\ngot %s chars\\n' \"${#pw}\"; sleep 2"
                    .into(),
            ],
            ..Default::default()
        };
        let s = Session::spawn(&cmd, size(), |_| {}).expect("spawn");
        let seen = Arc::new(Mutex::new(Vec::new()));
        let s2 = seen.clone();
        s.set_output_sink(Some(Box::new(move |b: &[u8]| {
            s2.lock().expect("seen").extend_from_slice(b)
        })))
        .expect("PTY output can be observed on Unix");
        assert!(wait_for(&s, "Password:"));
        s.write(b"hunter2-s3cret\r".to_vec());
        assert!(wait_for(&s, "got 14 chars"));
        let deadline = Instant::now() + Duration::from_secs(10);
        while Instant::now() < deadline
            && !String::from_utf8_lossy(&seen.lock().expect("seen")).contains("chars")
        {
            std::thread::sleep(Duration::from_millis(20));
        }
        let logged = String::from_utf8_lossy(&seen.lock().expect("seen")).into_owned();
        assert!(logged.contains("got 14 chars"), "{logged:?}");
        assert!(!logged.contains("hunter2"), "secret in the tee: {logged:?}");
        assert!(!s.transcript().contains("hunter2"));
    }

    /// TERM-014 "lock input on failure": while the lock is set, typed bytes and pastes never reach the PTY.
    #[test]
    fn the_input_lock_keeps_every_byte_from_the_pty() {
        let cmd = Command {
            program: Some("/bin/cat".into()),
            ..Default::default()
        };
        let s = Session::spawn(&cmd, size(), |_| {}).expect("spawn");
        let lock = s.input_lock();
        lock.store(true, Ordering::Release);
        s.write(b"locked-typing\r".to_vec());
        s.paste("locked-paste\n");
        std::thread::sleep(Duration::from_millis(300));
        lock.store(false, Ordering::Release);
        s.write(b"unlocked\r".to_vec());
        assert!(wait_for(&s, "unlocked"));
        assert!(!s.transcript().contains("locked-"), "{}", s.transcript());
    }

    #[test]
    fn resize_changes_the_grid() {
        let cmd = Command {
            program: Some("/bin/cat".into()),
            ..Default::default()
        };
        let mut s = Session::spawn(&cmd, size(), |_| {}).expect("spawn");
        s.resize(Size {
            cols: 100,
            rows: 30,
            cell_width: 8,
            cell_height: 16,
        });
        let snap = s.snapshot(&Palette::default());
        assert_eq!((snap.cols, snap.rows), (100, 30));
    }

    #[test]
    fn selection_copies_text() {
        let cmd = Command {
            program: Some("/bin/sh".into()),
            args: vec!["-c".into(), "printf 'copy-me please'; sleep 2".into()],
            ..Default::default()
        };
        let s = Session::spawn(&cmd, size(), |_| {}).expect("spawn");
        assert!(wait_for(&s, "copy-me"));
        s.selection_start(0, 0, SelectKind::Simple);
        s.selection_update(6, 0);
        assert_eq!(s.selection_text().as_deref(), Some("copy-me"));
    }

    #[test]
    fn a_pty_exit_reports_the_exit_code() {
        let (tx, rx) = mpsc::channel();
        let cmd = Command {
            program: Some("/bin/sh".into()),
            args: vec!["-c".into(), "exit 3".into()],
            ..Default::default()
        };
        let s = Session::spawn(&cmd, size(), move |n| {
            let _ = tx.send(n);
        })
        .expect("spawn");
        let deadline = Instant::now() + Duration::from_secs(10);
        while Instant::now() < deadline && s.exit_reason().is_none() {
            let _ = rx.recv_timeout(Duration::from_millis(100));
        }
        assert_eq!(s.exit_reason().as_deref(), Some("exit code 3"));
    }

    #[test]
    fn prelude_is_printable_text_with_a_dim_marker() {
        // ESC, BEL and other controls from the transcript can never become sequences in the new session.
        let p = reconnect_prelude(
            "ok line\n\x1b]52;c;ZXZpbA==\x07bad\x1b[2J\n\tindented   \n\n\n",
            "— reconnected 14:03 —\x1b[31m",
        );
        let text = String::from_utf8(p).expect("utf-8");
        assert_eq!(
            text,
            "ok line\r\n]52;c;ZXZpbA==bad[2J\r\n\tindented\r\n\x1b[2m— reconnected 14:03 —[31m\x1b[0m\r\n"
        );
        assert_eq!(text.matches('\x1b').count(), 2, "only the marker's own SGR");
        assert_eq!(
            reconnect_prelude("", "m"),
            b"\x1b[2mm\x1b[0m\r\n".to_vec(),
            "an empty transcript is just the marker"
        );
    }

    #[test]
    fn a_seeded_session_shows_the_old_transcript_then_the_new_output() {
        let old = sh(r"printf 'before-drop one\nbefore-drop two\n'", size());
        assert!(wait_for(&old, "before-drop two"));
        let transcript = old.transcript();
        assert!(
            transcript.contains("before-drop one\nbefore-drop two"),
            "{transcript:?}"
        );
        let prelude = reconnect_prelude(&transcript, "-- reconnected --");
        let cmd = Command {
            program: Some("/bin/sh".into()),
            args: vec!["-c".into(), "printf 'after-reconnect'; sleep 5".into()],
            ..Default::default()
        };
        let new = Session::spawn_seeded(&cmd, size(), &prelude, |_| {}).expect("spawn");
        assert!(wait_for(&new, "after-reconnect"));
        let lines: Vec<String> = new
            .snapshot(&Palette::default())
            .lines
            .into_iter()
            .map(|l| l.text.trim_end().to_string())
            .collect();
        let at = |needle: &str| {
            lines
                .iter()
                .position(|l| l.contains(needle))
                .unwrap_or_else(|| panic!("{needle} missing: {lines:?}"))
        };
        assert!(at("before-drop one") < at("before-drop two"));
        assert!(at("before-drop two") < at("-- reconnected --"));
        assert!(at("-- reconnected --") < at("after-reconnect"));
        // The marker is drawn dim.
        let p = Palette::default();
        let marker = &new.snapshot(&p).lines[at("-- reconnected --")];
        assert_ne!(marker.runs[0].fg, p.foreground, "{:?}", marker.runs);
    }

    fn sh(script: &str, size: Size) -> Session {
        let cmd = Command {
            program: Some("/bin/sh".into()),
            args: vec!["-c".into(), format!("{script}; sleep 5")],
            ..Default::default()
        };
        Session::spawn(&cmd, size, |_| {}).expect("spawn")
    }

    fn texts(s: &Session, r: &SearchResults) -> Vec<String> {
        r.matches.iter().map(|m| s.match_text(m)).collect()
    }

    const PLAIN: SearchOptions = SearchOptions {
        case_sensitive: false,
        regex: false,
    };
    const REGEX: SearchOptions = SearchOptions {
        case_sensitive: false,
        regex: true,
    };

    #[test]
    fn search_is_case_insensitive_unless_asked() {
        let s = sh("printf 'Error error ERROR end'", size());
        assert!(wait_for(&s, "end"));
        let any = s.search("error", PLAIN).expect("search");
        assert_eq!(
            texts(&s, &any),
            ["ERROR", "error", "Error"],
            "newest (rightmost) first"
        );
        let exact = SearchOptions {
            case_sensitive: true,
            ..PLAIN
        };
        assert_eq!(
            texts(&s, &s.search("error", exact).expect("search")),
            ["error"]
        );
        assert_eq!(
            texts(&s, &s.search("ERROR", exact).expect("search")),
            ["ERROR"]
        );
        // Upper case in the query doesn't silently switch to case-sensitive (no hidden smart-case).
        assert_eq!(s.search("ERROR", PLAIN).expect("search").matches.len(), 3);
    }

    #[test]
    fn search_regex_and_literal_modes() {
        let s = sh("printf 'id=42 id=7 id=x a.c abc end'", size());
        assert!(wait_for(&s, "end"));
        assert_eq!(
            texts(&s, &s.search(r"id=\d+", REGEX).expect("search")),
            ["id=7", "id=42"]
        );
        assert!(
            s.search(r"id=\d+", PLAIN)
                .expect("search")
                .matches
                .is_empty(),
            "literal mode doesn't interpret the regex"
        );
        // "." is literal unless regex mode is on.
        assert_eq!(texts(&s, &s.search("a.c", PLAIN).expect("search")), ["a.c"]);
        assert_eq!(s.search("a.c", REGEX).expect("search").matches.len(), 2);
        assert!(matches!(
            s.search("(", REGEX),
            Err(SearchError::InvalidRegex(_))
        ));
        assert_eq!(s.search("", PLAIN), Err(SearchError::Empty));
    }

    #[test]
    fn search_spans_soft_wraps_but_not_newlines() {
        let narrow = Size { cols: 20, ..size() };
        // 16 x's then HELLOWORLD: the word wraps after "HELL" at column 20.
        let s = sh(
            r"printf 'xxxxxxxxxxxxxxxxHELLOWORLD\nHELLO\nWORLD\nend'",
            narrow,
        );
        assert!(wait_for(&s, "end"));
        let r = s.search("helloworld", PLAIN).expect("search");
        assert_eq!(
            r.matches.len(),
            1,
            "the hard newline between HELLO and WORLD isn't crossed"
        );
        let m = r.matches[0];
        assert_eq!((m.start.line, m.start.col), (0, 16));
        assert_eq!((m.end.line, m.end.col), (1, 5));
        assert_eq!(s.match_text(&m), "HELLOWORLD");
    }

    #[test]
    fn search_reaches_scrollback_and_find_scrolls_to_it() {
        let s = sh(
            r"printf 'needle-one\n'; i=0; while [ $i -lt 100 ]; do echo filler $i; i=$((i+1)); done; printf 'needle-two\nend'",
            size(),
        );
        assert!(wait_for(&s, "end"));
        let r = s.search("needle", PLAIN).expect("search");
        assert_eq!(r.matches.len(), 2);
        assert!(
            r.matches[1].start.line < 0,
            "the older match is in scrollback"
        );

        let status = s.find("needle", PLAIN).expect("find");
        assert_eq!(
            (status.current, status.total, status.capped),
            (Some(1), 2, false)
        );
        assert_eq!(
            s.snapshot(&Palette::default()).display_offset,
            0,
            "the newest match is on screen"
        );
        let older = s.find_step(true).expect("active");
        assert_eq!(older.current, Some(2));
        let snap = s.snapshot(&Palette::default());
        assert!(snap.display_offset > 0, "scrolled back to the older match");
        assert!(snap.lines.iter().any(|l| l.text.contains("needle-one")));
        assert_eq!(
            s.find_step(true).expect("active").current,
            Some(1),
            "wraps around"
        );
        assert_eq!(
            s.find_step(false).expect("active").current,
            Some(2),
            "and back"
        );
        s.find_clear();
        assert!(!s.find_active());
        assert_eq!(s.find_step(true), None);
    }

    #[test]
    fn find_highlights_matches_and_emphasises_the_current_one() {
        let s = sh("printf 'abc xx abc yy abc end'", size());
        assert!(wait_for(&s, "end"));
        let p = Palette::default();
        s.find("abc", PLAIN).expect("find");
        let snap = s.snapshot(&p);
        let line = snap
            .lines
            .iter()
            .find(|l| l.text.contains("abc"))
            .expect("line");
        let current = line
            .runs
            .iter()
            .filter(|r| r.bg == Some(p.search_current))
            .count();
        let others = line
            .runs
            .iter()
            .filter(|r| r.bg == Some(p.search_match))
            .count();
        assert_eq!((current, others), (1, 2), "{:?}", line.runs);
        // The current match is the newest (rightmost) one, drawn in the current-match text colour.
        let yy = line.text.rfind("yy").expect("yy");
        let mut byte = 0;
        for run in &line.runs {
            if run.bg == Some(p.search_current) {
                assert_eq!(&line.text[byte..byte + run.len], "abc");
                assert_eq!(run.fg, p.search_current_text);
                assert!(byte > yy);
            }
            byte += run.len;
        }
        s.find_clear();
        let snap = s.snapshot(&p);
        let line = snap
            .lines
            .iter()
            .find(|l| l.text.contains("abc"))
            .expect("line");
        assert!(
            line.runs.iter().all(|r| r.bg.is_none()),
            "highlights end with the find"
        );
    }

    #[test]
    fn match_count_is_capped() {
        let s = sh(
            "i=0; while [ $i -lt 1200 ]; do printf 'ab '; i=$((i+1)); done; printf end",
            size(),
        );
        assert!(wait_for(&s, "end"));
        let r = s.search("ab", PLAIN).expect("search");
        assert!(r.capped);
        assert_eq!(r.matches.len(), MAX_MATCHES);
        let st = s.find("ab", PLAIN).expect("find");
        assert_eq!(
            (st.current, st.total, st.capped),
            (Some(1), MAX_MATCHES, true)
        );
    }

    #[test]
    fn find_never_changes_the_grid_size() {
        let s = sh(
            "i=0; while [ $i -lt 60 ]; do echo row $i; i=$((i+1)); done; printf end",
            size(),
        );
        assert!(wait_for(&s, "end"));
        let grid = |s: &Session| {
            let snap = s.snapshot(&Palette::default());
            (s.size(), snap.cols, snap.rows)
        };
        let before = grid(&s);
        s.find("row", PLAIN).expect("find");
        for older in [true, true, false, true] {
            s.find_step(older);
        }
        assert_eq!(grid(&s), before, "while the find is active");
        let _ = s.find("(", REGEX);
        s.find_clear();
        assert_eq!(grid(&s), before, "after it ends");
    }

    /// Timing probe for the bounded-work claim; run with `--run-ignored only`. Numbers are printed, not asserted.
    #[test]
    #[ignore = "timing probe"]
    fn search_timing_full_scrollback() {
        let wide = Size {
            cols: 120,
            rows: 40,
            cell_width: 8,
            cell_height: 16,
        };
        let s = sh(
            r#"awk 'BEGIN { for (i = 0; i < 12000; i++) printf "%05d lorem ipsum dolor sit amet consectetur adipiscing elit sed do eiusmod tempor incididunt\n", i; printf "end" }'"#,
            wide,
        );
        assert!(wait_for(&s, "end"));
        eprintln!("history lines: {}", s.snapshot(&Palette::default()).history);
        let t = Instant::now();
        let r = s.search("no-such-text", PLAIN).expect("search");
        eprintln!("full scan, 0 matches: {:?}", t.elapsed());
        assert!(r.matches.is_empty());
        let t = Instant::now();
        let r = s.search("02042", PLAIN).expect("search");
        eprintln!(
            "full scan, rare match: {:?} ({} found)",
            t.elapsed(),
            r.matches.len()
        );
        let t = Instant::now();
        let st = s.find("tempor", PLAIN).expect("find");
        eprintln!("find, capped at {MAX_MATCHES}: {:?} ({st:?})", t.elapsed());
        let t = Instant::now();
        let st = s.find("no-such-text", PLAIN).expect("find");
        eprintln!("find, 0 matches: {:?} ({st:?})", t.elapsed());
        s.find("tempor", PLAIN).expect("find");
        let t = Instant::now();
        let _ = s.snapshot(&Palette::default());
        eprintln!("snapshot with highlights: {:?}", t.elapsed());
        s.find_clear();
        let t = Instant::now();
        let _ = s.snapshot(&Palette::default());
        eprintln!("snapshot without find: {:?}", t.elapsed());
    }
}
