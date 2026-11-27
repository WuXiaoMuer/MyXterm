//! The window: tab bar, the active pane (terminal or tool tab), status bar, and the quick-connect box.

use crate::about::{self, AboutView};
use crate::connect;
use crate::terminal_view::{Identity, TerminalEvent, TerminalView};
use crate::theme::{self, c, color, size};
use crate::*;
use gpui::{
    AnyView, App, Context, Entity, FocusHandle, Focusable, FontWeight, KeyDownEvent, Subscription,
    Window, div, prelude::*, px,
};
use myxterm_terminal::Command;

enum Tab {
    Terminal(Entity<TerminalView>),
    About(Entity<AboutView>),
}

impl Tab {
    fn title(&self, cx: &App) -> String {
        match self {
            Tab::Terminal(v) => v.read(cx).title().to_string(),
            Tab::About(_) => "About MyXterm".into(),
        }
    }

    fn view(&self) -> AnyView {
        match self {
            Tab::Terminal(v) => v.clone().into(),
            Tab::About(v) => v.clone().into(),
        }
    }
}

struct QuickConnectBox {
    text: String,
    error: Option<String>,
    focus: FocusHandle,
}

pub struct Workspace {
    tabs: Vec<Tab>,
    active: usize,
    quick: Option<QuickConnectBox>,
    banner: Option<String>,
    focus: FocusHandle,
    _subs: Vec<Subscription>,
}

fn login_shell() -> String {
    std::env::var("SHELL")
        .ok()
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "/bin/zsh".into())
}

impl Workspace {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Workspace {
        let mut ws = Workspace {
            tabs: Vec::new(),
            active: 0,
            quick: None,
            banner: None,
            focus: cx.focus_handle(),
            _subs: Vec::new(),
        };
        ws.open_local(window, cx);
        ws
    }

    fn open_local(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let shell = login_shell();
        let name = std::path::Path::new(&shell)
            .file_name()
            .map_or_else(|| shell.clone(), |s| s.to_string_lossy().into_owned());
        // Login shell (`-l`), like Terminal.app, so the user's profile and PATH are loaded.
        let cmd = Command {
            program: Some(shell),
            args: vec!["-l".into()],
            working_directory: std::env::var_os("HOME").map(std::path::PathBuf::from),
            ..Default::default()
        };
        self.open_terminal(cmd, Identity::Local { shell: name }, window, cx);
    }

    fn open_terminal(
        &mut self,
        cmd: Command,
        identity: Identity,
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
                                if let Some(i) = ws
                                    .tabs
                                    .iter()
                                    .position(|t| matches!(t, Tab::Terminal(v) if v == view))
                                {
                                    ws.close(i, window, cx);
                                }
                            }
                        }
                    });
                self._subs.push(sub);
                self.tabs.push(Tab::Terminal(view));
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
        match &self.tabs[i] {
            Tab::Terminal(v) => window.focus(&v.focus_handle(cx), cx),
            Tab::About(_) => window.focus(&self.focus, cx),
        }
        cx.notify();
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
        let next = if self.active >= self.tabs.len() {
            self.tabs.len() - 1
        } else {
            self.active.min(self.tabs.len() - 1)
        };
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
        if k.modifiers.platform {
            if k.key == "v"
                && let Some(text) = cx.read_from_clipboard().and_then(|i| i.text())
            {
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
                    self.quick = None;
                    let cmd = target.command();
                    self.open_terminal(cmd, Identity::Ssh(target), window, cx);
                }
                Err(e) => q.error = Some(e),
            },
            "backspace" => {
                q.text.pop();
                q.error = None;
            }
            _ => {
                if let Some(ch) = k
                    .key_char
                    .as_deref()
                    .filter(|s| !s.chars().any(char::is_control))
                {
                    q.text.push_str(ch);
                    q.error = None;
                }
            }
        }
        cx.notify();
    }

    fn tab_bar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let mut bar = div()
            .h(px(size::TAB_BAR))
            .flex_none()
            .flex()
            .items_end()
            .pl(px(78.0)) // room for the macOS traffic lights
            .bg(c(color::APP))
            .border_b_1()
            .border_color(c(color::SEPARATOR));
        for (i, tab) in self.tabs.iter().enumerate() {
            let active = i == self.active;
            let exited = matches!(tab, Tab::Terminal(v) if v.read(cx).exited());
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
            Some(Tab::Terminal(v)) => {
                let v = v.read(cx);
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
                "{} {}  ·  ⌘K connect  ·  ⌘T new tab",
                about::NAME,
                about::version()
            ))
    }

    fn quick_box(&self, cx: &mut Context<Self>) -> Option<impl IntoElement> {
        let q = self.quick.as_ref()?;
        let shown = if q.text.is_empty() {
            "admin@10.0.0.1  ·  ssh -p 2222 root@host  ·  ssh://user@host".to_string()
        } else {
            q.text.clone()
        };
        let placeholder = q.text.is_empty();
        Some(
            div().absolute().top(px(size::TAB_BAR + 16.0)).left_0().right_0().flex().justify_center().child(
                div()
                    .track_focus(&q.focus)
                    .on_key_down(cx.listener(Self::quick_key))
                    .w(px(620.0))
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
                            .child(if placeholder { shown } else { format!("{shown}▏") }),
                    )
                    .when_some(q.error.clone(), |d, e| d.child(div().text_color(c(color::ERROR)).child(e)))
                    .child(div().text_size(px(size::UI_SECONDARY)).text_color(c(color::TEXT_TERTIARY)).child(
                        "Enter: connect with system OpenSSH   ·   Esc: cancel   ·   ⌘V pastes the first line only; nothing connects until you press Enter",
                    )),
            ),
        )
    }
}

impl Render for Workspace {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let content = self.tabs.get(self.active).map(Tab::view);
        div()
            .size_full()
            .relative()
            .flex()
            .flex_col()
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
            .on_action(cx.listener(|ws, _: &OpenAbout, window, cx| ws.open_about(window, cx)))
            .on_action(
                cx.listener(|ws, _: &QuickConnect, window, cx| ws.open_quick_connect(window, cx)),
            )
            .child(self.tab_bar(cx))
            .when_some(self.banner.clone(), |d, b| {
                d.child(
                    div()
                        .px_3()
                        .py_1()
                        .bg(c(color::ERROR))
                        .text_color(c(color::ON_FILL))
                        .text_size(px(size::UI_SECONDARY))
                        .child(b),
                )
            })
            .child(div().flex_1().min_h_0().children(content))
            .child(self.status_bar(cx))
            .when_some(self.quick_box(cx), |d, q| d.child(q))
    }
}
