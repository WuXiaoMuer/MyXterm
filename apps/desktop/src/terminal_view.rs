//! One terminal pane: identity strip + GPU-painted grid + input, selection, scrollback and the paste guard.

use crate::connect::SshTarget;
use crate::keys::{self, Mods};
use crate::theme::{self, c, color, size};
use crate::{ClearScrollback, Copy, Paste, ZoomIn, ZoomOut, ZoomReset};
use futures::StreamExt;
use gpui::{
    App, Bounds, ClipboardItem, Context, ElementInputHandler, Entity, EntityInputHandler,
    EventEmitter, FocusHandle, Focusable, FontStyle, FontWeight, KeyDownEvent, MouseButton,
    MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, Point, ScrollEvent, SharedString, Task,
    TextAlign, TextRun, UTF16Selection, UnderlineStyle, Window, canvas, div, fill, font, point,
    prelude::*, px, size as gsize,
};
use myxterm_terminal::{Command, Notice, Palette, SelectKind, Session, Size, Snapshot};
use unicode_width::UnicodeWidthChar;

const PAD: f32 = 6.0;

#[derive(Debug, Clone)]
pub enum Identity {
    Local { shell: String },
    Ssh(SshTarget),
}

pub enum TerminalEvent {
    TitleChanged,
    Exited,
    CloseRequested,
    /// User input while broadcasting (multi-input): the workspace forwards it to the other panes.
    Input(Vec<u8>),
    /// A confirmed paste while broadcasting; each receiver applies its own bracketed-paste mode.
    Pasted(String),
}

pub struct TerminalView {
    session: Session,
    focus: FocusHandle,
    palette: Palette,
    identity: Identity,
    title: String,
    exited: bool,
    font_size: f32,
    cell: (Pixels, Pixels),
    bounds: Option<Bounds<Pixels>>,
    scroll_acc: f32,
    selecting: bool,
    option_as_meta: bool,
    pending_paste: Option<PendingPaste>,
    /// IME pre-edit text (e.g. Japanese/Chinese composition), drawn at the cursor until committed.
    marked: Option<String>,
    /// Cursor cell from the last frame, for placing the IME candidate window.
    last_cursor: Option<(u16, u16)>,
    /// Multi-input: report typed bytes and pastes as events so the workspace can mirror them.
    broadcast: bool,
    _io: Task<()>,
}

struct PendingPaste {
    text: String,
    lines: usize,
    hidden: usize,
}

impl EventEmitter<TerminalEvent> for TerminalView {}

impl Focusable for TerminalView {
    fn focus_handle(&self, _cx: &App) -> FocusHandle {
        self.focus.clone()
    }
}

/// Characters a paste should never carry silently (SAFE-101 v1.0 subset): C0/C1 controls except tab/CR/LF,
/// zero-width characters and bidirectional overrides.
fn is_hidden(ch: char) -> bool {
    (ch.is_control() && !matches!(ch, '\t' | '\n' | '\r'))
        || matches!(ch, '\u{200B}'..='\u{200D}' | '\u{2060}' | '\u{FEFF}' | '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}')
}

impl TerminalView {
    /// Starts `cmd` on a PTY and creates the view. Fails if the process can't be started.
    pub fn open(
        cmd: Command,
        identity: Identity,
        cx: &mut App,
    ) -> std::io::Result<Entity<TerminalView>> {
        let (tx, rx) = futures::channel::mpsc::unbounded::<Notice>();
        let initial = Size {
            cols: 100,
            rows: 30,
            cell_width: 8,
            cell_height: 16,
        };
        let session = Session::spawn(&cmd, initial, move |n| {
            let _ = tx.unbounded_send(n);
        })?;
        Ok(cx.new(|cx| TerminalView::from_parts(session, rx, identity, cx)))
    }

    fn from_parts(
        session: Session,
        mut rx: futures::channel::mpsc::UnboundedReceiver<Notice>,
        identity: Identity,
        cx: &mut Context<Self>,
    ) -> TerminalView {
        let io = cx.spawn(async move |this, cx| {
            while let Some(first) = rx.next().await {
                // Coalesce a burst of notices into one redraw.
                let mut batch = vec![first];
                while let Ok(n) = rx.try_recv() {
                    batch.push(n);
                }
                if this.update(cx, |view, cx| view.handle(batch, cx)).is_err() {
                    break;
                }
            }
        });
        let title = match &identity {
            Identity::Local { shell } => shell.clone(),
            Identity::Ssh(t) => t.label(),
        };
        TerminalView {
            session,
            focus: cx.focus_handle(),
            palette: Palette::default(),
            identity,
            title,
            exited: false,
            font_size: size::TERMINAL_FONT,
            cell: (px(8.0), px(16.0)),
            bounds: None,
            scroll_acc: 0.0,
            selecting: false,
            option_as_meta: false,
            pending_paste: None,
            marked: None,
            last_cursor: None,
            broadcast: false,
            _io: io,
        }
    }

    pub fn title(&self) -> &str {
        &self.title
    }

    pub fn identity(&self) -> &Identity {
        &self.identity
    }

    pub fn exited(&self) -> bool {
        self.exited
    }

    pub fn set_broadcast(&mut self, on: bool) {
        self.broadcast = on;
    }

    /// Input mirrored from another pane (multi-input). Never re-broadcast.
    pub fn send_input(&mut self, bytes: &[u8], cx: &mut Context<Self>) {
        if self.exited {
            return;
        }
        self.session.scroll_to_bottom();
        self.session.write(bytes.to_vec());
        cx.notify();
    }

    /// A paste mirrored from another pane (multi-input), already confirmed there.
    pub fn send_paste(&mut self, text: &str, cx: &mut Context<Self>) {
        if self.exited {
            return;
        }
        self.session.scroll_to_bottom();
        self.session.paste(text);
        cx.notify();
    }

    /// Writes user input to this pane's PTY and, while broadcasting, reports it for the other panes.
    fn typed(&mut self, bytes: Vec<u8>, cx: &mut Context<Self>) {
        if self.broadcast {
            cx.emit(TerminalEvent::Input(bytes.clone()));
        }
        self.session.write(bytes);
    }

    fn pasted(&mut self, text: &str, cx: &mut Context<Self>) {
        if self.broadcast {
            cx.emit(TerminalEvent::Pasted(text.to_string()));
        }
        self.session.paste(text);
    }

    pub fn grid_size(&self) -> (u16, u16) {
        let s = self.session.size();
        (s.cols, s.rows)
    }

    fn handle(&mut self, batch: Vec<Notice>, cx: &mut Context<Self>) {
        for n in batch {
            match n {
                Notice::Damage | Notice::Bell => {}
                Notice::Title(t) => {
                    self.title = if t.trim().is_empty() {
                        match &self.identity {
                            Identity::Local { shell } => shell.clone(),
                            Identity::Ssh(s) => s.label(),
                        }
                    } else {
                        t
                    };
                    cx.emit(TerminalEvent::TitleChanged);
                }
                Notice::Exited => {
                    self.exited = true;
                    cx.emit(TerminalEvent::Exited);
                }
            }
        }
        // OSC 52 clipboard writes from remote programs are dropped in v0.1 (never applied silently).
        let _ = self.session.take_clipboard_request();
        cx.notify();
    }

    /// Called from the canvas prepaint with the real bounds: fits the grid to the pane.
    fn layout(
        &mut self,
        bounds: Bounds<Pixels>,
        cell_w: Pixels,
        line_h: Pixels,
        cx: &mut Context<Self>,
    ) {
        self.bounds = Some(bounds);
        self.cell = (cell_w, line_h);
        let w = (f32::from(bounds.size.width) - 2.0 * PAD).max(0.0);
        let h = (f32::from(bounds.size.height) - 2.0 * PAD).max(0.0);
        let cols = (w / f32::from(cell_w)).floor().clamp(2.0, 1000.0) as u16;
        let rows = (h / f32::from(line_h)).floor().clamp(1.0, 500.0) as u16;
        let new = Size {
            cols,
            rows,
            cell_width: f32::from(cell_w) as u16,
            cell_height: f32::from(line_h) as u16,
        };
        if new != self.session.size() {
            self.session.resize(new);
            cx.notify();
        }
    }

    fn cell_at(&self, pos: Point<Pixels>) -> (u16, u16) {
        let Some(b) = self.bounds else { return (0, 0) };
        let x = (f32::from(pos.x - b.origin.x) - PAD) / f32::from(self.cell.0);
        let y = (f32::from(pos.y - b.origin.y) - PAD) / f32::from(self.cell.1);
        (x.max(0.0) as u16, y.max(0.0) as u16)
    }

    fn key_down(&mut self, ev: &KeyDownEvent, _window: &mut Window, cx: &mut Context<Self>) {
        let k = &ev.keystroke;
        if std::env::var_os("MYXTERM_DEBUG_KEYS").is_some() {
            // Opt-in diagnostics; never on by default (typed secrets must not reach logs).
            eprintln!(
                "key: key={:?} key_char={:?} mods={:?} held={} prefer_char={}",
                k.key, k.key_char, k.modifiers, ev.is_held, ev.prefer_character_input
            );
        }
        if k.modifiers.platform {
            return; // Cmd shortcuts are app actions (UI_SPEC §6).
        }
        if let Some(p) = &self.pending_paste {
            match k.key.as_str() {
                "enter" => {
                    let text = p.text.clone();
                    self.pending_paste = None;
                    self.pasted(&text, cx);
                }
                "escape" => self.pending_paste = None,
                _ => {}
            }
            cx.stop_propagation();
            cx.notify();
            return;
        }
        if self.exited {
            if k.key == "enter" {
                cx.emit(TerminalEvent::CloseRequested);
            }
            cx.stop_propagation();
            return;
        }
        if self.marked.is_some() {
            return; // An IME composition is in progress: every key belongs to the input method.
        }
        let mods = Mods {
            ctrl: k.modifiers.control,
            alt: k.modifiers.alt,
            shift: k.modifiers.shift,
        };
        // Plain text goes through the OS text-input system (EntityInputHandler below), which gives correct results for
        // every keyboard layout, dead keys, IME, dictation and accessibility tools. Only control/navigation keys and
        // Ctrl/Meta chords are translated here.
        if keys::is_plain_text(&k.key, mods, self.option_as_meta) {
            return;
        }
        if let Some(bytes) = keys::to_bytes(
            &k.key,
            k.key_char.as_deref(),
            mods,
            self.session.app_cursor(),
            self.option_as_meta,
        ) {
            self.session.scroll_to_bottom();
            self.session.selection_clear();
            self.typed(bytes, cx);
            cx.stop_propagation();
            cx.notify();
        }
    }

    fn mouse_down(&mut self, ev: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.focus, cx);
        let (col, row) = self.cell_at(ev.position);
        let kind = match ev.click_count {
            2 => SelectKind::Word,
            n if n >= 3 => SelectKind::Line,
            _ if ev.modifiers.alt => SelectKind::Block,
            _ => SelectKind::Simple,
        };
        self.session.selection_start(col, row, kind);
        self.selecting = true;
        cx.notify();
    }

    fn mouse_move(&mut self, ev: &MouseMoveEvent, _window: &mut Window, cx: &mut Context<Self>) {
        if self.selecting && ev.pressed_button == Some(MouseButton::Left) {
            let (col, row) = self.cell_at(ev.position);
            self.session.selection_update(col, row);
            cx.notify();
        }
    }

    fn mouse_up(&mut self, _ev: &MouseUpEvent, _window: &mut Window, cx: &mut Context<Self>) {
        self.selecting = false;
        cx.notify();
    }

    fn scroll_wheel(&mut self, ev: &ScrollEvent, _window: &mut Window, cx: &mut Context<Self>) {
        let line_h = self.cell.1;
        self.scroll_acc += f32::from(ev.delta.pixel_delta(line_h).y) / f32::from(line_h);
        let lines = self.scroll_acc.trunc();
        if lines == 0.0 {
            return;
        }
        self.scroll_acc -= lines;
        let snap_alt = self.session.snapshot(&self.palette).alt_screen;
        if snap_alt {
            // Alternate screen (vim, less, htop): wheel becomes arrow keys, as most terminals do.
            let seq: &[u8] = if self.session.app_cursor() {
                if lines > 0.0 { b"\x1bOA" } else { b"\x1bOB" }
            } else if lines > 0.0 {
                b"\x1b[A"
            } else {
                b"\x1b[B"
            };
            for _ in 0..(lines.abs() as usize).min(50) {
                self.session.write(seq.to_vec());
            }
        } else {
            self.session.scroll(lines as i32);
        }
        cx.notify();
    }

    fn copy(&mut self, _: &Copy, _window: &mut Window, cx: &mut Context<Self>) {
        if let Some(text) = self.session.selection_text() {
            cx.write_to_clipboard(ClipboardItem::new_string(text));
        }
    }

    fn paste(&mut self, _: &Paste, _window: &mut Window, cx: &mut Context<Self>) {
        let Some(text) = cx.read_from_clipboard().and_then(|i| i.text()) else {
            return;
        };
        if self.exited || text.is_empty() {
            return;
        }
        let lines = text.trim_end_matches(['\n', '\r']).lines().count();
        let hidden = text.chars().filter(|c| is_hidden(*c)).count();
        if lines > 1 || hidden > 0 {
            // Paste guard (TERM-009 / SAFE-101): never send multi-line or hidden-character pastes without a deliberate Enter.
            self.pending_paste = Some(PendingPaste {
                text,
                lines,
                hidden,
            });
        } else {
            self.session.scroll_to_bottom();
            self.pasted(&text, cx);
        }
        cx.notify();
    }

    fn clear_scrollback(
        &mut self,
        _: &ClearScrollback,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.session.clear_scrollback();
        cx.notify();
    }

    fn zoom(&mut self, delta: f32, cx: &mut Context<Self>) {
        self.font_size = if delta == 0.0 {
            size::TERMINAL_FONT
        } else {
            (self.font_size + delta).clamp(size::TERMINAL_FONT_MIN, size::TERMINAL_FONT_MAX)
        };
        cx.notify();
    }

    fn identity_strip(&self) -> impl IntoElement {
        let (tag, tag_bg, text, band) = match &self.identity {
            Identity::Local { shell } => (
                "LOCAL",
                color::LOCAL,
                format!("{shell} on {}", crate::platform::local_label()),
                color::LOCAL,
            ),
            Identity::Ssh(t) => {
                let via = t
                    .jump
                    .as_ref()
                    .map(|j| format!("  ·  via {j}"))
                    .unwrap_or_default();
                (
                    "SSH",
                    color::ACCENT,
                    format!("{}{via}  ·  system OpenSSH (reported)", t.label()),
                    color::SEPARATOR_STRONG,
                )
            }
        };
        let state = if self.exited {
            Some(("EXITED", color::WARN))
        } else {
            None
        };
        div()
            .flex()
            .flex_col()
            .flex_none()
            .child(
                div()
                    .h(px(size::IDENTITY_STRIP))
                    .px_2()
                    .flex()
                    .items_center()
                    .gap_2()
                    .bg(c(color::APP))
                    .text_size(px(size::UI_SECONDARY))
                    .text_color(c(color::TEXT_SECONDARY))
                    .child(
                        div()
                            .px_1()
                            .bg(c(tag_bg))
                            .text_color(c(color::ON_FILL))
                            .font_weight(FontWeight::BOLD)
                            .text_size(px(11.0))
                            .child(tag),
                    )
                    .child(
                        div()
                            .font_family(theme::MONO_FONT)
                            .text_color(c(color::TEXT))
                            .child(text),
                    )
                    .when_some(state, |d, (label, col)| {
                        d.child(
                            div()
                                .px_1()
                                .bg(c(col))
                                .text_color(c(color::ON_FILL))
                                .font_weight(FontWeight::BOLD)
                                .text_size(px(11.0))
                                .child(label),
                        )
                    }),
            )
            .child(div().h(px(size::BAND)).bg(c(band)))
    }

    fn overlay(&self) -> Option<impl IntoElement> {
        let (title, body, hint) = if let Some(p) = &self.pending_paste {
            let mut body = format!(
                "You're about to paste {} line{}.",
                p.lines,
                if p.lines == 1 { "" } else { "s" }
            );
            if p.hidden > 0 {
                body.push_str(&format!(" It contains {} hidden or control character{} (zero-width, bidi or control codes).", p.hidden, if p.hidden == 1 { "" } else { "s" }));
            }
            ("Confirm paste", body, "Enter: paste   ·   Esc: cancel")
        } else {
            return None;
        };
        Some(
            div()
                .absolute()
                .top(px(12.0))
                .left(px(12.0))
                .right(px(12.0))
                .flex()
                .justify_center()
                .child(
                    div()
                        .max_w(px(560.0))
                        .p_3()
                        .bg(c(color::RAISED))
                        .border_1()
                        .border_color(c(color::SEPARATOR_STRONG))
                        .rounded(px(6.0))
                        .shadow_lg()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .text_size(px(size::UI_TEXT))
                        .text_color(c(color::TEXT))
                        .child(div().font_weight(FontWeight::SEMIBOLD).child(title))
                        .child(div().text_color(c(color::TEXT_SECONDARY)).child(body))
                        .child(
                            div()
                                .pt_1()
                                .text_color(c(color::TEXT_TERTIARY))
                                .text_size(px(size::UI_SECONDARY))
                                .child(hint),
                        ),
                ),
        )
    }
}

impl Render for TerminalView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mono = font(theme::MONO_FONT);
        let font_size = px(self.font_size);
        let font_id = window.text_system().resolve_font(&mono);
        let cell_w = window
            .text_system()
            .advance(font_id, font_size, 'm')
            .map(|s| s.width)
            .unwrap_or(px(8.0));
        let line_h = px((self.font_size * size::LINE_HEIGHT).round());
        let snapshot = self.session.snapshot(&self.palette);
        let palette = self.palette.clone();
        let focused = self.focus.is_focused(window);
        let entity = cx.entity();
        let input_entity = cx.entity();
        let input_focus = self.focus.clone();
        self.last_cursor = snapshot.cursor.map(|c| (c.col, c.row));
        let marked = self.marked.clone();

        div()
            .flex()
            .flex_col()
            .size_full()
            .child(self.identity_strip())
            .child(
                div()
                    .id("terminal")
                    .flex_1()
                    .relative()
                    .overflow_hidden()
                    .bg(c(palette.background))
                    .track_focus(&self.focus)
                    .key_context("Terminal")
                    .on_key_down(cx.listener(Self::key_down))
                    .on_mouse_down(MouseButton::Left, cx.listener(Self::mouse_down))
                    .on_mouse_move(cx.listener(Self::mouse_move))
                    .on_mouse_up(MouseButton::Left, cx.listener(Self::mouse_up))
                    .on_scroll(cx.listener(Self::scroll_wheel))
                    .on_action(cx.listener(Self::copy))
                    .on_action(cx.listener(Self::paste))
                    .on_action(cx.listener(Self::clear_scrollback))
                    .on_action(cx.listener(|this, _: &ZoomIn, _, cx| this.zoom(1.0, cx)))
                    .on_action(cx.listener(|this, _: &ZoomOut, _, cx| this.zoom(-1.0, cx)))
                    .on_action(cx.listener(|this, _: &ZoomReset, _, cx| this.zoom(0.0, cx)))
                    .child(
                        canvas(
                            move |bounds, _window, cx| {
                                entity
                                    .update(cx, |view, cx| view.layout(bounds, cell_w, line_h, cx));
                            },
                            move |bounds, (), window, cx| {
                                window.handle_input(
                                    &input_focus,
                                    ElementInputHandler::new(bounds, input_entity),
                                    cx,
                                );
                                paint_grid(
                                    &snapshot,
                                    &palette,
                                    bounds,
                                    mono.clone(),
                                    font_size,
                                    cell_w,
                                    line_h,
                                    focused,
                                    window,
                                    cx,
                                );
                                if let Some(text) = marked.filter(|t| !t.is_empty()) {
                                    paint_marked(
                                        &snapshot, &palette, bounds, mono, font_size, cell_w,
                                        line_h, &text, window, cx,
                                    );
                                }
                            },
                        )
                        .size_full(),
                    )
                    .when_some(self.overlay(), |d, o| d.child(o)),
            )
            .when(self.exited, |d| {
                // In the layout (not an overlay), so the last output, usually the reason, stays readable.
                d.child(
                    div()
                        .h(px(28.0))
                        .flex_none()
                        .px_3()
                        .flex()
                        .items_center()
                        .gap_3()
                        .bg(c(color::RAISED))
                        .border_t_1()
                        .border_color(c(color::WARN))
                        .text_size(px(size::UI_SECONDARY))
                        .child(
                            div()
                                .text_color(c(color::WARN))
                                .font_weight(FontWeight::SEMIBOLD)
                                .child("Session ended"),
                        )
                        .child(
                            div()
                                .text_color(c(color::TEXT_SECONDARY))
                                .child("The process in this tab has exited."),
                        )
                        .child(
                            div()
                                .text_color(c(color::TEXT_TERTIARY))
                                .child("Enter: close tab   ·   ⌘T: new tab"),
                        ),
                )
            })
    }
}

#[allow(clippy::too_many_arguments)]
fn paint_grid(
    snap: &Snapshot,
    palette: &Palette,
    bounds: Bounds<Pixels>,
    mono: gpui::Font,
    font_size: Pixels,
    cell_w: Pixels,
    line_h: Pixels,
    focused: bool,
    window: &mut Window,
    cx: &mut App,
) {
    let origin = point(bounds.origin.x + px(PAD), bounds.origin.y + px(PAD));
    let selection_bg = c(palette.selection);
    for (row, line) in snap.lines.iter().enumerate() {
        if line.text.is_empty() {
            continue;
        }
        let y = origin.y + line_h * row as f32;
        // Backgrounds and selection: walk runs in cell units (wide characters take two cells).
        let mut col = 0usize;
        let mut byte = 0usize;
        let mut runs = Vec::with_capacity(line.runs.len());
        for run in &line.runs {
            let text = &line.text[byte..byte + run.len];
            let cells: usize = text
                .chars()
                .map(|ch| UnicodeWidthChar::width(ch).unwrap_or(1).max(1))
                .sum::<usize>()
                - text
                    .chars()
                    .filter(|ch| UnicodeWidthChar::width(*ch) == Some(0))
                    .count();
            let bg = if run.selected {
                Some(selection_bg)
            } else {
                run.bg.map(c)
            };
            if let Some(bg) = bg {
                let x = origin.x + cell_w * col as f32;
                window.paint_quad(fill(
                    Bounds::new(point(x, y), gsize(cell_w * cells as f32, line_h)),
                    bg,
                ));
            }
            let mut f = mono.clone();
            if run.bold {
                f.weight = FontWeight::BOLD;
            }
            if run.italic {
                f.style = FontStyle::Italic;
            }
            runs.push(TextRun {
                len: run.len,
                font: f,
                color: c(run.fg),
                background_color: None,
                underline: run.underline.then(|| UnderlineStyle {
                    thickness: px(1.0),
                    color: Some(c(run.fg)),
                    wavy: false,
                }),
                strikethrough: None,
            });
            col += cells;
            byte += run.len;
        }
        paint_text(
            &line.text, &runs, origin.x, y, cell_w, line_h, font_size, window, cx,
        );
    }

    // Cursor: filled block when focused (character redrawn in the "on fill" colour), hollow when not.
    if let Some(cur) = snap
        .cursor
        .filter(|c| c.visible && snap.display_offset == 0)
    {
        let x = origin.x + cell_w * f32::from(cur.col);
        let y = origin.y + line_h * f32::from(cur.row);
        let rect = Bounds::new(point(x, y), gsize(cell_w, line_h));
        if focused {
            window.paint_quad(fill(rect, c(palette.cursor)));
            if let Some(ch) = char_at_cell(snap, cur.row, cur.col).filter(|ch| !ch.is_whitespace())
            {
                let run = TextRun {
                    len: ch.len_utf8(),
                    font: mono,
                    color: c(color::ON_FILL),
                    background_color: None,
                    underline: None,
                    strikethrough: None,
                };
                let shaped = window.text_system().shape_line(
                    SharedString::from(ch.to_string()),
                    font_size,
                    &[run],
                    Some(cell_w),
                );
                let _ = shaped.paint(point(x, y), line_h, TextAlign::Left, None, window, cx);
            }
        } else {
            window.paint_quad(gpui::outline(
                rect,
                c(palette.cursor),
                gpui::BorderStyle::Solid,
            ));
        }
    }
}

fn char_at_cell(snap: &Snapshot, row: u16, col: u16) -> Option<char> {
    let line = snap.lines.get(usize::from(row))?;
    let mut c = 0usize;
    for ch in line.text.chars() {
        let w = UnicodeWidthChar::width(ch).unwrap_or(1);
        if w == 0 {
            continue;
        }
        if c == usize::from(col) {
            return Some(ch);
        }
        c += w;
        if c > usize::from(col) {
            return None;
        }
    }
    None
}

/// Draws IME pre-edit text over the cursor, underlined, on the raised surface colour.
#[allow(clippy::too_many_arguments)]
fn paint_marked(
    snap: &Snapshot,
    palette: &Palette,
    bounds: Bounds<Pixels>,
    mono: gpui::Font,
    font_size: Pixels,
    cell_w: Pixels,
    line_h: Pixels,
    text: &str,
    window: &mut Window,
    cx: &mut App,
) {
    let Some(cur) = snap.cursor else { return };
    let x = bounds.origin.x + px(PAD) + cell_w * f32::from(cur.col);
    let y = bounds.origin.y + px(PAD) + line_h * f32::from(cur.row);
    let cells: usize = text
        .chars()
        .map(|ch| UnicodeWidthChar::width(ch).unwrap_or(1))
        .sum();
    window.paint_quad(fill(
        Bounds::new(point(x, y), gsize(cell_w * cells.max(1) as f32, line_h)),
        c(color::RAISED),
    ));
    let run = TextRun {
        len: text.len(),
        font: mono,
        color: c(palette.foreground),
        background_color: None,
        underline: Some(UnderlineStyle {
            thickness: px(1.0),
            color: Some(c(palette.cursor)),
            wavy: false,
        }),
        strikethrough: None,
    };
    let shaped = window.text_system().shape_line(
        SharedString::from(text.to_string()),
        font_size,
        &[run],
        None,
    );
    let _ = shaped.paint(point(x, y), line_h, TextAlign::Left, None, window, cx);
}

fn utf16_len(s: &str) -> usize {
    s.encode_utf16().count()
}

/// OS text input (insertText / IME composition). Committed text is written to the PTY; pre-edit text is only drawn.
impl EntityInputHandler for TerminalView {
    fn text_for_range(
        &mut self,
        range: std::ops::Range<usize>,
        adjusted_range: &mut Option<std::ops::Range<usize>>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<String> {
        let marked = self.marked.clone().unwrap_or_default();
        let units: Vec<u16> = marked.encode_utf16().collect();
        let end = range.end.min(units.len());
        let start = range.start.min(end);
        adjusted_range.replace(start..end);
        Some(String::from_utf16_lossy(&units[start..end]))
    }

    fn selected_text_range(
        &mut self,
        _ignore_disabled_input: bool,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        let len = self.marked.as_deref().map_or(0, utf16_len);
        Some(UTF16Selection {
            range: len..len,
            reversed: false,
        })
    }

    fn marked_text_range(
        &self,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<std::ops::Range<usize>> {
        self.marked.as_deref().map(|m| 0..utf16_len(m))
    }

    fn unmark_text(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        self.marked = None;
        cx.notify();
    }

    fn replace_text_in_range(
        &mut self,
        _range: Option<std::ops::Range<usize>>,
        text: &str,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.marked = None;
        if text.is_empty() || self.exited || self.pending_paste.is_some() {
            cx.notify();
            return;
        }
        // Committed text from the keyboard / IME / dictation. Newlines become CR like a typed Enter.
        let bytes = text.replace("\r\n", "\r").replace('\n', "\r").into_bytes();
        self.session.scroll_to_bottom();
        self.session.selection_clear();
        self.typed(bytes, cx);
        cx.notify();
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        _range: Option<std::ops::Range<usize>>,
        new_text: &str,
        _new_selected_range: Option<std::ops::Range<usize>>,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.marked = (!new_text.is_empty()).then(|| new_text.to_string());
        cx.notify();
    }

    fn bounds_for_range(
        &mut self,
        _range_utf16: std::ops::Range<usize>,
        element_bounds: Bounds<Pixels>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        // Where the IME candidate window should appear: just at the cursor cell.
        let (col, row) = self.last_cursor.unwrap_or((0, 0));
        let (cw, lh) = self.cell;
        Some(Bounds::new(
            point(
                element_bounds.origin.x + px(PAD) + cw * f32::from(col),
                element_bounds.origin.y + px(PAD) + lh * f32::from(row),
            ),
            gsize(cw, lh),
        ))
    }

    fn character_index_for_point(
        &mut self,
        _point: Point<Pixels>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<usize> {
        None
    }

    fn accepts_text_input(&self, _window: &mut Window, _cx: &mut Context<Self>) -> bool {
        !self.exited
    }
}

/// Clips styled runs to the byte range `start..end` of the line.
fn runs_for(runs: &[TextRun], start: usize, end: usize) -> Vec<TextRun> {
    let mut out = Vec::new();
    let mut pos = 0usize;
    for r in runs {
        let (a, b) = (pos, pos + r.len);
        pos = b;
        let (s, e) = (a.max(start), b.min(end));
        if s < e {
            let mut clipped = r.clone();
            clipped.len = e - s;
            out.push(clipped);
        }
    }
    out
}

/// Paints one line on the cell grid. ASCII lines are shaped once with every glyph forced to one cell (fast path);
/// lines with wide characters are split so each wide glyph is centred in its two cells and never squeezes its neighbours.
#[allow(clippy::too_many_arguments)]
fn paint_text(
    text: &str,
    runs: &[TextRun],
    x0: Pixels,
    y: Pixels,
    cell_w: Pixels,
    line_h: Pixels,
    font_size: Pixels,
    window: &mut Window,
    cx: &mut App,
) {
    let paint = |start: usize,
                 end: usize,
                 col: usize,
                 force: Option<Pixels>,
                 center_cells: usize,
                 window: &mut Window,
                 cx: &mut App| {
        if start >= end {
            return;
        }
        let shaped = window.text_system().shape_line(
            SharedString::from(text[start..end].to_string()),
            font_size,
            &runs_for(runs, start, end),
            force,
        );
        let mut x = x0 + cell_w * col as f32;
        if center_cells > 0 {
            let slot = cell_w * center_cells as f32;
            if shaped.width < slot {
                x += (slot - shaped.width) / 2.0;
            }
        }
        let _ = shaped.paint(point(x, y), line_h, TextAlign::Left, None, window, cx);
    };
    if text.is_ascii() {
        paint(0, text.len(), 0, Some(cell_w), 0, window, cx);
        return;
    }
    let (mut col, mut seg_start, mut seg_col) = (0usize, 0usize, 0usize);
    let mut chars = text.char_indices().peekable();
    while let Some((i, ch)) = chars.next() {
        match UnicodeWidthChar::width(ch).unwrap_or(1) {
            0 => {}
            2 => {
                paint(seg_start, i, seg_col, Some(cell_w), 0, window, cx);
                // Keep combining marks / variation selectors with their base glyph.
                let mut end = i + ch.len_utf8();
                while let Some(&(j, next)) = chars.peek() {
                    if UnicodeWidthChar::width(next) == Some(0) {
                        end = j + next.len_utf8();
                        chars.next();
                    } else {
                        break;
                    }
                }
                paint(i, end, col, None, 2, window, cx);
                col += 2;
                seg_start = end;
                seg_col = col;
            }
            _ => col += 1,
        }
    }
    paint(seg_start, text.len(), seg_col, Some(cell_w), 0, window, cx);
}
