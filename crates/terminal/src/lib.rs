//! MyXterm terminal sessions.
//!
//! A [`Session`] owns one child process on a PTY plus the VT engine that interprets its output. The UI never touches the
//! engine directly: it sends input/resize/scroll/selection requests and reads a [`Snapshot`] of the visible screen.
//! That boundary lets the interim engine (`alacritty_terminal`, ADR-0002) be replaced by our compact grid (ADR-0001)
//! without touching the UI.

#![forbid(unsafe_code)]

mod palette;

pub use palette::Palette;

use alacritty_terminal::event::{Event, EventListener, WindowSize};
use alacritty_terminal::event_loop::{EventLoop, EventLoopSender, Msg};
use alacritty_terminal::grid::{Dimensions, Scroll};
use alacritty_terminal::index::{Column, Line, Point, Side};
use alacritty_terminal::selection::{Selection, SelectionType};
use alacritty_terminal::sync::FairMutex;
use alacritty_terminal::term::cell::Flags;
use alacritty_terminal::term::{Config, Term, TermMode};
use alacritty_terminal::tty;
use std::borrow::Cow;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock};

/// What to run in the session. Arguments are passed as a vector, never through a shell (CLAUDE.md §5).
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
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Notice {
    /// New output arrived; the UI should redraw (coalesce these).
    Damage,
    Title(String),
    Bell,
    /// The child exited (or the PTY closed).
    Exited,
}

type Notify = Arc<dyn Fn(Notice) + Send + Sync>;

#[derive(Clone)]
struct Listener {
    notify: Notify,
    sender: Arc<OnceLock<EventLoopSender>>,
    clipboard: Arc<Mutex<Option<String>>>,
}

impl EventListener for Listener {
    fn send_event(&self, event: Event) {
        match event {
            Event::Wakeup => (self.notify)(Notice::Damage),
            Event::Title(t) => (self.notify)(Notice::Title(t)),
            Event::ResetTitle => (self.notify)(Notice::Title(String::new())),
            Event::Bell => (self.notify)(Notice::Bell),
            Event::Exit | Event::ChildExit(_) => (self.notify)(Notice::Exited),
            // Replies the terminal must send back to the application (DSR, DA, …).
            Event::PtyWrite(text) => {
                if let Some(s) = self.sender.get() {
                    let _ = s.send(Msg::Input(Cow::Owned(text.into_bytes())));
                }
            }
            // OSC 52 clipboard *writes* from remote programs are held for the UI to confirm; they're never applied silently.
            Event::ClipboardStore(_, text) => {
                if let Ok(mut c) = self.clipboard.lock() {
                    *c = Some(text);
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
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SnapshotLine {
    pub text: String,
    pub runs: Vec<Run>,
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
}

pub struct Session {
    term: Arc<FairMutex<Term<Listener>>>,
    sender: EventLoopSender,
    size: Size,
    clipboard: Arc<Mutex<Option<String>>>,
    _io: std::thread::JoinHandle<(
        EventLoop<tty::Pty, Listener>,
        alacritty_terminal::event_loop::State,
    )>,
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
        let notify: Notify = Arc::new(notify);
        let sender_cell = Arc::new(OnceLock::new());
        let clipboard = Arc::new(Mutex::new(None));
        let listener = Listener {
            notify,
            sender: sender_cell.clone(),
            clipboard: clipboard.clone(),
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
        let config = Config {
            scrolling_history: SCROLLBACK_LINES,
            ..Config::default()
        };
        let term = Arc::new(FairMutex::new(Term::new(config, &size, listener.clone())));
        let event_loop = EventLoop::new(term.clone(), listener, pty, true, false)?;
        let sender = event_loop.channel();
        let _ = sender_cell.set(sender.clone());
        let io = event_loop.spawn();
        Ok(Session {
            term,
            sender,
            size,
            clipboard,
            _io: io,
        })
    }

    /// Writes user input (keystrokes, paste) to the child.
    pub fn write(&self, bytes: impl Into<Cow<'static, [u8]>>) {
        let _ = self.sender.send(Msg::Input(bytes.into()));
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
        let _ = self.sender.send(Msg::Resize(size.window_size()));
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
            .filter(|s| !s.is_empty())
    }

    /// Text a remote program asked to put on the clipboard (OSC 52), if any; the UI decides whether to apply it.
    pub fn take_clipboard_request(&self) -> Option<String> {
        self.clipboard.lock().ok().and_then(|mut c| c.take())
    }

    /// Visible screen as styled lines, resolved against `palette`.
    pub fn snapshot(&self, palette: &Palette) -> Snapshot {
        let t = self.term.lock();
        let content = t.renderable_content();
        let cols = t.columns();
        let rows = t.screen_lines();
        let display_offset = content.display_offset;
        let selection = content.selection;
        let mut lines: Vec<SnapshotLine> = (0..rows).map(|_| SnapshotLine::default()).collect();
        for indexed in content.display_iter {
            let Some(vp) =
                alacritty_terminal::term::point_to_viewport(display_offset, indexed.point)
            else {
                continue;
            };
            let cell = indexed.cell;
            if cell.flags.contains(Flags::WIDE_CHAR_SPACER)
                || cell.flags.contains(Flags::LEADING_WIDE_CHAR_SPACER)
            {
                continue;
            }
            let Some(line) = lines.get_mut(vp.line) else {
                continue;
            };
            let selected = selection.is_some_and(|s| s.contains(indexed.point));
            let inverse = cell.flags.contains(Flags::INVERSE);
            let mut fg = palette.resolve(
                cell.fg,
                content.colors,
                true,
                cell.flags.contains(Flags::BOLD),
            );
            let mut bg = palette.resolve_bg(cell.bg, content.colors);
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
            let ch = if cell.c == '\0' { ' ' } else { cell.c };
            let start = line.text.len();
            line.text.push(ch);
            if let Some(extra) = cell.zerowidth() {
                for z in extra {
                    line.text.push(*z);
                }
            }
            let len = line.text.len() - start;
            let run = Run {
                len,
                fg,
                bg,
                bold: cell.flags.contains(Flags::BOLD),
                italic: cell.flags.contains(Flags::ITALIC),
                underline: cell.flags.intersects(Flags::ALL_UNDERLINES),
                selected,
            };
            match line.runs.last_mut() {
                Some(last)
                    if last.fg == run.fg
                        && last.bg == run.bg
                        && last.bold == run.bold
                        && last.italic == run.italic
                        && last.underline == run.underline
                        && last.selected == run.selected =>
                {
                    last.len += run.len
                }
                _ => line.runs.push(run),
            }
        }
        let mode = content.mode;
        let cursor_point = content.cursor.point;
        let cursor =
            alacritty_terminal::term::point_to_viewport(display_offset, cursor_point).map(|p| {
                Cursor {
                    col: u16::try_from(p.column.0).unwrap_or(u16::MAX),
                    row: u16::try_from(p.line).unwrap_or(u16::MAX),
                    visible: mode.contains(TermMode::SHOW_CURSOR),
                }
            });
        Snapshot {
            lines,
            cursor,
            cols: u16::try_from(cols).unwrap_or(u16::MAX),
            rows: u16::try_from(rows).unwrap_or(u16::MAX),
            display_offset,
            history: t.grid().history_size(),
            app_cursor: mode.contains(TermMode::APP_CURSOR),
            bracketed_paste: mode.contains(TermMode::BRACKETED_PASTE),
            alt_screen: mode.contains(TermMode::ALT_SCREEN),
        }
    }

    pub fn app_cursor(&self) -> bool {
        self.term.lock().mode().contains(TermMode::APP_CURSOR)
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        // Ends the I/O thread; dropping the PTY hangs up the child (no orphans, REG-024).
        let _ = self.sender.send(Msg::Shutdown);
    }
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
    Point::new(line, vp.column)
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
}
