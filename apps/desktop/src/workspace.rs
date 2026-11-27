//! The window: Sessions sidebar, tab bar, the active pane (terminal or tool tab), status bar, and the quick-connect box.

use crate::about::{self, AboutView};
use crate::connect::{self, SshTarget};
use crate::files_panel::FilesPanel;
use crate::terminal_view::{Identity, TerminalEvent, TerminalView};
use crate::theme::{self, c, color, size};
use crate::*;
use gpui::{
    AnyView, App, Context, Entity, FocusHandle, Focusable, FontWeight, KeyDownEvent, MouseButton,
    MouseDownEvent, Subscription, Window, div, prelude::*, px,
};
use myxterm_sessions::{Entry, Store, ssh_config};
use myxterm_terminal::Command;

const SIDEBAR_W: f32 = 260.0;
const ROW_H: f32 = 28.0;
/// Room for the macOS traffic lights in the transparent title bar.
const TRAFFIC_LIGHTS_W: f32 = 78.0;

enum Tab {
    Terminal {
        view: Entity<TerminalView>,
        session: Option<String>,
        files: Option<Entity<FilesPanel>>,
    },
    About(Entity<AboutView>),
}

impl Tab {
    fn title(&self, cx: &App) -> String {
        match self {
            Tab::Terminal { view, .. } => view.read(cx).title().to_string(),
            Tab::About(_) => "About MyXterm".into(),
        }
    }

    fn view(&self) -> AnyView {
        match self {
            Tab::Terminal { view, .. } => view.clone().into(),
            Tab::About(v) => v.clone().into(),
        }
    }
}

struct QuickConnectBox {
    text: String,
    error: Option<String>,
    focus: FocusHandle,
}

/// One visible row of the Sessions tree.
#[derive(Clone)]
enum Row {
    Group(&'static str, usize),
    Folder(String, usize),
    Local,
    Session(Entry, usize),
}

pub struct Workspace {
    tabs: Vec<Tab>,
    active: usize,
    quick: Option<QuickConnectBox>,
    banner: Option<String>,
    focus: FocusHandle,
    sidebar_open: bool,
    files_open: bool,
    store: Option<Store>,
    imported: Vec<Entry>,
    filter: String,
    filter_focus: FocusHandle,
    selected: Option<String>,
    _subs: Vec<Subscription>,
}

fn login_shell() -> String {
    std::env::var("SHELL")
        .ok()
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "/bin/zsh".into())
}

fn shell_name() -> String {
    let shell = login_shell();
    std::path::Path::new(&shell)
        .file_name()
        .map_or_else(|| shell.clone(), |s| s.to_string_lossy().into_owned())
}

fn target_of(e: &Entry) -> SshTarget {
    SshTarget {
        user: e.user.clone(),
        host: e.host.clone(),
        port: e.port,
        jump: e.jump.clone(),
        identity_file: e.identity_file.clone(),
    }
}

impl Workspace {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Workspace {
        let (store, banner) =
            match myxterm_sessions::data_dir().map(|d| Store::load(d.join("sessions.toml"))) {
                Some(Ok(s)) => (Some(s), None),
                Some(Err(e)) => (
                    None,
                    Some(format!(
                        "Saved sessions couldn't be read ({e}); the file was left untouched."
                    )),
                ),
                None => (
                    None,
                    Some("No home directory: saved sessions are unavailable.".into()),
                ),
            };
        let imported = ssh_config::import_user_config().entries;
        let mut ws = Workspace {
            tabs: Vec::new(),
            active: 0,
            quick: None,
            banner,
            focus: cx.focus_handle(),
            sidebar_open: true,
            files_open: false,
            store,
            imported,
            filter: String::new(),
            filter_focus: cx.focus_handle(),
            selected: None,
            _subs: Vec::new(),
        };
        ws.open_local(window, cx);
        ws
    }

    fn open_local(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // Login shell (`-l`), like Terminal.app, so the user's profile and PATH are loaded.
        let cmd = Command {
            program: Some(login_shell()),
            args: vec!["-l".into()],
            working_directory: std::env::var_os("HOME").map(std::path::PathBuf::from),
            ..Default::default()
        };
        self.open_terminal(
            cmd,
            Identity::Local {
                shell: shell_name(),
            },
            None,
            window,
            cx,
        );
    }

    fn open_entry(
        &mut self,
        entry: &Entry,
        force_new: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !force_new
            && let Some(i) = self
                .tabs
                .iter()
                .position(|t| matches!(t, Tab::Terminal { session: Some(s), .. } if *s == entry.id))
        {
            // An open session is focused, never duplicated (UI_SPEC §3); Shift+double-click opens another.
            self.activate(i, window, cx);
            return;
        }
        let target = target_of(entry);
        self.open_terminal(
            target.command(),
            Identity::Ssh(target),
            Some(entry.id.clone()),
            window,
            cx,
        );
    }

    fn open_terminal(
        &mut self,
        cmd: Command,
        identity: Identity,
        session: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match TerminalView::open(cmd, identity, cx) {
            Ok(view) => {
                let sub =
                    cx.subscribe_in(&view, window, |ws, view, ev: &TerminalEvent, window, cx| {
                        match ev {
                            TerminalEvent::TitleChanged | TerminalEvent::Exited => cx.notify(),
                            TerminalEvent::CloseRequested => {
                                if let Some(i) = ws.tabs.iter().position(
                                    |t| matches!(t, Tab::Terminal { view: v, .. } if v == view),
                                ) {
                                    ws.close(i, window, cx);
                                }
                            }
                        }
                    });
                self._subs.push(sub);
                self.tabs.push(Tab::Terminal {
                    view,
                    session,
                    files: None,
                });
                self.activate(self.tabs.len() - 1, window, cx);
            }
            Err(e) => {
                self.banner = Some(format!("Couldn't start the session: {e}"));
                cx.notify();
            }
        }
    }

    fn activate(&mut self, i: usize, window: &mut Window, cx: &mut Context<Self>) {
        if i >= self.tabs.len() {
            return;
        }
        self.active = i;
        if self.files_open {
            self.ensure_files(cx);
        }
        match &self.tabs[i] {
            Tab::Terminal { view, .. } => window.focus(&view.focus_handle(cx), cx),
            Tab::About(_) => window.focus(&self.focus, cx),
        }
        cx.notify();
    }

    /// Creates the active SSH tab's Files panel on first use (bound to that tab's host for its lifetime).
    fn ensure_files(&mut self, cx: &mut Context<Self>) {
        let Some(Tab::Terminal { view, files, .. }) = self.tabs.get_mut(self.active) else {
            return;
        };
        if files.is_some() {
            return;
        }
        if let Identity::Ssh(target) = view.read(cx).identity().clone() {
            *files = Some(cx.new(|cx| FilesPanel::new(&target, cx)));
        }
    }

    fn files_dock(&self, cx: &App) -> gpui::AnyElement {
        match self.tabs.get(self.active) {
            Some(Tab::Terminal {
                files: Some(panel), ..
            }) => panel.clone().into_any_element(),
            other => {
                let local = matches!(other, Some(Tab::Terminal { view, .. }) if matches!(view.read(cx).identity(), Identity::Local { .. }));
                div()
                    .size_full()
                    .p_3()
                    .bg(c(color::SURFACE))
                    .text_size(px(size::UI_TEXT))
                    .text_color(c(color::TEXT_SECONDARY))
                    .child(div().text_size(px(11.0)).font_weight(FontWeight::SEMIBOLD).pb_2().child("FILES"))
                    .child(if local {
                        "Files are shown for SSH sessions. This tab is a local shell: use Finder for local files."
                    } else {
                        "Open an SSH session to browse its files."
                    })
                    .into_any_element()
            }
        }
    }

    fn close(&mut self, i: usize, window: &mut Window, cx: &mut Context<Self>) {
        if i >= self.tabs.len() {
            return;
        }
        self.tabs.remove(i);
        if self.tabs.is_empty() {
            cx.quit(); // last tab closed: quit, like closing the last window
            return;
        }
        let next = self.active.min(self.tabs.len() - 1);
        self.activate(next, window, cx);
    }

    fn open_about(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(i) = self.tabs.iter().position(|t| matches!(t, Tab::About(_))) {
            self.activate(i, window, cx);
            return;
        }
        let view = cx.new(|_| AboutView::new());
        self.tabs.push(Tab::About(view));
        self.activate(self.tabs.len() - 1, window, cx);
    }

    fn open_quick_connect(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        self.quick = Some(QuickConnectBox {
            text: String::new(),
            error: None,
            focus,
        });
        cx.notify();
    }

    fn quick_key(&mut self, ev: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let k = &ev.keystroke;
        let Some(q) = self.quick.as_mut() else { return };
        cx.stop_propagation();
        if k.modifiers.platform && k.key == "v" {
            if let Some(text) = cx.read_from_clipboard().and_then(|i| i.text()) {
                // Paste-to-connect: only the first line, never submitted automatically (UI_SPEC §15).
                q.text.push_str(text.lines().next().unwrap_or("").trim());
                q.error = None;
                cx.notify();
            }
            return;
        }
        match k.key.as_str() {
            "escape" => {
                self.quick = None;
                self.activate(self.active, window, cx);
            }
            "enter" => match connect::parse(&q.text) {
                Ok(target) => {
                    let save = k.modifiers.platform;
                    self.quick = None;
                    let mut session = None;
                    if save {
                        match self.save_target(&target) {
                            Ok(id) => session = Some(id),
                            Err(e) => self.banner = Some(format!("Couldn't save the session: {e}")),
                        }
                    }
                    let cmd = target.command();
                    self.open_terminal(cmd, Identity::Ssh(target), session, window, cx);
                }
                Err(e) => q.error = Some(e),
            },
            "backspace" => {
                q.text.pop();
                q.error = None;
            }
            _ if !k.modifiers.platform && !k.modifiers.control => {
                if let Some(ch) = k
                    .key_char
                    .as_deref()
                    .filter(|s| !s.chars().any(char::is_control))
                {
                    q.text.push_str(ch);
                    q.error = None;
                }
            }
            _ => {}
        }
        cx.notify();
    }

    fn save_target(&mut self, t: &SshTarget) -> Result<String, String> {
        let store = self
            .store
            .as_mut()
            .ok_or("saved sessions are unavailable")?;
        let mut e = myxterm_sessions::entry(&t.label(), &t.host, t.user.as_deref(), t.port);
        e.jump = t.jump.clone();
        e.identity_file = t.identity_file.clone();
        store.add(e).map_err(|e| e.to_string())
    }

    /// Visible rows of the tree, filtered.
    fn rows(&self) -> Vec<Row> {
        let mut rows = Vec::new();
        let f = self.filter.trim();
        let fl = f.to_lowercase();
        if f.is_empty() || "local terminal".contains(&fl) || shell_name().contains(&fl) {
            rows.push(Row::Group("LOCAL", 0));
            rows.push(Row::Local);
        }
        let mut saved: Vec<&Entry> = self
            .store
            .as_ref()
            .map(|s| s.entries().iter().filter(|e| e.matches(f)).collect())
            .unwrap_or_default();
        if !saved.is_empty() || f.is_empty() {
            rows.push(Row::Group("SAVED", saved.len()));
            saved.sort_by(|a, b| {
                a.folder
                    .cmp(&b.folder)
                    .then(a.name.to_lowercase().cmp(&b.name.to_lowercase()))
            });
            let mut last_folder: Vec<String> = Vec::new();
            for e in saved {
                // Emit folder headers where the path changes (nested folders indent one level each).
                for (depth, part) in e.folder.iter().enumerate() {
                    if last_folder.get(depth) != Some(part) {
                        rows.push(Row::Folder(part.clone(), depth));
                    }
                }
                last_folder = e.folder.clone();
                rows.push(Row::Session(e.clone(), e.folder.len()));
            }
        }
        let imported: Vec<&Entry> = self.imported.iter().filter(|e| e.matches(f)).collect();
        if !imported.is_empty() {
            rows.push(Row::Group("~/.ssh/config (read-only)", imported.len()));
            for e in imported {
                rows.push(Row::Session(e.clone(), 0));
            }
        }
        rows
    }

    fn selectable(rows: &[Row]) -> Vec<String> {
        rows.iter()
            .filter_map(|r| match r {
                Row::Local => Some("local".to_string()),
                Row::Session(e, _) => Some(e.id.clone()),
                _ => None,
            })
            .collect()
    }

    fn open_selected(&mut self, force_new: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(id) = self.selected.clone() else {
            return;
        };
        if id == "local" {
            self.open_local(window, cx);
            return;
        }
        let entry = self
            .store
            .as_ref()
            .and_then(|s| s.entries().iter().find(|e| e.id == id).cloned())
            .or_else(|| self.imported.iter().find(|e| e.id == id).cloned());
        if let Some(e) = entry {
            self.open_entry(&e, force_new, window, cx);
        }
    }

    fn filter_key(&mut self, ev: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let k = &ev.keystroke;
        if k.modifiers.platform {
            return;
        }
        cx.stop_propagation();
        let ids = Self::selectable(&self.rows());
        let pos = self
            .selected
            .as_ref()
            .and_then(|s| ids.iter().position(|i| i == s));
        match k.key.as_str() {
            "escape" => {
                if self.filter.is_empty() {
                    self.activate(self.active, window, cx);
                } else {
                    self.filter.clear();
                }
            }
            "enter" => self.open_selected(k.modifiers.shift, window, cx),
            "down" => {
                self.selected = ids
                    .get(pos.map_or(0, |p| (p + 1).min(ids.len().saturating_sub(1))))
                    .cloned()
            }
            "up" => self.selected = ids.get(pos.map_or(0, |p| p.saturating_sub(1))).cloned(),
            "backspace" => {
                self.filter.pop();
            }
            _ if !k.modifiers.control => {
                if let Some(ch) = k
                    .key_char
                    .as_deref()
                    .filter(|s| !s.chars().any(char::is_control))
                {
                    self.filter.push_str(ch);
                    let ids = Self::selectable(&self.rows());
                    if !self.selected.as_ref().is_some_and(|s| ids.contains(s)) {
                        self.selected = ids.into_iter().next();
                    }
                }
            }
            _ => {}
        }
        cx.notify();
    }

    fn is_open(&self, id: &str) -> bool {
        self.tabs
            .iter()
            .any(|t| matches!(t, Tab::Terminal { session: Some(s), .. } if s == id))
    }

    fn sidebar(&self, window: &Window, cx: &mut Context<Self>) -> impl IntoElement {
        let filter_focused = self.filter_focus.is_focused(window);
        let rows = self.rows();
        let total = self.store.as_ref().map_or(0, |s| s.entries().len()) + self.imported.len();
        let mut list = div()
            .id("session-tree")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .py_1();
        for (i, row) in rows.into_iter().enumerate() {
            list = list.child(match row {
                Row::Group(label, count) => div()
                    .h(px(ROW_H))
                    .px_3()
                    .pt_2()
                    .flex()
                    .items_center()
                    .justify_between()
                    .text_size(px(11.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(c(color::TEXT_TERTIARY))
                    .child(label)
                    .when(count > 0, |d| d.child(count.to_string()))
                    .into_any_element(),
                Row::Folder(name, depth) => div()
                    .h(px(ROW_H))
                    .pl(px(12.0 + 16.0 * depth as f32))
                    .flex()
                    .items_center()
                    .gap_1()
                    .text_color(c(color::TEXT_SECONDARY))
                    .child("▾")
                    .child(name)
                    .into_any_element(),
                Row::Local => self.session_row(
                    i,
                    "local".into(),
                    format!("Terminal ({})", shell_name()),
                    "this Mac".into(),
                    None,
                    0,
                    cx,
                ),
                Row::Session(e, depth) => {
                    let env = e.environment.clone();
                    self.session_row(i, e.id.clone(), e.name.clone(), e.label(), env, depth, cx)
                }
            });
        }
        div()
            .w(px(SIDEBAR_W))
            .h_full()
            .flex_none()
            .flex()
            .flex_col()
            .bg(c(color::SURFACE))
            .border_r_1()
            .border_color(c(color::SEPARATOR))
            .text_size(px(size::UI_TEXT))
            .child(
                div()
                    .h(px(size::TAB_BAR))
                    .flex_none()
                    .pl(px(TRAFFIC_LIGHTS_W))
                    .pr_2()
                    .flex()
                    .items_center()
                    .justify_between()
                    .text_size(px(11.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(c(color::TEXT_SECONDARY))
                    .child("SESSIONS")
                    .child(
                        div()
                            .id("sidebar-connect")
                            .px_2()
                            .text_size(px(15.0))
                            .cursor_pointer()
                            .text_color(c(color::TEXT_TERTIARY))
                            .hover(|s| s.text_color(c(color::TEXT)))
                            .on_click(cx.listener(|ws, _, window, cx| ws.open_quick_connect(window, cx)))
                            .child("+"),
                    ),
            )
            .child(
                div().px_2().pb_2().flex_none().child(
                    div()
                        .id("session-filter")
                        .track_focus(&self.filter_focus)
                        .on_key_down(cx.listener(Self::filter_key))
                        .on_mouse_down(MouseButton::Left, cx.listener(|ws, _: &MouseDownEvent, window, cx| {
                            window.focus(&ws.filter_focus, cx);
                            cx.notify();
                        }))
                        .h(px(26.0))
                        .px_2()
                        .flex()
                        .items_center()
                        .rounded(px(4.0))
                        .bg(c(color::TERMINAL))
                        .border_1()
                        .border_color(c(if filter_focused { color::ACCENT } else { color::CONTROL_BORDER }))
                        .text_color(c(if self.filter.is_empty() && !filter_focused { color::TEXT_TERTIARY } else { color::TEXT }))
                        .child(if self.filter.is_empty() && !filter_focused {
                            format!("Filter {total} sessions…")
                        } else if filter_focused {
                            format!("{}▏", self.filter)
                        } else {
                            self.filter.clone()
                        }),
                ),
            )
            .child(list)
            .child(
                div()
                    .flex_none()
                    .px_3()
                    .py_2()
                    .border_t_1()
                    .border_color(c(color::SEPARATOR))
                    .text_size(px(11.0))
                    .text_color(c(color::TEXT_TERTIARY))
                    .child("Double-click or Enter: connect · ⇧: another tab · ⌘K: quick connect · ⌘↩ there saves"),
            )
    }

    #[allow(clippy::too_many_arguments)]
    fn session_row(
        &self,
        i: usize,
        id: String,
        name: String,
        detail: String,
        env: Option<String>,
        depth: usize,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        let selected = self.selected.as_deref() == Some(id.as_str());
        let open_dot = id != "local" && self.is_open(&id);
        let click_id = id.clone();
        div()
            .id(("session-row", i))
            .h(px(40.0))
            .flex_none()
            .mx_1()
            .pl(px(8.0 + 16.0 * depth as f32))
            .pr_2()
            .flex()
            .items_center()
            .gap_2()
            .rounded(px(4.0))
            .when(selected, |d| d.bg(c(color::HOVER)))
            .hover(|s| s.bg(c(color::HOVER)))
            .cursor_pointer()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |ws, ev: &MouseDownEvent, window, cx| {
                    ws.selected = Some(click_id.clone());
                    if ev.click_count >= 2 {
                        ws.open_selected(ev.modifiers.shift, window, cx);
                    } else {
                        window.focus(&ws.filter_focus, cx);
                    }
                    cx.notify();
                }),
            )
            .child(
                div()
                    .w(px(8.0))
                    .flex_none()
                    .text_color(c(color::OK))
                    .text_size(px(10.0))
                    .child(if open_dot { "●" } else { "" }),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .min_w_0()
                    .child(
                        div()
                            .text_color(c(color::TEXT))
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .text_ellipsis()
                            .child(name),
                    )
                    .child(
                        div()
                            .text_size(px(11.0))
                            .font_family(theme::MONO_FONT)
                            .text_color(c(color::TEXT_TERTIARY))
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .text_ellipsis()
                            .child(detail),
                    ),
            )
            .when_some(env, |d, env| {
                let prod = env.eq_ignore_ascii_case("prod");
                d.child(
                    div()
                        .ml_auto()
                        .flex_none()
                        .px_1()
                        .text_size(px(10.0))
                        .font_weight(FontWeight::BOLD)
                        .bg(c(if prod {
                            color::PROD
                        } else {
                            color::SEPARATOR_STRONG
                        }))
                        .text_color(c(if prod { color::ON_FILL } else { color::TEXT }))
                        .child(env.to_uppercase()),
                )
            })
            .into_any_element()
    }

    fn tab_bar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let mut bar = div()
            .h(px(size::TAB_BAR))
            .flex_none()
            .flex()
            .items_end()
            .bg(c(color::APP))
            .border_b_1()
            .border_color(c(color::SEPARATOR))
            .when(!self.sidebar_open, |d| d.pl(px(TRAFFIC_LIGHTS_W)));
        for (i, tab) in self.tabs.iter().enumerate() {
            let active = i == self.active;
            let exited = matches!(tab, Tab::Terminal { view, .. } if view.read(cx).exited());
            let title = tab.title(cx);
            bar = bar.child(
                div()
                    .id(("tab", i))
                    .h(px(size::TAB_BAR - 4.0))
                    .max_w(px(240.0))
                    .px_3()
                    .flex()
                    .items_center()
                    .gap_2()
                    .rounded_t(px(4.0))
                    .text_size(px(size::UI_SECONDARY))
                    .text_color(c(if active {
                        color::TEXT
                    } else {
                        color::TEXT_TERTIARY
                    }))
                    .when(active, |d| {
                        d.bg(c(color::TERMINAL))
                            .border_t_2()
                            .border_color(c(color::ACCENT))
                    })
                    .when(!active, |d| d.hover(|s| s.bg(c(color::HOVER))))
                    .cursor_pointer()
                    .on_click(cx.listener(move |ws, _, window, cx| ws.activate(i, window, cx)))
                    .child(
                        div()
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .text_ellipsis()
                            .child(format!("{}  {}", i + 1, title)),
                    )
                    .when(exited, |d| {
                        d.child(div().text_color(c(color::WARN)).child("●"))
                    }),
            );
        }
        bar.child(
            div()
                .id("new-tab")
                .h(px(size::TAB_BAR - 4.0))
                .px_3()
                .flex()
                .items_center()
                .text_color(c(color::TEXT_TERTIARY))
                .cursor_pointer()
                .hover(|s| s.text_color(c(color::TEXT)))
                .on_click(cx.listener(|ws, _, window, cx| ws.open_local(window, cx)))
                .child("+"),
        )
    }

    fn status_bar(&self, cx: &App) -> impl IntoElement {
        let left = match self.tabs.get(self.active) {
            Some(Tab::Terminal { view, .. }) => {
                let v = view.read(cx);
                let (cols, rows) = v.grid_size();
                let who = match v.identity() {
                    Identity::Local { shell } => format!("LOCAL  {shell}"),
                    Identity::Ssh(t) => format!("SSH  {}", t.label()),
                };
                format!("{who}   ·   {cols}×{rows}   ·   UTF-8")
            }
            Some(Tab::About(_)) => "About".to_string(),
            None => String::new(),
        };
        div()
            .h(px(size::STATUS_BAR))
            .flex_none()
            .px_3()
            .flex()
            .items_center()
            .justify_between()
            .bg(c(color::APP))
            .border_t_1()
            .border_color(c(color::SEPARATOR))
            .text_size(px(size::UI_SECONDARY))
            .text_color(c(color::TEXT_TERTIARY))
            .child(div().font_family(theme::MONO_FONT).child(left))
            .child(format!(
                "{} {}  ·  ⌘B sessions  ·  ⌘⇧L files  ·  ⌘K connect",
                about::NAME,
                about::version()
            ))
    }

    fn quick_box(&self, cx: &mut Context<Self>) -> Option<impl IntoElement> {
        let q = self.quick.as_ref()?;
        let placeholder = q.text.is_empty();
        let shown = if placeholder {
            "admin@10.0.0.1  ·  ssh -p 2222 root@host  ·  ssh://user@host".to_string()
        } else {
            format!("{}▏", q.text)
        };
        Some(
            div().absolute().top(px(size::TAB_BAR + 16.0)).left_0().right_0().flex().justify_center().child(
                div()
                    .track_focus(&q.focus)
                    .on_key_down(cx.listener(Self::quick_key))
                    .w(px(640.0))
                    .p_3()
                    .bg(c(color::RAISED))
                    .border_1()
                    .border_color(c(color::SEPARATOR_STRONG))
                    .rounded(px(6.0))
                    .shadow_lg()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .text_size(px(size::UI_TEXT))
                    .child(div().font_weight(FontWeight::SEMIBOLD).text_color(c(color::TEXT)).child("Connect (SSH)"))
                    .child(
                        div()
                            .px_2()
                            .py_1()
                            .border_1()
                            .border_color(c(color::ACCENT))
                            .rounded(px(4.0))
                            .bg(c(color::TERMINAL))
                            .font_family(theme::MONO_FONT)
                            .text_color(c(if placeholder { color::TEXT_TERTIARY } else { color::TEXT }))
                            .child(shown),
                    )
                    .when_some(q.error.clone(), |d, e| d.child(div().text_color(c(color::ERROR)).child(e)))
                    .child(div().text_size(px(size::UI_SECONDARY)).text_color(c(color::TEXT_TERTIARY)).child(
                        "Enter: connect   ·   ⌘Enter: save to Sessions and connect   ·   Esc: cancel   ·   ⌘V pastes the first line only",
                    )),
            ),
        )
    }
}

impl Render for Workspace {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let content = self.tabs.get(self.active).map(Tab::view);
        div()
            .size_full()
            .relative()
            .flex()
            .bg(c(color::TERMINAL))
            .font_family(theme::UI_FONT)
            .track_focus(&self.focus)
            .key_context("Workspace")
            .on_action(cx.listener(|ws, _: &NewTab, window, cx| ws.open_local(window, cx)))
            .on_action(cx.listener(|ws, _: &CloseTab, window, cx| ws.close(ws.active, window, cx)))
            .on_action(cx.listener(|ws, _: &NextTab, window, cx| {
                let n = ws.tabs.len().max(1);
                ws.activate((ws.active + 1) % n, window, cx)
            }))
            .on_action(cx.listener(|ws, _: &PrevTab, window, cx| {
                let n = ws.tabs.len().max(1);
                ws.activate((ws.active + n - 1) % n, window, cx)
            }))
            .on_action(cx.listener(|ws, _: &SelectTab1, window, cx| ws.activate(0, window, cx)))
            .on_action(cx.listener(|ws, _: &SelectTab2, window, cx| ws.activate(1, window, cx)))
            .on_action(cx.listener(|ws, _: &SelectTab3, window, cx| ws.activate(2, window, cx)))
            .on_action(cx.listener(|ws, _: &SelectTab4, window, cx| ws.activate(3, window, cx)))
            .on_action(cx.listener(|ws, _: &SelectTab5, window, cx| ws.activate(4, window, cx)))
            .on_action(cx.listener(|ws, _: &SelectTab6, window, cx| ws.activate(5, window, cx)))
            .on_action(cx.listener(|ws, _: &SelectTab7, window, cx| ws.activate(6, window, cx)))
            .on_action(cx.listener(|ws, _: &SelectTab8, window, cx| ws.activate(7, window, cx)))
            .on_action(cx.listener(|ws, _: &SelectTab9, window, cx| {
                let last = ws.tabs.len().saturating_sub(1);
                ws.activate(last, window, cx)
            }))
            .on_action(cx.listener(|_, _: &Minimize, window, _| window.minimize_window()))
            .on_action(cx.listener(|ws, _: &ToggleSidebar, _, cx| {
                ws.sidebar_open = !ws.sidebar_open;
                cx.notify();
            }))
            .on_action(cx.listener(|ws, _: &ToggleFiles, _, cx| {
                ws.files_open = !ws.files_open;
                if ws.files_open {
                    ws.ensure_files(cx);
                }
                cx.notify();
            }))
            .on_action(cx.listener(|ws, _: &OpenAbout, window, cx| ws.open_about(window, cx)))
            .on_action(
                cx.listener(|ws, _: &QuickConnect, window, cx| ws.open_quick_connect(window, cx)),
            )
            .when(self.sidebar_open, |d| d.child(self.sidebar(window, cx)))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .child(self.tab_bar(cx))
                    .when_some(self.banner.clone(), |d, b| {
                        d.child(
                            div()
                                .px_3()
                                .py_1()
                                .bg(c(color::WARN))
                                .text_color(c(color::ON_FILL))
                                .text_size(px(size::UI_SECONDARY))
                                .child(b),
                        )
                    })
                    .child(
                        div()
                            .flex_1()
                            .min_h_0()
                            .flex()
                            .child(div().flex_1().min_w_0().children(content))
                            .when(self.files_open, |d| {
                                d.child(
                                    div()
                                        .w(px(340.0))
                                        .flex_none()
                                        .border_l_1()
                                        .border_color(c(color::SEPARATOR))
                                        .child(self.files_dock(cx)),
                                )
                            }),
                    )
                    .child(self.status_bar(cx)),
            )
            .when_some(self.quick_box(cx), |d, q| d.child(q))
    }
}
