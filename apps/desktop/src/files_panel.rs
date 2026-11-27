//! Files panel (SFTP) for one SSH tab, bound to that tab's host and identity (UI_SPEC §3.5, §5): the binding header
//! always names the host it is bound to, it never follows a nested `ssh` silently, and it shares the terminal's sign-in
//! (no second prompt). Visual language: DES-004 §3.3 (binding header, breadcrumbs, toolbar, columns, 24 px rows).
//!
//! Performance: the list is virtualized (`uniform_list`); sorting and filtering run only when a listing, the sort or the
//! hidden-files toggle changes; nothing animates or polls, so an idle panel costs nothing. All SFTP work runs on the
//! engine's own thread (`myxterm-files`); the UI thread only receives events. Focus moves only on a user action.

use crate::assets::icon;
use crate::connect::SshTarget;
use crate::theme::{self, c, color, size};
use futures::StreamExt;
use gpui::{
    AnyView, App, ClipboardItem, Context, ExternalPaths, FocusHandle, FontWeight, KeyDownEvent,
    MouseButton, MouseDownEvent, PathPromptOptions, ScrollStrategy, SharedString, Task,
    UniformListScrollHandle, Window, canvas, div, prelude::*, px, relative, uniform_list,
};
use myxterm_files::{
    Channels, ConflictChoice, Event, FileEntry, Files, Op, Remote, Verified, join_remote,
    parent_remote,
};
use myxterm_terminal::{WorkingDir, same_host};
use std::cell::Cell;
use std::cmp::Ordering;
use std::collections::VecDeque;
use std::path::PathBuf;
use std::rc::Rc;
use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

const ROW_H: f32 = 24.0;
const HEADER_H: f32 = 36.0;
const BAR_H: f32 = 28.0;
const COLUMNS_H: f32 = 24.0;
const FOOTER_H: f32 = 24.0;
const SIZE_W: f32 = 52.0;
const MODIFIED_W: f32 = 64.0;
const PERMS_W: f32 = 62.0;
const GAP: f32 = 6.0;
/// Row chrome outside the name column: margins, padding, icon, gaps and the three fact columns.
const ROW_FIXED: f32 =
    8.0 + 8.0 + 16.0 + GAP + GAP + SIZE_W + GAP + MODIFIED_W + GAP + PERMS_W + 8.0;
/// Average advance of the 12 px UI font and the 12 px mono font, for the character budgets of ellipsis decisions.
const UI_CHAR_PX: f32 = 6.4;
const MONO_CHAR_PX: f32 = 7.3;
/// Finished/failed transfers kept for the strip (bounded: CLAUDE.md §4).
const HISTORY_CAP: usize = 50;
/// The dock's default width until the first layout measures it.
const DEFAULT_W: f32 = 340.0;

/// Files-list shortcuts per platform (macOS ⌘; Windows/Linux Ctrl, and Alt+arrows for folder moves like Explorer).
/// Matched against [`combo`]; the lead switches these to `platform::key` at merge.
mod keys {
    const MAC: bool = cfg!(target_os = "macos");
    pub const PARENT: &str = if MAC { "cmd-up" } else { "alt-up" };
    pub const OPEN: &str = if MAC { "cmd-down" } else { "alt-down" };
    pub const REFRESH: &str = if MAC { "cmd-r" } else { "ctrl-r" };
    pub const EDIT_PATH: &str = if MAC { "cmd-l" } else { "ctrl-l" };
    pub const NEW_FOLDER: &str = if MAC { "cmd-shift-n" } else { "ctrl-shift-n" };
    pub const TOGGLE_HIDDEN: &str = if MAC { "cmd-shift-." } else { "ctrl-shift-." };
    pub const PERMISSIONS: &str = if MAC { "cmd-i" } else { "ctrl-i" };
    pub const DELETE: &str = if MAC { "cmd-backspace" } else { "delete" };
    pub const REFRESH_CAPS: &[&str] = if MAC { &["⌘", "R"] } else { &["Ctrl", "R"] };
    pub const PARENT_CAPS: &[&str] = if MAC {
        &["⌘", "↑"]
    } else {
        &["Alt", "↑"]
    };
    pub const EDIT_PATH_CAPS: &[&str] = if MAC { &["⌘", "L"] } else { &["Ctrl", "L"] };
    pub const NEW_FOLDER_CAPS: &[&str] = if MAC {
        &["⇧", "⌘", "N"]
    } else {
        &["Ctrl", "Shift", "N"]
    };
    pub const TOGGLE_HIDDEN_CAPS: &[&str] = if MAC {
        &["⇧", "⌘", "."]
    } else {
        &["Ctrl", "Shift", "."]
    };
    /// Word-wise caret moves and deletes in text fields: ⌥ on macOS, Ctrl elsewhere.
    pub fn word(m: &gpui::Modifiers) -> bool {
        if MAC { m.alt } else { m.control }
    }
    /// Line-wise (to start / end) caret moves and deletes: ⌘ on macOS only.
    pub fn line(m: &gpui::Modifiers) -> bool {
        MAC && m.platform
    }
}

/// A keystroke as `ctrl-alt-shift-cmd-key` (only the modifiers that are down), for matching [`keys`].
fn combo(k: &gpui::Keystroke) -> String {
    let m = &k.modifiers;
    // ⇧. arrives as ">" on some layouts: fold it back so one binding string matches.
    let (key, shift) = match k.key.as_str() {
        ">" => (".", true),
        other => (other, m.shift),
    };
    let mut s = String::with_capacity(24);
    for (on, name) in [
        (m.control, "ctrl-"),
        (m.alt, "alt-"),
        (m.platform, "cmd-"),
        (shift, "shift-"),
    ] {
        if on {
            s.push_str(name);
        }
    }
    // Canonical order used by the constants: cmd/ctrl/alt first, then shift.
    s.push_str(key);
    s
}

#[derive(Debug, Clone, PartialEq)]
enum Conn {
    Starting,
    Waiting,
    Ready,
    Unavailable(String),
    /// The server has no SFTP (switch, router, firewall): a calm state, not an error.
    NoSftp(String),
    /// Files can't run for this tab on this platform/setup at all (no reconnect offered).
    Unsupported(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SortKey {
    Name,
    Size,
    Modified,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Sort {
    key: SortKey,
    ascending: bool,
}

/// What the in-flight listing request was for, so its answer is handled right.
#[derive(Debug, Clone, PartialEq)]
enum Pending {
    Browse,
    /// Same folder again: keep the selection.
    Refresh,
    /// A symlink was opened: a folder is entered, a file is downloaded.
    OpenLink,
}

#[derive(Debug, Clone)]
struct Transfer {
    id: u64,
    name: String,
    upload: bool,
    /// Upload: the remote folder (refreshed when the last upload into it ends).
    remote_dir: String,
    done: u64,
    total: u64,
    /// Transfers started together share a batch ("apply to all").
    batch: u64,
}

/// A transfer waiting for the user's answer: its target already exists (XFER-102).
#[derive(Debug, Clone, PartialEq)]
struct ConflictCard {
    id: u64,
    name: String,
    upload: bool,
    target: String,
    local: (u64, Option<u32>),
    remote: (u64, Option<u32>),
}

#[derive(Debug, Clone, PartialEq)]
enum Outcome {
    /// Where it landed, and what was verified ("SHA-256 verified", "size verified").
    Done(String, String),
    Failed(String),
    /// The target existed and was kept.
    Skipped(String),
    Cancelled,
}

/// What the strip says about a finished transfer's verification (XFER-002).
fn check_label(v: &Verified) -> String {
    match v {
        Verified::Size {
            checksum_unavailable: Some(why),
        } => format!("size verified (no checksum: {why})"),
        other => other.label().to_string(),
    }
}

#[derive(Debug, Clone)]
struct Finished {
    name: String,
    upload: bool,
    outcome: Outcome,
}

/// A minimal single-line text field (path bar, new-folder name): caret, editing keys, paste. No selection.
struct Field {
    text: String,
    caret: usize,
    focus: FocusHandle,
}

enum FieldKey {
    Edited,
    Submit,
    Cancel,
    Ignored,
}

impl Field {
    fn new(text: String, focus: FocusHandle) -> Field {
        let caret = text.len();
        Field { text, caret, focus }
    }

    fn prev(&self) -> usize {
        self.text[..self.caret]
            .chars()
            .next_back()
            .map_or(0, |ch| self.caret - ch.len_utf8())
    }

    fn next(&self) -> usize {
        self.text[self.caret..]
            .chars()
            .next()
            .map_or(self.text.len(), |ch| self.caret + ch.len_utf8())
    }

    /// Start of the previous word (path separators, spaces and punctuation end a word).
    fn prev_word(&self) -> usize {
        let sep = |ch: char| !ch.is_alphanumeric();
        let before = &self.text[..self.caret];
        let trimmed = before.trim_end_matches(sep);
        trimmed
            .char_indices()
            .rev()
            .find(|&(_, ch)| sep(ch))
            .map_or(0, |(i, ch)| i + ch.len_utf8())
    }

    /// End of the next word.
    fn next_word(&self) -> usize {
        let sep = |ch: char| !ch.is_alphanumeric();
        let after = &self.text[self.caret..];
        let skipped = after.len() - after.trim_start_matches(sep).len();
        after[skipped..]
            .char_indices()
            .find(|&(_, ch)| sep(ch))
            .map_or(self.text.len(), |(i, _)| self.caret + skipped + i)
    }

    fn insert(&mut self, s: &str) {
        let clean: String = s.chars().filter(|ch| !ch.is_control()).collect();
        self.text.insert_str(self.caret, &clean);
        self.caret += clean.len();
    }

    fn key(&mut self, ev: &KeyDownEvent) -> FieldKey {
        let k = &ev.keystroke;
        let m = &k.modifiers;
        match k.key.as_str() {
            "enter" => return FieldKey::Submit,
            "escape" => return FieldKey::Cancel,
            "left" if keys::line(m) => self.caret = 0,
            "right" if keys::line(m) => self.caret = self.text.len(),
            "left" if keys::word(m) => self.caret = self.prev_word(),
            "right" if keys::word(m) => self.caret = self.next_word(),
            "left" => self.caret = self.prev(),
            "right" => self.caret = self.next(),
            "home" | "up" => self.caret = 0,
            "end" | "down" => self.caret = self.text.len(),
            "backspace" if keys::line(m) => {
                self.text.replace_range(..self.caret, "");
                self.caret = 0;
            }
            "backspace" if keys::word(m) => {
                let p = self.prev_word();
                self.text.replace_range(p..self.caret, "");
                self.caret = p;
            }
            "backspace" => {
                let p = self.prev();
                self.text.replace_range(p..self.caret, "");
                self.caret = p;
            }
            "delete" => {
                let n = self.next();
                self.text.replace_range(self.caret..n, "");
            }
            _ if !m.platform && !m.control => match k.key_char.as_deref() {
                Some(ch) if !ch.chars().any(char::is_control) => self.insert(ch),
                _ => return FieldKey::Ignored,
            },
            _ => return FieldKey::Ignored,
        }
        FieldKey::Edited
    }

    /// The text with a caret glyph, windowed so the caret stays visible within `cols` columns.
    fn display(&self, focused: bool, cols: usize) -> String {
        caret_display(&self.text, self.caret, focused, cols)
    }
}

/// `text` with a caret glyph at byte `caret`; when the text before the caret doesn't fit in `cols`, its tail is shown
/// after an ellipsis so the caret stays visible.
fn caret_display(text: &str, caret: usize, focused: bool, cols: usize) -> String {
    if !focused {
        return text.to_string();
    }
    let (before, after) = text.split_at(caret.min(text.len()));
    let cols = cols.max(4);
    if before.width() + 1 < cols {
        return format!("{before}▏{after}");
    }
    format!("…{}▏", tail_cols(before, cols - 2))
}

/// The last `cols` display columns of `s`.
fn tail_cols(s: &str, cols: usize) -> &str {
    let mut used = 0;
    let mut start = s.len();
    for (i, ch) in s.char_indices().rev() {
        let w = ch.width().unwrap_or(0);
        if used + w > cols {
            break;
        }
        used += w;
        start = i;
    }
    &s[start..]
}

/// How the panel reaches its bound host: always through the terminal's own connection.
#[derive(Clone)]
enum Source {
    /// The system ssh tab's control master.
    System(Remote),
    /// New channels on the built-in engine tab's connection (SSH-013).
    Engine(std::sync::Arc<dyn Channels>),
}

pub struct FilesPanel {
    source: Option<Source>,
    /// SFTP was up at least once (a later loss keeps the dock open to show it: files_auto).
    ever_ready: bool,
    client: Option<Files>,
    label: String,
    environment: Option<String>,
    conn: Conn,
    home: String,
    path: String,
    entries: Vec<FileEntry>,
    /// Indices into `entries`, filtered (hidden files) and sorted; rebuilt only when those inputs change.
    view: Vec<usize>,
    hidden_count: usize,
    sort: Sort,
    show_hidden: bool,
    generation: u64,
    loading: bool,
    pending: Pending,
    requested: String,
    /// A failed listing: (path, message). The previous listing stays in `entries`.
    error: Option<(String, String)>,
    /// A non-blocking message (a failed new folder, "this is a file"), dismissable.
    notice: Option<String>,
    /// Index into `view`.
    selected: Option<usize>,
    reselect: Option<String>,
    list_focus: FocusHandle,
    scroll: UniformListScrollHandle,
    path_field: Option<Field>,
    new_folder: Option<Field>,
    active: Vec<Transfer>,
    history: VecDeque<Finished>,
    /// Questions about existing targets, oldest first (the engine asks one at a time; bounded by `active`).
    conflicts: Vec<ConflictCard>,
    /// "Apply to all in this batch" on the shown conflict card.
    apply_all: bool,
    /// Verify transfers by SHA-256 too (off: size + mtime).
    checksum: bool,
    next_batch: u64,
    /// Names of the bound host: the session's host and what `hostname` prints there (OSC 7 matching, SFTP-003).
    bound_hosts: Vec<String>,
    /// The host as the session names it (alias, name or IP).
    target_host: String,
    /// Follow the terminal's folder (OSC 7) while the terminal is on the bound host. Off by default.
    follow: bool,
    /// The pane's last OSC 7 report.
    term_cwd: Option<WorkingDir>,
    /// Inline rename (F2): the entry being renamed and the field.
    rename: Option<(String, Field)>,
    /// Delete confirmation for the selected entry.
    confirm_delete: Option<DeleteConfirm>,
    /// Permissions dialog for the selected entry.
    chmod: Option<Chmod>,
    /// chmod waiting for confirmation (old → new mode).
    confirm_chmod: Option<ChmodConfirm>,
    /// Request counter for delete counts (separate from listing generations: minor 13).
    count_gen: u64,
    /// Keyboard state of the card that owns the keyboard (conflict, delete, chmod).
    nav: CardNav,
    width: Rc<Cell<f32>>,
    _task: Task<()>,
}

/// "Delete … ?" for one entry. Folders are deleted only after the count is known and the button names it.
#[derive(Debug, Clone, PartialEq)]
struct DeleteConfirm {
    name: String,
    is_dir: bool,
    generation: u64,
    /// `None` while counting; `(items, truncated)` once known.
    count: Option<(u64, bool)>,
}

/// "Change permissions of … from 644 to 755?" (Fable R1 B3: chmod is confirmed like delete).
#[derive(Debug, Clone, PartialEq)]
struct ChmodConfirm {
    name: String,
    old: u32,
    new: u32,
}

/// A button on a confirmation or conflict card.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CardAction {
    Skip,
    Rename,
    NewerOnly,
    Overwrite,
    Delete,
    ChmodApply,
    Cancel,
}

impl CardAction {
    /// Replaces or removes something on the server: on PROD it needs a second, deliberate press.
    fn destructive(self) -> bool {
        matches!(
            self,
            CardAction::Overwrite | CardAction::Delete | CardAction::ChmodApply
        )
    }
}

/// Which card currently owns the keyboard (one at a time: a pending delete or chmod first, then the oldest conflict).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CardId {
    Conflict(u64),
    Delete(u64),
    Chmod,
}

/// The card's buttons in Tab order; the first is the safe one (Escape presses it too).
fn card_actions(id: CardId) -> &'static [CardAction] {
    match id {
        CardId::Conflict(_) => &[
            CardAction::Skip,
            CardAction::Rename,
            CardAction::NewerOnly,
            CardAction::Overwrite,
        ],
        CardId::Delete(_) => &[CardAction::Cancel, CardAction::Delete],
        CardId::Chmod => &[CardAction::Cancel, CardAction::ChmodApply],
    }
}

/// The safe default is selected so Enter never destroys anything; on PROD nothing is selected (no Enter default).
fn default_selection(prod: bool) -> Option<usize> {
    (!prod).then_some(0)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum NavKey {
    Move(isize),
    Press,
    Cancel,
    ToggleAll,
    Ignored,
}

/// Keys on a focused card: Tab / Shift-Tab / arrows move between buttons, Enter or Space press the selected one,
/// Escape takes the safe way out, A toggles "apply to all".
fn nav_key(key: &str, shift: bool) -> NavKey {
    match key {
        "tab" if shift => NavKey::Move(-1),
        "tab" | "right" | "down" => NavKey::Move(1),
        "left" | "up" => NavKey::Move(-1),
        "enter" | "space" => NavKey::Press,
        "escape" => NavKey::Cancel,
        "a" => NavKey::ToggleAll,
        _ => NavKey::Ignored,
    }
}

/// Moves a selection over `n` buttons, wrapping; from "nothing selected" forward lands on the first, back on the last.
fn move_selection(selected: Option<usize>, delta: isize, n: usize) -> Option<usize> {
    if n == 0 {
        return None;
    }
    let n = n as isize;
    let next = match selected {
        Some(i) => (i as isize + delta).rem_euclid(n),
        None if delta > 0 => 0,
        None => n - 1,
    };
    Some(next as usize)
}

/// What pressing `action` does: on PROD a destructive button arms first and acts on the second press (B3).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PressOutcome {
    Arm,
    Execute,
}

fn press_outcome(action: CardAction, prod: bool, armed: Option<CardAction>) -> PressOutcome {
    if action.destructive() && prod && armed != Some(action) {
        PressOutcome::Arm
    } else {
        PressOutcome::Execute
    }
}

/// Keyboard state of the card that owns the keyboard.
struct CardNav {
    id: Option<CardId>,
    selected: Option<usize>,
    armed: Option<CardAction>,
    focus: FocusHandle,
    /// Move focus into the card at the next render, but only if the panel already has it (never steal focus).
    want_focus: bool,
}

/// The permissions dialog: the bits as checkboxes plus an octal field, kept in sync.
struct Chmod {
    name: String,
    /// The mode when the dialog opened (shown as "old → new" in the confirmation).
    old: u32,
    mode: u32,
    field: Field,
}

/// What the Files panel asks the workspace to do.
pub enum FilesEvent {
    /// Open a new pane on the bound host in this folder (SFTP-105). The path is data: it is quoted, never interpreted.
    OpenTerminalHere(String),
    /// [`FilesPanel::sftp`] changed (the dock follows it: files_auto).
    SftpChanged,
}

impl gpui::EventEmitter<FilesEvent> for FilesPanel {}

/// Whether the terminal's reported folder can be used by this panel.
#[derive(Debug, Clone, PartialEq, Eq)]
enum TermFolder<'a> {
    Unknown,
    /// On the bound host.
    Here(&'a str),
    /// The shell says it's on another host (nested ssh, su to a container …): never followed.
    Elsewhere(&'a str),
}

/// What OSC 7 reports are matched against once the server said its own name: that name, plus the address the user
/// connected to if it is an IP literal (a typed alias is dropped: it may be a short name a nested host also has).
fn bound_after_hostname(target_host: &str, hostname: String) -> Vec<String> {
    let mut v = vec![hostname];
    if target_host.parse::<std::net::IpAddr>().is_ok() && !v.contains(&target_host.to_string()) {
        v.push(target_host.to_string());
    }
    v
}

fn term_folder<'a>(cwd: Option<&'a WorkingDir>, bound: &[String]) -> TermFolder<'a> {
    let Some(wd) = cwd else {
        return TermFolder::Unknown;
    };
    let bound: Vec<&str> = bound.iter().map(String::as_str).collect();
    if same_host(&wd.host, &bound) {
        TermFolder::Here(&wd.path)
    } else {
        TermFolder::Elsewhere(&wd.host)
    }
}

/// `0o755` → `"755"`; a typed octal string → mode bits (at most 4 digits, `0o7777`).
fn parse_octal(s: &str) -> Option<u32> {
    let s = s.trim();
    if s.is_empty() || s.len() > 4 {
        return None;
    }
    u32::from_str_radix(s, 8).ok().filter(|m| *m <= 0o7777)
}

impl FilesPanel {
    /// A panel bound to `target`. Built-in-engine tabs pass their pane's `link` (SFTP opens on that connection);
    /// system ssh tabs pass `None` and share the control master.
    pub fn new(
        target: &SshTarget,
        link: Option<myxterm_sshterm::EngineLink>,
        cx: &mut Context<Self>,
    ) -> FilesPanel {
        let source = if target.is_builtin() {
            link.map(|l| Source::Engine(std::sync::Arc::new(l)))
        } else {
            target.files_remote().map(Source::System)
        };
        let mut panel = FilesPanel {
            source,
            ever_ready: false,
            client: None,
            label: target.label(),
            environment: None,
            conn: Conn::Starting,
            home: String::new(),
            path: String::new(),
            entries: Vec::new(),
            view: Vec::new(),
            hidden_count: 0,
            sort: Sort {
                key: SortKey::Name,
                ascending: true,
            },
            show_hidden: false,
            generation: 0,
            loading: false,
            pending: Pending::Browse,
            requested: String::new(),
            error: None,
            notice: None,
            selected: None,
            reselect: None,
            list_focus: cx.focus_handle(),
            scroll: UniformListScrollHandle::new(),
            path_field: None,
            new_folder: None,
            active: Vec::new(),
            history: VecDeque::new(),
            conflicts: Vec::new(),
            apply_all: false,
            checksum: true, // B1: SHA-256 by default; "size verified" where the server can't run it
            next_batch: 0,
            bound_hosts: vec![target.host.clone()],
            target_host: target.host.clone(),
            follow: false,
            term_cwd: None,
            rename: None,
            confirm_delete: None,
            chmod: None,
            confirm_chmod: None,
            count_gen: 0,
            nav: CardNav {
                id: None,
                selected: None,
                armed: None,
                focus: cx.focus_handle(),
                want_focus: false,
            },
            width: Rc::new(Cell::new(DEFAULT_W)),
            _task: Task::ready(()),
        };
        panel.connect(cx);
        panel
    }

    /// The bound session's environment (`prod`, `staging`, `lab` …): drives the band and plate in the binding header.
    pub fn set_environment(&mut self, environment: Option<String>, cx: &mut Context<Self>) {
        if self.environment != environment {
            self.environment = environment;
            cx.notify();
        }
    }

    /// Starts (or restarts, after a disconnect) the engine for the bound host. The old engine, if any, is dropped,
    /// which stops its thread, transfers and `ssh` child.
    fn connect(&mut self, cx: &mut Context<Self>) {
        for t in std::mem::take(&mut self.active) {
            self.finish(&t, Outcome::Failed("the connection ended".into()));
        }
        self.conflicts.clear();
        self.client = None;
        let Some(source) = self.source.clone() else {
            // Windows OpenSSH has no ControlMaster, so a system ssh tab has no connection to share.
            self.conn = Conn::Unsupported(if cfg!(windows) {
                "On Windows, Files share the connection of built-in-engine tabs: tick \"Built-in SSH engine\" in this session's Advanced SSH settings. The terminal works as usual.".into()
            } else {
                "There's no private control-socket directory, so Files can't share the terminal's sign-in. The terminal works as usual."
                    .into()
            });
            return;
        };
        let (tx, mut rx) = futures::channel::mpsc::unbounded::<Event>();
        let notify = move |e| {
            let _ = tx.unbounded_send(e);
        };
        let client = match source {
            Source::System(remote) => Files::start(remote, notify),
            Source::Engine(channels) => Files::start_on(channels, self.label.clone(), notify),
        };
        client.set_checksum(self.checksum);
        self.client = Some(client);
        self.conn = Conn::Starting;
        self.loading = false;
        self._task = cx.spawn(async move |this, cx| {
            while let Some(e) = rx.next().await {
                let r = this.update(cx, |p, cx| {
                    let before = p.sftp();
                    p.handle(e, cx);
                    if p.sftp() != before {
                        cx.emit(FilesEvent::SftpChanged);
                    }
                });
                if r.is_err() {
                    break;
                }
            }
        });
    }

    /// This panel's SFTP for the dock rule (files_auto). Once SFTP was up, any later state counts as `Lost`, so a
    /// disconnect or a Reconnect never makes the dock vanish under the user.
    pub fn sftp(&self) -> crate::files_auto::Sftp {
        use crate::files_auto::Sftp;
        match &self.conn {
            Conn::Ready => Sftp::Up,
            _ if self.ever_ready => Sftp::Lost,
            Conn::Starting | Conn::Waiting => Sftp::Pending,
            Conn::NoSftp(_) => Sftp::Missing,
            Conn::Unavailable(_) | Conn::Unsupported(_) => Sftp::Failed,
        }
    }

    fn handle(&mut self, e: Event, cx: &mut Context<Self>) {
        match e {
            Event::Waiting => self.conn = Conn::Waiting,
            Event::Ready { home } => {
                self.conn = Conn::Ready;
                self.ever_ready = true;
                self.home = home.clone();
                let start = match term_folder(self.term_cwd.as_ref(), &self.bound_hosts) {
                    TermFolder::Here(p) if self.follow => p.to_string(),
                    _ if self.path.is_empty() => home,
                    _ => self.path.clone(), // reconnected: stay where the user was
                };
                self.navigate(start, Pending::Browse);
            }
            Event::RemoteHost { name } => {
                self.bound_hosts = bound_after_hostname(&self.target_host, name);
                // A report that didn't match the session's host name may match the server's own name.
                if self.follow {
                    self.go_to_terminal_folder();
                }
            }
            Event::Counted {
                generation,
                items,
                truncated,
            } => {
                if let Some(c) = self.confirm_delete.as_mut()
                    && c.generation == generation
                {
                    c.count = Some((items, truncated));
                }
            }
            Event::Listing {
                generation,
                path,
                entries,
            } if generation == self.generation => {
                let keep = if path == self.path {
                    self.selected_entry().map(|e| e.name.clone())
                } else {
                    None
                };
                let changed_dir = path != self.path;
                if changed_dir {
                    self.rename = None;
                    self.confirm_delete = None;
                    self.chmod = None;
                }
                self.path = path;
                self.entries = entries;
                self.loading = false;
                self.error = None;
                self.rebuild_view();
                self.selected = self
                    .reselect
                    .take()
                    .or(keep)
                    .and_then(|name| self.position_of(&name));
                if let Some(i) = self.selected {
                    self.scroll.scroll_to_item(i, ScrollStrategy::Nearest);
                } else if changed_dir {
                    self.scroll.scroll_to_item(0, ScrollStrategy::Top);
                }
            }
            Event::Error {
                generation,
                message,
            } if generation == self.generation => {
                self.loading = false;
                self.reselect = None;
                self.error = Some((self.requested.clone(), message));
            }
            Event::NotADirectory {
                generation,
                path,
                size,
            } if generation == self.generation => {
                self.loading = false;
                if self.pending == Pending::OpenLink {
                    let name = path.rsplit('/').next().unwrap_or_default().to_string();
                    self.start_download(path, name, size);
                } else {
                    self.notice = Some(format!("{path} is a file, not a folder"));
                }
            }
            // Stale responses after fast navigation are ignored (REG-004).
            Event::Listing { .. } | Event::Error { .. } | Event::NotADirectory { .. } => {}
            Event::Unavailable { .. } | Event::NoSftp { .. } => {
                self.conn = match e {
                    Event::NoSftp { reason } => Conn::NoSftp(reason),
                    Event::Unavailable { reason } => Conn::Unavailable(reason),
                    _ => unreachable!("matched above"),
                };
                self.loading = false;
                self.path_field = None;
                self.new_folder = None;
                self.rename = None;
                self.confirm_delete = None;
                self.chmod = None;
            }
            Event::TransferProgress {
                id, done, total, ..
            } => {
                if let Some(t) = self.active.iter_mut().find(|t| t.id == id) {
                    t.done = done;
                    t.total = total;
                }
            }
            Event::TransferDone {
                id,
                local_or_remote,
                verified,
                ..
            } => self.end_transfer(id, Outcome::Done(local_or_remote, check_label(&verified))),
            Event::TransferFailed { id, message, .. } => {
                self.end_transfer(id, Outcome::Failed(message))
            }
            Event::TransferCancelled { id, .. } => self.end_transfer(id, Outcome::Cancelled),
            Event::TransferSkipped { id, reason, .. } => {
                self.end_transfer(id, Outcome::Skipped(reason))
            }
            Event::Conflict {
                id,
                name,
                upload,
                target,
                local_size,
                local_mtime,
                remote_size,
                remote_mtime,
                folder,
            } => {
                // Only for transfers this panel started (bounded by `active`); a file of a folder transfer is known
                // through its folder.
                if self
                    .active
                    .iter()
                    .any(|t| t.id == id || Some(t.id) == folder)
                    && !self.conflicts.iter().any(|c| c.id == id)
                {
                    if self.conflicts.is_empty() {
                        self.apply_all = false;
                    }
                    self.conflicts.push(ConflictCard {
                        id,
                        name,
                        upload,
                        target,
                        local: (local_size, local_mtime),
                        remote: (remote_size, remote_mtime),
                    });
                }
            }
            Event::OperationFailed { message } => self.notice = Some(message),
            Event::FolderProgress { .. } => {}
            Event::FolderDone {
                id, at, summary, ..
            } => self.end_transfer(id, Outcome::Done(at, summary.describe())),
        }
        cx.notify();
    }

    fn end_transfer(&mut self, id: u64, outcome: Outcome) {
        let Some(pos) = self.active.iter().position(|t| t.id == id) else {
            return;
        };
        let t = self.active.remove(pos);
        self.conflicts.retain(|c| c.id != id);
        let refresh = t.upload
            && matches!(outcome, Outcome::Done(..))
            && t.remote_dir == self.path
            && !self
                .active
                .iter()
                .any(|o| o.upload && o.remote_dir == t.remote_dir);
        self.finish(&t, outcome);
        if refresh && self.conn == Conn::Ready && !self.loading {
            self.navigate(self.path.clone(), Pending::Refresh);
        }
    }

    fn finish(&mut self, t: &Transfer, outcome: Outcome) {
        self.history.push_front(Finished {
            name: t.name.clone(),
            upload: t.upload,
            outcome,
        });
        self.history.truncate(HISTORY_CAP);
    }

    fn navigate(&mut self, path: String, pending: Pending) {
        let Some(client) = &self.client else { return };
        if self.conn != Conn::Ready {
            return;
        }
        self.generation += 1;
        self.loading = true;
        self.notice = None;
        self.pending = pending;
        self.requested = path.clone();
        client.list(path, self.generation);
    }

    fn refresh(&mut self) {
        let path = if self.path.is_empty() {
            self.home.clone()
        } else {
            self.path.clone()
        };
        self.navigate(path, Pending::Refresh);
    }

    fn go_up(&mut self) {
        if self.path.is_empty() || self.path == "/" {
            return;
        }
        // Select the folder we came from, like every file manager.
        self.reselect = self.path.rsplit('/').next().map(str::to_string);
        self.navigate(parent_remote(&self.path), Pending::Browse);
    }

    fn rebuild_view(&mut self) {
        let (view, hidden) = build_view(&self.entries, self.show_hidden, self.sort);
        self.view = view;
        self.hidden_count = hidden;
    }

    /// Re-sorts or re-filters while keeping the selected entry selected.
    fn relayout(&mut self) {
        let keep = self.selected_entry().map(|e| e.name.clone());
        self.rebuild_view();
        self.selected = keep.and_then(|n| self.position_of(&n));
        if let Some(i) = self.selected {
            self.scroll.scroll_to_item(i, ScrollStrategy::Nearest);
        }
    }

    fn position_of(&self, name: &str) -> Option<usize> {
        self.view.iter().position(|&i| self.entries[i].name == name)
    }

    fn selected_entry(&self) -> Option<&FileEntry> {
        self.selected
            .and_then(|i| self.view.get(i))
            .map(|&i| &self.entries[i])
    }

    fn set_sort(&mut self, key: SortKey) {
        self.sort = if self.sort.key == key {
            Sort {
                key,
                ascending: !self.sort.ascending,
            }
        } else {
            // Names A→Z; sizes and dates biggest/newest first: the useful first click.
            Sort {
                key,
                ascending: key == SortKey::Name,
            }
        };
        self.relayout();
    }

    fn toggle_hidden(&mut self) {
        self.show_hidden = !self.show_hidden;
        self.relayout();
    }

    fn open(&mut self, i: usize) {
        let Some(e) = self.view.get(i).map(|&i| self.entries[i].clone()) else {
            return;
        };
        let Some(full) = join_remote(&self.path, &e.name) else {
            return;
        };
        if e.is_dir {
            self.navigate(full, Pending::Browse);
        } else if e.is_symlink {
            self.navigate(full, Pending::OpenLink);
        } else {
            self.start_download(full, e.name, e.size);
        }
    }

    fn download_selected(&mut self) {
        let Some(e) = self.selected_entry().cloned() else {
            return;
        };
        if e.is_dir {
            return;
        }
        if let Some(full) = join_remote(&self.path, &e.name) {
            if e.is_symlink {
                self.navigate(full, Pending::OpenLink);
            } else {
                self.start_download(full, e.name, e.size);
            }
        }
    }

    fn start_download(&mut self, remote: String, name: String, size: u64) {
        let Some(client) = &self.client else { return };
        let id = client.download(remote, downloads_dir());
        self.next_batch += 1;
        self.active.push(Transfer {
            id,
            name,
            upload: false,
            remote_dir: String::new(),
            done: 0,
            total: size,
            batch: self.next_batch,
        });
    }

    fn upload_paths(&mut self, paths: Vec<PathBuf>, remote_dir: String) {
        if self.conn != Conn::Ready || remote_dir.is_empty() || paths.is_empty() {
            return;
        }
        let Some(client) = &self.client else { return };
        let names: Vec<String> = paths
            .iter()
            .map(|local| {
                local
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default()
            })
            .collect();
        // One drop or one dialog = one batch: "apply to all" covers exactly these files.
        let ids = client.upload_batch(paths, remote_dir.clone());
        self.next_batch += 1;
        for (id, name) in ids.into_iter().zip(names) {
            self.active.push(Transfer {
                id,
                name,
                upload: true,
                remote_dir: remote_dir.clone(),
                done: 0,
                total: 0,
                batch: self.next_batch,
            });
        }
    }

    /// Answers the conflict card for `id`. On PROD "apply to all" never extends an Overwrite to other files (B3): each
    /// replacement is confirmed on its own.
    fn resolve_conflict(&mut self, id: u64, choice: ConflictChoice) {
        let all = self.apply_all && !(self.is_prod() && choice == ConflictChoice::Overwrite);
        if let Some(client) = &self.client {
            client.resolve(id, choice, all);
        }
        self.conflicts.retain(|c| c.id != id);
        self.apply_all = false;
    }

    fn is_prod(&self) -> bool {
        self.environment
            .as_deref()
            .is_some_and(|e| matches!(e.to_lowercase().as_str(), "prod" | "production"))
    }

    /// The card that owns the keyboard: a pending delete or chmod first, then the oldest conflict.
    fn top_card(&self) -> Option<CardId> {
        if let Some(d) = &self.confirm_delete {
            return Some(CardId::Delete(d.generation));
        }
        if self.confirm_chmod.is_some() {
            return Some(CardId::Chmod);
        }
        self.conflicts.first().map(|c| CardId::Conflict(c.id))
    }

    /// Called at render: a new card gets the safe default (none on PROD) and, if the panel has focus, the focus.
    fn sync_card(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let top = self.top_card();
        if self.nav.id != top {
            let had_card_focus = self.nav.focus.is_focused(window);
            self.nav.id = top;
            self.nav.selected = default_selection(self.is_prod());
            self.nav.armed = None;
            self.nav.want_focus = top.is_some();
            if top.is_none() && had_card_focus {
                window.focus(&self.list_focus, cx);
            }
        }
        if self.nav.want_focus {
            self.nav.want_focus = false;
            // Never steal focus from the terminal: only move it when the panel already has it.
            let panel_has_focus = self.list_focus.is_focused(window)
                || self
                    .chmod
                    .as_ref()
                    .is_some_and(|c| c.field.focus.is_focused(window))
                || self.nav.focus.is_focused(window);
            if panel_has_focus {
                window.focus(&self.nav.focus, cx);
            }
        }
    }

    fn card_key(&mut self, ev: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let Some(id) = self.nav.id else { return };
        let actions = card_actions(id);
        let k = &ev.keystroke;
        match nav_key(k.key.as_str(), k.modifiers.shift) {
            NavKey::Ignored => return,
            NavKey::Move(d) => {
                self.nav.selected = move_selection(self.nav.selected, d, actions.len());
                self.nav.armed = None;
            }
            NavKey::Press => {
                if let Some(&action) = self.nav.selected.and_then(|i| actions.get(i)) {
                    self.press(action, window, cx);
                }
            }
            NavKey::Cancel => self.press(actions[0], window, cx),
            NavKey::ToggleAll => {
                if matches!(id, CardId::Conflict(_)) {
                    self.apply_all = !self.apply_all;
                }
            }
        }
        cx.stop_propagation();
        cx.notify();
    }

    /// Presses a card button (click or keyboard). Destructive ones on PROD arm first (B3).
    fn press(&mut self, action: CardAction, window: &mut Window, cx: &mut Context<Self>) {
        let Some(id) = self.nav.id else { return };
        // A folder delete can't be pressed until its count is known (and isn't over the cap).
        if action == CardAction::Delete
            && !self
                .confirm_delete
                .as_ref()
                .is_some_and(|d| matches!(d.count, Some((_, false))))
        {
            return;
        }
        if press_outcome(action, self.is_prod(), self.nav.armed) == PressOutcome::Arm {
            self.nav.armed = Some(action);
            self.nav.selected = card_actions(id).iter().position(|&a| a == action);
            return;
        }
        let refocus = self.nav.focus.is_focused(window);
        match (id, action) {
            (CardId::Conflict(cid), a) => {
                let choice = match a {
                    CardAction::Rename => ConflictChoice::Rename,
                    CardAction::NewerOnly => ConflictChoice::NewerOnly,
                    CardAction::Overwrite => ConflictChoice::Overwrite,
                    _ => ConflictChoice::Skip,
                };
                self.resolve_conflict(cid, choice);
            }
            (CardId::Delete(_), CardAction::Delete) => self.delete_confirmed(),
            (CardId::Delete(_), _) => self.confirm_delete = None,
            (CardId::Chmod, CardAction::ChmodApply) => {
                if let Some(c) = self.confirm_chmod.take() {
                    self.reselect = Some(c.name.clone());
                    self.operate(Op::Chmod {
                        name: c.name,
                        mode: c.new,
                    });
                }
            }
            (CardId::Chmod, _) => self.confirm_chmod = None,
        }
        self.nav.armed = None;
        if refocus {
            window.focus(&self.list_focus, cx);
        }
    }

    /// Other transfers of `id`'s batch still waiting or running (what "apply to all" would cover).
    fn batch_rest(&self, id: u64) -> usize {
        let Some(batch) = self.active.iter().find(|t| t.id == id).map(|t| t.batch) else {
            return 0;
        };
        self.active
            .iter()
            .filter(|t| t.batch == batch && t.id != id)
            .count()
    }

    // ---- Follow the terminal folder (SFTP-003) ----

    /// The pane's shell reported a folder (OSC 7). Followed only when "Follow terminal folder" is on and the report
    /// names the bound host; otherwise it is only remembered (and a different host is shown, never followed).
    pub fn set_terminal_cwd(&mut self, wd: WorkingDir, cx: &mut Context<Self>) {
        if self.term_cwd.as_ref() == Some(&wd) {
            return;
        }
        self.term_cwd = Some(wd);
        if self.follow {
            self.go_to_terminal_folder();
        }
        cx.notify();
    }

    fn go_to_terminal_folder(&mut self) {
        if let TermFolder::Here(p) = term_folder(self.term_cwd.as_ref(), &self.bound_hosts)
            && p != self.path
            && self.conn == Conn::Ready
        {
            let p = p.to_string();
            self.navigate(p, Pending::Browse);
        }
    }

    fn toggle_follow(&mut self) {
        self.follow = !self.follow;
        if self.follow {
            self.go_to_terminal_folder();
        }
    }

    // ---- File operations (SFTP-004) ----

    fn operate(&mut self, op: Op) {
        let Some(client) = &self.client else { return };
        if self.conn != Conn::Ready {
            return;
        }
        self.generation += 1;
        self.loading = true;
        self.notice = None;
        self.pending = Pending::Refresh;
        self.requested = self.path.clone();
        client.operate(self.path.clone(), op, self.generation);
    }

    fn begin_rename(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.conn != Conn::Ready || self.loading {
            return;
        }
        let Some(name) = self.selected_entry().map(|e| e.name.clone()) else {
            return;
        };
        let mut field = Field::new(name.clone(), cx.focus_handle());
        // Select the stem like every file manager: the caret goes before the extension.
        if let Some((stem, _)) = name.rsplit_once('.')
            && !stem.is_empty()
        {
            field.caret = stem.len();
        }
        window.focus(&field.focus, cx);
        self.rename = Some((name, field));
        cx.notify();
    }

    fn rename_key(&mut self, ev: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let Some((from, field)) = self.rename.as_mut() else {
            return;
        };
        match field.key(ev) {
            FieldKey::Ignored => return,
            FieldKey::Edited => {}
            FieldKey::Cancel => {
                self.rename = None;
                window.focus(&self.list_focus, cx);
            }
            FieldKey::Submit => {
                let to = field.text.trim().to_string();
                let from = from.clone();
                if to.is_empty() || to == from {
                    self.rename = None;
                    window.focus(&self.list_focus, cx);
                } else if join_remote(&self.path, &to).is_none() {
                    self.notice = Some(format!("“{to}” isn't a valid name (no “/”, “.” or “..”)"));
                } else {
                    self.reselect = Some(to.clone());
                    self.operate(Op::Rename { from, to });
                    self.rename = None;
                    window.focus(&self.list_focus, cx);
                }
            }
        }
        cx.stop_propagation();
        cx.notify();
    }

    fn begin_delete(&mut self) {
        let Some(e) = self.selected_entry().cloned() else {
            return;
        };
        if self.conn != Conn::Ready {
            return;
        }
        self.count_gen += 1;
        let generation = self.count_gen;
        // Folders: count first, so the button can say exactly what goes.
        if e.is_dir
            && let Some(client) = &self.client
        {
            client.count(self.path.clone(), vec![e.name.clone()], generation);
        }
        self.confirm_delete = Some(DeleteConfirm {
            name: e.name,
            is_dir: e.is_dir,
            generation,
            count: (!e.is_dir).then_some((1, false)),
        });
    }

    fn delete_confirmed(&mut self) {
        let Some(c) = self.confirm_delete.take() else {
            return;
        };
        match c.count {
            Some((_, false)) => self.operate(Op::Delete {
                names: vec![c.name],
                recursive: c.is_dir,
            }),
            _ => self.confirm_delete = Some(c), // still counting, or too big: nothing happens
        }
    }

    fn begin_chmod(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(e) = self.selected_entry().cloned() else {
            return;
        };
        if self.conn != Conn::Ready {
            return;
        }
        let mode = e.permissions.unwrap_or(0o644) & 0o7777;
        let field = Field::new(format!("{mode:o}"), cx.focus_handle());
        window.focus(&field.focus, cx);
        self.chmod = Some(Chmod {
            name: e.name,
            old: mode,
            mode,
            field,
        });
        cx.notify();
    }

    fn toggle_bit(&mut self, bit: u32) {
        if let Some(c) = self.chmod.as_mut() {
            c.mode ^= bit;
            c.field.text = format!("{:o}", c.mode);
            c.field.caret = c.field.text.len();
        }
    }

    fn chmod_key(&mut self, ev: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let Some(c) = self.chmod.as_mut() else { return };
        match c.field.key(ev) {
            FieldKey::Ignored => return,
            FieldKey::Edited => {
                if let Some(m) = parse_octal(&c.field.text) {
                    c.mode = m;
                }
            }
            FieldKey::Cancel => {
                self.chmod = None;
                window.focus(&self.list_focus, cx);
            }
            FieldKey::Submit => self.apply_chmod(window, cx),
        }
        cx.stop_propagation();
        cx.notify();
    }

    fn apply_chmod(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(c) = self.chmod.as_ref() else { return };
        match parse_octal(&c.field.text) {
            Some(mode) if mode == c.old => {
                self.chmod = None;
                window.focus(&self.list_focus, cx);
            }
            // B3: nothing changes until the old → new confirmation is pressed.
            Some(mode) => {
                self.confirm_chmod = Some(ChmodConfirm {
                    name: c.name.clone(),
                    old: c.old,
                    new: mode,
                });
                self.chmod = None;
                window.focus(&self.nav.focus, cx);
            }
            None => {
                self.notice = Some("Permissions are 3 or 4 octal digits, like 644 or 0755".into())
            }
        }
    }

    /// The folder to open a terminal in: the selected folder, else the current one.
    fn terminal_target(&self) -> Option<String> {
        match self.selected_entry() {
            Some(e) if e.is_dir => join_remote(&self.path, &e.name),
            _ => (!self.path.is_empty()).then(|| self.path.clone()),
        }
    }

    fn open_terminal_here(&mut self, cx: &mut Context<Self>) {
        if self.conn != Conn::Ready {
            return;
        }
        if let Some(dir) = self.terminal_target() {
            cx.emit(FilesEvent::OpenTerminalHere(dir));
        }
    }

    fn copy_path(&self, cx: &mut Context<Self>) {
        let path = match self.selected_entry() {
            Some(e) => join_remote(&self.path, &e.name),
            None => (!self.path.is_empty()).then(|| self.path.clone()),
        };
        if let Some(path) = path {
            cx.write_to_clipboard(ClipboardItem::new_string(path));
        }
    }

    fn toggle_checksum(&mut self) {
        self.checksum = !self.checksum;
        if let Some(client) = &self.client {
            client.set_checksum(self.checksum);
        }
    }

    fn upload_dialog(&mut self, cx: &mut Context<Self>) {
        if self.conn != Conn::Ready {
            return;
        }
        let rx = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: true,
            prompt: Some("Upload".into()),
        });
        let remote_dir = self.path.clone();
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(paths))) = rx.await else {
                return;
            };
            let _ = this.update(cx, |p, cx| {
                p.upload_paths(paths, remote_dir);
                cx.notify();
            });
        })
        .detach();
    }

    fn cancel_transfer(&mut self, id: u64) {
        if let Some(client) = &self.client {
            client.cancel(id);
        }
    }

    fn begin_path_edit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.conn != Conn::Ready {
            return;
        }
        let field = Field::new(self.path.clone(), cx.focus_handle());
        window.focus(&field.focus, cx);
        self.path_field = Some(field);
        cx.notify();
    }

    fn begin_new_folder(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.conn != Conn::Ready || self.loading {
            return;
        }
        let field = Field::new(String::new(), cx.focus_handle());
        window.focus(&field.focus, cx);
        self.new_folder = Some(field);
        cx.notify();
    }

    fn path_key(&mut self, ev: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let Some(field) = self.path_field.as_mut() else {
            return;
        };
        match field.key(ev) {
            FieldKey::Ignored => return,
            FieldKey::Edited => {}
            FieldKey::Cancel => {
                self.path_field = None;
                window.focus(&self.list_focus, cx);
            }
            FieldKey::Submit => {
                let typed = field.text.trim().to_string();
                self.path_field = None;
                window.focus(&self.list_focus, cx);
                if let Some(target) = resolve_typed_path(&typed, &self.path, &self.home) {
                    self.navigate(target, Pending::Browse);
                }
            }
        }
        cx.stop_propagation();
        cx.notify();
    }

    fn folder_key(&mut self, ev: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let Some(field) = self.new_folder.as_mut() else {
            return;
        };
        match field.key(ev) {
            FieldKey::Ignored => return,
            FieldKey::Edited => {}
            FieldKey::Cancel => {
                self.new_folder = None;
                window.focus(&self.list_focus, cx);
            }
            FieldKey::Submit => {
                let name = field.text.trim().to_string();
                if name.is_empty() {
                    self.new_folder = None;
                    window.focus(&self.list_focus, cx);
                } else if join_remote(&self.path, &name).is_none() {
                    self.notice = Some(format!(
                        "“{name}” isn't a valid folder name (no “/”, “.” or “..”)"
                    ));
                } else if let Some(client) = &self.client {
                    self.generation += 1;
                    self.loading = true;
                    self.notice = None;
                    self.pending = Pending::Refresh;
                    self.requested = self.path.clone();
                    self.reselect = Some(name.clone());
                    client.mkdir(self.path.clone(), name, self.generation);
                    self.new_folder = None;
                    window.focus(&self.list_focus, cx);
                }
            }
        }
        cx.stop_propagation();
        cx.notify();
    }

    fn select(&mut self, i: usize) {
        if self.view.is_empty() {
            self.selected = None;
            return;
        }
        let i = i.min(self.view.len() - 1);
        self.selected = Some(i);
        self.scroll.scroll_to_item(i, ScrollStrategy::Nearest);
    }

    fn list_key(&mut self, ev: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let page = 10;
        let cur = self.selected;
        match combo(&ev.keystroke).as_str() {
            k if k == keys::PARENT => self.go_up(),
            k if k == keys::OPEN || k == "enter" => {
                if let Some(i) = cur {
                    self.open(i);
                }
            }
            k if k == keys::REFRESH || k == "f5" => self.refresh(),
            k if k == keys::EDIT_PATH => self.begin_path_edit(window, cx),
            k if k == keys::NEW_FOLDER => self.begin_new_folder(window, cx),
            k if k == keys::TOGGLE_HIDDEN => self.toggle_hidden(),
            k if k == keys::PERMISSIONS => self.begin_chmod(window, cx),
            k if k == keys::DELETE => self.begin_delete(),
            "f2" => self.begin_rename(window, cx),
            // Escape closes a pending delete question first; Enter never confirms it.
            "escape" if self.confirm_delete.is_some() => self.confirm_delete = None,
            "down" => self.select(cur.map_or(0, |i| i + 1)),
            "up" => self.select(cur.map_or(0, |i| i.saturating_sub(1))),
            "pagedown" => self.select(cur.map_or(0, |i| i + page)),
            "pageup" => self.select(cur.map_or(0, |i| i.saturating_sub(page))),
            "home" => self.select(0),
            "end" => self.select(usize::MAX),
            "backspace" => self.go_up(),
            "escape" => self.selected = None,
            _ => return,
        }
        cx.stop_propagation();
        cx.notify();
    }
}

/// The user's Downloads folder (`%USERPROFILE%\Downloads` on Windows, `~/Downloads` elsewhere). Local paths are only
/// ever built with `Path::join`, never by string concatenation; remote paths stay POSIX.
fn downloads_dir() -> PathBuf {
    let home = if cfg!(windows) { "USERPROFILE" } else { "HOME" };
    std::env::var_os(home)
        .filter(|h| !h.is_empty())
        .map(PathBuf::from)
        .map(|h| h.join("Downloads"))
        .unwrap_or_else(std::env::temp_dir)
}

/// A path typed in the path bar: absolute, `~`-relative (the remote home) or relative to the current folder.
fn resolve_typed_path(typed: &str, current: &str, home: &str) -> Option<String> {
    if typed.is_empty() || typed.contains('\0') {
        return None;
    }
    Some(if typed.starts_with('/') {
        typed.to_string()
    } else if typed == "~" {
        home.to_string()
    } else if let Some(rest) = typed.strip_prefix("~/") {
        format!("{}/{rest}", home.trim_end_matches('/'))
    } else {
        format!("{}/{typed}", current.trim_end_matches('/'))
    })
}

// ---------- Pure presentation helpers (unit-tested) ----------

/// Case-insensitive name order without allocating, exact order as the tie-break.
fn name_cmp(a: &str, b: &str) -> Ordering {
    a.chars()
        .flat_map(char::to_lowercase)
        .cmp(b.chars().flat_map(char::to_lowercase))
        .then_with(|| a.cmp(b))
}

/// Visible entries (hidden files filtered unless shown), folders first, then by the sort key. Returns the view and
/// how many entries are hidden.
fn build_view(entries: &[FileEntry], show_hidden: bool, sort: Sort) -> (Vec<usize>, usize) {
    let mut view: Vec<usize> = (0..entries.len())
        .filter(|&i| show_hidden || !entries[i].name.starts_with('.'))
        .collect();
    let hidden = entries.len() - view.len();
    view.sort_by(|&a, &b| {
        let (x, y) = (&entries[a], &entries[b]);
        y.is_dir.cmp(&x.is_dir).then_with(|| {
            let o = match sort.key {
                SortKey::Name => Ordering::Equal,
                SortKey::Size if x.is_dir && y.is_dir => Ordering::Equal,
                SortKey::Size => x.size.cmp(&y.size),
                SortKey::Modified => x.mtime.cmp(&y.mtime),
            }
            .then_with(|| name_cmp(&x.name, &y.name));
            if sort.ascending { o } else { o.reverse() }
        })
    });
    (view, hidden)
}

/// `512 B`, `4.2 KB`, `187 MB`, `1.3 GB` (binary units, two or three significant digits).
fn human_size(n: u64) -> String {
    const UNITS: [&str; 6] = ["B", "KB", "MB", "GB", "TB", "PB"];
    if n < 1024 {
        return format!("{n} B");
    }
    let mut v = n as f64;
    let mut u = 0;
    while v >= 1024.0 && u < UNITS.len() - 1 {
        v /= 1024.0;
        u += 1;
    }
    if v < 10.0 {
        format!("{v:.1} {}", UNITS[u])
    } else {
        format!("{v:.0} {}", UNITS[u])
    }
}

/// Civil date (UTC) from days since 1970-01-01 (H. Hinnant's algorithm).
fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (yoe + era * 400 + i64::from(m <= 2), m, d)
}

/// Relative when under 7 days (`now`, `12 min`, `3 h`, `5 d`), else the date (`2026-11-20`, UTC). Computed when the
/// row is drawn, never ticking.
/// Text of a conflict card: what is where, so the user sees exactly what would be replaced.
struct ConflictLines {
    headline: String,
    existing: String,
    incoming: String,
}

fn conflict_lines(card: &ConflictCard, host: &str, now: u64) -> ConflictLines {
    let side = |label: &str, (size, mtime): (u64, Option<u32>)| {
        let when = if mtime.is_some() {
            modified_label(mtime, now)
        } else {
            "date unknown".into()
        };
        format!("{label}: {} · {when}", human_size(size))
    };
    if card.upload {
        ConflictLines {
            headline: format!("“{}” already exists on {host}", card.name),
            existing: side("On the server", card.remote),
            incoming: side("Uploading", card.local),
        }
    } else {
        ConflictLines {
            headline: format!("“{}” is already in this folder on your computer", card.name),
            existing: side("On this computer", card.local),
            incoming: side("Downloading", card.remote),
        }
    }
}

fn modified_label(mtime: Option<u32>, now: u64) -> String {
    let Some(t) = mtime.map(u64::from) else {
        return String::new();
    };
    if t <= now + 60 {
        let age = now.saturating_sub(t);
        match age {
            0..60 => return "now".into(),
            60..3_600 => return format!("{} min", age / 60),
            3_600..86_400 => return format!("{} h", age / 3_600),
            86_400..604_800 => return format!("{} d", age / 86_400),
            _ => {}
        }
    }
    // Like `ls -l`: "Sep 17" this year, "Apr 2024" otherwise; fits the narrow dock column.
    const MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    let (y, m, d) = civil_from_days((t / 86_400) as i64);
    let (this_year, _, _) = civil_from_days((now / 86_400) as i64);
    let month = MONTHS[(m.clamp(1, 12) - 1) as usize];
    if y == this_year {
        format!("{month} {d}")
    } else {
        format!("{month} {y}")
    }
}

/// `rwxr-xr-x`, with setuid/setgid/sticky as `s`/`S`/`t`/`T`.
fn perms_label(mode: Option<u32>) -> String {
    let Some(m) = mode else {
        return String::new();
    };
    let mut s = String::with_capacity(9);
    for (i, shift) in [6u32, 3, 0].into_iter().enumerate() {
        let bits = (m >> shift) & 7;
        s.push(if bits & 4 != 0 { 'r' } else { '-' });
        s.push(if bits & 2 != 0 { 'w' } else { '-' });
        let x = bits & 1 != 0;
        let special = m & [0o4000, 0o2000, 0o1000][i] != 0;
        s.push(match (special, x, i) {
            (true, true, 2) => 't',
            (true, false, 2) => 'T',
            (true, true, _) => 's',
            (true, false, _) => 'S',
            (false, true, _) => 'x',
            (false, false, _) => '-',
        });
    }
    s
}

/// Shortens `s` to `max` display columns by cutting the middle, keeping a short extension visible
/// (`very_long_rep…2026.tar.gz`). `None` when it already fits.
fn middle_ellipsis(s: &str, max: usize) -> Option<String> {
    if s.width() <= max || max < 5 {
        return None;
    }
    let avail = max - 1;
    let ext = s
        .rfind('.')
        .filter(|&i| i > 0 && s.len() - i <= 8)
        .map_or(0, |i| s[i..].width());
    let tail_w = (avail / 2).max(ext.min(avail.saturating_sub(3)));
    let head_w = avail - tail_w;
    let mut head = String::new();
    let mut used = 0;
    for ch in s.chars() {
        let w = ch.width().unwrap_or(0);
        if used + w > head_w {
            break;
        }
        used += w;
        head.push(ch);
    }
    Some(format!("{head}…{}", tail_cols(s, tail_w)))
}

/// Breadcrumb segments: `("/", "/")`, then each folder with its full path.
fn crumbs(path: &str) -> Vec<(String, String)> {
    let mut out = vec![("/".to_string(), "/".to_string())];
    let mut acc = String::new();
    for part in path.split('/').filter(|p| !p.is_empty()) {
        acc.push('/');
        acc.push_str(part);
        out.push((part.to_string(), acc.clone()));
    }
    out
}

/// Which crumbs fit in `budget` px: all of them, or the root, an ellipsis and as many trailing segments as fit (the
/// last one always). Returns (first trailing index, collapsed).
fn fit_crumbs(crumbs: &[(String, String)], budget: f32) -> (usize, bool) {
    let cost = |i: usize| crumbs[i].0.width() as f32 * MONO_CHAR_PX + 8.0 + 16.0;
    let total: f32 = (0..crumbs.len()).map(cost).sum();
    if total <= budget || crumbs.len() <= 2 {
        return (1, false);
    }
    let mut used = cost(0) + 28.0; // root + "…"
    let mut start = crumbs.len();
    while start > 1 && used + cost(start - 1) <= budget {
        used += cost(start - 1);
        start -= 1;
    }
    (start.min(crumbs.len() - 1).max(1), start > 1)
}

// ---------- Shared chrome (mirrors workspace.rs: plate, band, env colour; one definition each per DES-004) ----------

/// Environment colour and whether the band is solid (PROD), dashed (staging) or dotted (lab, other).
fn env_style(env: &str) -> (u32, f32, f32) {
    match env.to_lowercase().as_str() {
        "prod" | "production" => (color::PROD, 0.0, 0.0),
        "staging" | "stage" | "stg" => (color::WARN, 6.0, 3.0),
        "lab" | "dev" | "test" => (color::LAB, 3.0, 3.0),
        _ => (color::TEXT_TERTIARY, 3.0, 3.0),
    }
}

fn env_label(env: &str) -> String {
    match env.to_lowercase().as_str() {
        "production" => "PROD".into(),
        "staging" | "stage" => "STG".into(),
        other => other.to_uppercase(),
    }
}

/// The 3 px vertical environment band on the binding header's left edge (DES-004 §4.2).
fn band(env: &str) -> gpui::Div {
    let (col, on, off) = env_style(env);
    let base = div()
        .w(px(size::BAND))
        .h_full()
        .flex_none()
        .overflow_hidden();
    if on == 0.0 {
        return base.bg(c(col));
    }
    let mut d = base.flex().flex_col().gap(px(off));
    for _ in 0..8 {
        d = d.child(div().w_full().h(px(on)).flex_none().bg(c(col)));
    }
    d
}

fn plate(text: String, col: u32, filled: bool) -> gpui::Div {
    div()
        .h(px(16.0))
        .px(px(4.0))
        .flex_none()
        .flex()
        .items_center()
        .rounded(px(2.0))
        .text_size(px(10.0))
        .font_family(theme::UI_FONT)
        .font_weight(FontWeight::SEMIBOLD)
        .when(filled, |d| d.bg(c(col)).text_color(c(color::ON_FILL)))
        .when(!filled, |d| {
            d.border_1().border_color(c(col)).text_color(c(col))
        })
        .child(text)
}

fn keycap(k: &'static str) -> gpui::Div {
    div()
        .h(px(16.0))
        .min_w(px(16.0))
        .px(px(3.0))
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(3.0))
        .border_1()
        .border_color(c(color::SEPARATOR_STRONG))
        .bg(c(color::SURFACE))
        .font_family(theme::MONO_FONT)
        .text_size(px(11.0))
        .text_color(c(color::TEXT_SECONDARY))
        .child(k)
}

/// Tooltip: one line of text plus optional keycaps, on the raised plane.
pub(crate) struct Tip {
    text: SharedString,
    keys: &'static [&'static str],
}

impl Render for Tip {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .px(px(8.0))
            .py(px(4.0))
            .flex()
            .items_center()
            .gap(px(6.0))
            .rounded(px(4.0))
            .bg(c(color::RAISED))
            .border_1()
            .border_color(c(color::SEPARATOR_STRONG))
            .font_family(theme::UI_FONT)
            .text_size(px(size::UI_SECONDARY))
            .text_color(c(color::TEXT))
            .child(self.text.clone())
            .child(
                div()
                    .flex()
                    .gap(px(2.0))
                    .children(self.keys.iter().map(|k| keycap(k))),
            )
    }
}

pub(crate) fn tip(
    text: impl Into<SharedString>,
    keys: &'static [&'static str],
) -> impl Fn(&mut Window, &mut App) -> AnyView + 'static {
    let text = text.into();
    move |_, cx| {
        let text = text.clone();
        cx.new(|_| Tip { text, keys }).into()
    }
}

fn tool_button(
    id: &'static str,
    icon_name: &'static str,
    enabled: bool,
    on: bool,
) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id)
        .size(px(24.0))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(4.0))
        .when(on, |d| d.bg(c(color::HOVER)))
        .when(enabled, |d| {
            d.cursor_pointer().hover(|s| s.bg(c(color::HOVER)))
        })
        .when(!enabled, |d| d.opacity(0.4))
        .child(icon(
            icon_name,
            16.0,
            if on {
                color::TEXT
            } else {
                color::TEXT_SECONDARY
            },
        ))
}

fn text_button(id: &'static str, label: &'static str, primary: bool) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id)
        .h(px(24.0))
        .px(px(10.0))
        .flex_none()
        .flex()
        .items_center()
        .rounded(px(4.0))
        .cursor_pointer()
        .text_size(px(size::UI_SECONDARY))
        .when(primary, |d| {
            d.bg(c(color::ACCENT))
                .text_color(c(color::ON_FILL))
                .font_weight(FontWeight::SEMIBOLD)
        })
        .when(!primary, |d| {
            d.border_1()
                .border_color(c(color::SEPARATOR_STRONG))
                .text_color(c(color::TEXT))
                .hover(|s| s.bg(c(color::HOVER)))
        })
        .child(label)
}

fn now_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

// ---------- Rendering ----------

impl FilesPanel {
    fn binding_header(&self) -> impl IntoElement {
        div()
            .id("files-binding")
            .h(px(HEADER_H))
            .flex_none()
            .flex()
            .items_center()
            .bg(c(color::SURFACE))
            .border_b_1()
            .border_color(c(color::SEPARATOR))
            .tooltip(tip(
                "Bound to this tab's SSH connection. It follows only folder reports that name this host exactly; a nested host with the same name can't be told apart",
                &[],
            ))
            .when_some(self.environment.as_deref(), |d, env| d.child(band(env)))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .px(px(10.0))
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .child(icon("server", 16.0, color::TEXT_SECONDARY))
                    .child(
                        div()
                            .min_w_0()
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .text_ellipsis()
                            .font_family(theme::MONO_FONT)
                            .text_size(px(size::UI_TEXT))
                            .text_color(c(color::TEXT))
                            .child(self.label.clone()),
                    )
                    .when_some(self.environment.as_deref(), |d, env| {
                        d.child(plate(env_label(env), env_style(env).0, true))
                    })
                    .child(div().flex_1())
                    .child(plate("SFTP".into(), color::TEXT_TERTIARY, false)),
            )
    }

    fn toolbar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let ready = self.conn == Conn::Ready;
        let can_up = ready && !self.path.is_empty() && self.path != "/";
        let can_download = ready && self.selected_entry().is_some_and(|e| !e.is_dir);
        div()
            .h(px(BAR_H))
            .flex_none()
            .px(px(6.0))
            .flex()
            .items_center()
            .gap(px(2.0))
            .border_b_1()
            .border_color(c(color::SEPARATOR))
            .child(
                tool_button("files-up", "arrow-up", can_up, false)
                    .tooltip(tip("Up one folder", keys::PARENT_CAPS))
                    .when(can_up, |d| {
                        d.on_click(cx.listener(|p, _, _, cx| {
                            p.go_up();
                            cx.notify();
                        }))
                    }),
            )
            .child(
                tool_button("files-refresh", "refresh", ready, false)
                    .tooltip(tip("Refresh", keys::REFRESH_CAPS))
                    .when(ready, |d| {
                        d.on_click(cx.listener(|p, _, _, cx| {
                            p.refresh();
                            cx.notify();
                        }))
                    }),
            )
            .child(
                div()
                    .w(px(1.0))
                    .h(px(14.0))
                    .mx(px(4.0))
                    .bg(c(color::SEPARATOR)),
            )
            .child(
                tool_button("files-mkdir", "folder-plus", ready, false)
                    .tooltip(tip("New folder", keys::NEW_FOLDER_CAPS))
                    .when(ready, |d| {
                        d.on_click(cx.listener(|p, _, window, cx| p.begin_new_folder(window, cx)))
                    }),
            )
            .child(
                tool_button("files-upload", "upload", ready, false)
                    .tooltip(tip("Upload files… (or drop them on the list)", &[]))
                    .when(ready, |d| {
                        d.on_click(cx.listener(|p, _, _, cx| p.upload_dialog(cx)))
                    }),
            )
            .child(
                tool_button("files-download", "download", can_download, false)
                    .tooltip(tip("Download to your Downloads folder", &["↵"]))
                    .when(can_download, |d| {
                        d.on_click(cx.listener(|p, _, _, cx| {
                            p.download_selected();
                            cx.notify();
                        }))
                    }),
            )
            .child(
                div()
                    .w(px(1.0))
                    .h(px(14.0))
                    .mx(px(4.0))
                    .bg(c(color::SEPARATOR)),
            )
            .child(
                tool_button("files-term-here", "split-right", ready, false)
                    .tooltip(tip(
                        "Open a terminal here (new pane on this host, in the selected or current folder)",
                        &[],
                    ))
                    .when(ready, |d| {
                        d.on_click(cx.listener(|p, _, _, cx| p.open_terminal_here(cx)))
                    }),
            )
            .child(
                tool_button("files-follow", "link", true, self.follow)
                    .tooltip(tip(
                        if self.follow {
                            "Following the terminal folder (click to stop)"
                        } else {
                            "Follow terminal folder (needs OSC 7 from the shell; only on this host)"
                        },
                        &[],
                    ))
                    .on_click(cx.listener(|p, _, _, cx| {
                        p.toggle_follow();
                        cx.notify();
                    })),
            )
            .child({
                let here = ready
                    && matches!(
                        term_folder(self.term_cwd.as_ref(), &self.bound_hosts),
                        TermFolder::Here(_)
                    );
                tool_button("files-goto-term", "terminal", here, false)
                    .tooltip(tip(
                        match term_folder(self.term_cwd.as_ref(), &self.bound_hosts) {
                            TermFolder::Here(p) => format!("Go to terminal folder: {p}"),
                            TermFolder::Elsewhere(_) => {
                                "The terminal is on a different host".to_string()
                            }
                            TermFolder::Unknown => {
                                "Go to terminal folder (the shell hasn't reported one: see docs/user/OSC7.md)"
                                    .to_string()
                            }
                        },
                        &[],
                    ))
                    .when(here, |d| {
                        d.on_click(cx.listener(|p, _, _, cx| {
                            p.go_to_terminal_folder();
                            cx.notify();
                        }))
                    })
            })
            .child(div().flex_1())
            .child(
                tool_button("files-checksum", "check", true, self.checksum)
                    .tooltip(tip(
                        if self.checksum {
                            "Transfers are verified with SHA-256 (click for size + date only)"
                        } else {
                            "Also verify transfers with SHA-256 (needs a shell on the server)"
                        },
                        &[],
                    ))
                    .on_click(cx.listener(|p, _, _, cx| {
                        p.toggle_checksum();
                        cx.notify();
                    })),
            )
            .child(
                tool_button(
                    "files-hidden",
                    if self.show_hidden { "eye" } else { "eye-off" },
                    true,
                    self.show_hidden,
                )
                .tooltip(tip(
                    if self.show_hidden {
                        "Hide hidden files"
                    } else {
                        "Show hidden files"
                    },
                    keys::TOGGLE_HIDDEN_CAPS,
                ))
                .on_click(cx.listener(|p, _, _, cx| {
                    p.toggle_hidden();
                    cx.notify();
                })),
            )
    }

    fn path_row(&self, window: &Window, cx: &mut Context<Self>) -> impl IntoElement {
        let inner = (self.width.get() - 16.0).max(80.0);
        let row = div()
            .id("files-path")
            .relative()
            .h(px(BAR_H))
            .flex_none()
            .px(px(8.0))
            .flex()
            .items_center()
            .gap(px(2.0))
            .border_b_1()
            .border_color(c(color::SEPARATOR))
            .font_family(theme::MONO_FONT)
            .text_size(px(size::UI_SECONDARY));
        let row = if let Some(field) = &self.path_field {
            let focused = field.focus.is_focused(window);
            row.child(
                div()
                    .id("files-path-field")
                    .track_focus(&field.focus)
                    .on_key_down(cx.listener(Self::path_key))
                    .on_action(cx.listener(|p, _: &crate::Paste, _, cx| {
                        if let (Some(f), Some(text)) = (
                            p.path_field.as_mut(),
                            cx.read_from_clipboard().and_then(|i| i.text()),
                        ) {
                            f.insert(text.lines().next().unwrap_or_default());
                            cx.notify();
                        }
                    }))
                    .flex_1()
                    .min_w_0()
                    .h(px(22.0))
                    .px(px(6.0))
                    .flex()
                    .items_center()
                    .rounded(px(4.0))
                    .bg(c(color::APP))
                    .border_1()
                    .border_color(c(if focused {
                        color::ACCENT
                    } else {
                        color::SEPARATOR_STRONG
                    }))
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_color(c(color::TEXT))
                    .child(field.display(focused, ((inner - 14.0) / MONO_CHAR_PX) as usize)),
            )
            .child(
                div()
                    .flex_none()
                    .pl(px(4.0))
                    .flex()
                    .gap(px(2.0))
                    .child(keycap("↵"))
                    .child(keycap("esc")),
            )
        } else if self.path.is_empty() {
            row.child(div().text_color(c(color::TEXT_TERTIARY)).child("—"))
        } else {
            let all = crumbs(&self.path);
            let (start, collapsed) = fit_crumbs(&all, inner - 24.0);
            let last = all.len() - 1;
            let mut row = row
                .cursor_text()
                .tooltip(tip("Edit path", keys::EDIT_PATH_CAPS))
                .on_click(cx.listener(|p, _, window, cx| p.begin_path_edit(window, cx)));
            let mut shown: Vec<usize> = vec![0];
            shown.extend(start..all.len());
            for (n, &i) in shown.iter().enumerate() {
                if n == 1 && collapsed {
                    row = row.child(
                        div()
                            .id("crumb-more")
                            .px(px(4.0))
                            .rounded(px(3.0))
                            .cursor_pointer()
                            .text_color(c(color::TEXT_TERTIARY))
                            .hover(|s| s.bg(c(color::HOVER)))
                            .on_click(cx.listener(|p, _, window, cx| {
                                cx.stop_propagation();
                                p.begin_path_edit(window, cx);
                            }))
                            .child("…"),
                    );
                }
                if i > 0 {
                    row = row.child(icon("chevron-right", 12.0, color::TEXT_TERTIARY));
                }
                let (label, target) = all[i].clone();
                let is_last = i == last;
                let label = if is_last {
                    let room = ((inner - 60.0) / MONO_CHAR_PX).max(6.0) as usize;
                    middle_ellipsis(&label, room).unwrap_or(label)
                } else {
                    label
                };
                row = row.child(
                    div()
                        .id(("crumb", i))
                        .flex_none()
                        .px(px(4.0))
                        .rounded(px(3.0))
                        .whitespace_nowrap()
                        .cursor_pointer()
                        .hover(|s| s.bg(c(color::HOVER)))
                        .text_color(c(if is_last {
                            color::TEXT
                        } else {
                            color::TEXT_SECONDARY
                        }))
                        .when(is_last, |d| d.font_weight(FontWeight::SEMIBOLD))
                        .on_click(cx.listener(move |p, _, _, cx| {
                            cx.stop_propagation();
                            p.navigate(target.clone(), Pending::Browse);
                            cx.notify();
                        }))
                        .child(label),
                );
            }
            row
        };
        // Loading: a thin static line along the bottom edge (no animation, so nothing redraws while waiting).
        row.when(
            self.loading || matches!(self.conn, Conn::Starting | Conn::Waiting),
            |d| {
                d.child(
                    div()
                        .absolute()
                        .left_0()
                        .right_0()
                        .bottom(px(-1.0))
                        .h(px(2.0))
                        .bg(c(color::ACCENT).opacity(0.7)),
                )
            },
        )
    }

    fn notice_row(&self, cx: &mut Context<Self>) -> Option<impl IntoElement> {
        let text = self.notice.clone()?;
        Some(
            div()
                .flex_none()
                .px(px(8.0))
                .py(px(5.0))
                .flex()
                .items_center()
                .gap(px(6.0))
                .bg(c(color::RAISED))
                .border_b_1()
                .border_color(c(color::SEPARATOR))
                .text_size(px(size::UI_SECONDARY))
                .text_color(c(color::TEXT_SECONDARY))
                .child(icon("status-error", 14.0, color::WARN))
                .child(div().flex_1().min_w_0().child(text))
                .child(
                    div()
                        .id("notice-close")
                        .size(px(20.0))
                        .flex_none()
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded(px(3.0))
                        .cursor_pointer()
                        .hover(|s| s.bg(c(color::HOVER)))
                        .on_click(cx.listener(|p, _, _, cx| {
                            p.notice = None;
                            cx.notify();
                        }))
                        .child(icon("close", 12.0, color::TEXT_TERTIARY)),
                ),
        )
    }

    /// Shown while the terminal's shell reports another host (nested ssh …): the panel stays bound and never follows.
    fn hop_row(&self) -> Option<impl IntoElement> {
        let TermFolder::Elsewhere(host) = term_folder(self.term_cwd.as_ref(), &self.bound_hosts)
        else {
            return None;
        };
        let host = if host.is_empty() {
            "an unnamed host".to_string()
        } else {
            host.to_string()
        };
        Some(
            div()
                .flex_none()
                .px(px(8.0))
                .py(px(4.0))
                .flex()
                .items_center()
                .gap(px(6.0))
                .bg(c(color::RAISED))
                .border_b_1()
                .border_color(c(color::SEPARATOR))
                .text_size(px(11.0))
                .text_color(c(color::TEXT_SECONDARY))
                .child(icon("info", 14.0, color::WARN))
                .child(div().flex_1().min_w_0().child(format!(
                    "The terminal is on a different host ({host}); Files stays on {}",
                    self.label
                ))),
        )
    }

    /// A one-line field row (rename, permissions) in the style of the new-folder row.
    fn field_row(
        id: &'static str,
        field: &Field,
        focused: bool,
        cols: usize,
    ) -> gpui::Stateful<gpui::Div> {
        div()
            .id(id)
            .track_focus(&field.focus)
            .flex_1()
            .min_w_0()
            .h(px(22.0))
            .px(px(6.0))
            .flex()
            .items_center()
            .rounded(px(4.0))
            .bg(c(color::APP))
            .border_1()
            .border_color(c(if focused {
                color::ACCENT
            } else {
                color::SEPARATOR_STRONG
            }))
            .overflow_hidden()
            .whitespace_nowrap()
            .text_size(px(size::UI_SECONDARY))
            .text_color(c(color::TEXT))
            .child(field.display(focused, cols))
    }

    fn rename_row(&self, window: &Window, cx: &mut Context<Self>) -> Option<impl IntoElement> {
        let (_, field) = self.rename.as_ref()?;
        let focused = field.focus.is_focused(window);
        let cols = ((self.width.get() - 120.0) / UI_CHAR_PX).max(8.0) as usize;
        Some(
            div()
                .h(px(BAR_H))
                .flex_none()
                .mx_1()
                .px(px(8.0))
                .flex()
                .items_center()
                .gap(px(8.0))
                .border_b_1()
                .border_color(c(color::SEPARATOR))
                .child(icon("file", 16.0, color::TEXT_SECONDARY))
                .child(
                    Self::field_row("files-rename", field, focused, cols)
                        .on_key_down(cx.listener(Self::rename_key))
                        .on_action(cx.listener(|p, _: &crate::Paste, _, cx| {
                            if let (Some((_, f)), Some(text)) = (
                                p.rename.as_mut(),
                                cx.read_from_clipboard().and_then(|i| i.text()),
                            ) {
                                f.insert(text.lines().next().unwrap_or_default());
                                cx.notify();
                            }
                        })),
                )
                .child(
                    div()
                        .flex_none()
                        .flex()
                        .gap(px(2.0))
                        .child(keycap("↵"))
                        .child(keycap("esc")),
                ),
        )
    }

    /// One card button: the selected one has a focus ring; a destructive one armed on PROD says what the second press
    /// will do (B3, M7: everything here works from the keyboard too).
    fn card_button(
        &self,
        index: usize,
        action: CardAction,
        label: String,
        enabled: bool,
        cx: &mut Context<Self>,
    ) -> gpui::Stateful<gpui::Div> {
        let selected = self.nav.selected == Some(index);
        let armed = self.nav.armed == Some(action);
        let danger = action.destructive();
        let label = if armed {
            format!("Press again: {label} on PROD")
        } else {
            label
        };
        div()
            .id(("card-button", index))
            .h(px(24.0))
            .px(px(10.0))
            .flex_none()
            .flex()
            .items_center()
            .rounded(px(4.0))
            .text_size(px(size::UI_SECONDARY))
            .border_1()
            .border_color(c(if danger {
                color::ERROR
            } else {
                color::SEPARATOR_STRONG
            }))
            .text_color(c(if danger { color::ERROR } else { color::TEXT }))
            .when(armed, |d| {
                d.bg(c(color::ERROR))
                    .text_color(c(color::ON_FILL))
                    .font_weight(FontWeight::SEMIBOLD)
            })
            .when(selected, |d| d.border_2().border_color(c(color::ACCENT)))
            .when(!enabled, |d| d.opacity(0.4))
            .when(enabled, |d| {
                d.cursor_pointer()
                    .hover(|s| s.bg(c(color::HOVER)))
                    .on_click(cx.listener(move |p, _, window, cx| {
                        p.nav.selected = Some(index);
                        p.press(action, window, cx);
                        cx.notify();
                    }))
            })
            .child(label)
    }

    /// The frame shared by confirmation cards: focusable, keyboard-driven, PROD plate when bound to PROD.
    fn card_frame(
        &self,
        id: &'static str,
        border: u32,
        owns: bool,
        cx: &mut Context<Self>,
    ) -> gpui::Stateful<gpui::Div> {
        div()
            .id(id)
            .when(owns, |d| {
                d.track_focus(&self.nav.focus)
                    .on_key_down(cx.listener(Self::card_key))
            })
            .flex_none()
            .mx_1()
            .px(px(8.0))
            .py(px(6.0))
            .flex()
            .flex_col()
            .gap(px(6.0))
            .bg(c(color::RAISED))
            .border_1()
            .border_color(c(border).opacity(0.6))
            .rounded(px(4.0))
            .text_size(px(size::UI_SECONDARY))
            .text_color(c(color::TEXT))
    }

    fn card_header(&self, icon_name: &'static str, col: u32, text: String) -> gpui::Div {
        div()
            .flex()
            .gap(px(6.0))
            .items_center()
            .child(icon(icon_name, 14.0, col))
            .when(self.is_prod(), |d| {
                d.child(plate("PROD".into(), color::PROD, true))
            })
            .child(div().flex_1().min_w_0().child(text))
    }

    fn card_hint(&self) -> gpui::Div {
        div()
            .text_size(px(11.0))
            .text_color(c(color::TEXT_TERTIARY))
            .child(if self.is_prod() {
                "Tab to choose, Enter or Space to press; destructive buttons need a second press on PROD. Esc cancels."
            } else {
                "Tab or arrows to choose, Enter or Space to press, Esc cancels."
            })
    }

    fn delete_row(&self, cx: &mut Context<Self>) -> Option<impl IntoElement> {
        let d = self.confirm_delete.as_ref()?;
        let full = join_remote(&self.path, &d.name).unwrap_or_else(|| d.name.clone());
        let (question, button, ready): (String, String, bool) = match (d.is_dir, d.count) {
            (false, _) => (
                format!(
                    "Delete the file {full} on {}? This can't be undone.",
                    self.label
                ),
                "Delete".into(),
                true,
            ),
            (true, None) => (
                format!("Counting what's in {full}…"),
                "Delete".into(),
                false,
            ),
            (true, Some((_, true))) => (
                format!(
                    "{full} holds more than {} items; delete it from the terminal instead.",
                    myxterm_files::MAX_DELETE_ENTRIES
                ),
                "Too many".into(),
                false,
            ),
            (true, Some((n, false))) => (
                format!(
                    "Delete the folder {full} on {} and everything inside it ({n} item{} in all, recursively)? \
                     This can't be undone.",
                    self.label,
                    if n == 1 { "" } else { "s" }
                ),
                format!(
                    "Delete, including {n} item{}",
                    if n == 1 { "" } else { "s" }
                ),
                true,
            ),
        };
        Some(
            self.card_frame(
                "files-delete-card",
                color::ERROR,
                matches!(self.nav.id, Some(CardId::Delete(_))),
                cx,
            )
            .child(self.card_header("status-error", color::ERROR, question))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap(px(6.0))
                    .child(self.card_button(0, CardAction::Cancel, "Cancel".into(), true, cx))
                    .child(self.card_button(1, CardAction::Delete, button, ready, cx)),
            )
            .child(self.card_hint()),
        )
    }

    fn chmod_confirm_row(&self, cx: &mut Context<Self>) -> Option<impl IntoElement> {
        let ch = self.confirm_chmod.as_ref()?;
        let full = join_remote(&self.path, &ch.name).unwrap_or_else(|| ch.name.clone());
        let special = ch.new & 0o7000 != 0 && ch.new & 0o7000 != ch.old & 0o7000;
        let question = format!(
            "Change permissions of {full} on {} from {:o} ({}) to {:o} ({})?{}",
            self.label,
            ch.old,
            perms_label(Some(ch.old)),
            ch.new,
            perms_label(Some(ch.new)),
            if special {
                " This sets setuid/setgid/sticky bits."
            } else {
                ""
            }
        );
        Some(
            self.card_frame(
                "files-chmod-card",
                color::WARN,
                self.nav.id == Some(CardId::Chmod),
                cx,
            )
            .child(self.card_header("lock", color::WARN, question))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap(px(6.0))
                    .child(self.card_button(0, CardAction::Cancel, "Cancel".into(), true, cx))
                    .child(self.card_button(
                        1,
                        CardAction::ChmodApply,
                        format!("Change to {:o}", ch.new),
                        true,
                        cx,
                    )),
            )
            .child(self.card_hint()),
        )
    }

    fn chmod_row(&self, window: &Window, cx: &mut Context<Self>) -> Option<impl IntoElement> {
        let ch = self.chmod.as_ref()?;
        let focused = ch.field.focus.is_focused(window);
        let mut grid = div().flex().flex_col().gap(px(2.0));
        for (row, who) in ["Owner", "Group", "Others"].iter().enumerate() {
            let mut line = div()
                .flex()
                .items_center()
                .gap(px(8.0))
                .child(div().w(px(48.0)).child(*who));
            for (col, what) in ["read", "write", "run"].iter().enumerate() {
                let bit = 1u32 << (8 - (row * 3 + col));
                let on = ch.mode & bit != 0;
                line = line.child(
                    div()
                        .id(("chmod-bit", row * 3 + col))
                        .flex()
                        .items_center()
                        .gap(px(4.0))
                        .cursor_pointer()
                        .on_click(cx.listener(move |p, _, _, cx| {
                            p.toggle_bit(bit);
                            cx.notify();
                        }))
                        .child(
                            div()
                                .size(px(12.0))
                                .flex()
                                .items_center()
                                .justify_center()
                                .rounded(px(2.0))
                                .border_1()
                                .border_color(c(if on {
                                    color::ACCENT
                                } else {
                                    color::SEPARATOR_STRONG
                                }))
                                .when(on, |d| {
                                    d.bg(c(color::ACCENT)).child(icon(
                                        "check",
                                        10.0,
                                        color::ON_FILL,
                                    ))
                                }),
                        )
                        .child(*what),
                );
            }
            grid = grid.child(line);
        }
        Some(
            div()
                .flex_none()
                .mx_1()
                .px(px(8.0))
                .py(px(6.0))
                .flex()
                .flex_col()
                .gap(px(6.0))
                .border_b_1()
                .border_color(c(color::SEPARATOR))
                .text_size(px(11.0))
                .text_color(c(color::TEXT_SECONDARY))
                .child(format!(
                    "Permissions of {} ({})",
                    ch.name,
                    perms_label(Some(ch.mode))
                ))
                .child(grid)
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .child("Octal")
                        .child(
                            Self::field_row("files-chmod", &ch.field, focused, 6)
                                .max_w(px(80.0))
                                .font_family(theme::MONO_FONT)
                                .on_key_down(cx.listener(Self::chmod_key)),
                        )
                        .child(text_button("files-chmod-apply", "Apply", true).on_click(
                            cx.listener(|p, _, window, cx| {
                                p.apply_chmod(window, cx);
                                cx.notify();
                            }),
                        ))
                        .child(text_button("files-chmod-cancel", "Cancel", false).on_click(
                            cx.listener(|p, _, window, cx| {
                                p.chmod = None;
                                window.focus(&p.list_focus, cx);
                                cx.notify();
                            }),
                        )),
                ),
        )
    }

    fn new_folder_row(&self, window: &Window, cx: &mut Context<Self>) -> Option<impl IntoElement> {
        let field = self.new_folder.as_ref()?;
        let focused = field.focus.is_focused(window);
        let cols = ((self.width.get() - 120.0) / UI_CHAR_PX).max(8.0) as usize;
        Some(
            div()
                .h(px(BAR_H))
                .flex_none()
                .mx_1()
                .px(px(8.0))
                .flex()
                .items_center()
                .gap(px(8.0))
                .border_b_1()
                .border_color(c(color::SEPARATOR))
                .child(icon("folder-plus", 16.0, color::TEXT_SECONDARY))
                .child(
                    div()
                        .id("files-new-folder")
                        .track_focus(&field.focus)
                        .on_key_down(cx.listener(Self::folder_key))
                        .on_action(cx.listener(|p, _: &crate::Paste, _, cx| {
                            if let (Some(f), Some(text)) = (
                                p.new_folder.as_mut(),
                                cx.read_from_clipboard().and_then(|i| i.text()),
                            ) {
                                f.insert(text.lines().next().unwrap_or_default());
                                cx.notify();
                            }
                        }))
                        .flex_1()
                        .min_w_0()
                        .h(px(22.0))
                        .px(px(6.0))
                        .flex()
                        .items_center()
                        .rounded(px(4.0))
                        .bg(c(color::APP))
                        .border_1()
                        .border_color(c(if focused {
                            color::ACCENT
                        } else {
                            color::SEPARATOR_STRONG
                        }))
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_size(px(size::UI_SECONDARY))
                        .text_color(c(if field.text.is_empty() && !focused {
                            color::TEXT_TERTIARY
                        } else {
                            color::TEXT
                        }))
                        .child(if field.text.is_empty() && !focused {
                            "Folder name".to_string()
                        } else {
                            field.display(focused, cols)
                        }),
                )
                .child(
                    div()
                        .flex_none()
                        .flex()
                        .gap(px(2.0))
                        .child(keycap("↵"))
                        .child(keycap("esc")),
                ),
        )
    }

    fn column_headers(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let header = |id: &'static str,
                      label: &'static str,
                      key: Option<SortKey>,
                      w: Option<f32>,
                      right: bool| {
            let active = key.is_some_and(|k| k == self.sort.key);
            let mut d = div()
                .id(id)
                .h_full()
                .flex()
                .items_center()
                .gap(px(2.0))
                .text_color(c(if active {
                    color::TEXT_SECONDARY
                } else {
                    color::TEXT_TERTIARY
                }))
                .when(right, |d| d.justify_end())
                .child(label)
                .when(active, |d| {
                    d.child(icon(
                        if self.sort.ascending {
                            "chevron-up"
                        } else {
                            "chevron-down"
                        },
                        10.0,
                        color::TEXT_SECONDARY,
                    ))
                });
            d = match w {
                Some(w) => d.w(px(w)).flex_none(),
                None => d.flex_1().min_w_0(),
            };
            if let Some(k) = key {
                d = d
                    .cursor_pointer()
                    .hover(|s| s.text_color(c(color::TEXT)))
                    .on_click(cx.listener(move |p, _, _, cx| {
                        p.set_sort(k);
                        cx.notify();
                    }));
            }
            d
        };
        div()
            .h(px(COLUMNS_H))
            .flex_none()
            .mx_1()
            .pl(px(8.0 + 16.0 + GAP))
            .pr(px(8.0))
            .flex()
            .items_center()
            .gap(px(GAP))
            .border_b_1()
            .border_color(c(color::SEPARATOR))
            .text_size(px(10.0))
            .font_weight(FontWeight::SEMIBOLD)
            .child(header("col-name", "NAME", Some(SortKey::Name), None, false))
            .child(header(
                "col-size",
                "SIZE",
                Some(SortKey::Size),
                Some(SIZE_W),
                true,
            ))
            .child(header(
                "col-modified",
                "MODIFIED",
                Some(SortKey::Modified),
                Some(MODIFIED_W),
                false,
            ))
            .child(header("col-perms", "PERMS", None, Some(PERMS_W), false))
    }

    fn rows(
        &self,
        range: std::ops::Range<usize>,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Vec<gpui::AnyElement> {
        let now = now_secs();
        let focused = self.list_focus.is_focused(window);
        let name_cols = ((self.width.get() - ROW_FIXED) / UI_CHAR_PX).max(6.0) as usize;
        let dir_for_drop = self.path.clone();
        range
            .filter_map(|vi| {
                let &ei = self.view.get(vi)?;
                let e = &self.entries[ei];
                let selected = self.selected == Some(vi);
                let hidden = e.name.starts_with('.');
                let short = middle_ellipsis(&e.name, name_cols);
                let (kind, kind_col) = if e.is_dir {
                    ("folder", color::TEXT_SECONDARY)
                } else if e.is_symlink {
                    ("link", color::TEXT_TERTIARY)
                } else {
                    ("file", color::TEXT_TERTIARY)
                };
                let drop_dir = if e.is_dir {
                    join_remote(&dir_for_drop, &e.name)
                } else {
                    None
                };
                let full_name = e.name.clone();
                let row = div()
                    .id(("file", vi))
                    .relative()
                    .h(px(ROW_H))
                    .mx_1()
                    .pl(px(8.0))
                    .pr(px(8.0))
                    .flex()
                    .items_center()
                    .gap(px(GAP))
                    .rounded(px(4.0))
                    .when(selected, |d| {
                        d.bg(c(color::SELECTED)).when(focused, |d| {
                            d.child(
                                div()
                                    .absolute()
                                    .left_0()
                                    .top(px(4.0))
                                    .bottom(px(4.0))
                                    .w(px(2.0))
                                    .rounded(px(1.0))
                                    .bg(c(color::ACCENT)),
                            )
                        })
                    })
                    .when(!selected, |d| d.hover(|s| s.bg(c(color::HOVER))))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |p, ev: &MouseDownEvent, window, cx| {
                            window.focus(&p.list_focus, cx);
                            p.path_field = None;
                            p.selected = Some(vi);
                            if ev.click_count >= 2 {
                                p.open(vi);
                            }
                            cx.notify();
                        }),
                    )
                    .when_some(drop_dir, |d, dir| {
                        d.drag_over::<ExternalPaths>(|s, _, _, _| {
                            s.bg(c(color::SELECTED))
                                .border_1()
                                .border_dashed()
                                .border_color(c(color::ACCENT))
                        })
                        .on_drop(cx.listener(
                            move |p, paths: &ExternalPaths, _, cx| {
                                p.upload_paths(paths.paths().to_vec(), dir.clone());
                                cx.notify();
                            },
                        ))
                    })
                    .when(short.is_some(), |d| d.tooltip(tip(full_name, &[])))
                    .child(icon(kind, 16.0, kind_col))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .text_ellipsis()
                            .text_size(px(size::UI_SECONDARY))
                            .text_color(c(if hidden {
                                color::TEXT_TERTIARY
                            } else {
                                color::TEXT
                            }))
                            .when(selected, |d| d.font_weight(FontWeight::SEMIBOLD))
                            .child(short.unwrap_or_else(|| e.name.clone())),
                    )
                    .child(
                        div()
                            .w(px(SIZE_W))
                            .flex_none()
                            .flex()
                            .justify_end()
                            .whitespace_nowrap()
                            .font_family(theme::MONO_FONT)
                            .text_size(px(11.0))
                            .text_color(c(color::TEXT_SECONDARY))
                            .when(!e.is_dir, |d| d.child(human_size(e.size))),
                    )
                    .child(
                        div()
                            .w(px(MODIFIED_W))
                            .flex_none()
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .text_size(px(11.0))
                            .text_color(c(color::TEXT_TERTIARY))
                            .child(modified_label(e.mtime, now)),
                    )
                    .child(
                        div()
                            .w(px(PERMS_W))
                            .flex_none()
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .font_family(theme::MONO_FONT)
                            .text_size(px(11.0))
                            .text_color(c(color::TEXT_TERTIARY))
                            .child(perms_label(e.permissions)),
                    );
                Some(row.into_any_element())
            })
            .collect()
    }

    /// A centred message for the empty / error / disconnected / waiting states.
    fn state_message(
        icon_name: &'static str,
        icon_col: u32,
        title: String,
        lines: Vec<(String, bool)>,
    ) -> gpui::Div {
        let mut d = div()
            .px(px(20.0))
            .pt(px(28.0))
            .flex()
            .flex_col()
            .items_center()
            .gap(px(6.0))
            .text_size(px(size::UI_SECONDARY))
            .child(icon(icon_name, 24.0, icon_col))
            .child(
                div()
                    .pt(px(2.0))
                    .text_size(px(size::UI_TEXT))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(c(color::TEXT))
                    .child(title),
            );
        for (line, mono) in lines {
            d = d.child(
                div()
                    .max_w_full()
                    .text_center()
                    .text_color(c(if mono {
                        color::TEXT_TERTIARY
                    } else {
                        color::TEXT_SECONDARY
                    }))
                    .when(mono, |d| {
                        d.font_family(theme::MONO_FONT).text_size(px(11.0))
                    })
                    .child(line),
            );
        }
        d
    }

    fn body(&self, cx: &mut Context<Self>) -> gpui::AnyElement {
        match &self.conn {
            Conn::Starting | Conn::Waiting => Self::state_message(
                "server",
                color::TEXT_TERTIARY,
                "Waiting for the terminal to sign in".into(),
                vec![(
                    "Files uses the same connection, so you won't be asked again.".into(),
                    false,
                )],
            )
            .into_any_element(),
            Conn::Unavailable(reason) => {
                let can_retry = self.source.is_some();
                Self::state_message(
                    "disconnected",
                    color::TEXT_TERTIARY,
                    "Files disconnected".into(),
                    vec![
                        (reason.clone(), false),
                        ("The terminal is not affected.".into(), false),
                    ],
                )
                .when(can_retry, |d| {
                    d.child(
                        div().pt(px(8.0)).child(
                            text_button("files-reconnect", "Reconnect", true)
                                .tooltip(tip(
                                    "Reuses the terminal's sign-in; it never asks again",
                                    &[],
                                ))
                                .on_click(cx.listener(|p, _, _, cx| {
                                    p.connect(cx);
                                    cx.notify();
                                })),
                        ),
                    )
                })
                .into_any_element()
            }
            Conn::NoSftp(_) => Self::state_message(
                "info",
                color::TEXT_TERTIARY,
                "This device has no SFTP".into(),
                vec![
                    (
                        "It doesn't offer file transfer, as usual for switches, routers and firewalls.".into(),
                        false,
                    ),
                    ("The terminal works as usual.".into(), false),
                ],
            )
            .child(
                div().pt(px(8.0)).child(
                    text_button("files-retry", "Try again", false)
                        .tooltip(tip("Asks the server for SFTP again on the same connection", &[]))
                        .on_click(cx.listener(|p, _, _, cx| {
                            p.connect(cx);
                            cx.notify();
                        })),
                ),
            )
            .into_any_element(),
            Conn::Unsupported(reason) => Self::state_message(
                "info",
                color::TEXT_TERTIARY,
                "Files aren't available for this tab yet".into(),
                vec![(reason.clone(), false)],
            )
            .into_any_element(),
            Conn::Ready => {
                if let Some((path, message)) = &self.error {
                    let denied = message.to_lowercase().contains("permission");
                    let has_listing = !self.path.is_empty();
                    let retry = path.clone();
                    let parent = parent_remote(path);
                    Self::state_message(
                        if denied { "lock" } else { "status-error" },
                        if denied { color::WARN } else { color::ERROR },
                        if denied {
                            "Permission denied".into()
                        } else {
                            "Couldn't open this folder".into()
                        },
                        vec![(path.clone(), true), (message.clone(), false)],
                    )
                    .child(
                        div()
                            .pt(px(8.0))
                            .flex()
                            .gap(px(8.0))
                            .child(
                                text_button("files-retry", "Retry", true).on_click(cx.listener(
                                    move |p, _, _, cx| {
                                        p.navigate(retry.clone(), Pending::Browse);
                                        cx.notify();
                                    },
                                )),
                            )
                            .child(if has_listing {
                                text_button("files-back", "Back", false).on_click(cx.listener(
                                    |p, _, _, cx| {
                                        p.error = None;
                                        cx.notify();
                                    },
                                ))
                            } else {
                                text_button("files-parent", "Open parent", false).on_click(
                                    cx.listener(move |p, _, _, cx| {
                                        p.navigate(parent.clone(), Pending::Browse);
                                        cx.notify();
                                    }),
                                )
                            }),
                    )
                    .into_any_element()
                } else if self.view.is_empty() && !self.path.is_empty() && !self.loading {
                    let mut lines = vec![("Drop files here to upload them.".to_string(), false)];
                    if self.hidden_count > 0 && !self.show_hidden {
                        lines.insert(
                            0,
                            (
                                format!(
                                    "{} hidden item{}",
                                    self.hidden_count,
                                    if self.hidden_count == 1 { "" } else { "s" }
                                ),
                                false,
                            ),
                        );
                    }
                    let show = self.hidden_count > 0 && !self.show_hidden;
                    Self::state_message(
                        "folder",
                        color::TEXT_TERTIARY,
                        "This folder is empty".into(),
                        lines,
                    )
                    .when(show, |d| {
                        d.child(div().pt(px(8.0)).child(
                            text_button("files-show-hidden", "Show hidden files", false).on_click(
                                cx.listener(|p, _, _, cx| {
                                    p.toggle_hidden();
                                    cx.notify();
                                }),
                            ),
                        ))
                    })
                    .into_any_element()
                } else {
                    uniform_list(
                        "files-list",
                        self.view.len(),
                        cx.processor(|p, range: std::ops::Range<usize>, window, cx| {
                            p.rows(range, window, cx)
                        }),
                    )
                    .track_scroll(&self.scroll)
                    .size_full()
                    .into_any_element()
                }
            }
        }
    }

    fn footer(&self) -> impl IntoElement {
        let ready = self.conn == Conn::Ready && !self.path.is_empty();
        let n = self.view.len();
        let left = if !ready {
            String::new()
        } else if self.hidden_count > 0 && !self.show_hidden {
            format!(
                "{n} item{} · {} hidden",
                if n == 1 { "" } else { "s" },
                self.hidden_count
            )
        } else {
            format!("{n} item{}", if n == 1 { "" } else { "s" })
        };
        let right = if self.loading {
            "Loading…".to_string()
        } else {
            self.selected_entry()
                .filter(|e| !e.is_dir)
                .map(|e| human_size(e.size))
                .unwrap_or_default()
        };
        div()
            .h(px(FOOTER_H))
            .flex_none()
            .px(px(10.0))
            .flex()
            .items_center()
            .justify_between()
            .border_t_1()
            .border_color(c(color::SEPARATOR))
            .text_size(px(11.0))
            .text_color(c(color::TEXT_TERTIARY))
            .child(left)
            .child(div().font_family(theme::MONO_FONT).child(right))
    }

    /// The inline question for the oldest conflict: what exists where (size and date on both sides), the four answers
    /// and "apply to all" for the rest of the batch. Nothing is replaced until a button is pressed.
    fn conflict_card(&self, cx: &mut Context<Self>) -> Option<gpui::Stateful<gpui::Div>> {
        let card = self.conflicts.first()?;
        let id = card.id;
        let rest = self.batch_rest(id);
        let lines = conflict_lines(card, &self.label, now_secs());
        let renamed = myxterm_files::numbered(&card.name, 1);
        let owns = self.nav.id == Some(CardId::Conflict(id));
        let mut d = div()
            .id("conflict-card")
            .when(owns, |d| {
                d.track_focus(&self.nav.focus)
                    .on_key_down(cx.listener(Self::card_key))
            })
            .mx(px(6.0))
            .my(px(4.0))
            .px(px(8.0))
            .py(px(6.0))
            .flex()
            .flex_col()
            .gap(px(4.0))
            .rounded(px(4.0))
            .bg(c(color::RAISED))
            .border_1()
            .border_color(c(color::WARN).opacity(0.6))
            .text_size(px(size::UI_SECONDARY))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .child(icon("status-error", 14.0, color::WARN))
                    .when(self.is_prod(), |d| {
                        d.child(plate("PROD".into(), color::PROD, true))
                    })
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_color(c(color::TEXT))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(lines.headline),
                    ),
            )
            .child(
                div()
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_ellipsis()
                    .font_family(theme::MONO_FONT)
                    .text_size(px(11.0))
                    .text_color(c(color::TEXT_TERTIARY))
                    .child(card.target.clone()),
            )
            .child(
                div()
                    .text_size(px(11.0))
                    .text_color(c(color::TEXT_SECONDARY))
                    .child(lines.existing),
            )
            .child(
                div()
                    .text_size(px(11.0))
                    .text_color(c(color::TEXT_SECONDARY))
                    .child(lines.incoming),
            )
            .child(
                div()
                    .pt(px(2.0))
                    .flex()
                    .flex_wrap()
                    .gap(px(6.0))
                    .child(
                        self.card_button(0, CardAction::Skip, "Skip".into(), owns, cx)
                            .tooltip(tip("Keep the existing file; nothing is written (Esc)", &[])),
                    )
                    .child(
                        self.card_button(1, CardAction::Rename, "Rename".into(), owns, cx)
                            .tooltip(tip(
                                format!("Keep both: save the new one as “{renamed}” (or the next free name)"),
                                &[],
                            )),
                    )
                    .child(
                        self.card_button(2, CardAction::NewerOnly, "Newer only".into(), owns, cx)
                            .tooltip(tip("Replace only if the new file is newer; otherwise skip", &[])),
                    )
                    .child(
                        self.card_button(3, CardAction::Overwrite, "Overwrite".into(), owns, cx)
                            .tooltip(tip(format!("Replace {} (only the version shown here)", card.target), &[])),
                    ),
            )
            .when(owns, |d| d.child(self.card_hint()));
        if rest > 0 {
            let on = self.apply_all;
            d = d.child(
                div()
                    .id("conflict-apply-all")
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .cursor_pointer()
                    .text_size(px(11.0))
                    .text_color(c(color::TEXT_SECONDARY))
                    .on_click(cx.listener(|p, _, _, cx| {
                        p.apply_all = !p.apply_all;
                        cx.notify();
                    }))
                    .child(
                        div()
                            .size(px(12.0))
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded(px(2.0))
                            .border_1()
                            .border_color(c(if on {
                                color::ACCENT
                            } else {
                                color::SEPARATOR_STRONG
                            }))
                            .when(on, |d| d.bg(c(color::ACCENT)))
                            .when(on, |d| d.child(icon("check", 10.0, color::ON_FILL))),
                    )
                    .child(if self.is_prod() {
                        format!(
                            "Apply to the other {rest} in this batch (A); on PROD each overwrite is still asked"
                        )
                    } else {
                        format!("Apply to the other {rest} in this batch (A; asks again for a new batch)")
                    }),
            );
        }
        if self.conflicts.len() > 1 {
            d = d.child(
                div()
                    .text_size(px(11.0))
                    .text_color(c(color::TEXT_TERTIARY))
                    .child(format!("{} more waiting", self.conflicts.len() - 1)),
            );
        }
        Some(d)
    }

    fn transfers(&self, cx: &mut Context<Self>) -> Option<impl IntoElement> {
        if self.active.is_empty() && self.history.is_empty() {
            return None;
        }
        let mut list = div().flex().flex_col();
        if let Some(card) = self.conflict_card(cx) {
            list = list.child(card);
        }
        for t in &self.active {
            let id = t.id;
            let frac = if t.total > 0 {
                (t.done as f32 / t.total as f32).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let bytes = if t.done == 0 && t.total == 0 {
                "queued".to_string()
            } else {
                format!("{} / {}", human_size(t.done), human_size(t.total))
            };
            list = list.child(
                div()
                    .px(px(10.0))
                    .py(px(4.0))
                    .flex()
                    .flex_col()
                    .gap(px(4.0))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.0))
                            .child(icon(
                                if t.upload { "arrow-up" } else { "arrow-down" },
                                14.0,
                                color::TEXT_SECONDARY,
                            ))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .overflow_hidden()
                                    .whitespace_nowrap()
                                    .text_ellipsis()
                                    .text_size(px(size::UI_SECONDARY))
                                    .text_color(c(color::TEXT))
                                    .child(t.name.clone()),
                            )
                            .child(
                                div()
                                    .flex_none()
                                    .font_family(theme::MONO_FONT)
                                    .text_size(px(11.0))
                                    .text_color(c(color::TEXT_SECONDARY))
                                    .child(bytes),
                            )
                            .child(
                                div()
                                    .id(("cancel-transfer", id as usize))
                                    .size(px(20.0))
                                    .flex_none()
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .rounded(px(3.0))
                                    .cursor_pointer()
                                    .hover(|s| s.bg(c(color::HOVER)))
                                    .tooltip(tip("Cancel transfer", &[]))
                                    .on_click(cx.listener(move |p, _, _, cx| {
                                        p.cancel_transfer(id);
                                        cx.notify();
                                    }))
                                    .child(icon("close", 12.0, color::TEXT_SECONDARY)),
                            ),
                    )
                    .child(
                        div()
                            .h(px(2.0))
                            .w_full()
                            .rounded(px(1.0))
                            .bg(c(color::SEPARATOR))
                            .child(
                                div()
                                    .h_full()
                                    .w(relative(frac))
                                    .rounded(px(1.0))
                                    .bg(c(color::ACCENT)),
                            ),
                    ),
            );
        }
        for (i, f) in self.history.iter().enumerate() {
            let (icon_name, icon_col, detail) = match &f.outcome {
                Outcome::Done(at, check) => ("status-ok", color::OK, format!("{check} · {at}")),
                Outcome::Failed(m) => ("status-error", color::ERROR, m.clone()),
                Outcome::Skipped(why) => ("info", color::TEXT_TERTIARY, format!("skipped: {why}")),
                Outcome::Cancelled => ("close", color::TEXT_TERTIARY, "cancelled".to_string()),
            };
            let reveal = match &f.outcome {
                Outcome::Done(at, _) if !f.upload => Some(PathBuf::from(at)),
                _ => None,
            };
            let full = format!("{}: {detail}", f.name);
            list = list.child(
                div()
                    .id(("transfer-done", i))
                    .h(px(22.0))
                    .px(px(10.0))
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .text_size(px(11.0))
                    .tooltip(tip(
                        if reveal.is_some() {
                            format!("{full} — click to open in file manager")
                        } else {
                            full
                        },
                        &[],
                    ))
                    .when_some(reveal, |d, path| {
                        d.cursor_pointer()
                            .hover(|s| s.bg(c(color::HOVER)))
                            .on_click(cx.listener(move |_, _, _, cx| cx.reveal_path(&path)))
                    })
                    .child(icon(icon_name, 14.0, icon_col))
                    .child(
                        div()
                            .flex_none()
                            .max_w(px(140.0))
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .text_ellipsis()
                            .text_color(c(color::TEXT_SECONDARY))
                            .child(f.name.clone()),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .text_ellipsis()
                            .text_color(c(color::TEXT_TERTIARY))
                            .child(detail),
                    ),
            );
        }
        let active = self.active.len();
        Some(
            div()
                .flex_none()
                .flex()
                .flex_col()
                .border_t_1()
                .border_color(c(color::SEPARATOR))
                .bg(c(color::SURFACE))
                .child(
                    div()
                        .h(px(FOOTER_H))
                        .px(px(10.0))
                        .flex()
                        .items_center()
                        .gap(px(6.0))
                        .text_size(px(10.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(c(color::TEXT_TERTIARY))
                        .child("TRANSFERS")
                        .when(active > 0, |d| d.child(format!("{active} ACTIVE")))
                        .child(div().flex_1())
                        .when(!self.history.is_empty(), |d| {
                            d.child(
                                div()
                                    .id("transfers-clear")
                                    .px(px(6.0))
                                    .rounded(px(3.0))
                                    .cursor_pointer()
                                    .font_weight(FontWeight::NORMAL)
                                    .text_size(px(11.0))
                                    .hover(|s| s.bg(c(color::HOVER)).text_color(c(color::TEXT)))
                                    .on_click(cx.listener(|p, _, _, cx| {
                                        p.history.clear();
                                        cx.notify();
                                    }))
                                    .child("Clear"),
                            )
                        }),
                )
                .child(
                    div()
                        .id("transfers-list")
                        .max_h(px(150.0))
                        .overflow_y_scroll()
                        .pb(px(4.0))
                        .child(list),
                ),
        )
    }
}

impl Render for FilesPanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.sync_card(window, cx);
        let ready = self.conn == Conn::Ready;
        let width = self.width.clone();
        let entity = cx.entity().downgrade();
        let list_focused = self.list_focus.is_focused(window);
        let current = self.path.clone();
        let show_list_chrome = ready && self.error.is_none();
        div()
            .size_full()
            .relative()
            .flex()
            .flex_col()
            .bg(c(color::SURFACE))
            .font_family(theme::UI_FONT)
            .text_size(px(size::UI_TEXT))
            // Measures the dock once per layout change (no per-frame work when the width is stable).
            .child(
                div().absolute().top_0().left_0().size_full().child(
                    canvas(
                        move |bounds, _, cx| {
                            let w = f32::from(bounds.size.width);
                            if (w - width.get()).abs() > 0.5 {
                                width.set(w);
                                let _ = entity.update(cx, |_, cx| cx.notify());
                            }
                        },
                        |_, _, _, _| {},
                    )
                    .size_full(),
                ),
            )
            .child(self.binding_header())
            .child(self.toolbar(cx))
            .child(self.path_row(window, cx))
            .children(self.notice_row(cx))
            .children(self.new_folder_row(window, cx))
            .children(self.rename_row(window, cx))
            .children(self.delete_row(cx))
            .children(self.chmod_confirm_row(cx))
            .children(self.chmod_row(window, cx))
            .children(self.hop_row())
            .when(show_list_chrome, |d| d.child(self.column_headers(cx)))
            .child(
                div()
                    .id("files-list-area")
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .flex_col()
                    .pt(px(2.0))
                    .track_focus(&self.list_focus)
                    .key_context("FilesList")
                    .on_key_down(cx.listener(Self::list_key))
                    .on_action(cx.listener(|p, _: &crate::Copy, _, cx| p.copy_path(cx)))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|p, _: &MouseDownEvent, window, cx| {
                            window.focus(&p.list_focus, cx);
                            cx.notify();
                        }),
                    )
                    .when(ready, |d| {
                        d.drag_over::<ExternalPaths>(|s, _, _, _| {
                            s.border_1()
                                .border_dashed()
                                .border_color(c(color::ACCENT))
                                .bg(c(color::SELECTED).opacity(0.35))
                        })
                        .on_drop(cx.listener(
                            move |p, paths: &ExternalPaths, _, cx| {
                                p.upload_paths(paths.paths().to_vec(), current.clone());
                                cx.notify();
                            },
                        ))
                    })
                    .when(list_focused, |d| {
                        d.border_t_1().border_color(c(color::ACCENT).opacity(0.5))
                    })
                    // A stale listing stays readable while the next one loads.
                    .when(self.loading, |d| d.opacity(0.6))
                    .child(self.body(cx)),
            )
            .child(self.footer())
            .children(self.transfers(cx))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(name: &str, is_dir: bool, size: u64, mtime: u32) -> FileEntry {
        FileEntry {
            name: name.into(),
            is_dir,
            is_symlink: false,
            size,
            mtime: Some(mtime),
            permissions: Some(0o644),
        }
    }

    fn names(entries: &[FileEntry], view: &[usize]) -> Vec<String> {
        view.iter().map(|&i| entries[i].name.clone()).collect()
    }

    #[test]
    fn view_puts_folders_first_and_sorts_by_each_column() {
        let e = vec![
            entry("b.log", false, 300, 10),
            entry("Zeta", true, 0, 50),
            entry("a.txt", false, 100, 30),
            entry(".hidden", false, 999, 99),
            entry("alpha", true, 0, 20),
            entry("C.bin", false, 200, 20),
        ];
        let by = |key, ascending, hidden| {
            let (v, h) = build_view(&e, hidden, Sort { key, ascending });
            (names(&e, &v), h)
        };
        assert_eq!(
            by(SortKey::Name, true, false),
            (
                vec!["alpha", "Zeta", "a.txt", "b.log", "C.bin"]
                    .into_iter()
                    .map(String::from)
                    .collect(),
                1
            )
        );
        assert_eq!(
            by(SortKey::Name, false, false).0,
            vec!["Zeta", "alpha", "C.bin", "b.log", "a.txt"]
        );
        assert_eq!(
            by(SortKey::Size, false, false).0,
            vec!["Zeta", "alpha", "b.log", "C.bin", "a.txt"],
            "folders stay first; sizes biggest first"
        );
        assert_eq!(
            by(SortKey::Modified, false, true).0,
            vec!["Zeta", "alpha", ".hidden", "a.txt", "C.bin", "b.log"]
        );
        assert_eq!(by(SortKey::Name, true, true).1, 0);
    }

    #[test]
    fn sizes_are_short_and_human() {
        assert_eq!(human_size(0), "0 B");
        assert_eq!(human_size(1023), "1023 B");
        assert_eq!(human_size(1024), "1.0 KB");
        assert_eq!(human_size(4300), "4.2 KB");
        assert_eq!(human_size(187 << 20), "187 MB");
        assert_eq!(human_size(64 << 20), "64 MB");
        assert_eq!(human_size((13 << 30) / 10), "1.3 GB");
    }

    #[test]
    fn modified_is_relative_within_a_week_then_a_date() {
        let now = 1_764_000_000; // 2025-11-24
        assert_eq!(modified_label(Some(now as u32), now), "now");
        assert_eq!(modified_label(Some((now - 125) as u32), now), "2 min");
        assert_eq!(modified_label(Some((now - 3 * 3600) as u32), now), "3 h");
        assert_eq!(modified_label(Some((now - 6 * 86_400) as u32), now), "6 d");
        assert_eq!(modified_label(Some(1_700_000_000), now), "Nov 2023");
        assert_eq!(modified_label(Some(0), now), "Jan 1970");
        assert_eq!(
            modified_label(Some(1_750_000_000), now),
            "Jun 15",
            "same year: month and day"
        );
        assert_eq!(
            modified_label(Some((now + 86_400) as u32), now),
            "Nov 25",
            "future (clock skew) shows the date"
        );
        assert_eq!(modified_label(None, now), "");
        assert_eq!(civil_from_days(19_782), (2024, 2, 29));
    }

    #[test]
    fn permissions_render_like_ls() {
        assert_eq!(perms_label(Some(0o755)), "rwxr-xr-x");
        assert_eq!(perms_label(Some(0o100_644)), "rw-r--r--");
        assert_eq!(perms_label(Some(0o4755)), "rwsr-xr-x");
        assert_eq!(perms_label(Some(0o2750)), "rwxr-s---");
        assert_eq!(perms_label(Some(0o1777)), "rwxrwxrwt");
        assert_eq!(perms_label(Some(0o1666)), "rw-rw-rwT");
        assert_eq!(perms_label(None), "");
    }

    #[test]
    fn middle_ellipsis_keeps_both_ends_and_the_extension() {
        assert_eq!(middle_ellipsis("short.txt", 20), None);
        let s = middle_ellipsis("very_long_report_for_2026.tar.gz", 18).expect("shortened");
        assert_eq!(s.width(), 18);
        assert!(
            s.starts_with("very_lon") && s.ends_with(".tar.gz") && s.contains('…'),
            "{s}"
        );
        let wide = middle_ellipsis("日本語のとても長いファイル名.txt", 12).expect("shortened");
        assert!(wide.width() <= 12 && wide.ends_with(".txt"), "{wide}");
    }

    #[test]
    fn breadcrumbs_collapse_the_middle_and_keep_the_last() {
        let all = crumbs("/var/log/nginx");
        assert_eq!(
            all.iter().map(|c| c.1.as_str()).collect::<Vec<_>>(),
            vec!["/", "/var", "/var/log", "/var/log/nginx"]
        );
        assert_eq!(fit_crumbs(&all, 1000.0), (1, false));
        let deep = crumbs("/srv/data/projects/customer-a/releases/2026/november/build-42");
        let (start, collapsed) = fit_crumbs(&deep, 260.0);
        assert!(collapsed && start > 1 && start < deep.len());
        let (start, _) = fit_crumbs(&deep, 10.0);
        assert_eq!(start, deep.len() - 1, "the last segment is always shown");
        assert_eq!(crumbs("/"), vec![("/".to_string(), "/".to_string())]);
    }

    #[test]
    fn typed_paths_resolve_against_home_and_current() {
        assert_eq!(
            resolve_typed_path("/etc", "/home/u", "/home/u").as_deref(),
            Some("/etc")
        );
        assert_eq!(
            resolve_typed_path("~", "/tmp", "/home/u").as_deref(),
            Some("/home/u")
        );
        assert_eq!(
            resolve_typed_path("~/logs", "/tmp", "/home/u/").as_deref(),
            Some("/home/u/logs")
        );
        assert_eq!(
            resolve_typed_path("sub", "/", "/home/u").as_deref(),
            Some("/sub")
        );
        assert_eq!(resolve_typed_path("", "/", "/"), None);
        assert_eq!(resolve_typed_path("a\0b", "/", "/"), None);
    }

    #[test]
    fn platform_shortcuts_match_their_keystrokes() {
        for k in [
            keys::PARENT,
            keys::OPEN,
            keys::REFRESH,
            keys::EDIT_PATH,
            keys::NEW_FOLDER,
            keys::TOGGLE_HIDDEN,
            "enter",
            "f5",
            "backspace",
        ] {
            let ks = gpui::Keystroke::parse(k).expect("parse");
            assert_eq!(combo(&ks), k);
        }
        if cfg!(target_os = "macos") {
            assert_eq!(keys::PARENT, "cmd-up");
        } else {
            assert_eq!((keys::PARENT, keys::REFRESH), ("alt-up", "ctrl-r"));
        }
    }

    #[test]
    fn caret_window_keeps_the_caret_visible() {
        let text = "/very/long/path/that/does/not/fit";
        assert_eq!(
            caret_display(text, 5, true, 80),
            "/very▏/long/path/that/does/not/fit"
        );
        assert_eq!(caret_display(text, 5, false, 80), text);
        let shown = caret_display(text, text.len(), true, 12);
        assert_eq!(shown, "…es/not/fit▏");
        assert_eq!(shown.width(), 12);
        assert_eq!(tail_cols("abcdef", 3), "def");
    }

    #[test]
    fn terminal_folder_is_used_only_on_the_bound_host() {
        let wd = |host: &str, path: &str| WorkingDir {
            host: host.into(),
            path: path.into(),
        };
        let bound = vec!["10.0.0.5".to_string()];
        assert_eq!(term_folder(None, &bound), TermFolder::Unknown);
        // Connected by IP: the shell's name only matches once `hostname` on the server is known.
        let here = wd("web01", "/var/log");
        assert_eq!(
            term_folder(Some(&here), &bound),
            TermFolder::Elsewhere("web01")
        );
        let bound = vec!["10.0.0.5".to_string(), "web01".to_string()];
        assert_eq!(
            term_folder(Some(&here), &bound),
            TermFolder::Here("/var/log")
        );
        // A nested ssh to another machine is never followed.
        let nested = wd("db02", "/root");
        assert_eq!(
            term_folder(Some(&nested), &bound),
            TermFolder::Elsewhere("db02")
        );
        let anonymous = wd("", "/tmp");
        assert_eq!(
            term_folder(Some(&anonymous), &bound),
            TermFolder::Elsewhere("")
        );
    }

    #[test]
    fn the_servers_own_hostname_replaces_a_typed_alias() {
        // Fable R1 M5: after `hostname` answers, an alias like "web01" no longer matches a nested web01.dev shell.
        assert_eq!(
            bound_after_hostname("web01", "web01.prod.example".into()),
            vec!["web01.prod.example".to_string()]
        );
        // An IP the user connected to stays valid next to the server's name.
        assert_eq!(
            bound_after_hostname("10.0.0.5", "web01".into()),
            vec!["web01".to_string(), "10.0.0.5".to_string()]
        );
        assert_eq!(
            bound_after_hostname("::1", "box".into()),
            vec!["box".to_string(), "::1".to_string()]
        );
        let bound = bound_after_hostname("10.0.0.5", "web01".into());
        let short = WorkingDir {
            host: "10".into(),
            path: "/x".into(),
        };
        assert_eq!(
            term_folder(Some(&short), &bound),
            TermFolder::Elsewhere("10")
        );
    }

    #[test]
    fn cards_are_keyboard_operable_with_a_safe_default() {
        // Tab / arrows move, Enter / Space press, Escape cancels, A toggles apply-to-all.
        assert_eq!(nav_key("tab", false), NavKey::Move(1));
        assert_eq!(nav_key("tab", true), NavKey::Move(-1));
        assert_eq!(nav_key("right", false), NavKey::Move(1));
        assert_eq!(nav_key("left", false), NavKey::Move(-1));
        assert_eq!(nav_key("enter", false), NavKey::Press);
        assert_eq!(nav_key("space", false), NavKey::Press);
        assert_eq!(nav_key("escape", false), NavKey::Cancel);
        assert_eq!(nav_key("a", false), NavKey::ToggleAll);
        assert_eq!(nav_key("x", false), NavKey::Ignored);
        assert_eq!(move_selection(Some(3), 1, 4), Some(0), "wraps");
        assert_eq!(move_selection(Some(0), -1, 4), Some(3));
        assert_eq!(move_selection(None, 1, 2), Some(0));
        assert_eq!(move_selection(None, -1, 2), Some(1));
        // The first button of every card is the safe one (Escape presses it), and it is the default off PROD.
        for id in [CardId::Conflict(1), CardId::Delete(1), CardId::Chmod] {
            let first = card_actions(id)[0];
            assert!(!first.destructive(), "{id:?}");
            assert!(card_actions(id).iter().any(|a| a.destructive()), "{id:?}");
        }
        assert_eq!(default_selection(false), Some(0), "Enter = the safe button");
        assert_eq!(default_selection(true), None, "no Enter default on PROD");
    }

    #[test]
    fn prod_needs_a_second_deliberate_press_for_destructive_actions() {
        for action in [
            CardAction::Overwrite,
            CardAction::Delete,
            CardAction::ChmodApply,
        ] {
            assert_eq!(press_outcome(action, false, None), PressOutcome::Execute);
            assert_eq!(press_outcome(action, true, None), PressOutcome::Arm);
            assert_eq!(
                press_outcome(action, true, Some(action)),
                PressOutcome::Execute
            );
            // Arming one button doesn't arm another.
            assert_eq!(
                press_outcome(action, true, Some(CardAction::Skip)),
                PressOutcome::Arm
            );
        }
        for safe in [
            CardAction::Skip,
            CardAction::Rename,
            CardAction::NewerOnly,
            CardAction::Cancel,
        ] {
            assert_eq!(press_outcome(safe, true, None), PressOutcome::Execute);
        }
    }

    #[test]
    fn permissions_parse_as_octal_only() {
        assert_eq!(parse_octal("755"), Some(0o755));
        assert_eq!(parse_octal(" 0644 "), Some(0o644));
        assert_eq!(parse_octal("4755"), Some(0o4755));
        assert_eq!(parse_octal("888"), None);
        assert_eq!(parse_octal("77777"), None);
        assert_eq!(parse_octal(""), None);
        assert_eq!(parse_octal("rwx"), None);
    }

    #[test]
    fn conflict_cards_name_both_sides_and_the_host() {
        let now = 1_800_000_000u64;
        let card = ConflictCard {
            id: 1,
            name: "app.conf".into(),
            upload: true,
            target: "/etc/app.conf".into(),
            local: (2048, Some((now - 120) as u32)),
            remote: (10, None),
        };
        let l = conflict_lines(&card, "root@web01", now);
        assert_eq!(l.headline, "“app.conf” already exists on root@web01");
        assert!(
            l.existing.starts_with("On the server: 10 B"),
            "{}",
            l.existing
        );
        assert!(l.existing.ends_with("date unknown"), "{}", l.existing);
        assert!(
            l.incoming.starts_with("Uploading: 2.0 KB"),
            "{}",
            l.incoming
        );
        let down = ConflictCard {
            upload: false,
            ..card
        };
        let l = conflict_lines(&down, "root@web01", now);
        assert!(l.headline.contains("on your computer"));
        assert!(
            l.existing.starts_with("On this computer: 2.0 KB"),
            "{}",
            l.existing
        );
        assert!(
            l.incoming.starts_with("Downloading: 10 B"),
            "{}",
            l.incoming
        );
    }
}
