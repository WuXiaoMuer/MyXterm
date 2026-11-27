//! The file list shared by the Files dock and both panels of the Commander (FTP_COMMANDER_R1 M3): one virtualized
//! list, one sort, one selection model, one set of column and name rules, so a safety or display fix is made once.
//!
//! [`FileList`] is plain state (entries, sorted view, cursor, marks, scroll handle). Rendering is generic over the
//! view that owns the list ([`ListHost`]): rows and column headers call back into the host with the list's [`Side`],
//! so the dock (one list) and the Commander (two) wire the same rows to their own actions.
//!
//! Performance: the view (filtered, sorted indices) is rebuilt only when the listing, the sort or the hidden-files
//! toggle changes; rows are built only for the visible range (`uniform_list`); nothing ticks or polls.

use crate::assets::icon;
use crate::theme::{self, c, color, size};
use gpui::{
    AnyElement, Context, ExternalPaths, FontWeight, Modifiers, MouseButton, MouseDownEvent,
    ScrollStrategy, UniformListScrollHandle, Window, div, prelude::*, px, uniform_list,
};
use myxterm_files::FileEntry;
use std::borrow::Cow;
use std::cmp::Ordering;
use std::collections::HashSet;
use std::path::PathBuf;
use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

pub(crate) const ROW_H: f32 = 24.0;
pub(crate) const COLUMNS_H: f32 = 24.0;
pub(crate) const SIZE_W: f32 = 52.0;
pub(crate) const MODIFIED_W: f32 = 64.0;
pub(crate) const PERMS_W: f32 = 62.0;
pub(crate) const GAP: f32 = 6.0;
/// Average advance of the 12 px UI font and the 12 px mono font, for the character budgets of ellipsis decisions.
pub(crate) const UI_CHAR_PX: f32 = 6.4;
pub(crate) const MONO_CHAR_PX: f32 = 7.3;

/// Which list of a view an event is about. The dock has one ([`Side::Remote`]); the Commander has both, local
/// always left and remote always right (a fixed side is a safety property, FTP_COMMANDER_R1 Q4).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum Side {
    Local,
    Remote,
}

impl Side {
    pub(crate) fn other(self) -> Side {
        match self {
            Side::Local => Side::Remote,
            Side::Remote => Side::Local,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SortKey {
    Name,
    Size,
    Modified,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Sort {
    pub key: SortKey,
    pub ascending: bool,
}

/// Which fact columns fit. They drop in the order perms, modified, size as the list narrows (FTP_COMMANDER_R1 Q4).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Columns {
    pub size: bool,
    pub modified: bool,
    pub perms: bool,
}

impl Columns {
    /// For a list `width` px wide: the name keeps at least ~14 characters.
    pub(crate) fn for_width(width: f32) -> Columns {
        let base = 8.0 + 8.0 + 16.0 + GAP + 8.0 + 14.0 * UI_CHAR_PX;
        let with = |n: f32| width >= base + n;
        Columns {
            size: with(SIZE_W + GAP),
            modified: with(SIZE_W + MODIFIED_W + 2.0 * GAP),
            perms: with(SIZE_W + MODIFIED_W + PERMS_W + 3.0 * GAP),
        }
    }

    fn fixed(self) -> f32 {
        let mut w = 8.0 + 8.0 + 16.0 + GAP + 8.0;
        if self.size {
            w += SIZE_W + GAP;
        }
        if self.modified {
            w += MODIFIED_W + GAP;
        }
        if self.perms {
            w += PERMS_W + GAP;
        }
        w
    }
}

/// Files dragged from one Commander panel (drop on the other = F5, the same card: FTP_COMMANDER_R1 Q4).
#[derive(Debug, Clone)]
pub(crate) struct DraggedFiles {
    pub side: Side,
    /// The folder they are in (remote POSIX path or local path).
    pub dir: String,
    pub names: Vec<String>,
}

/// The chip that follows the pointer while dragging files.
pub(crate) struct DragFilesChip(pub String);

impl Render for DragFilesChip {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .h(px(24.0))
            .px_2()
            .flex()
            .items_center()
            .gap_2()
            .rounded(px(size::R_MD))
            .bg(c(color::RAISED))
            .border_1()
            .border_color(c(color::ACCENT))
            .shadow(theme::elevation(2))
            .text_size(px(size::UI_SECONDARY))
            .text_color(c(color::TEXT))
            .child(icon("file", 14.0, color::TEXT_SECONDARY))
            .child(self.0.clone())
    }
}

/// The view that owns one or more [`FileList`]s and receives their row and header events.
pub(crate) trait ListHost: Sized + 'static {
    fn file_list(&self, side: Side) -> &FileList;
    fn file_list_mut(&mut self, side: Side) -> &mut FileList;
    /// A row was pressed (`click_count` 2 = double-click).
    fn row_pressed(
        &mut self,
        side: Side,
        index: usize,
        click_count: usize,
        modifiers: Modifiers,
        window: &mut Window,
        cx: &mut Context<Self>,
    );
    /// Files from the OS were dropped on folder row `dir_name` (dock: upload into it).
    fn external_drop(
        &mut self,
        _side: Side,
        _dir_name: String,
        _paths: Vec<PathBuf>,
        _cx: &mut Context<Self>,
    ) {
    }
    /// Files from the other panel were dropped on folder row `dir_name` (Commander: copy into it).
    fn internal_drop(
        &mut self,
        _side: Side,
        _dir_name: String,
        _files: &DraggedFiles,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) {
    }
    /// Whether rows of `side` can be dragged to another panel.
    fn draggable(&self, _side: Side) -> bool {
        false
    }
    /// Whether rows of `side` accept files dropped from the OS.
    fn accepts_external(&self, _side: Side) -> bool {
        false
    }
}

/// One folder's listing as a list: entries, the sorted/filtered view, the cursor and the marks.
pub(crate) struct FileList {
    pub path: String,
    pub entries: Vec<FileEntry>,
    /// Indices into `entries`, filtered (hidden files) and sorted; rebuilt only when those inputs change.
    pub view: Vec<usize>,
    pub hidden_count: usize,
    pub sort: Sort,
    pub show_hidden: bool,
    /// The cursor: an index into `view`.
    pub selected: Option<usize>,
    /// Marked names (Space / Insert in the Commander). Kept across refreshes while the name still exists.
    pub marked: HashSet<String>,
    pub scroll: UniformListScrollHandle,
    /// Put the cursor on the first row when a listing arrives without one (Commander; the dock starts without).
    pub cursor_on_open: bool,
}

impl Default for FileList {
    fn default() -> FileList {
        FileList::new()
    }
}

impl FileList {
    pub(crate) fn new() -> FileList {
        FileList {
            path: String::new(),
            entries: Vec::new(),
            view: Vec::new(),
            hidden_count: 0,
            sort: Sort {
                key: SortKey::Name,
                ascending: true,
            },
            show_hidden: false,
            selected: None,
            marked: HashSet::new(),
            scroll: UniformListScrollHandle::new(),
            cursor_on_open: false,
        }
    }

    /// A new listing of `path`. `select` names the entry to put the cursor on (the folder we came from, a new
    /// folder); otherwise a refresh of the same folder keeps the cursor's entry.
    pub(crate) fn set_listing(
        &mut self,
        path: String,
        entries: Vec<FileEntry>,
        select: Option<String>,
    ) {
        let same_dir = path == self.path;
        let keep = if same_dir {
            self.selected_entry().map(|e| e.name.clone())
        } else {
            None
        };
        self.path = path;
        self.entries = entries;
        if same_dir {
            let names: HashSet<&str> = self.entries.iter().map(|e| e.name.as_str()).collect();
            self.marked.retain(|m| names.contains(m.as_str()));
        } else {
            self.marked.clear();
        }
        self.rebuild();
        self.selected = select.or(keep).and_then(|name| self.position_of(&name));
        if self.selected.is_none() && self.cursor_on_open && !self.view.is_empty() {
            // Keyboard-first lists (Commander) always have a cursor, like every two-panel manager.
            self.selected = Some(0);
        }
        if let Some(i) = self.selected {
            self.scroll.scroll_to_item(i, ScrollStrategy::Nearest);
        } else if !same_dir {
            self.scroll.scroll_to_item(0, ScrollStrategy::Top);
        }
    }

    pub(crate) fn rebuild(&mut self) {
        let (view, hidden) = build_view(&self.entries, self.show_hidden, self.sort);
        self.view = view;
        self.hidden_count = hidden;
    }

    /// Re-sorts or re-filters while keeping the cursor on the same entry.
    pub(crate) fn relayout(&mut self) {
        let keep = self.selected_entry().map(|e| e.name.clone());
        self.rebuild();
        self.selected = keep.and_then(|n| self.position_of(&n));
        if let Some(i) = self.selected {
            self.scroll.scroll_to_item(i, ScrollStrategy::Nearest);
        }
    }

    pub(crate) fn position_of(&self, name: &str) -> Option<usize> {
        self.view.iter().position(|&i| self.entries[i].name == name)
    }

    pub(crate) fn entry_at(&self, vi: usize) -> Option<&FileEntry> {
        self.view.get(vi).map(|&i| &self.entries[i])
    }

    pub(crate) fn selected_entry(&self) -> Option<&FileEntry> {
        self.selected.and_then(|i| self.entry_at(i))
    }

    pub(crate) fn set_sort(&mut self, key: SortKey) {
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

    pub(crate) fn toggle_hidden(&mut self) {
        self.show_hidden = !self.show_hidden;
        let visible: HashSet<String> = self
            .entries
            .iter()
            .filter(|e| self.show_hidden || !e.name.starts_with('.'))
            .map(|e| e.name.clone())
            .collect();
        // A mark never applies to something the user can't see.
        self.marked.retain(|m| visible.contains(m));
        self.relayout();
    }

    /// Moves the cursor to `i` (clamped), scrolling it into view.
    pub(crate) fn select(&mut self, i: usize) {
        if self.view.is_empty() {
            self.selected = None;
            return;
        }
        let i = i.min(self.view.len() - 1);
        self.selected = Some(i);
        self.scroll.scroll_to_item(i, ScrollStrategy::Nearest);
    }

    pub(crate) fn move_cursor(&mut self, delta: isize) {
        let next = match self.selected {
            Some(i) => (i as isize + delta).max(0) as usize,
            None => 0,
        };
        self.select(next);
    }

    /// Space / Insert: toggles the mark on the cursor's entry and moves down (Total Commander).
    pub(crate) fn toggle_mark_and_advance(&mut self) {
        if let Some(name) = self.selected_entry().map(|e| e.name.clone()) {
            if !self.marked.remove(&name) {
                self.marked.insert(name);
            }
            if let Some(i) = self.selected {
                self.select(i + 1);
            }
        }
    }

    /// Shift+arrow: marks the cursor's entry, then moves.
    pub(crate) fn extend_mark(&mut self, delta: isize) {
        if let Some(name) = self.selected_entry().map(|e| e.name.clone()) {
            self.marked.insert(name);
        }
        self.move_cursor(delta);
        if let Some(name) = self.selected_entry().map(|e| e.name.clone()) {
            self.marked.insert(name);
        }
    }

    /// Cmd/Ctrl+A: marks every visible entry, or clears the marks when all are marked.
    pub(crate) fn mark_all(&mut self) {
        let all: HashSet<String> = self
            .view
            .iter()
            .map(|&i| self.entries[i].name.clone())
            .collect();
        if !all.is_empty() && all.iter().all(|n| self.marked.contains(n)) {
            self.marked.clear();
        } else {
            self.marked = all;
        }
    }

    /// What an operation acts on: the marked entries, else the cursor's entry. In view order.
    pub(crate) fn targets(&self) -> Vec<FileEntry> {
        if self.marked.is_empty() {
            return self.selected_entry().cloned().into_iter().collect();
        }
        self.view
            .iter()
            .map(|&i| &self.entries[i])
            .filter(|e| self.marked.contains(&e.name))
            .cloned()
            .collect()
    }

    /// Typing jumps to the first visible name starting with `prefix` (case-insensitive), from the cursor on.
    pub(crate) fn jump_to_prefix(&mut self, prefix: &str) -> bool {
        let p = prefix.to_lowercase();
        let n = self.view.len();
        let start = self.selected.map_or(0, |i| i + 1);
        let hit = (0..n).map(|k| (start + k) % n.max(1)).find(|&vi| {
            self.entry_at(vi)
                .is_some_and(|e| e.name.to_lowercase().starts_with(&p))
        });
        if let Some(vi) = hit {
            self.select(vi);
        }
        hit.is_some()
    }

    // ---- Rendering (generic over the owning view) ----

    pub(crate) fn column_headers<V: ListHost>(
        &self,
        side: Side,
        cols: Columns,
        cx: &mut Context<V>,
    ) -> impl IntoElement + use<V> {
        let sort = self.sort;
        let header = |id: (&'static str, usize),
                      label: &'static str,
                      key: Option<SortKey>,
                      w: Option<f32>,
                      right: bool,
                      cx: &mut Context<V>| {
            let active = key.is_some_and(|k| k == sort.key);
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
                        if sort.ascending {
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
                    .on_click(cx.listener(move |host: &mut V, _, _, cx| {
                        host.file_list_mut(side).set_sort(k);
                        cx.notify();
                    }));
            }
            d
        };
        let n = side as usize;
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
            .child(header(
                ("col-name", n),
                "NAME",
                Some(SortKey::Name),
                None,
                false,
                cx,
            ))
            .when(cols.size, |d| {
                d.child(header(
                    ("col-size", n),
                    "SIZE",
                    Some(SortKey::Size),
                    Some(SIZE_W),
                    true,
                    cx,
                ))
            })
            .when(cols.modified, |d| {
                d.child(header(
                    ("col-modified", n),
                    "MODIFIED",
                    Some(SortKey::Modified),
                    Some(MODIFIED_W),
                    false,
                    cx,
                ))
            })
            .when(cols.perms, |d| {
                d.child(header(
                    ("col-perms", n),
                    "PERMS",
                    None,
                    Some(PERMS_W),
                    false,
                    cx,
                ))
            })
    }

    /// The virtualized rows. `focused` = the list owns the keyboard (accent cursor line, full-strength selection).
    pub(crate) fn list_element<V: ListHost>(
        &self,
        id: &'static str,
        side: Side,
        focused: bool,
        width: f32,
        cx: &mut Context<V>,
    ) -> AnyElement {
        uniform_list(
            id,
            self.view.len(),
            cx.processor(
                move |host: &mut V, range: std::ops::Range<usize>, _window, cx| {
                    let flags = (host.accepts_external(side), host.draggable(side));
                    host.file_list(side)
                        .rows(side, range, focused, width, flags, cx)
                },
            ),
        )
        .track_scroll(&self.scroll)
        .size_full()
        .into_any_element()
    }

    fn rows<V: ListHost>(
        &self,
        side: Side,
        range: std::ops::Range<usize>,
        focused: bool,
        width: f32,
        (accepts_external, draggable): (bool, bool),
        cx: &mut Context<V>,
    ) -> Vec<AnyElement> {
        let now = now_secs();
        let cols = Columns::for_width(width);
        let name_cols = ((width - cols.fixed()) / UI_CHAR_PX).max(6.0) as usize;
        let side_ix = side as usize;
        range
            .filter_map(|vi| {
                let &ei = self.view.get(vi)?;
                let e = &self.entries[ei];
                let selected = self.selected == Some(vi);
                let marked = self.marked.contains(&e.name);
                let hidden = e.name.starts_with('.');
                let shown = display_name(&e.name);
                let short = middle_ellipsis(&shown, name_cols);
                let shortened = short.is_some();
                let (kind, kind_col) = if e.is_dir {
                    ("folder", color::TEXT_SECONDARY)
                } else if e.is_symlink {
                    ("link", color::TEXT_TERTIARY)
                } else {
                    ("file", color::TEXT_TERTIARY)
                };
                let full_name = shown.to_string();
                let label = short.unwrap_or_else(|| shown.to_string());
                let mut row = div()
                    .id(("file", vi * 2 + side_ix))
                    .relative()
                    .h(px(ROW_H))
                    .mx_1()
                    .pl(px(8.0))
                    .pr(px(8.0))
                    .flex()
                    .items_center()
                    .gap(px(GAP))
                    .rounded(px(size::R_MD))
                    // Focus never by colour alone: the cursor is a fill plus (focused) an accent line; marks are
                    // a check glyph and accent text.
                    .when(selected && focused, |d| d.bg(c(color::SELECTED)))
                    .when(selected && !focused, |d| {
                        d.border_1().border_color(c(color::SEPARATOR_STRONG))
                    })
                    .when(selected && focused, |d| {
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
                    .when(!selected, |d| d.hover(|s| s.bg(c(color::HOVER))))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |host: &mut V, ev: &MouseDownEvent, window, cx| {
                            host.row_pressed(side, vi, ev.click_count, ev.modifiers, window, cx);
                        }),
                    )
                    .when(shortened, |d| {
                        d.tooltip(crate::files_panel::tip(full_name.clone(), &[]))
                    })
                    .child(if marked {
                        icon("check", 16.0, color::ACCENT)
                    } else {
                        icon(kind, 16.0, kind_col)
                    })
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .text_ellipsis()
                            .text_size(px(size::UI_SECONDARY))
                            .text_color(c(if marked {
                                color::ACCENT
                            } else if hidden {
                                color::TEXT_TERTIARY
                            } else {
                                color::TEXT
                            }))
                            .when(selected || marked, |d| d.font_weight(FontWeight::SEMIBOLD))
                            .child(label),
                    )
                    .when(cols.size, |d| {
                        d.child(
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
                    })
                    .when(cols.modified, |d| {
                        d.child(
                            div()
                                .w(px(MODIFIED_W))
                                .flex_none()
                                .overflow_hidden()
                                .whitespace_nowrap()
                                .text_size(px(11.0))
                                .text_color(c(color::TEXT_TERTIARY))
                                .child(modified_label(e.mtime, now)),
                        )
                    })
                    .when(cols.perms, |d| {
                        d.child(
                            div()
                                .w(px(PERMS_W))
                                .flex_none()
                                .overflow_hidden()
                                .whitespace_nowrap()
                                .font_family(theme::MONO_FONT)
                                .text_size(px(11.0))
                                .text_color(c(color::TEXT_TERTIARY))
                                .child(perms_label(e.permissions)),
                        )
                    });
                if e.is_dir {
                    let dir_name = e.name.clone();
                    if accepts_external {
                        let name = dir_name.clone();
                        row = row
                            .drag_over::<ExternalPaths>(|s, _, _, _| {
                                s.bg(c(color::SELECTED))
                                    .border_1()
                                    .border_dashed()
                                    .border_color(c(color::ACCENT))
                            })
                            .on_drop(cx.listener(
                                move |host: &mut V, paths: &ExternalPaths, _, cx| {
                                    host.external_drop(
                                        side,
                                        name.clone(),
                                        paths.paths().to_vec(),
                                        cx,
                                    );
                                },
                            ));
                    }
                    row = row
                        .drag_over::<DraggedFiles>(move |s, d: &DraggedFiles, _, _| {
                            if d.side != side {
                                s.bg(c(color::SELECTED))
                                    .border_1()
                                    .border_dashed()
                                    .border_color(c(color::ACCENT))
                            } else {
                                s
                            }
                        })
                        .on_drop(
                            cx.listener(move |host: &mut V, d: &DraggedFiles, window, cx| {
                                if d.side != side {
                                    cx.stop_propagation();
                                    host.internal_drop(side, dir_name.clone(), d, window, cx);
                                }
                            }),
                        );
                }
                if draggable {
                    // Dragging a marked row drags every mark; an unmarked row drags itself.
                    let names: Vec<String> = if marked {
                        self.targets().into_iter().map(|e| e.name).collect()
                    } else {
                        vec![e.name.clone()]
                    };
                    let payload = DraggedFiles {
                        side,
                        dir: self.path.clone(),
                        names,
                    };
                    row = row.on_drag(payload, |d: &DraggedFiles, _, _, cx| {
                        let label = match d.names.as_slice() {
                            [one] => display_name(one).into_owned(),
                            many => format!("{} items", many.len()),
                        };
                        cx.new(|_| DragFilesChip(label))
                    });
                }
                Some(row.into_any_element())
            })
            .collect()
    }
}

// ---------- Pure presentation helpers (unit-tested) ----------

/// Case-insensitive name order without allocating, exact order as the tie-break.
pub(crate) fn name_cmp(a: &str, b: &str) -> Ordering {
    a.chars()
        .flat_map(char::to_lowercase)
        .cmp(b.chars().flat_map(char::to_lowercase))
        .then_with(|| a.cmp(b))
}

/// Visible entries (hidden files filtered unless shown), folders first, then by the sort key. Returns the view and
/// how many entries are hidden.
pub(crate) fn build_view(
    entries: &[FileEntry],
    show_hidden: bool,
    sort: Sort,
) -> (Vec<usize>, usize) {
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

/// A name as it is shown: control characters, bidi controls (U+202E …) and leading/trailing spaces are made
/// visible, so two names that look alike can't be confused and a name can't reorder the text around it
/// (FTP_COMMANDER_R1 m5). The real name is kept for every operation.
pub(crate) fn display_name(name: &str) -> Cow<'_, str> {
    let bidi = |ch: char| matches!(ch, '\u{200E}' | '\u{200F}' | '\u{061C}' | '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}');
    let needs = name.chars().any(|ch| ch.is_control() || bidi(ch))
        || name.starts_with(' ')
        || name.ends_with(' ');
    if !needs {
        return Cow::Borrowed(name);
    }
    let lead = name.len() - name.trim_start_matches(' ').len();
    let trail = name.len() - name.trim_end_matches(' ').len();
    let mut out = String::with_capacity(name.len() + 8);
    for (i, ch) in name.char_indices() {
        let edge_space = ch == ' ' && (i < lead || i >= name.len() - trail);
        if edge_space {
            out.push('␠');
        } else if ch.is_control() || bidi(ch) {
            out.push_str(&format!("\\u{{{:X}}}", ch as u32));
        } else {
            out.push(ch);
        }
    }
    Cow::Owned(out)
}

/// `512 B`, `4.2 KB`, `187 MB`, `1.3 GB` (binary units, two or three significant digits).
pub(crate) fn human_size(n: u64) -> String {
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
pub(crate) fn civil_from_days(days: i64) -> (i64, u32, u32) {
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

/// Relative when under 7 days (`now`, `12 min`, `3 h`, `5 d`), else the date (`Sep 17` this year, `Apr 2024`).
/// Computed when the row is drawn, never ticking.
pub(crate) fn modified_label(mtime: Option<u32>, now: u64) -> String {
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
pub(crate) fn perms_label(mode: Option<u32>) -> String {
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

/// The last `cols` display columns of `s`.
pub(crate) fn tail_cols(s: &str, cols: usize) -> &str {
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

/// Shortens `s` to `max` display columns by cutting the middle, keeping a short extension visible
/// (`very_long_rep…2026.tar.gz`). `None` when it already fits.
pub(crate) fn middle_ellipsis(s: &str, max: usize) -> Option<String> {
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

/// Breadcrumb segments of a POSIX path: `("/", "/")`, then each folder with its full path.
pub(crate) fn crumbs(path: &str) -> Vec<(String, String)> {
    let mut out = vec![("/".to_string(), "/".to_string())];
    let mut acc = String::new();
    for part in path.split('/').filter(|p| !p.is_empty()) {
        acc.push('/');
        acc.push_str(part);
        out.push((part.to_string(), acc.clone()));
    }
    out
}

/// Breadcrumbs of a local path (`C:\` style roots on Windows, `/` elsewhere).
pub(crate) fn local_crumbs(path: &std::path::Path) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut acc = PathBuf::new();
    for comp in path.components() {
        acc.push(comp.as_os_str());
        let label = match comp {
            std::path::Component::RootDir if out.is_empty() => "/".to_string(),
            std::path::Component::RootDir => continue,
            other => other.as_os_str().to_string_lossy().into_owned(),
        };
        out.push((label, acc.display().to_string()));
    }
    if out.is_empty() {
        out.push(("/".into(), "/".into()));
    }
    out
}

/// Which crumbs fit in `budget` px: all of them, or the root, an ellipsis and as many trailing segments as fit (the
/// last one always). Returns (first trailing index, collapsed).
pub(crate) fn fit_crumbs(crumbs: &[(String, String)], budget: f32) -> (usize, bool) {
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

pub(crate) fn now_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(name: &str, is_dir: bool) -> FileEntry {
        FileEntry {
            name: name.into(),
            is_dir,
            is_symlink: false,
            size: 1,
            mtime: Some(1),
            permissions: Some(0o644),
        }
    }

    fn list(names: &[(&str, bool)]) -> FileList {
        let mut l = FileList::new();
        l.set_listing(
            "/d".into(),
            names.iter().map(|(n, d)| entry(n, *d)).collect(),
            None,
        );
        l
    }

    #[test]
    fn marks_select_targets_in_view_order_and_survive_a_refresh() {
        let mut l = list(&[("b", false), ("a", false), ("dir", true), ("c", false)]);
        assert!(l.targets().is_empty(), "nothing under the cursor yet");
        l.select(0);
        assert_eq!(
            l.targets()[0].name,
            "dir",
            "the cursor's entry when nothing is marked"
        );
        l.toggle_mark_and_advance();
        assert_eq!(l.selected, Some(1), "Space marks and moves down");
        l.select(3);
        l.toggle_mark_and_advance();
        assert_eq!(l.selected, Some(3), "the last row stays the cursor");
        let names: Vec<String> = l.targets().into_iter().map(|e| e.name).collect();
        assert_eq!(names, ["dir", "c"]);
        // A refresh of the same folder keeps marks of names that still exist.
        l.set_listing(
            "/d".into(),
            vec![entry("dir", true), entry("a", false)],
            None,
        );
        assert_eq!(l.marked.len(), 1);
        // Another folder starts clean.
        l.set_listing("/e".into(), vec![entry("dir", true)], None);
        assert!(l.marked.is_empty());
    }

    #[test]
    fn mark_all_toggles_and_shift_extends() {
        let mut l = list(&[("a", false), ("b", false), ("c", false)]);
        l.mark_all();
        assert_eq!(l.marked.len(), 3);
        l.mark_all();
        assert!(l.marked.is_empty(), "a second press clears");
        l.select(0);
        l.extend_mark(1);
        assert_eq!(l.marked.len(), 2);
        assert_eq!(l.selected, Some(1));
    }

    #[test]
    fn hidden_marks_are_dropped_when_hidden_files_are_hidden_again() {
        let mut l = list(&[(".env", false), ("a", false)]);
        l.toggle_hidden();
        l.select(0);
        assert_eq!(l.selected_entry().map(|e| e.name.as_str()), Some(".env"));
        l.toggle_mark_and_advance();
        l.toggle_hidden();
        assert!(
            l.marked.is_empty(),
            "never act on something that isn't shown"
        );
    }

    #[test]
    fn typing_jumps_to_the_next_matching_name() {
        let mut l = list(&[("alpha", false), ("beta", false), ("bravo", false)]);
        assert!(l.jump_to_prefix("b"));
        assert_eq!(l.selected_entry().map(|e| e.name.as_str()), Some("beta"));
        assert!(l.jump_to_prefix("b"));
        assert_eq!(l.selected_entry().map(|e| e.name.as_str()), Some("bravo"));
        assert!(!l.jump_to_prefix("z"));
    }

    #[test]
    fn names_with_controls_bidi_or_edge_spaces_are_made_visible() {
        assert_eq!(display_name("plain.txt"), "plain.txt");
        assert_eq!(display_name("a b"), "a b", "inner spaces are fine");
        assert_eq!(display_name(" lead"), "␠lead");
        assert_eq!(display_name("trail  "), "trail␠␠");
        assert_eq!(display_name("evil\u{202E}txt.exe"), "evil\\u{202E}txt.exe");
        assert_eq!(display_name("line\nbreak"), "line\\u{A}break");
        assert_eq!(display_name("esc\u{1b}[31m"), "esc\\u{1B}[31m");
    }

    #[test]
    fn columns_drop_perms_then_modified_then_size() {
        let wide = Columns::for_width(600.0);
        assert!(wide.size && wide.modified && wide.perms);
        let mid = Columns::for_width(300.0);
        assert!(mid.size && mid.modified && !mid.perms, "{mid:?}");
        let narrow = Columns::for_width(220.0);
        assert!(
            narrow.size && !narrow.modified && !narrow.perms,
            "{narrow:?}"
        );
        let tiny = Columns::for_width(150.0);
        assert!(!tiny.size && !tiny.modified && !tiny.perms, "{tiny:?}");
    }

    #[test]
    fn local_breadcrumbs_start_at_the_root() {
        let c = local_crumbs(std::path::Path::new("/Users/me/src"));
        let labels: Vec<&str> = c.iter().map(|x| x.0.as_str()).collect();
        if cfg!(windows) {
            assert!(!labels.is_empty());
        } else {
            assert_eq!(labels, ["/", "Users", "me", "src"]);
            assert_eq!(c[2].1, "/Users/me");
        }
    }
}
