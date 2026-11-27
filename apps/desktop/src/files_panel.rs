//! Files panel (SFTP) for one SSH tab, bound to that tab's host and identity (UI_SPEC §3.5): it never follows
//! a nested `ssh` silently, and it shares the terminal's sign-in (no second prompt).

use crate::connect::SshTarget;
use crate::theme::{self, c, color, size};
use futures::StreamExt;
use gpui::{
    Context, FontWeight, MouseButton, MouseDownEvent, PathPromptOptions, Task, Window, div,
    prelude::*, px, uniform_list,
};
use myxterm_files::{Event, FileEntry, Files, join_remote, parent_remote};

#[derive(Debug, Clone, PartialEq)]
enum State {
    Starting,
    Waiting,
    Ready,
    Unavailable(String),
}

#[derive(Debug, Clone)]
enum TransferState {
    Running { done: u64, total: u64 },
    Done(String),
    Failed(String),
}

#[derive(Debug, Clone)]
struct Transfer {
    id: u64,
    name: String,
    upload: bool,
    state: TransferState,
}

pub struct FilesPanel {
    client: Option<Files>,
    label: String,
    state: State,
    home: String,
    path: String,
    entries: Vec<FileEntry>,
    generation: u64,
    loading: bool,
    error: Option<String>,
    selected: Option<usize>,
    transfers: Vec<Transfer>,
    _task: Task<()>,
}

fn human(n: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    let mut v = n as f64;
    let mut u = 0;
    while v >= 1024.0 && u < UNITS.len() - 1 {
        v /= 1024.0;
        u += 1;
    }
    if u == 0 {
        format!("{n} B")
    } else {
        format!("{v:.1} {}", UNITS[u])
    }
}

fn downloads_dir() -> std::path::PathBuf {
    std::env::var_os("HOME")
        .map(std::path::PathBuf::from)
        .map(|h| h.join("Downloads"))
        .unwrap_or_else(std::env::temp_dir)
}

impl FilesPanel {
    pub fn new(target: &SshTarget, cx: &mut Context<Self>) -> FilesPanel {
        let (tx, mut rx) = futures::channel::mpsc::unbounded::<Event>();
        let (client, state) = match target.files_remote() {
            Some(remote) => (
                Some(Files::start(remote, move |e| {
                    let _ = tx.unbounded_send(e);
                })),
                State::Starting,
            ),
            None => (None, State::Unavailable("no private control-socket directory, so the Files panel can't share the terminal's sign-in".into())),
        };
        let task = cx.spawn(async move |this, cx| {
            while let Some(e) = rx.next().await {
                if this.update(cx, |p, cx| p.handle(e, cx)).is_err() {
                    break;
                }
            }
        });
        FilesPanel {
            client,
            label: target.label(),
            state,
            home: String::new(),
            path: String::new(),
            entries: Vec::new(),
            generation: 0,
            loading: false,
            error: None,
            selected: None,
            transfers: Vec::new(),
            _task: task,
        }
    }

    fn handle(&mut self, e: Event, cx: &mut Context<Self>) {
        match e {
            Event::Waiting => self.state = State::Waiting,
            Event::Ready { home } => {
                self.state = State::Ready;
                self.home = home.clone();
                self.navigate(home);
            }
            Event::Listing {
                generation,
                path,
                entries,
            } if generation == self.generation => {
                self.path = path;
                self.entries = entries;
                self.loading = false;
                self.error = None;
                self.selected = None;
            }
            Event::Error {
                generation,
                message,
            } if generation == self.generation => {
                self.loading = false;
                self.error = Some(message);
            }
            Event::Listing { .. } | Event::Error { .. } => {} // stale response after fast navigation: ignored (REG-004)
            Event::Unavailable { reason } => self.state = State::Unavailable(reason),
            Event::TransferProgress {
                id, done, total, ..
            } => {
                if let Some(t) = self.transfers.iter_mut().find(|t| t.id == id) {
                    t.state = TransferState::Running { done, total };
                }
            }
            Event::TransferDone {
                id,
                local_or_remote,
                ..
            } => {
                let mut refresh = false;
                if let Some(t) = self.transfers.iter_mut().find(|t| t.id == id) {
                    t.state = TransferState::Done(local_or_remote);
                    refresh = t.upload;
                }
                if refresh {
                    self.navigate(self.path.clone());
                }
            }
            Event::TransferFailed { id, message, .. } => {
                if let Some(t) = self.transfers.iter_mut().find(|t| t.id == id) {
                    t.state = TransferState::Failed(message);
                }
            }
        }
        cx.notify();
    }

    fn navigate(&mut self, path: String) {
        let Some(client) = &self.client else { return };
        self.generation += 1;
        self.loading = true;
        client.list(path, self.generation);
    }

    fn open_entry(&mut self, i: usize, cx: &mut Context<Self>) {
        let Some(e) = self.entries.get(i).cloned() else {
            return;
        };
        let Some(full) = join_remote(&self.path, &e.name) else {
            return;
        };
        if e.is_dir || e.is_symlink {
            self.navigate(full);
        } else if let Some(client) = &self.client {
            let id = client.download(full, downloads_dir());
            self.transfers.insert(
                0,
                Transfer {
                    id,
                    name: e.name,
                    upload: false,
                    state: TransferState::Running {
                        done: 0,
                        total: e.size,
                    },
                },
            );
        }
        cx.notify();
    }

    fn upload(&mut self, cx: &mut Context<Self>) {
        if self.state != State::Ready {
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
                if let Some(client) = &p.client {
                    for local in paths {
                        let name = local
                            .file_name()
                            .map(|n| n.to_string_lossy().into_owned())
                            .unwrap_or_default();
                        let id = client.upload(local, remote_dir.clone());
                        p.transfers.insert(
                            0,
                            Transfer {
                                id,
                                name,
                                upload: true,
                                state: TransferState::Running { done: 0, total: 0 },
                            },
                        );
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn button(id: &'static str, label: &'static str, enabled: bool) -> gpui::Stateful<gpui::Div> {
        div()
            .id(id)
            .px_2()
            .py(px(2.0))
            .rounded(px(4.0))
            .border_1()
            .border_color(c(color::CONTROL_BORDER))
            .text_size(px(size::UI_SECONDARY))
            .text_color(c(if enabled {
                color::TEXT
            } else {
                color::TEXT_TERTIARY
            }))
            .when(enabled, |d| {
                d.cursor_pointer().hover(|s| s.bg(c(color::HOVER)))
            })
            .child(label)
    }

    fn breadcrumbs(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let mut row = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap_1()
            .font_family(theme::MONO_FONT)
            .text_size(px(size::UI_SECONDARY));
        let mut acc = String::new();
        let parts: Vec<&str> = self.path.split('/').filter(|p| !p.is_empty()).collect();
        row = row.child(
            div()
                .id("crumb-root")
                .text_color(c(color::ACCENT))
                .cursor_pointer()
                .on_click(cx.listener(|p, _, _, cx| {
                    p.navigate("/".into());
                    cx.notify();
                }))
                .child("/"),
        );
        for (i, part) in parts.iter().enumerate() {
            acc.push('/');
            acc.push_str(part);
            let target = acc.clone();
            let last = i + 1 == parts.len();
            row = row.child(
                div()
                    .id(("crumb", i))
                    .text_color(c(if last { color::TEXT } else { color::ACCENT }))
                    .when(!last, |d| d.cursor_pointer())
                    .on_click(cx.listener(move |p, _, _, cx| {
                        p.navigate(target.clone());
                        cx.notify();
                    }))
                    .child(format!("{part}{}", if last { "" } else { " /" })),
            );
        }
        row
    }
}

impl Render for FilesPanel {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let ready = self.state == State::Ready;
        let count = self.entries.len();
        let body: gpui::AnyElement = match &self.state {
            State::Starting | State::Waiting => div()
                .p_3()
                .text_color(c(color::TEXT_SECONDARY))
                .child("Waiting for the terminal to finish signing in… The Files panel uses the same connection, so you won't be asked again.")
                .into_any_element(),
            State::Unavailable(reason) => div()
                .p_3()
                .flex()
                .flex_col()
                .gap_2()
                .child(div().text_color(c(color::WARN)).font_weight(FontWeight::SEMIBOLD).child("Files unavailable"))
                .child(div().text_color(c(color::TEXT_SECONDARY)).child(reason.clone()))
                .child(div().text_color(c(color::TEXT_TERTIARY)).child("The terminal is not affected."))
                .into_any_element(),
            State::Ready => uniform_list(
                "files-list",
                count,
                cx.processor(|p, range: std::ops::Range<usize>, _window, cx| {
                    range
                        .map(|i| {
                            let e = &p.entries[i];
                            let selected = p.selected == Some(i);
                            let icon = if e.is_dir { "▸" } else if e.is_symlink { "↪" } else { "·" };
                            div()
                                .id(("file", i))
                                .h(px(24.0))
                                .px_2()
                                .flex()
                                .items_center()
                                .gap_2()
                                .rounded(px(3.0))
                                .when(selected, |d| d.bg(c(color::HOVER)))
                                .hover(|s| s.bg(c(color::HOVER)))
                                .cursor_pointer()
                                .on_mouse_down(MouseButton::Left, cx.listener(move |p, ev: &MouseDownEvent, _, cx| {
                                    p.selected = Some(i);
                                    if ev.click_count >= 2 {
                                        p.open_entry(i, cx);
                                    }
                                    cx.notify();
                                }))
                                .child(div().w(px(10.0)).text_color(c(if e.is_dir { color::ACCENT } else { color::TEXT_TERTIARY })).child(icon))
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .overflow_hidden()
                                        .whitespace_nowrap()
                                        .text_ellipsis()
                                        .text_color(c(if e.is_dir { color::TEXT } else { color::TEXT_SECONDARY }))
                                        .child(e.name.clone()),
                                )
                                .when(!e.is_dir, |d| {
                                    d.child(div().flex_none().font_family(theme::MONO_FONT).text_size(px(11.0)).text_color(c(color::TEXT_TERTIARY)).child(human(e.size)))
                                })
                        })
                        .collect()
                }),
            )
            .flex_1()
            .into_any_element(),
        };
        div()
            .size_full()
            .flex()
            .flex_col()
            .bg(c(color::SURFACE))
            .text_size(px(size::UI_TEXT))
            .child(
                div()
                    .h(px(size::TAB_BAR))
                    .flex_none()
                    .px_3()
                    .flex()
                    .items_center()
                    .gap_2()
                    .border_b_1()
                    .border_color(c(color::SEPARATOR))
                    .child(div().text_size(px(11.0)).font_weight(FontWeight::SEMIBOLD).text_color(c(color::TEXT_SECONDARY)).child("FILES"))
                    .child(
                        div().px_1().bg(c(color::ACCENT)).text_color(c(color::ON_FILL)).text_size(px(10.0)).font_weight(FontWeight::BOLD).child("SFTP"),
                    )
                    .child(div().font_family(theme::MONO_FONT).text_size(px(size::UI_SECONDARY)).text_color(c(color::TEXT)).child(self.label.clone())),
            )
            .child(
                div()
                    .px_3()
                    .py_2()
                    .flex_none()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .border_b_1()
                    .border_color(c(color::SEPARATOR))
                    .child(
                        div()
                            .flex()
                            .gap_1()
                            .child(Self::button("files-up", "↑ Up", ready).on_click(cx.listener(|p, _, _, cx| {
                                p.navigate(parent_remote(&p.path));
                                cx.notify();
                            })))
                            .child(Self::button("files-home", "Home", ready).on_click(cx.listener(|p, _, _, cx| {
                                p.navigate(p.home.clone());
                                cx.notify();
                            })))
                            .child(Self::button("files-refresh", "Refresh", ready).on_click(cx.listener(|p, _, _, cx| {
                                p.navigate(p.path.clone());
                                cx.notify();
                            })))
                            .child(Self::button("files-upload", "Upload…", ready).on_click(cx.listener(|p, _, _, cx| p.upload(cx)))),
                    )
                    .when(ready, |d| d.child(self.breadcrumbs(cx)))
                    .when(self.loading, |d| d.child(div().text_size(px(11.0)).text_color(c(color::TEXT_TERTIARY)).child("Loading…")))
                    .when_some(self.error.clone(), |d, e| d.child(div().text_size(px(11.0)).text_color(c(color::ERROR)).child(e))),
            )
            .child(div().flex_1().min_h_0().flex().flex_col().py_1().child(body))
            .when(!self.transfers.is_empty(), |d| {
                let mut list = div().flex_none().max_h(px(160.0)).overflow_hidden().border_t_1().border_color(c(color::SEPARATOR)).px_3().py_2().flex().flex_col().gap_1();
                list = list.child(div().text_size(px(11.0)).font_weight(FontWeight::SEMIBOLD).text_color(c(color::TEXT_SECONDARY)).child("TRANSFERS"));
                for t in self.transfers.iter().take(6) {
                    let arrow = if t.upload { "↑" } else { "↓" };
                    let (status, col) = match &t.state {
                        TransferState::Running { done, total } if *total > 0 => (format!("{}%", done * 100 / total), color::TEXT_SECONDARY),
                        TransferState::Running { .. } => ("…".to_string(), color::TEXT_SECONDARY),
                        TransferState::Done(where_) => (format!("✓ {where_}"), color::OK),
                        TransferState::Failed(m) => (format!("✗ {m}"), color::ERROR),
                    };
                    list = list.child(
                        div()
                            .flex()
                            .gap_2()
                            .text_size(px(11.0))
                            .child(div().flex_none().text_color(c(color::TEXT)).child(format!("{arrow} {}", t.name)))
                            .child(div().min_w_0().overflow_hidden().whitespace_nowrap().text_ellipsis().text_color(c(col)).child(status)),
                    );
                }
                d.child(list)
            })
            .child(
                div()
                    .flex_none()
                    .px_3()
                    .py_1()
                    .border_t_1()
                    .border_color(c(color::SEPARATOR))
                    .text_size(px(11.0))
                    .text_color(c(color::TEXT_TERTIARY))
                    .child("Double-click a folder to open it, a file to download it to ~/Downloads. Bound to this tab's host; it never follows a nested ssh."),
            )
    }
}
