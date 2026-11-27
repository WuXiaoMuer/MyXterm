//! The window: Sessions sidebar, tab bar, the active pane (terminal or tool tab), status bar, and the quick-connect box.

use crate::about::{self, AboutView};
use crate::assets::icon;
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
    Home,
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
            Tab::Home => "Hosts".into(),
        }
    }

    fn view(&self) -> Option<AnyView> {
        match self {
            Tab::Terminal { view, .. } => Some(view.clone().into()),
            Tab::About(v) => Some(v.clone().into()),
            Tab::Home => None,
        }
    }

    fn icon(&self, cx: &App) -> &'static str {
        match self {
            Tab::Home => "home",
            Tab::About(_) => "info",
            Tab::Terminal { view, .. } => match view.read(cx).identity() {
                Identity::Local { .. } => "terminal",
                Identity::Ssh(_) => "server",
            },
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
    Session(Box<Entry>, usize),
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
    home_focus: FocusHandle,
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
        // Demo mode (DES-004 §5.10): invented inventory in a throw-away store; real sessions are not loaded.
        let demo = std::env::var_os("MYXTERM_DEMO").is_some();
        let (store, banner) = if demo { demo_store() } else { (store, banner) };
        let imported = if demo {
            Vec::new()
        } else {
            ssh_config::import_user_config().entries
        };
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
            home_focus: cx.focus_handle(),
            selected: None,
            _subs: Vec::new(),
        };
        ws.tabs.push(Tab::Home);
        ws.activate(0, window, cx);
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
            Tab::Home => window.focus(&self.home_focus, cx),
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
                rows.push(Row::Session(Box::new(e.clone()), e.folder.len()));
            }
        }
        let imported: Vec<&Entry> = self.imported.iter().filter(|e| e.matches(f)).collect();
        if !imported.is_empty() {
            rows.push(Row::Group("~/.ssh/config", imported.len()));
            for e in imported {
                rows.push(Row::Session(Box::new(e.clone()), 0));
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

    fn entry_by_id(&self, id: &str) -> Option<&Entry> {
        self.store
            .as_ref()
            .and_then(|s| s.entries().iter().find(|e| e.id == id))
            .or_else(|| self.imported.iter().find(|e| e.id == id))
    }

    fn tab_env(&self, tab: &Tab) -> Option<String> {
        match tab {
            Tab::Terminal {
                session: Some(id), ..
            } => self.entry_by_id(id).and_then(|e| e.environment.clone()),
            _ => None,
        }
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
            .pb_2();
        for (i, row) in rows.into_iter().enumerate() {
            list = list.child(match row {
                Row::Group(label, count) => div()
                    .h(px(ROW_H))
                    .flex_none()
                    .mt(px(if i == 0 { 8.0 } else { 12.0 }))
                    .px_3()
                    .flex()
                    .items_center()
                    .gap_1()
                    .text_size(px(11.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(c(color::TEXT_TERTIARY))
                    .child(label)
                    .when(label.starts_with('~'), |d| {
                        d.child(icon("lock", 11.0, color::TEXT_TERTIARY))
                    })
                    .when(count > 0, |d| {
                        d.child(
                            div()
                                .ml_auto()
                                .font_family(theme::MONO_FONT)
                                .child(count.to_string()),
                        )
                    })
                    .into_any_element(),
                Row::Folder(name, depth) => div()
                    .h(px(ROW_H))
                    .flex_none()
                    .pl(px(12.0 + 12.0 * depth as f32))
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .text_color(c(color::TEXT))
                    .child(icon("chevron-down", 12.0, color::TEXT_TERTIARY))
                    .child(icon("folder", 16.0, color::TEXT_SECONDARY))
                    .child(name)
                    .into_any_element(),
                Row::Local => self.session_row(
                    i,
                    "local".into(),
                    shell_name(),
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
        let has_filter = !self.filter.is_empty();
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
                // Title row: same plane and height as the tab bar so the traffic lights sit on one strip.
                div()
                    .h(px(size::TAB_BAR))
                    .flex_none()
                    .pl(px(TRAFFIC_LIGHTS_W))
                    .pr_2()
                    .flex()
                    .items_center()
                    .justify_between()
                    .bg(c(color::APP))
                    .border_b_1()
                    .border_color(c(color::SEPARATOR))
                    .text_size(px(12.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(c(color::TEXT_SECONDARY))
                    .child("Sessions")
                    .child(
                        div()
                            .id("sidebar-connect")
                            .size(px(24.0))
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded(px(4.0))
                            .cursor_pointer()
                            .hover(|s| s.bg(c(color::HOVER)))
                            .on_click(
                                cx.listener(|ws, _, window, cx| ws.open_quick_connect(window, cx)),
                            )
                            .child(icon("plus", 16.0, color::TEXT_SECONDARY)),
                    ),
            )
            .child(
                div().px_3().pt_3().flex_none().child(
                    div()
                        .id("session-filter")
                        .track_focus(&self.filter_focus)
                        .on_key_down(cx.listener(Self::filter_key))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|ws, _: &MouseDownEvent, window, cx| {
                                window.focus(&ws.filter_focus, cx);
                                cx.notify();
                            }),
                        )
                        .h(px(ROW_H))
                        .pl(px(8.0))
                        .pr(px(4.0))
                        .flex()
                        .items_center()
                        .gap(px(6.0))
                        .rounded(px(4.0))
                        .bg(c(color::APP))
                        .border_1()
                        .border_color(c(if filter_focused {
                            color::ACCENT
                        } else {
                            color::SEPARATOR_STRONG
                        }))
                        .child(icon("search", 16.0, color::TEXT_TERTIARY))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .overflow_hidden()
                                .whitespace_nowrap()
                                .text_color(c(if !has_filter && !filter_focused {
                                    color::TEXT_TERTIARY
                                } else {
                                    color::TEXT
                                }))
                                .child(if !has_filter && !filter_focused {
                                    "Filter hosts".to_string()
                                } else if filter_focused {
                                    format!("{}▏", self.filter)
                                } else {
                                    self.filter.clone()
                                }),
                        )
                        .when(has_filter, |d| {
                            d.child(
                                div()
                                    .id("filter-clear")
                                    .size(px(20.0))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .rounded(px(3.0))
                                    .cursor_pointer()
                                    .hover(|s| s.bg(c(color::HOVER)))
                                    .on_click(cx.listener(|ws, _, _, cx| {
                                        ws.filter.clear();
                                        cx.notify();
                                    }))
                                    .child(icon("close", 12.0, color::TEXT_TERTIARY)),
                            )
                        }),
                ),
            )
            .child(list)
            .child(
                div()
                    .h(px(ROW_H))
                    .flex_none()
                    .pl_3()
                    .pr_2()
                    .flex()
                    .items_center()
                    .justify_between()
                    .border_t_1()
                    .border_color(c(color::SEPARATOR))
                    .text_size(px(11.0))
                    .text_color(c(color::TEXT_TERTIARY))
                    .child(format!("{total} host{}", if total == 1 { "" } else { "s" }))
                    .child(hint(&["⌘", "K"], "Connect")),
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
        let indent = 12.0 + 12.0 * depth as f32 + if depth > 0 { 18.0 } else { 0.0 };
        div()
            .id(("session-row", i))
            .relative()
            .h(px(ROW_H))
            .flex_none()
            .mx_1()
            .pl(px(indent - 4.0))
            .pr_2()
            .flex()
            .items_center()
            .gap(px(8.0))
            .rounded(px(4.0))
            .when(selected, |d| {
                d.bg(c(color::SELECTED)).child(
                    div()
                        .absolute()
                        .left_0()
                        .top(px(5.0))
                        .bottom(px(5.0))
                        .w(px(2.0))
                        .rounded(px(1.0))
                        .bg(c(color::ACCENT)),
                )
            })
            .when(!selected, |d| d.hover(|s| s.bg(c(color::HOVER))))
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
            .child(icon(
                if id == "local" { "terminal" } else { "server" },
                16.0,
                color::TEXT_SECONDARY,
            ))
            .child(
                div()
                    .flex_none()
                    .max_w(px(140.0))
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_ellipsis()
                    .text_color(c(color::TEXT))
                    .when(selected, |d| d.font_weight(FontWeight::SEMIBOLD))
                    .child(name),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_ellipsis()
                    .font_family(theme::MONO_FONT)
                    .text_size(px(11.0))
                    .text_color(c(color::TEXT_TERTIARY))
                    .child(detail),
            )
            .when_some(env, |d, env| d.child(env_plate(&env, false)))
            .when(open_dot, |d| d.child(dot(color::OK)))
            .into_any_element()
    }

    fn tab_bar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let mut bar = div()
            .h(px(size::TAB_BAR))
            .flex_none()
            .flex()
            .bg(c(color::APP))
            .border_b_1()
            .border_color(c(color::SEPARATOR))
            .when(!self.sidebar_open, |d| d.pl(px(TRAFFIC_LIGHTS_W)));
        for (i, tab) in self.tabs.iter().enumerate() {
            let active = i == self.active;
            let exited = matches!(tab, Tab::Terminal { view, .. } if view.read(cx).exited());
            let home = matches!(tab, Tab::Home);
            let group: gpui::SharedString = format!("tab-{i}").into();
            let mut t = div()
                .id(("tab", i))
                .group(group.clone())
                .relative()
                .h_full()
                .flex()
                .items_center()
                .border_r_1()
                .border_color(c(color::SEPARATOR))
                .cursor_pointer()
                .text_size(px(size::UI_TEXT))
                .text_color(c(if active {
                    color::TEXT
                } else {
                    color::TEXT_SECONDARY
                }))
                .when(active, |d| {
                    d.bg(c(color::TERMINAL)).child(
                        div()
                            .absolute()
                            .top_0()
                            .left_0()
                            .right_0()
                            .h(px(2.0))
                            .bg(c(color::ACCENT)),
                    )
                })
                .when(!active, |d| {
                    d.hover(|s| s.bg(c(color::SURFACE)).text_color(c(color::TEXT)))
                })
                .on_click(cx.listener(move |ws, _, window, cx| ws.activate(i, window, cx)));
            if home {
                // Pinned Hosts tab: icon only, never closes (DES-004 §3.2).
                t = t.w(px(40.0)).flex_none().justify_center().child(icon(
                    "home",
                    16.0,
                    if active {
                        color::TEXT
                    } else {
                        color::TEXT_TERTIARY
                    },
                ));
            } else {
                let close = div()
                    .id(("tab-close", i))
                    .size(px(18.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(3.0))
                    .hover(|s| s.bg(c(color::HOVER)))
                    .when(!active, |d| {
                        d.invisible().group_hover(group.clone(), |s| s.visible())
                    })
                    .on_click(cx.listener(move |ws, _, window, cx| {
                        cx.stop_propagation();
                        ws.close(i, window, cx);
                    }))
                    .child(icon("close", 12.0, color::TEXT_TERTIARY));
                t = t
                    .w(px(180.0))
                    .min_w(px(96.0))
                    .flex_shrink(1.0)
                    .pl(px(11.0))
                    .pr(px(6.0))
                    .gap(px(6.0))
                    .children(
                        band(self.tab_env(tab).as_deref(), true)
                            .map(|b| div().absolute().left_0().top_0().bottom_0().child(b)),
                    )
                    .child(icon(
                        tab.icon(cx),
                        16.0,
                        if active {
                            color::TEXT_SECONDARY
                        } else {
                            color::TEXT_TERTIARY
                        },
                    ))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .text_ellipsis()
                            .when(active, |d| d.font_weight(FontWeight::SEMIBOLD))
                            .when(exited, |d| d.text_color(c(color::TEXT_TERTIARY)))
                            .child(tab.title(cx)),
                    )
                    .when(exited, |d| d.child(dot(color::WARN)))
                    .child(close);
            }
            bar = bar.child(t);
        }
        bar.child(
            div()
                .id("new-tab")
                .ml_1()
                .self_center()
                .size(px(ROW_H))
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(4.0))
                .cursor_pointer()
                .hover(|s| s.bg(c(color::HOVER)))
                .on_click(cx.listener(|ws, _, window, cx| ws.open_local(window, cx)))
                .child(icon("plus", 16.0, color::TEXT_SECONDARY)),
        )
    }

    fn status_bar(&self, cx: &App) -> impl IntoElement {
        let mut left = div()
            .flex()
            .items_center()
            .gap_2()
            .font_family(theme::MONO_FONT);
        match self.tabs.get(self.active) {
            Some(tab @ Tab::Terminal { view, .. }) => {
                let v = view.read(cx);
                let (cols, rows) = v.grid_size();
                match v.identity() {
                    Identity::Local { shell } => {
                        left = left.child(plate("LOCAL".into(), color::LOCAL, true)).child(
                            div()
                                .text_color(c(color::TEXT_SECONDARY))
                                .child(shell.clone()),
                        );
                    }
                    Identity::Ssh(t) => {
                        if let Some(env) = self.tab_env(tab) {
                            left = left.child(env_plate(&env, true));
                        }
                        left = left
                            .child(div().text_color(c(color::TEXT_SECONDARY)).child(t.label()))
                            .child("SSH");
                    }
                }
                left = left.child(format!("{cols}×{rows}")).child("UTF-8");
            }
            Some(Tab::About(_)) => left = left.child("About"),
            Some(Tab::Home) => {
                let total =
                    self.store.as_ref().map_or(0, |s| s.entries().len()) + self.imported.len();
                left = left.child(format!("{total} hosts"));
            }
            None => {}
        }
        div()
            .h(px(size::STATUS_BAR))
            .flex_none()
            .px_2()
            .flex()
            .items_center()
            .justify_between()
            .bg(c(color::APP))
            .border_t_1()
            .border_color(c(color::SEPARATOR))
            .text_size(px(size::UI_SECONDARY))
            .text_color(c(color::TEXT_TERTIARY))
            .child(left)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_4()
                    .child(hint(&["⌘", "K"], "Connect"))
                    .child(hint(&["⌘", "B"], "Sessions"))
                    .child(hint(&["⌘", "⇧", "L"], "Files")),
            )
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
        static TRACED: std::sync::Once = std::sync::Once::new();
        TRACED.call_once(|| {
            if std::env::var_os("MYXTERM_TRACE_STARTUP").is_some()
                && let Some(t0) = crate::STARTED.get()
            {
                eprintln!("startup: first render in {:?}", t0.elapsed());
            }
        });
        let content: Option<gpui::AnyElement> = match self.tabs.get(self.active) {
            Some(Tab::Home) => Some(self.home(window, cx).into_any_element()),
            Some(t) => t.view().map(|v| v.into_any_element()),
            None => None,
        };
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
            .on_action(cx.listener(|ws, _: &ImportMobaXterm, _, cx| ws.import_mobaxterm(cx)))
            .on_action(cx.listener(|ws, _: &ShowHosts, window, cx| ws.activate(0, window, cx)))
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

fn demo_store() -> (Option<Store>, Option<String>) {
    let dir = std::env::temp_dir().join(format!("myxterm-demo-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&dir);
    let _ = std::fs::remove_file(dir.join("sessions.toml"));
    match Store::load(dir.join("sessions.toml")) {
        Ok(mut s) => {
            let _ = s.import(myxterm_sessions::demo::inventory());
            (Some(s), Some("Demo mode: invented hosts on documentation networks. Your saved sessions are not loaded.".into()))
        }
        Err(e) => (None, Some(format!("Demo store unavailable: {e}"))),
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Pattern {
    Solid,
    Hatched,
    Dotted,
}

/// Environment colour and band pattern. The pattern carries the meaning in greyscale too (UI_SPEC §5, §17).
fn env_style(env: Option<&str>) -> Option<(u32, Pattern)> {
    Some(match env?.to_lowercase().as_str() {
        "prod" | "production" => (color::PROD, Pattern::Solid),
        "staging" | "stage" | "stg" => (color::WARN, Pattern::Hatched),
        "lab" | "dev" | "test" => (color::LAB, Pattern::Dotted),
        _ => (color::TEXT_TERTIARY, Pattern::Dotted),
    })
}

fn env_label(env: &str) -> String {
    match env.to_lowercase().as_str() {
        "production" => "PROD".into(),
        "staging" | "stage" => "STG".into(),
        other => other.to_uppercase(),
    }
}

/// The environment band: 3 px, solid / dashed / dotted. `None` when the host is unclassified.
fn band(env: Option<&str>, vertical: bool) -> Option<gpui::AnyElement> {
    let (col, pattern) = env_style(env)?;
    let base = if vertical {
        div().w(px(size::BAND)).h_full()
    } else {
        div().h(px(size::BAND)).w_full()
    }
    .flex_none()
    .overflow_hidden();
    Some(match pattern {
        Pattern::Solid => base.bg(c(col)).into_any_element(),
        Pattern::Hatched | Pattern::Dotted => {
            let (on, off) = if pattern == Pattern::Hatched {
                (6.0, 3.0)
            } else {
                (3.0, 3.0)
            };
            let mut d = base.flex().gap(px(off));
            if vertical {
                d = d.flex_col();
            }
            for _ in 0..48 {
                let seg = if vertical {
                    div().w_full().h(px(on))
                } else {
                    div().h_full().w(px(on))
                };
                d = d.child(seg.flex_none().bg(c(col)));
            }
            d.into_any_element()
        }
    })
}

/// The one plate component for every tag (DES-004 §4.2): filled for strips and cards, outlined in lists.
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
            d.border_1()
                .border_color(c(col))
                .text_color(c(if col == color::PROD {
                    color::PROD_TEXT
                } else {
                    col
                }))
        })
        .child(text)
}

fn env_plate(env: &str, filled: bool) -> gpui::Div {
    let (col, _) = env_style(Some(env)).unwrap_or((color::TEXT_TERTIARY, Pattern::Dotted));
    plate(env_label(env), col, filled)
}

fn dot(col: u32) -> gpui::Div {
    div().size(px(6.0)).flex_none().rounded_full().bg(c(col))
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

/// Keycap plates plus a label, e.g. [⌘][K] Connect (DES-004 §3.4).
fn hint(keys: &[&'static str], label: &'static str) -> gpui::Div {
    let mut d = div().flex().items_center().gap(px(2.0));
    for k in keys {
        d = d.child(keycap(k));
    }
    d.child(
        div()
            .ml(px(4.0))
            .text_color(c(color::TEXT_TERTIARY))
            .child(label),
    )
}

impl Workspace {
    fn import_mobaxterm(&mut self, cx: &mut Context<Self>) {
        let rx = cx.prompt_for_paths(gpui::PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Import".into()),
        });
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(paths))) = rx.await else { return };
            let Some(path) = paths.into_iter().next() else { return };
            let message = match std::fs::read(&path) {
                Err(e) => format!("Couldn't read {}: {e}", path.display()),
                Ok(bytes) => {
                    let parsed = myxterm_sessions::mobaxterm::parse(&myxterm_sessions::mobaxterm::decode_bytes(&bytes));
                    let skipped = parsed.skipped.len();
                    let unsupported = parsed.unsupported_fields.len();
                    let result = this.update(cx, |ws, _| ws.store.as_mut().map(|s| s.import(parsed.entries)));
                    match result {
                        Ok(Some(Ok((added, dup)))) => format!(
                            "MobaXterm import: {added} SSH session{} added, {dup} already present, {skipped} skipped (other session types come later), {unsupported} unsupported setting{} not applied. Passwords are never imported.",
                            if added == 1 { "" } else { "s" },
                            if unsupported == 1 { "" } else { "s" }
                        ),
                        Ok(Some(Err(e))) => format!("Couldn't save imported sessions: {e}"),
                        _ => "Saved sessions are unavailable.".to_string(),
                    }
                }
            };
            let _ = this.update(cx, |ws, cx| {
                ws.banner = Some(message);
                cx.notify();
            });
        })
        .detach();
    }

    fn button(
        id: &'static str,
        icon_name: &'static str,
        label: &'static str,
        primary: bool,
    ) -> gpui::Stateful<gpui::Div> {
        div()
            .id(id)
            .h(px(32.0))
            .px_3()
            .flex_none()
            .flex()
            .items_center()
            .gap_2()
            .rounded(px(6.0))
            .cursor_pointer()
            .text_size(px(size::UI_TEXT))
            .when(primary, |d| {
                d.bg(c(color::ACCENT))
                    .text_color(c(color::ON_FILL))
                    .font_weight(FontWeight::SEMIBOLD)
            })
            .when(!primary, |d| {
                d.bg(c(color::SURFACE))
                    .border_1()
                    .border_color(c(color::SEPARATOR_STRONG))
                    .text_color(c(color::TEXT))
                    .hover(|s| s.bg(c(color::HOVER)))
            })
            .child(icon(
                icon_name,
                16.0,
                if primary {
                    color::ON_FILL
                } else {
                    color::TEXT_SECONDARY
                },
            ))
            .child(label)
    }

    fn host_card(
        &self,
        key: usize,
        e: &Entry,
        show_folder: bool,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        let open = self.is_open(&e.id);
        let selected = self.selected.as_deref() == Some(e.id.as_str());
        let entry = e.clone();
        div()
            .id(("host-card", key))
            .w(px(264.0))
            .h(px(92.0))
            .flex_none()
            .flex()
            .flex_col()
            .rounded(px(6.0))
            .bg(c(if selected {
                color::RAISED
            } else {
                color::SURFACE
            }))
            .border_1()
            .border_color(c(if selected {
                color::ACCENT
            } else {
                color::SEPARATOR
            }))
            .overflow_hidden()
            .cursor_pointer()
            .hover(|s| {
                s.bg(c(color::RAISED))
                    .border_color(c(color::SEPARATOR_STRONG))
            })
            .active(|s| s.bg(c(color::HOVER)))
            .on_click(cx.listener(move |ws, ev: &gpui::ClickEvent, window, cx| {
                ws.selected = Some(entry.id.clone());
                ws.open_entry(&entry, ev.modifiers().shift, window, cx);
            }))
            // The signature environment band (UI_SPEC §17) along the top edge; none when unclassified.
            .children(band(e.environment.as_deref(), false))
            .child(
                div()
                    .flex_1()
                    .px_3()
                    .flex()
                    .gap_3()
                    .items_center()
                    .child(
                        div()
                            .size(px(40.0))
                            .flex_none()
                            .rounded(px(6.0))
                            .bg(c(color::HOVER))
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(icon("server", 20.0, color::TEXT_SECONDARY)),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap(px(3.0))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap_2()
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_w_0()
                                            .overflow_hidden()
                                            .whitespace_nowrap()
                                            .text_ellipsis()
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(c(color::TEXT))
                                            .child(e.name.clone()),
                                    )
                                    .when(open, |d| d.child(dot(color::OK))),
                            )
                            .child(
                                div()
                                    .flex()
                                    .min_w_0()
                                    .overflow_hidden()
                                    .whitespace_nowrap()
                                    .font_family(theme::MONO_FONT)
                                    .text_size(px(12.0))
                                    .text_color(c(color::TEXT_SECONDARY))
                                    .child(div().flex_none().child(e.label()))
                                    .when_some(e.jump.clone(), |d, j| {
                                        d.child(
                                            div()
                                                .ml_1()
                                                .min_w_0()
                                                .overflow_hidden()
                                                .whitespace_nowrap()
                                                .text_ellipsis()
                                                .text_color(c(color::TEXT_TERTIARY))
                                                .child(format!("› via {j}")),
                                        )
                                    }),
                            )
                            .child(
                                div()
                                    .flex()
                                    .gap_1()
                                    .items_center()
                                    .text_size(px(11.0))
                                    .text_color(c(color::TEXT_TERTIARY))
                                    .when_some(e.environment.clone(), |d, env| {
                                        d.child(env_plate(&env, true))
                                    })
                                    .when(e.origin == myxterm_sessions::Origin::SshConfig, |d| {
                                        d.child(plate(
                                            "SSH CONFIG".into(),
                                            color::TEXT_TERTIARY,
                                            false,
                                        ))
                                    })
                                    .when(show_folder && !e.folder.is_empty(), |d| {
                                        d.child(
                                            div()
                                                .overflow_hidden()
                                                .whitespace_nowrap()
                                                .text_ellipsis()
                                                .child(e.folder.join(" › ")),
                                        )
                                    }),
                            ),
                    ),
            )
            .into_any_element()
    }

    fn action_tile(
        id: &'static str,
        icon_name: &'static str,
        title: &'static str,
        sub: String,
        enabled: bool,
    ) -> gpui::Stateful<gpui::Div> {
        div()
            .id(id)
            .w(px(284.0))
            .h(px(72.0))
            .px_4()
            .flex()
            .items_center()
            .gap_3()
            .rounded(px(6.0))
            .bg(c(color::SURFACE))
            .border_1()
            .border_color(c(color::SEPARATOR))
            .when(enabled, |d| {
                d.cursor_pointer().hover(|s| {
                    s.bg(c(color::RAISED))
                        .border_color(c(color::SEPARATOR_STRONG))
                })
            })
            .child(icon(
                icon_name,
                24.0,
                if enabled {
                    color::TEXT_SECONDARY
                } else {
                    color::TEXT_TERTIARY
                },
            ))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(2.0))
                    .child(
                        div()
                            .text_size(px(14.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(c(if enabled {
                                color::TEXT
                            } else {
                                color::TEXT_SECONDARY
                            }))
                            .child(title),
                    )
                    .child(
                        div()
                            .text_size(px(12.0))
                            .text_color(c(color::TEXT_TERTIARY))
                            .child(sub),
                    ),
            )
    }

    fn first_run(&self, cx: &mut Context<Self>) -> gpui::AnyElement {
        div()
            .pt(px(72.0))
            .flex()
            .flex_col()
            .items_center()
            .gap_2()
            .child(
                div()
                    .text_size(px(20.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(c(color::TEXT))
                    .child(about::NAME),
            )
            .child(
                div()
                    .text_color(c(color::TEXT_SECONDARY))
                    .child("Your hosts will live here. Nothing leaves this machine."),
            )
            .child(
                div()
                    .mt_6()
                    .w(px(584.0))
                    .flex()
                    .flex_wrap()
                    .gap_4()
                    .child(
                        Self::action_tile(
                            "first-import",
                            "import",
                            "Import from MobaXterm",
                            "Choose a .mxtsessions or MobaXterm.ini file…".into(),
                            true,
                        )
                        .on_click(cx.listener(|ws, _, _, cx| ws.import_mobaxterm(cx))),
                    )
                    .child(Self::action_tile(
                        "first-sshcfg",
                        "lock",
                        "~/.ssh/config",
                        "No hosts found. They appear here automatically.".into(),
                        false,
                    ))
                    .child(
                        Self::action_tile(
                            "first-new",
                            "plus",
                            "New SSH host",
                            "Type user@host to connect".into(),
                            true,
                        )
                        .on_click(
                            cx.listener(|ws, _, window, cx| ws.open_quick_connect(window, cx)),
                        ),
                    )
                    .child(
                        Self::action_tile(
                            "first-local",
                            "terminal",
                            "Local terminal",
                            shell_name(),
                            true,
                        )
                        .on_click(cx.listener(|ws, _, window, cx| ws.open_local(window, cx))),
                    ),
            )
            .child(
                div()
                    .mt_6()
                    .flex()
                    .items_center()
                    .gap_2()
                    .text_color(c(color::TEXT_TERTIARY))
                    .child("or press")
                    .child(hint(&["⌘", "K"], ""))
                    .child("and type user@host"),
            )
            .into_any_element()
    }

    fn section_header(title: String, lock: bool, entries: &[Entry]) -> gpui::Div {
        // Environment mix as outlined plates, e.g. PROD 6  STG 4.
        let mut mix: Vec<(String, usize)> = Vec::new();
        for e in entries {
            if let Some(env) = &e.environment {
                let l = env_label(env);
                match mix.iter_mut().find(|(k, _)| *k == l) {
                    Some((_, n)) => *n += 1,
                    None => mix.push((l, 1)),
                }
            }
        }
        let mut d = div()
            .flex()
            .items_center()
            .gap_2()
            .text_size(px(11.0))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(c(color::TEXT_TERTIARY))
            .child(icon("folder", 14.0, color::TEXT_TERTIARY))
            .child(div().text_color(c(color::TEXT_SECONDARY)).child(title))
            .when(lock, |d| d.child(icon("lock", 11.0, color::TEXT_TERTIARY)))
            .child(
                div()
                    .font_family(theme::MONO_FONT)
                    .child(entries.len().to_string()),
            );
        for (label, n) in mix {
            let (col, _) =
                env_style(Some(&label)).unwrap_or((color::TEXT_TERTIARY, Pattern::Dotted));
            d = d.child(plate(format!("{label} {n}"), col, false));
        }
        d
    }

    fn home(&self, window: &Window, cx: &mut Context<Self>) -> impl IntoElement {
        let f = self.filter.trim().to_string();
        let focused = self.home_focus.is_focused(window);
        let searching = !f.is_empty();
        let mut saved: Vec<Entry> = self
            .store
            .as_ref()
            .map(|s| {
                s.entries()
                    .iter()
                    .filter(|e| e.matches(&f))
                    .cloned()
                    .collect()
            })
            .unwrap_or_default();
        let imported: Vec<Entry> = self
            .imported
            .iter()
            .filter(|e| e.matches(&f))
            .cloned()
            .collect();
        let total = self.store.as_ref().map_or(0, |s| s.entries().len()) + self.imported.len();

        // Group by top-level folder; while searching, one flat result grid with the folder path on each card.
        saved.sort_by(|a, b| {
            a.folder
                .cmp(&b.folder)
                .then(a.name.to_lowercase().cmp(&b.name.to_lowercase()))
        });
        let mut groups: Vec<(String, bool, Vec<Entry>)> = Vec::new();
        if searching {
            let mut all = saved;
            all.extend(imported);
            if !all.is_empty() {
                groups.push(("RESULTS".into(), false, all));
            }
        } else {
            for e in saved {
                let title = e
                    .folder
                    .first()
                    .map_or_else(|| "OTHER HOSTS".to_string(), |f| f.to_uppercase());
                match groups.iter_mut().find(|(t, _, _)| *t == title) {
                    Some((_, _, v)) => v.push(e),
                    None => groups.push((title, false, vec![e])),
                }
            }
            // Unfiled hosts after the folders.
            if let Some(i) = groups.iter().position(|(t, _, _)| t == "OTHER HOSTS") {
                let g = groups.remove(i);
                groups.push(g);
            }
            if !imported.is_empty() {
                groups.push(("~/.ssh/config".into(), true, imported));
            }
        }

        let mut body = div()
            .id("home-scroll")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .px_6()
            .pb_8()
            .flex()
            .flex_col();
        if total == 0 {
            body = body.child(self.first_run(cx));
        } else if groups.is_empty() {
            body = body.child(
                div()
                    .pt_8()
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap_3()
                    .child(icon("search", 32.0, color::TEXT_TERTIARY))
                    .child(
                        div()
                            .text_color(c(color::TEXT_SECONDARY))
                            .child(format!("No hosts match \u{201c}{f}\u{201d}.")),
                    )
                    .child(
                        Self::button("nomatch-connect", "bolt", "Connect to it with ⌘K", false)
                            .on_click(
                                cx.listener(|ws, _, window, cx| ws.open_quick_connect(window, cx)),
                            ),
                    ),
            );
        }
        let mut key = 0usize;
        for (title, lock, entries) in groups {
            let mut grid = div().flex().flex_wrap().gap_4();
            for e in &entries {
                grid = grid.child(self.host_card(key, e, searching, cx));
                key += 1;
            }
            body = body.child(
                div()
                    .pt(px(ROW_H))
                    .flex()
                    .flex_col()
                    .gap_3()
                    .child(Self::section_header(title, lock, &entries))
                    .child(grid),
            );
        }

        div()
            .size_full()
            .flex()
            .flex_col()
            .bg(c(color::TERMINAL))
            .child(
                div()
                    .h(px(56.0))
                    .mt_2()
                    .px_6()
                    .flex_none()
                    .flex()
                    .items_center()
                    .gap_4()
                    .child(
                        div()
                            .flex()
                            .items_baseline()
                            .gap_2()
                            .flex_none()
                            .child(
                                div()
                                    .text_size(px(20.0))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(c(color::TEXT))
                                    .child("Hosts"),
                            )
                            .child(
                                div()
                                    .font_family(theme::MONO_FONT)
                                    .text_color(c(color::TEXT_TERTIARY))
                                    .child(total.to_string()),
                            ),
                    )
                    .child(
                        div()
                            .id("home-search")
                            .track_focus(&self.home_focus)
                            .on_key_down(cx.listener(Self::filter_key))
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|ws, _: &MouseDownEvent, window, cx| {
                                    window.focus(&ws.home_focus, cx);
                                    cx.notify();
                                }),
                            )
                            .flex_1()
                            .min_w(px(240.0))
                            .max_w(px(560.0))
                            .h(px(32.0))
                            .px_3()
                            .flex()
                            .items_center()
                            .gap_2()
                            .rounded(px(6.0))
                            .bg(c(color::APP))
                            .border_1()
                            .border_color(c(if focused {
                                color::ACCENT
                            } else {
                                color::SEPARATOR_STRONG
                            }))
                            .child(icon("search", 16.0, color::TEXT_TERTIARY))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .overflow_hidden()
                                    .whitespace_nowrap()
                                    .text_color(c(if self.filter.is_empty() {
                                        color::TEXT_TERTIARY
                                    } else {
                                        color::TEXT
                                    }))
                                    .child(match (self.filter.is_empty(), focused) {
                                        (true, true) => "▏Search hosts by name, address, user, folder or environment".to_string(),
                                        (true, false) => "Search hosts by name, address, user, folder or environment".to_string(),
                                        (false, true) => format!("{}▏", self.filter),
                                        (false, false) => self.filter.clone(),
                                    }),
                            )
                            .when(searching, |d| d.child(hint(&["↩"], "Connect"))),
                    )
                                        .child(
                        Self::button("home-local", "terminal", "Local", false)
                            .on_click(cx.listener(|ws, _, window, cx| ws.open_local(window, cx))),
                    )
                    .child(
                        Self::button("home-import", "import", "Import", false)
                            .on_click(cx.listener(|ws, _, _, cx| ws.import_mobaxterm(cx))),
                    )
                    .child(Self::button("home-new", "plus", "New host", true).on_click(
                        cx.listener(|ws, _, window, cx| ws.open_quick_connect(window, cx)),
                    )),
            )
            .child(body)
    }
}
