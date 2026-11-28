//! The Sessions sidebar tree (Fable SESSION_TREE_R1): a virtualized list (`uniform_list`) over the cached index in
//! `session_tree`, rebuilt only when the store, the filter or the collapse state changes; its own keyboard focus
//! with the full navigation table of R1 §1.8; collapse state persisted in `settings.toml`; and the confirmation
//! sheet that guards "Open all" (R1 F7).

use super::*;
use crate::session_tree::{self as st, Group, Index, Key, Row};
use gpui::{ScrollStrategy, UniformListScrollHandle};
use std::collections::HashSet;

/// "Open all" asks first above this many sessions (or with any PROD session in the set; R1 F7).
pub(super) const OPEN_ALL_ASK_ABOVE: usize = 10;
/// "Open all" never opens more than this at once.
pub(super) const OPEN_ALL_MAX: usize = 50;
/// First run with more sessions than this: top-level folders start collapsed (R1 §4 #1).
const COLLAPSE_DEFAULT_ABOVE: usize = 200;
/// Indentation stops growing after this level; the tooltip carries the full path (R1 §1.2).
const MAX_INDENT_LEVEL: u16 = 6;

/// What a confirmation sheet does when confirmed.
#[derive(Clone)]
pub(super) enum ConfirmAction {
    /// Open these sessions (ids), at most [`OPEN_ALL_MAX`].
    OpenAll(Vec<String>),
}

/// A tree confirmation (R1 §1.5 / F7): default focus on Cancel; Enter on Cancel never acts.
pub(super) struct Confirm {
    pub title: String,
    pub lines: Vec<String>,
    pub prod: usize,
    pub button: String,
    pub action: ConfirmAction,
    /// The keyboard is on the confirm button (false = Cancel, the default).
    pub on_confirm: bool,
}

/// Sidebar tree state: the index, the visible rows, cursor, collapse set and focus.
pub(super) struct TreeState {
    pub index: Index,
    pub rows: Vec<Row>,
    /// (store revision, imported generation) the index was built from.
    index_of: Option<(u64, u64)>,
    /// What the rows were built from: index key, filter, collapse generation, local-visible.
    rows_of: Option<((u64, u64), String, u64, bool)>,
    pub collapsed: HashSet<Vec<String>>,
    collapsed_gen: u64,
    /// The collapse set came from settings or a user action (persist it); false = the first-run default.
    collapsed_saved: bool,
    pub focus: FocusHandle,
    pub scroll: UniformListScrollHandle,
    /// The keyboard cursor (a row identity, so it survives rebuilds).
    pub cursor: Option<Key>,
    pub imported_gen: u64,
    pub confirm: Option<Confirm>,
    pub confirm_focus: FocusHandle,
}

impl TreeState {
    pub fn new(settings: &crate::app_settings::Settings, cx: &mut App) -> TreeState {
        let (collapsed, saved) = match &settings.collapsed_folders {
            Some(list) => (list.iter().cloned().collect(), true),
            None => (HashSet::new(), false),
        };
        TreeState {
            index: Index::default(),
            rows: Vec::new(),
            index_of: None,
            rows_of: None,
            collapsed,
            collapsed_gen: 0,
            collapsed_saved: saved,
            focus: cx.focus_handle(),
            scroll: UniformListScrollHandle::new(),
            cursor: None,
            imported_gen: 0,
            confirm: None,
            confirm_focus: cx.focus_handle(),
        }
    }

    /// The collapse set to persist (`None` while it is still the untouched first-run default).
    pub fn collapsed_for_settings(&self) -> Option<Vec<Vec<String>>> {
        self.collapsed_saved.then(|| {
            let mut v: Vec<Vec<String>> = self.collapsed.iter().cloned().collect();
            v.sort();
            v
        })
    }
}

/// The secondary modifier: ⌘ on macOS, Ctrl elsewhere.
pub(super) fn secondary(m: &gpui::Modifiers) -> bool {
    if crate::platform::IS_MAC {
        m.platform
    } else {
        m.control
    }
}

impl Workspace {
    fn saved_entries(&self) -> &[Entry] {
        self.store.as_ref().map(|s| s.entries()).unwrap_or(&[])
    }

    /// Rebuilds the index and rows if (and only if) something they derive from changed.
    pub(super) fn refresh_tree(&mut self) {
        let index_key = (
            self.store.as_ref().map_or(0, |s| s.revision()),
            self.tree.imported_gen,
        );
        if self.tree.index_of != Some(index_key) {
            let folders = self.store.as_ref().map(|s| s.folders()).unwrap_or_default();
            self.tree.index = Index::build(self.saved_entries(), &folders, &self.imported);
            if !self.tree.collapsed_saved && self.tree.index_of.is_none() {
                // First run: a big inventory starts with its top level collapsed (R1 §4 #1).
                if self.tree.index.saved_count() > COLLAPSE_DEFAULT_ABOVE {
                    self.tree.collapsed = self
                        .tree
                        .index
                        .root_folders
                        .iter()
                        .map(|f| self.tree.index.folders[*f as usize].path.clone())
                        .collect();
                }
            }
            self.tree.index_of = Some(index_key);
        }
        let f = self.filter.trim().to_lowercase();
        let local = f.is_empty() || "local terminal".contains(&f) || shell_name().contains(&f);
        let rows_key = (
            index_key,
            self.filter.clone(),
            self.tree.collapsed_gen,
            local,
        );
        if self.tree.rows_of.as_ref() != Some(&rows_key) {
            self.tree.rows = st::rows(
                &self.tree.index,
                &st::ViewOpts {
                    filter: &self.filter,
                    collapsed: &self.tree.collapsed,
                    local,
                    new_folder_in: None,
                },
            );
            self.tree.rows_of = Some(rows_key);
        }
        self.sync_cursor();
    }

    /// The tree cursor follows `selected` when something else (Hosts page, palette, editor) changed it.
    fn sync_cursor(&mut self) {
        let agrees = match (&self.tree.cursor, self.selected.as_deref()) {
            (Some(Key::Folder(_)), None) => true,
            (Some(Key::Local), Some("local")) => true,
            (Some(Key::Session(a) | Key::Favorite(a) | Key::SshConfig(a)), Some(b)) => a == b,
            (None, None) => true,
            _ => false,
        };
        if !agrees {
            self.tree.cursor = self.selected.as_deref().map(|id| self.key_for_id(id));
        }
    }

    fn key_for_id(&self, id: &str) -> Key {
        if id == "local" {
            Key::Local
        } else if self.store.as_ref().is_some_and(|s| s.get(id).is_some()) {
            Key::Session(id.to_string())
        } else {
            Key::SshConfig(id.to_string())
        }
    }

    /// Moves the cursor (and the shared session selection) to `key`.
    pub(super) fn set_cursor(&mut self, key: Option<Key>) {
        self.selected = match &key {
            Some(Key::Local) => Some("local".into()),
            Some(Key::Session(id) | Key::Favorite(id) | Key::SshConfig(id)) => Some(id.clone()),
            Some(Key::Folder(_)) | None => None,
        };
        self.tree.cursor = key;
    }

    pub(super) fn key_at(&self, i: usize) -> Option<Key> {
        let row = self.tree.rows.get(i)?;
        st::key_of(row, &self.tree.index, self.saved_entries(), &self.imported)
    }

    /// The cursor's row index in the visible rows.
    pub(super) fn cursor_row(&self) -> Option<usize> {
        let key = self.tree.cursor.as_ref()?;
        let (ix, entries, imported) = (&self.tree.index, self.saved_entries(), &self.imported);
        self.tree
            .rows
            .iter()
            .position(|r| st::row_is(r, key, ix, entries, imported))
    }

    fn row_selected(&self, i: usize) -> bool {
        let Some(key) = self.tree.cursor.as_ref() else {
            return false;
        };
        self.tree.rows.get(i).is_some_and(|r| {
            st::row_is(
                r,
                key,
                &self.tree.index,
                self.saved_entries(),
                &self.imported,
            )
        })
    }

    /// The first selectable session row (the filter's default selection).
    pub(super) fn first_match(&mut self) -> Option<Key> {
        self.refresh_tree();
        let i = self.tree.rows.iter().position(|r| {
            matches!(
                r,
                Row::Session { .. } | Row::Favorite { .. } | Row::SshConfig { .. } | Row::Local
            )
        })?;
        self.key_at(i)
    }

    /// Whether the cursor is on a visible row.
    pub(super) fn cursor_visible(&mut self) -> bool {
        self.refresh_tree();
        self.cursor_row().is_some()
    }

    pub(super) fn set_collapsed(&mut self, path: &[String], collapsed: bool) {
        let changed = if collapsed {
            self.tree.collapsed.insert(path.to_vec())
        } else {
            self.tree.collapsed.remove(path)
        };
        if changed {
            self.collapsed_changed();
        }
    }

    /// Expands or collapses a folder and every folder below it (Alt+Right / Alt+Left, Alt-click).
    fn set_subtree(&mut self, path: &[String], collapsed: bool) {
        let paths: Vec<Vec<String>> = self
            .tree
            .index
            .folders
            .iter()
            .filter(|f| f.path.starts_with(path))
            .map(|f| f.path.clone())
            .collect();
        for p in paths {
            if collapsed {
                self.tree.collapsed.insert(p);
            } else {
                self.tree.collapsed.remove(&p);
            }
        }
        self.collapsed_changed();
    }

    /// A folder was renamed: its collapse state (and its sub-folders') follows the new path (R1 §1.4).
    pub(super) fn folder_renamed(&mut self, path: &[String], name: &str) {
        let mut to = path.to_vec();
        if let Some(last) = to.last_mut() {
            *last = name.to_string();
        }
        if self.tree.collapsed.iter().any(|p| p.starts_with(path)) {
            st::rekey(&mut self.tree.collapsed, |p| Some(st::rebase(p, path, &to)));
            self.collapsed_changed();
        }
        if let Some(Key::Folder(p)) = &self.tree.cursor
            && p.starts_with(path)
        {
            self.tree.cursor = Some(Key::Folder(st::rebase(p, path, &to)));
        }
    }

    pub(super) fn collapsed_changed(&mut self) {
        self.tree.collapsed_gen += 1;
        self.tree.collapsed_saved = true;
        self.save_settings();
    }

    fn toggle_folder(&mut self, path: &[String], subtree: bool, cx: &mut Context<Self>) {
        let collapse = !self.tree.collapsed.contains(path);
        if subtree {
            self.set_subtree(path, collapse);
        } else {
            self.set_collapsed(path, collapse);
        }
        cx.notify();
    }

    fn scroll_to_cursor(&mut self) {
        if let Some(i) = self.cursor_row() {
            self.tree.scroll.scroll_to_item(i, ScrollStrategy::Nearest);
        }
    }

    /// Rows that fit in the list's viewport (PageUp / PageDown step).
    fn page_rows(&self) -> usize {
        let h = f32::from(self.tree.scroll.0.borrow().base_handle.bounds().size.height);
        ((h / ROW_H).floor() as usize).saturating_sub(1).max(1)
    }

    /// The window position of a row's bottom-left corner (keyboard-opened menus anchor there).
    fn row_anchor(&self, i: usize, window: &Window) -> gpui::Point<gpui::Pixels> {
        let state = self.tree.scroll.0.borrow();
        let b = state.base_handle.bounds();
        let off = state.base_handle.offset().y;
        let y = b.origin.y + off + px(ROW_H * (i as f32 + 1.0));
        let y = y.clamp(b.origin.y, b.origin.y + b.size.height);
        gpui::point(px(sidebar_w(window) - 40.0), y)
    }

    /// Opens the cursor row's context menu (Shift+F10, the Menu key, R1 §1.8).
    pub(super) fn open_cursor_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        self.refresh_tree();
        let Some(i) = self.cursor_row() else {
            return false;
        };
        let at = self.row_anchor(i, window);
        let target = match self.tree.cursor.clone() {
            Some(Key::Folder(p)) => MenuTarget::Folder(p),
            Some(Key::Session(id) | Key::Favorite(id) | Key::SshConfig(id)) => {
                MenuTarget::Session(id)
            }
            _ => return false,
        };
        self.open_menu(target, at, cx);
        true
    }

    /// Down in the filter field: the tree takes the keyboard with the cursor on the first (or next) row.
    pub(super) fn enter_tree(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.refresh_tree();
        if self.cursor_row().is_none() {
            let first = if self.filter.trim().is_empty() {
                self.tree.rows.iter().position(st::selectable)
            } else {
                self.tree.rows.iter().position(|r| {
                    matches!(
                        r,
                        Row::Session { .. } | Row::Favorite { .. } | Row::SshConfig { .. }
                    )
                })
            };
            let key = first.and_then(|i| self.key_at(i));
            self.set_cursor(key);
        } else {
            self.move_cursor(1);
        }
        window.focus(&self.tree.focus, cx);
        self.scroll_to_cursor();
        cx.notify();
    }

    /// Moves the cursor `delta` selectable rows (clamped at both ends).
    fn move_cursor(&mut self, delta: isize) {
        let sel: Vec<usize> = (0..self.tree.rows.len())
            .filter(|i| st::selectable(&self.tree.rows[*i]))
            .collect();
        if sel.is_empty() {
            return;
        }
        let at = self
            .cursor_row()
            .and_then(|r| sel.iter().position(|i| *i >= r));
        let next = match at {
            None => 0,
            Some(p) => (p as isize + delta).clamp(0, sel.len() as isize - 1) as usize,
        };
        let key = self.key_at(sel[next]);
        self.set_cursor(key);
    }

    /// Keys while the tree has focus (R1 §1.8). Printable keys go back to the filter (search-first).
    pub(super) fn tree_key(
        &mut self,
        ev: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.refresh_tree();
        let k = &ev.keystroke;
        let m = k.modifiers;
        if self.menu_access_key(k.key.as_str(), &m, window, cx) {
            cx.stop_propagation();
            return;
        }
        let cur = self.cursor_row();
        let row = cur.and_then(|i| self.tree.rows.get(i).copied());
        let sec = secondary(&m);
        match k.key.as_str() {
            "down" | "up" if !sec => {
                self.move_cursor(if k.key == "down" { 1 } else { -1 });
            }
            "home" => self.move_cursor(isize::MIN / 2),
            "end" => self.move_cursor(isize::MAX / 2),
            "pagedown" => self.move_cursor(self.page_rows() as isize),
            "pageup" => self.move_cursor(-(self.page_rows() as isize)),
            "right" => match row {
                Some(Row::Folder {
                    folder, expanded, ..
                }) => {
                    let path = self.tree.index.folders[folder as usize].path.clone();
                    if m.alt {
                        self.set_subtree(&path, false);
                    } else if !expanded {
                        self.set_collapsed(&path, false);
                    } else if let Some(i) = cur
                        && let Some(Row::Folder { depth, .. }) = self.tree.rows.get(i).copied()
                        && self
                            .tree
                            .rows
                            .get(i + 1)
                            .and_then(st::tree_depth)
                            .is_some_and(|d| d > depth)
                    {
                        let key = self.key_at(i + 1);
                        self.set_cursor(key);
                    }
                }
                _ => return,
            },
            "left" => {
                if let Some(Row::Folder {
                    folder, expanded, ..
                }) = row
                {
                    let path = self.tree.index.folders[folder as usize].path.clone();
                    if m.alt {
                        self.set_subtree(&path, true);
                    } else if expanded && self.filter.trim().is_empty() {
                        self.set_collapsed(&path, true);
                    } else if let Some(p) = cur.and_then(|i| st::parent_row(&self.tree.rows, i)) {
                        let key = self.key_at(p);
                        self.set_cursor(key);
                    }
                } else if let Some(p) = cur.and_then(|i| st::parent_row(&self.tree.rows, i)) {
                    let key = self.key_at(p);
                    self.set_cursor(key);
                } else {
                    return;
                }
            }
            "enter" => match row {
                Some(Row::Folder { folder, .. }) => {
                    let path = self.tree.index.folders[folder as usize].path.clone();
                    self.toggle_folder(&path, false, cx);
                }
                Some(_) => self.open_selected(m.shift, window, cx),
                None => return,
            },
            "escape" => {
                if self.filter.is_empty() {
                    self.activate(self.active, window, cx);
                } else {
                    self.set_filter(String::new(), cx);
                }
            }
            "menu" | "contextmenu" | "apps" => {
                self.open_cursor_menu(window, cx);
            }
            "/" => window.focus(&self.filter_focus, cx),
            _ => {
                // A printable key returns to the filter and types there (R1 §1.8: search-first is kept).
                let printable = k.key_char.as_deref().filter(|c| {
                    !c.is_empty()
                        && !c.chars().any(char::is_control)
                        && !sec
                        && !m.control
                        && !m.alt
                });
                let Some(text) = printable else { return };
                let f = format!("{}{text}", self.filter);
                window.focus(&self.filter_focus, cx);
                self.set_filter(f, cx);
            }
        }
        self.scroll_to_cursor();
        cx.stop_propagation();
        cx.notify();
    }

    /// Access keys of the folder and session menus while the tree has the keyboard (R1 §1.8). True if handled.
    fn menu_access_key(
        &mut self,
        key: &str,
        m: &gpui::Modifiers,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(target) = self.menu.as_ref().map(|m| m.target.clone()) else {
            return false;
        };
        if key == "escape" {
            self.menu = None;
            cx.notify();
            return true;
        }
        if secondary(m) || m.alt || m.control {
            return false;
        }
        match target {
            MenuTarget::Folder(path) => self.folder_menu_key(&path, key, window, cx),
            MenuTarget::Session(id) => self.session_menu_key(&id, key, window, cx),
            _ => false,
        }
    }

    /// Folder menu by access key: **O**pen all, new **S**ession here.
    pub(super) fn folder_menu_key(
        &mut self,
        path: &[String],
        key: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        match key {
            "o" => {
                self.menu = None;
                self.open_folder_all(path, window, cx);
            }
            "s" => {
                self.menu = None;
                self.open_editor(None, path.to_vec(), window, cx);
            }
            _ => return false,
        }
        cx.notify();
        true
    }

    /// Session menu by access key: **C**onnect, connect in a new **T**ab, **E**dit.
    pub(super) fn session_menu_key(
        &mut self,
        id: &str,
        key: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(e) = self.entry_by_id(id).cloned() else {
            return false;
        };
        match key {
            "c" | "t" => {
                self.menu = None;
                self.open_entry(&e, key == "t", window, cx);
            }
            "e" => {
                self.menu = None;
                self.open_editor(Some(id.to_string()), Vec::new(), window, cx);
            }
            _ => return false,
        }
        cx.notify();
        true
    }

    /// "Open all": asks first for PROD or more than ten sessions; default button Cancel (R1 F7).
    pub(super) fn open_folder_all(
        &mut self,
        path: &[String],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let ids = self
            .store
            .as_ref()
            .map(|s| s.in_folder(path))
            .unwrap_or_default();
        let total = ids.len();
        let ids: Vec<String> = ids.into_iter().take(OPEN_ALL_MAX).collect();
        let prod = ids
            .iter()
            .filter(|id| self.session_is_prod(Some(id.as_str())))
            .count();
        if prod == 0 && ids.len() <= OPEN_ALL_ASK_ABOVE {
            self.open_ids(&ids, window, cx);
            return;
        }
        let n = ids.len();
        let mut lines = Vec::new();
        if prod > 0 {
            lines.push(format!(
                "{prod} {} PROD.",
                if prod == 1 { "is" } else { "are" }
            ));
        }
        if total > n {
            lines.push(format!(
                "The folder has {total}; only the first {n} open at once."
            ));
        }
        lines.push(format!(
            "Each opens in its own tab and connects right away. Folder: {}.",
            path.join(" / ")
        ));
        self.ask(
            Confirm {
                title: format!("Open {n} session{}?", if n == 1 { "" } else { "s" }),
                lines,
                prod,
                button: format!("Open {n}"),
                action: ConfirmAction::OpenAll(ids),
                on_confirm: false,
            },
            window,
            cx,
        );
    }

    fn open_ids(&mut self, ids: &[String], window: &mut Window, cx: &mut Context<Self>) {
        for id in ids {
            if let Some(e) = self.entry_by_id(id).cloned() {
                self.open_entry(&e, false, window, cx);
            }
        }
    }

    pub(super) fn ask(&mut self, confirm: Confirm, window: &mut Window, cx: &mut Context<Self>) {
        self.menu = None;
        self.tree.confirm = Some(confirm);
        window.focus(&self.tree.confirm_focus, cx);
        cx.notify();
    }

    fn close_confirm(&mut self, confirmed: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(c) = self.tree.confirm.take() else {
            return;
        };
        window.focus(&self.tree.focus, cx);
        if confirmed {
            match c.action {
                ConfirmAction::OpenAll(ids) => self.open_ids(&ids, window, cx),
            }
        }
        cx.notify();
    }

    /// The tree's confirmation sheet (Open all; Delete folder in slice 1).
    pub(super) fn tree_confirm_box(
        &self,
        cx: &mut Context<Self>,
    ) -> Option<impl IntoElement + use<>> {
        let conf = self.tree.confirm.as_ref()?;
        let prod = conf.prod > 0;
        let on = conf.on_confirm;
        let mut body = div().flex().flex_col().gap_1();
        for l in &conf.lines {
            body = body.child(div().text_color(c(color::TEXT_SECONDARY)).child(l.clone()));
        }
        let button: gpui::SharedString = conf.button.clone().into();
        Some(
            div()
                .absolute()
                .inset_0()
                .flex()
                .items_center()
                .justify_center()
                .bg(theme::scrim())
                .occlude()
                .child(
                    div()
                        .track_focus(&self.tree.confirm_focus)
                        .on_key_down(cx.listener(|ws, ev: &KeyDownEvent, window, cx| {
                            match ev.keystroke.key.as_str() {
                                "escape" => ws.close_confirm(false, window, cx),
                                "tab" | "left" | "right" => {
                                    if let Some(c) = ws.tree.confirm.as_mut() {
                                        c.on_confirm = !c.on_confirm;
                                    }
                                    cx.notify();
                                }
                                "enter" | "space" => {
                                    let yes =
                                        ws.tree.confirm.as_ref().is_some_and(|c| c.on_confirm);
                                    ws.close_confirm(yes, window, cx);
                                }
                                _ => return,
                            }
                            cx.stop_propagation();
                        }))
                        .w(px(480.0))
                        .max_w(gpui::relative(0.92))
                        .p_4()
                        .bg(c(color::SURFACE))
                        .border_1()
                        .border_color(c(if prod {
                            color::PROD
                        } else {
                            color::SEPARATOR_STRONG
                        }))
                        .rounded(px(size::R_XL))
                        .shadow(theme::elevation(3))
                        .flex()
                        .flex_col()
                        .gap_3()
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap_2()
                                .text_size(px(14.0))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(c(color::TEXT))
                                .when(prod, |d| d.child(env_plate("prod", true)))
                                .child(conf.title.clone()),
                        )
                        .child(body)
                        .child(
                            div()
                                .text_size(px(size::CAPTION))
                                .text_color(c(color::TEXT_TERTIARY))
                                .child("tab to the other button, then ↩ · esc cancels"),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_wrap()
                                .justify_end()
                                .items_center()
                                .gap_3()
                                .child(
                                    Self::button("tree-confirm-cancel", "", "Cancel", false)
                                        .when(!on, |d| d.shadow(theme::focus_ring()))
                                        .on_click(cx.listener(|ws, _, window, cx| {
                                            ws.close_confirm(false, window, cx)
                                        })),
                                )
                                .child(
                                    Self::button_kind(
                                        "tree-confirm-ok",
                                        "",
                                        "",
                                        ButtonKind::Danger,
                                    )
                                    .child(button)
                                    .when(prod, |d| {
                                        d.bg(c(color::PROD)).text_color(c(color::ON_FILL))
                                    })
                                    .when(on, |d| d.shadow(theme::focus_ring()))
                                    .on_click(cx.listener(
                                        |ws, _, window, cx| ws.close_confirm(true, window, cx),
                                    )),
                                ),
                        ),
                ),
        )
    }

    /// The virtualized tree (R1 F3): only the visible rows are built each frame.
    pub(super) fn tree_list(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let n = self.tree.rows.len();
        div()
            .id("session-tree")
            .flex_1()
            .min_h_0()
            .track_focus(&self.tree.focus)
            .key_context("SessionTree")
            .on_key_down(cx.listener(Self::tree_key))
            .on_action(cx.listener(|ws, _: &FocusSessionFilter, window, cx| {
                window.focus(&ws.filter_focus, cx);
                cx.notify();
            }))
            .child(
                gpui::uniform_list(
                    "session-tree-rows",
                    n,
                    cx.processor(|ws, range: std::ops::Range<usize>, window, cx| {
                        range
                            .map(|i| ws.tree_row(i, window, cx))
                            .collect::<Vec<_>>()
                    }),
                )
                .track_scroll(&self.tree.scroll)
                .size_full(),
            )
    }

    fn tree_row(
        &mut self,
        i: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        let Some(row) = self.tree.rows.get(i).copied() else {
            return div().h(px(ROW_H)).into_any_element();
        };
        let tree_focused = self.tree.focus.is_focused(window);
        match row {
            Row::Group(g, count) => self.group_row(i, g, count, cx),
            Row::Folder {
                folder,
                depth,
                expanded,
                count,
            } => self.folder_row(i, folder, depth, expanded, count, tree_focused, cx),
            Row::Local => self.session_row(
                i,
                SessionRowData {
                    id: "local".into(),
                    name: shell_name(),
                    detail: crate::platform::local_label().into(),
                    env: None,
                    depth: 0,
                    kind: Kind::Local,
                    draggable: false,
                },
                tree_focused,
                cx,
            ),
            Row::Session { entry, depth } => {
                let Some(e) = self.saved_entries().get(entry as usize) else {
                    return div().h(px(ROW_H)).into_any_element();
                };
                let data = SessionRowData::of(e, depth, true);
                self.session_row(i, data, tree_focused, cx)
            }
            Row::Favorite { entry } => {
                let Some(e) = self.saved_entries().get(entry as usize) else {
                    return div().h(px(ROW_H)).into_any_element();
                };
                // Favorites list a session twice; drag it from its folder (R1 §2.1).
                let data = SessionRowData::of(e, 0, false);
                self.session_row(i, data, tree_focused, cx)
            }
            Row::SshConfig { entry } => {
                let Some(e) = self.imported.get(entry as usize) else {
                    return div().h(px(ROW_H)).into_any_element();
                };
                let data = SessionRowData::of(e, 0, false);
                self.session_row(i, data, tree_focused, cx)
            }
            Row::NewFolder { .. } => div().h(px(ROW_H)).into_any_element(),
        }
    }

    fn group_row(
        &self,
        i: usize,
        g: Group,
        count: u32,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        let label = match g {
            Group::Local => "Local",
            Group::Favorites => "Favorites",
            Group::Saved => "Saved",
            Group::SshConfig => "~/.ssh/config",
        };
        div()
            .id(("group-row", i))
            .when(g == Group::Saved, |d| {
                d.drag_over::<DraggedSession>(|s, _, _, _| s.bg(c(color::SELECTED)))
                    .on_drop(
                        cx.listener(|ws, d: &DraggedSession, _, cx| {
                            ws.move_session(&d.id, &[], cx)
                        }),
                    )
            })
            .h(px(ROW_H))
            .flex_none()
            .px(px(14.0))
            .pt(px(if i == 0 { 4.0 } else { 8.0 }))
            .flex()
            .items_center()
            .gap_1()
            .text_size(px(size::UI_SECONDARY))
            .font_weight(FontWeight::MEDIUM)
            .text_color(c(color::TEXT_TERTIARY))
            .child(label)
            .when(g == Group::SshConfig, |d| {
                d.child(icon("lock", 12.0, color::TEXT_TERTIARY))
            })
            .when(count > 0 && g != Group::Saved, |d| {
                d.child(
                    div()
                        .ml_auto()
                        .font_family(theme::MONO_FONT)
                        .child(count.to_string()),
                )
            })
            .into_any_element()
    }

    #[allow(clippy::too_many_arguments)]
    fn folder_row(
        &self,
        i: usize,
        folder: u32,
        depth: u16,
        expanded: bool,
        count: u32,
        tree_focused: bool,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        let node = &self.tree.index.folders[folder as usize];
        let path = node.path.clone();
        let selected = self.row_selected(i);
        let indent = 8.0 + 14.0 * depth.min(MAX_INDENT_LEVEL) as f32;
        let tip = format!(
            "{} · {} session{}",
            path.join(" / "),
            node.total,
            if node.total == 1 { "" } else { "s" }
        );
        let (p_menu, p_click, p_chev, p_drop) =
            (path.clone(), path.clone(), path.clone(), path.clone());
        div()
            .id(("folder-row", i))
            .h(px(ROW_H))
            .flex_none()
            .mx(px(6.0))
            .rounded(px(size::R_MD))
            .when(selected, |d| {
                d.bg(c(color::SELECTED))
                    .when(tree_focused, |d| d.shadow(theme::focus_ring()))
            })
            .when(!selected, |d| d.hover(|s| s.bg(c(color::HOVER))))
            .tooltip(crate::files_panel::tip(tip, &[]))
            .drag_over::<DraggedSession>(|s, _, _, _| {
                s.bg(c(color::SELECTED))
                    .border_1()
                    .border_color(c(color::ACCENT))
            })
            .on_drop(
                cx.listener(move |ws, d: &DraggedSession, _, cx| {
                    ws.move_session(&d.id, &p_drop, cx)
                }),
            )
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |ws, ev: &MouseDownEvent, window, cx| {
                    ws.set_cursor(Some(Key::Folder(p_menu.clone())));
                    window.focus(&ws.tree.focus, cx);
                    ws.open_menu(MenuTarget::Folder(p_menu.clone()), ev.position, cx)
                }),
            )
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |ws, ev: &MouseDownEvent, window, cx| {
                    ws.set_cursor(Some(Key::Folder(p_click.clone())));
                    window.focus(&ws.tree.focus, cx);
                    if ev.click_count >= 2 {
                        ws.toggle_folder(&p_click, ev.modifiers.alt, cx);
                    }
                    cx.notify();
                }),
            )
            .pl(px(indent))
            .flex()
            .items_center()
            .gap(px(6.0))
            .font_weight(FontWeight::MEDIUM)
            .text_color(c(color::TEXT_SECONDARY))
            .child(
                div()
                    .id(("folder-chevron", i))
                    .size(px(16.0))
                    .flex()
                    .flex_none()
                    .items_center()
                    .justify_center()
                    .rounded(px(size::R_SM))
                    .cursor_pointer()
                    .hover(|s| s.bg(c(color::HOVER)))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |ws, ev: &MouseDownEvent, window, cx| {
                            ws.set_cursor(Some(Key::Folder(p_chev.clone())));
                            window.focus(&ws.tree.focus, cx);
                            ws.toggle_folder(&p_chev, ev.modifiers.alt, cx);
                            cx.stop_propagation();
                        }),
                    )
                    .child(icon(
                        if expanded {
                            "chevron-down"
                        } else {
                            "chevron-right"
                        },
                        12.0,
                        color::TEXT_TERTIARY,
                    )),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_ellipsis()
                    .child(node.name().to_string()),
            )
            .child(
                div()
                    .pr_2()
                    .text_size(px(size::UI_SECONDARY))
                    .font_weight(FontWeight::NORMAL)
                    .text_color(c(color::TEXT_TERTIARY))
                    .child(count.to_string()),
            )
            .into_any_element()
    }
}

/// What a session row shows (owned: only visible rows are built, so this is a handful per frame).
pub(super) struct SessionRowData {
    pub id: String,
    pub name: String,
    pub detail: String,
    pub env: Option<String>,
    pub depth: u16,
    pub kind: Kind,
    /// A saved session in its folder (not its Favorites copy, not `~/.ssh/config`).
    pub draggable: bool,
}

impl SessionRowData {
    fn of(e: &Entry, depth: u16, in_tree: bool) -> SessionRowData {
        SessionRowData {
            id: e.id.clone(),
            name: e.name.clone(),
            detail: e.label(),
            env: e.environment.clone(),
            depth,
            kind: e.kind,
            draggable: in_tree && e.origin == myxterm_sessions::Origin::Saved,
        }
    }
}

impl Workspace {
    pub(super) fn session_row(
        &self,
        i: usize,
        d: SessionRowData,
        tree_focused: bool,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        let SessionRowData {
            id,
            name,
            detail,
            env,
            depth,
            kind,
            draggable,
        } = d;
        let selected = self.row_selected(i);
        let open_dot = id != "local" && self.is_open(&id);
        let key = self.key_at(i);
        let lvl = depth.min(MAX_INDENT_LEVEL) as f32;
        let indent = 8.0 + 14.0 * lvl + if depth > 0 { 4.0 } else { 0.0 };
        // DES-007 §5.4: the address only when it fits whole-ish next to the name (no "me@192…" stubs; the address
        // is on the card, in the tooltip and in the editor). Estimated from character counts: rows don't re-layout.
        let room = SIDEBAR_W
            - 12.0
            - indent
            - 16.0
            - 8.0
            - name.chars().count() as f32 * 7.4
            - if env.is_some() { 44.0 } else { 0.0 }
            - if open_dot { 14.0 } else { 0.0 };
        let show_detail = room >= 96.0 && detail.chars().count() as f32 * 7.2 <= room;
        let tip = match kind_note(kind) {
            Some(note) => format!("{name}  {detail}  ·  {note}"),
            None => format!("{name}  {detail}"),
        };
        let (k_menu, k_click) = (key.clone(), key);
        let menu_id = id.clone();
        div()
            .id(("session-row", i))
            .relative()
            .h(px(ROW_H))
            .flex_none()
            .mx(px(6.0))
            .pl(px(indent))
            .pr_2()
            .flex()
            .items_center()
            .gap(px(8.0))
            .rounded(px(size::R_MD))
            .tooltip(crate::files_panel::tip(tip, &[]))
            .when(selected, |d| {
                d.bg(c(color::SELECTED))
                    .when(tree_focused, |d| d.shadow(theme::focus_ring()))
            })
            .when(!selected, |d| d.hover(|s| s.bg(c(color::HOVER))))
            .cursor_pointer()
            .when(draggable, |d| {
                d.on_drag(
                    DraggedSession {
                        id: id.clone(),
                        name: name.clone(),
                    },
                    |v, _, _, cx| cx.new(|_| DragChip(v.name.clone())),
                )
            })
            .when(id != "local", |d| {
                d.on_mouse_down(
                    MouseButton::Right,
                    cx.listener(move |ws, ev: &MouseDownEvent, window, cx| {
                        ws.set_cursor(k_menu.clone());
                        window.focus(&ws.tree.focus, cx);
                        ws.open_menu(MenuTarget::Session(menu_id.clone()), ev.position, cx)
                    }),
                )
            })
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |ws, ev: &MouseDownEvent, window, cx| {
                    ws.set_cursor(k_click.clone());
                    window.focus(&ws.tree.focus, cx);
                    if ev.click_count >= 2 {
                        ws.open_selected(ev.modifiers.shift, window, cx);
                    }
                    cx.notify();
                }),
            )
            .child(icon(kind_icon(kind), 16.0, color::TEXT_TERTIARY))
            .child(
                div()
                    .when(!show_detail, |d| d.flex_1())
                    .min_w_0()
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_ellipsis()
                    .text_color(c(color::TEXT))
                    .when(selected, |d| d.font_weight(FontWeight::MEDIUM))
                    .child(name),
            )
            .when(show_detail, |d| {
                d.child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .font_family(theme::MONO_FONT)
                        .text_size(px(size::CAPTION))
                        .text_color(c(color::TEXT_TERTIARY))
                        .child(detail),
                )
            })
            .when_some(env, |d, env| d.child(env_plate(&env, false)))
            .when(open_dot, |d| d.child(dot(color::OK)))
            .into_any_element()
    }
}
