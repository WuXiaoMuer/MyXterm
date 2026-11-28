//! The Sessions sidebar tree (Fable SESSION_TREE_R1): a virtualized list (`uniform_list`) over the cached index in
//! `session_tree`, rebuilt only when the store, the filter or the collapse state changes; its own keyboard focus
//! with the full navigation table of R1 §1.8; collapse state persisted in `settings.toml`; and the confirmation
//! sheet that guards "Open all" (R1 F7).

use super::*;
use crate::session_tree::{self as st, Group, Index, Key, Row};
use gpui::{ScrollStrategy, UniformListScrollHandle};
use myxterm_sessions::Op;
use std::collections::HashSet;

/// "Open all" asks first above this many sessions (or with any PROD session in the set; R1 F7).
pub(super) const OPEN_ALL_ASK_ABOVE: usize = 10;
/// "Open all" never opens more than this at once.
pub(super) const OPEN_ALL_MAX: usize = 50;
/// First run with more sessions than this: top-level folders start collapsed (R1 §4 #1).
const COLLAPSE_DEFAULT_ABOVE: usize = 200;
/// Indentation stops growing after this level; the tooltip carries the full path (R1 §1.2).
const MAX_INDENT_LEVEL: u16 = 6;

/// (index key, filter, collapse generation, Local visible, new-folder parent).
type RowsKey = ((u64, u64), String, u64, bool, Option<Vec<String>>);

/// What a confirmation sheet does when confirmed.
#[derive(Clone)]
pub(super) enum ConfirmAction {
    /// Open these sessions (ids), at most [`OPEN_ALL_MAX`].
    OpenAll(Vec<String>),
    /// Delete folders (with everything inside) and sessions, in one undoable write.
    Delete {
        sessions: Vec<String>,
        folders: Vec<Vec<String>>,
        label: String,
    },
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
    /// What the rows were built from: index key, filter, collapse generation, local-visible, new-folder parent.
    rows_of: Option<RowsKey>,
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
    /// The inline create / rename row.
    pub edit: Option<TreeEdit>,
    /// Undoable tree operations, oldest first.
    pub undo: Vec<UndoItem>,
    undo_seq: u64,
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
            edit: None,
            undo: Vec::new(),
            undo_seq: 0,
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
        let new_in = match self.tree.edit.as_ref().map(|e| &e.target) {
            Some(EditTarget::NewFolder(p)) => Some(p.clone()),
            _ => None,
        };
        let rows_key = (
            index_key,
            self.filter.clone(),
            self.tree.collapsed_gen,
            local,
            new_in,
        );
        if self.tree.rows_of.as_ref() != Some(&rows_key) {
            self.tree.rows = st::rows(
                &self.tree.index,
                &st::ViewOpts {
                    filter: &self.filter,
                    collapsed: &self.tree.collapsed,
                    local,
                    new_folder_in: rows_key.4.as_deref(),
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
        let k = &ev.keystroke;
        let m = k.modifiers;
        if self.tree.edit.is_some() {
            // The inline name field has the keyboard: Enter commits, Escape cancels, the rest is typing.
            match k.key.as_str() {
                "enter" => self.commit_edit(false, window, cx),
                "escape" => self.end_edit(false, window, cx),
                _ => return,
            }
            cx.stop_propagation();
            return;
        }
        self.refresh_tree();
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
            "f2" => self.start_rename(window, cx),
            "delete" => {
                let (s, f) = self.selection_payload();
                self.request_delete(s, f, window, cx);
            }
            "backspace" if crate::platform::IS_MAC && m.platform => {
                let (s, f) = self.selection_payload();
                self.request_delete(s, f, window, cx);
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

    /// Folder menu by access key: new **S**ession here, **N**ew subfolder, **O**pen all, **R**ename, **U**ngroup,
    /// **D**elete folder….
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
            "n" => {
                self.menu = None;
                self.start_new_folder(Some(path.to_vec()), window, cx);
            }
            "r" => {
                self.menu = None;
                self.set_cursor(Some(Key::Folder(path.to_vec())));
                self.start_rename(window, cx);
            }
            "u" => {
                self.menu = None;
                self.ungroup(path, cx);
            }
            "d" => {
                self.menu = None;
                self.request_delete(Vec::new(), vec![path.to_vec()], window, cx);
            }
            _ => return false,
        }
        cx.notify();
        true
    }

    /// Session menu by access key: **C**onnect, connect in a new **T**ab, **E**dit, **R**ename, **D**elete….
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
            "r" | "d" if e.origin == myxterm_sessions::Origin::Saved => {
                self.menu = None;
                if self.store.as_ref().is_some_and(|s| s.get(id).is_none()) {
                    return true;
                }
                if !matches!(&self.tree.cursor, Some(Key::Session(c) | Key::Favorite(c)) if c == id)
                {
                    self.set_cursor(Some(Key::Session(id.to_string())));
                }
                if key == "r" {
                    self.start_rename(window, cx);
                } else {
                    self.request_delete(vec![id.to_string()], Vec::new(), window, cx);
                }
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
                a @ ConfirmAction::Delete { .. } => self.run_delete(a, cx),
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
            .on_action(cx.listener(|ws, _: &TreeUndo, _, cx| ws.tree_undo(None, cx)))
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
            Row::NewFolder { depth } => self.new_folder_row(i, depth),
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
        let renaming = matches!(
            self.tree.edit.as_ref().map(|e| &e.target),
            Some(EditTarget::RenameFolder(p)) if *p == node.path
        );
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
            .when(renaming, |d| d.children(self.edit_field()))
            .when(!renaming, |d| {
                d.child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_ellipsis()
                        .child(node.name().to_string()),
                )
            })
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
        let renaming = selected
            && matches!(
                self.tree.edit.as_ref().map(|e| &e.target),
                Some(EditTarget::RenameSession(r)) if *r == id
            );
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
            .when(renaming, |d| d.children(self.edit_field()))
            .when(!renaming, |d| {
                d.child(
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
            })
            .when(show_detail && !renaming, |d| {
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

/// What the inline edit row edits (R1 §1.3 / §1.4: one inline row serves create and rename).
#[derive(Clone, PartialEq, Eq, Debug)]
pub(super) enum EditTarget {
    /// A new folder under this parent (empty = the top level).
    NewFolder(Vec<String>),
    RenameFolder(Vec<String>),
    RenameSession(String),
}

pub(super) struct TreeEdit {
    pub target: EditTarget,
    pub input: Entity<TextInput>,
    pub error: Option<String>,
    _blur: Subscription,
}

/// One undoable tree operation (the workspace keeps the last [`UNDO_MAX`]).
pub(super) struct UndoItem {
    seq: u64,
    label: String,
    undo: myxterm_sessions::Undo,
    /// The store revision right after the operation: undo only applies while nothing else changed since.
    after: u64,
    collapsed: HashSet<Vec<String>>,
}

pub(super) const UNDO_MAX: usize = 20;

fn plural(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

/// A folder path for messages ("the top level" for the root).
fn place(path: &[String]) -> String {
    if path.is_empty() {
        "the top level".into()
    } else {
        path.join(" / ")
    }
}

impl Workspace {
    /// Why the tree can't be changed right now (mutation items show this and stay disabled), or `None`.
    pub(super) fn tree_lock_reason(&self) -> Option<&'static str> {
        match &self.store {
            None => Some("Saved sessions are unavailable"),
            Some(s) if s.read_only() => Some("Saved by a newer MyXterm: read-only here"),
            Some(_) => None,
        }
    }

    /// One tree mutation: one write, one undo entry, and a toast that offers Undo (R1 §1.6).
    /// `Ok(false)`: nothing to do (no write, no toast). `Err`: the refusal in words; nothing changed.
    pub(super) fn tree_apply(
        &mut self,
        op: Op,
        done: String,
        cx: &mut Context<Self>,
    ) -> Result<bool, String> {
        if let Some(why) = self.tree_lock_reason() {
            return Err(format!("{why}."));
        }
        let collapsed = self.tree.collapsed.clone();
        let Some(store) = self.store.as_mut() else {
            return Ok(false);
        };
        match store.apply(op) {
            Ok(None) => Ok(false),
            Ok(Some(undo)) => {
                self.tree.undo_seq += 1;
                let seq = self.tree.undo_seq;
                let after = store.revision();
                self.tree.undo.push(UndoItem {
                    seq,
                    label: done.clone(),
                    undo,
                    after,
                    collapsed,
                });
                if self.tree.undo.len() > UNDO_MAX {
                    self.tree.undo.remove(0);
                }
                self.push_toast_with(done, Some(toasts::ToastAction::Undo(seq)), cx);
                Ok(true)
            }
            Err(e) => Err(e.to_string()),
        }
    }

    /// [`Self::tree_apply`] with a refusal shown as a banner.
    pub(super) fn tree_apply_or_say(
        &mut self,
        op: Op,
        done: String,
        cx: &mut Context<Self>,
    ) -> bool {
        match self.tree_apply(op, done, cx) {
            Ok(changed) => changed,
            Err(why) => {
                self.banner = Some(format!("Couldn't change the saved sessions: {why}"));
                cx.notify();
                false
            }
        }
    }

    /// Undoes the latest tree operation (`seq`: only if it is still the latest; the toast's Undo).
    /// Refused when the store changed in between, so an undo never overwrites a later edit.
    pub(super) fn tree_undo(&mut self, seq: Option<u64>, cx: &mut Context<Self>) {
        let Some(top) = self.tree.undo.last() else {
            self.info = Some("Nothing to undo in the session tree.".into());
            cx.notify();
            return;
        };
        if seq.is_some_and(|s| s != top.seq) {
            self.banner = Some("Can't undo that any more: a later change came after it.".into());
            cx.notify();
            return;
        }
        let Some(store) = self.store.as_mut() else {
            return;
        };
        if store.revision() != top.after {
            self.tree.undo.clear();
            self.banner =
                Some("Can't undo: the saved sessions changed since (nothing was changed).".into());
            cx.notify();
            return;
        }
        let Some(item) = self.tree.undo.pop() else {
            return;
        };
        match store.undo(item.undo) {
            Ok(()) => {
                let rev = store.revision();
                // The state now equals the one right after the previous operation.
                if let Some(prev) = self.tree.undo.last_mut() {
                    prev.after = rev;
                }
                self.tree.collapsed = item.collapsed;
                self.collapsed_changed();
                self.push_toast(format!("Undone: {}", item.label.trim_end_matches('.')), cx);
            }
            Err(e) => self.banner = Some(format!("Couldn't undo: {e}")),
        }
        cx.notify();
    }

    /// Where "New folder" goes: the cursor's folder, the cursor session's folder, or the top level (R1 §1.3).
    fn new_folder_parent(&self) -> Vec<String> {
        match &self.tree.cursor {
            Some(Key::Folder(p)) => p.clone(),
            Some(Key::Session(id)) => self
                .store
                .as_ref()
                .and_then(|s| s.get(id))
                .map(|e| e.folder.clone())
                .unwrap_or_default(),
            _ => Vec::new(),
        }
    }

    /// New folder / New subfolder: an inline edit row under the parent, "New folder" selected.
    pub(super) fn start_new_folder(
        &mut self,
        parent: Option<Vec<String>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(why) = self.tree_lock_reason() {
            self.banner = Some(format!("Can't add a folder: {why}."));
            cx.notify();
            return;
        }
        let parent = parent.unwrap_or_else(|| self.new_folder_parent());
        if !self.sidebar_open {
            self.sidebar_open = true;
        }
        if !self.filter.is_empty() {
            self.set_filter(String::new(), cx);
        }
        self.begin_edit(EditTarget::NewFolder(parent), "New folder", window, cx);
    }

    /// F2: rename the cursor's folder or saved session inline.
    pub(super) fn start_rename(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(why) = self.tree_lock_reason() {
            self.banner = Some(format!("Can't rename: {why}."));
            cx.notify();
            return;
        }
        match self.tree.cursor.clone() {
            Some(Key::Folder(p)) => {
                let name = p.last().cloned().unwrap_or_default();
                self.begin_edit(EditTarget::RenameFolder(p), &name, window, cx);
            }
            Some(Key::Session(id) | Key::Favorite(id)) => {
                let Some(name) = self
                    .store
                    .as_ref()
                    .and_then(|s| s.get(&id))
                    .map(|e| e.name.clone())
                else {
                    return;
                };
                self.begin_edit(EditTarget::RenameSession(id), &name, window, cx);
            }
            _ => {}
        }
    }

    fn begin_edit(
        &mut self,
        target: EditTarget,
        text: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.menu = None;
        let placeholder = match target {
            EditTarget::RenameSession(_) => "Session name",
            _ => "Folder name",
        };
        let max = if matches!(target, EditTarget::RenameSession(_)) {
            128
        } else {
            64
        };
        let input = cx.new(|cx| TextInput::new(placeholder, text, cx).bare().max_len(max));
        input.update(cx, |i, cx| i.select_whole(cx));
        let fh = input.focus_handle(cx);
        window.focus(&fh, cx);
        // Leaving the field commits a valid name and drops an invalid one (R1 §1.3).
        let blur = cx.on_blur(&fh, window, |ws, window, cx| {
            ws.commit_edit(true, window, cx)
        });
        if let EditTarget::NewFolder(p) = &target
            && !p.is_empty()
        {
            self.set_collapsed(p, false);
        }
        self.tree.edit = Some(TreeEdit {
            target,
            input,
            error: None,
            _blur: blur,
        });
        self.refresh_tree();
        if let Some(i) = self.edit_row() {
            self.tree.scroll.scroll_to_item(i, ScrollStrategy::Nearest);
        }
        cx.notify();
    }

    /// The row the inline editor is drawn in.
    fn edit_row(&self) -> Option<usize> {
        let edit = self.tree.edit.as_ref()?;
        match &edit.target {
            EditTarget::NewFolder(_) => self
                .tree
                .rows
                .iter()
                .position(|r| matches!(r, Row::NewFolder { .. })),
            EditTarget::RenameFolder(p) => self.row_of(&Key::Folder(p.clone())),
            EditTarget::RenameSession(id) => self
                .row_of(&Key::Session(id.clone()))
                .or_else(|| self.row_of(&Key::Favorite(id.clone()))),
        }
    }

    pub(super) fn row_of(&self, key: &Key) -> Option<usize> {
        let (ix, entries, imported) = (&self.tree.index, self.saved_entries(), &self.imported);
        self.tree
            .rows
            .iter()
            .position(|r| st::row_is(r, key, ix, entries, imported))
    }

    fn end_edit(&mut self, from_blur: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.tree.edit = None;
        if !from_blur {
            window.focus(&self.tree.focus, cx);
        }
        self.scroll_to_cursor();
        cx.notify();
    }

    /// Enter (or leaving the field): create or rename. An invalid name keeps the field open with the reason, except
    /// on blur, where it is dropped. An empty new folder creates nothing.
    pub(super) fn commit_edit(
        &mut self,
        from_blur: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(edit) = self.tree.edit.as_ref() else {
            return;
        };
        let name = edit.input.read(cx).text().trim().to_string();
        let target = edit.target.clone();
        let fail =
            |ws: &mut Workspace, why: String, window: &mut Window, cx: &mut Context<Self>| {
                if from_blur {
                    ws.end_edit(true, window, cx);
                } else if let Some(e) = ws.tree.edit.as_mut() {
                    e.error = Some(why);
                    cx.notify();
                }
            };
        match target {
            EditTarget::NewFolder(parent) => {
                if name.is_empty() {
                    return self.end_edit(from_blur, window, cx);
                }
                if let Err(why) = myxterm_sessions::validate_folder_name(&name) {
                    return fail(self, why, window, cx);
                }
                let mut path = parent.clone();
                path.push(name);
                let done = format!("Created folder {}.", place(&path));
                match self.tree_apply(Op::CreateFolder(path.clone()), done, cx) {
                    Ok(_) => {
                        self.end_edit(from_blur, window, cx);
                        self.set_cursor(Some(Key::Folder(path)));
                        self.scroll_to_cursor();
                    }
                    Err(why) => fail(self, why, window, cx),
                }
            }
            EditTarget::RenameFolder(path) => {
                if name.is_empty() || path.last() == Some(&name) {
                    return self.end_edit(from_blur, window, cx);
                }
                if let Err(why) = myxterm_sessions::validate_folder_name(&name) {
                    return fail(self, why, window, cx);
                }
                let done = format!(
                    "Renamed {} to {name}.",
                    path.last().map(String::as_str).unwrap_or_default()
                );
                let op = Op::RenameFolder {
                    path: path.clone(),
                    name: name.clone(),
                };
                match self.tree_apply(op, done, cx) {
                    Ok(_) => {
                        self.folder_renamed(&path, &name);
                        self.end_edit(from_blur, window, cx);
                    }
                    Err(why) => fail(self, why, window, cx),
                }
            }
            EditTarget::RenameSession(id) => {
                let Some(mut e) = self.store.as_ref().and_then(|s| s.get(&id)).cloned() else {
                    return self.end_edit(from_blur, window, cx);
                };
                if name.is_empty() || name == e.name {
                    return self.end_edit(from_blur, window, cx);
                }
                e.name = name.clone();
                let r = self.store.as_mut().map(|s| s.update(e));
                match r {
                    Some(Err(err)) => fail(self, err.to_string(), window, cx),
                    _ => {
                        self.info = Some(format!("Renamed to {name}."));
                        self.end_edit(from_blur, window, cx);
                    }
                }
            }
        }
    }

    /// The inline name field, with the refusal reason when there is one.
    fn edit_field(&self) -> Option<gpui::AnyElement> {
        let edit = self.tree.edit.as_ref()?;
        let err = edit.error.clone();
        Some(
            div()
                .id("tree-edit")
                .flex_1()
                .min_w_0()
                .h(px(22.0))
                .px_1()
                .flex()
                .items_center()
                .gap_1()
                .rounded(px(size::R_SM))
                .bg(c(color::APP))
                .border_1()
                .border_color(c(if err.is_some() {
                    color::ERROR
                } else {
                    color::ACCENT
                }))
                // Clicks in the field place the caret; they must not reach the row (that would commit).
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .child(div().flex_1().min_w_0().child(edit.input.clone()))
                .when_some(err, |d, err| {
                    d.tooltip(crate::files_panel::tip(err.clone(), &[]))
                        .child(icon("warning", 12.0, color::ERROR))
                        .child(
                            div()
                                .max_w(px(96.0))
                                .overflow_hidden()
                                .whitespace_nowrap()
                                .text_ellipsis()
                                .text_size(px(size::CAPTION))
                                .text_color(c(color::ERROR))
                                .child(err),
                        )
                })
                .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation())
                .into_any_element(),
        )
    }

    fn new_folder_row(&self, i: usize, depth: u16) -> gpui::AnyElement {
        let indent = 8.0 + 14.0 * depth.min(MAX_INDENT_LEVEL) as f32;
        div()
            .id(("new-folder-row", i))
            .h(px(ROW_H))
            .flex_none()
            .mx(px(6.0))
            .pl(px(indent))
            .pr_2()
            .flex()
            .items_center()
            .gap(px(6.0))
            .child(
                div()
                    .size(px(16.0))
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(icon("folder-plus", 12.0, color::TEXT_TERTIARY)),
            )
            .children(self.edit_field())
            .into_any_element()
    }

    /// What the Delete key and "Delete…" act on: (session ids, folder paths), descendants of a folder dropped.
    pub(super) fn selection_payload(&self) -> (Vec<String>, Vec<Vec<String>>) {
        let keys: Vec<Key> = self.tree.cursor.iter().cloned().collect();
        self.payload_of(&keys)
    }

    pub(super) fn payload_of(&self, keys: &[Key]) -> (Vec<String>, Vec<Vec<String>>) {
        let store = self.store.as_ref();
        let mut sessions = Vec::new();
        let mut folders = Vec::new();
        for k in keys {
            match k {
                Key::Folder(p) => folders.push(p.clone()),
                Key::Session(id) | Key::Favorite(id) => {
                    if let Some(e) = store.and_then(|s| s.get(id)) {
                        sessions.push((id.clone(), e.folder.clone()));
                    }
                }
                Key::Local | Key::SshConfig(_) => {}
            }
        }
        st::normalize(sessions, folders)
    }

    /// Delete key / "Delete…": the §1.5 sheet for anything that holds sessions; an empty folder goes at once.
    pub(super) fn request_delete(
        &mut self,
        sessions: Vec<String>,
        folders: Vec<Vec<String>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(why) = self.tree_lock_reason() {
            self.banner = Some(format!("Can't delete: {why}."));
            cx.notify();
            return;
        }
        if sessions.is_empty() && folders.is_empty() {
            return;
        }
        let Some(store) = self.store.as_ref() else {
            return;
        };
        let mut ids: Vec<String> = sessions.clone();
        for f in &folders {
            ids.extend(store.in_folder(f));
        }
        let subfolders: usize = folders
            .iter()
            .filter_map(|f| self.tree.index.folder(f))
            .map(|n| n.subfolders as usize)
            .sum();
        let prod = ids
            .iter()
            .filter(|id| self.session_is_prod(Some(id.as_str())))
            .count();
        let open = ids.iter().filter(|id| self.is_open(id)).count();
        let n = ids.len();
        let label = match (folders.as_slice(), sessions.as_slice()) {
            ([f], []) => format!(
                "\u{201c}{}\u{201d}",
                f.last().map(String::as_str).unwrap_or_default()
            ),
            ([], [id]) => format!(
                "\u{201c}{}\u{201d}",
                store.get(id).map(|e| e.name.as_str()).unwrap_or_default()
            ),
            (f, s) => {
                let mut parts = Vec::new();
                if !f.is_empty() {
                    parts.push(plural(f.len(), "folder", "folders"));
                }
                if !s.is_empty() {
                    parts.push(plural(s.len(), "session", "sessions"));
                }
                parts.join(" and ")
            }
        };
        let action = ConfirmAction::Delete {
            sessions,
            folders: folders.clone(),
            label: label.clone(),
        };
        if n == 0 {
            // Empty folders destroy nothing: no question, the toast offers Undo (R1 §1.5).
            return self.run_delete(action, cx);
        }
        let title = if folders.len() == 1 && sessions_only_in(&folders, &ids, store) {
            format!(
                "Delete {label} and its {}?",
                plural(n, "session", "sessions")
            )
        } else {
            format!("Delete {label}?")
        };
        let mut lines = Vec::new();
        if subfolders > 0 {
            lines.push(format!(
                "{}.",
                plural(subfolders, "subfolder", "subfolders")
            ));
        }
        if prod > 0 {
            lines.push(format!(
                "{} PROD.",
                plural(prod, "session is", "sessions are")
            ));
        }
        if open > 0 {
            lines.push(format!(
                "{} open now: {} stay open and become unsaved.",
                if open == 1 {
                    "1 is".to_string()
                } else {
                    format!("{open} are")
                },
                if open == 1 {
                    "its tab stays"
                } else {
                    "their tabs"
                }
            ));
        }
        lines.push(
            "Saved credentials in the keychain are not deleted. Undo brings everything back."
                .into(),
        );
        self.ask(
            Confirm {
                title,
                lines,
                prod,
                button: if n == 1 {
                    "Delete 1 session".into()
                } else {
                    format!("Delete {n} sessions")
                },
                action,
                on_confirm: false,
            },
            window,
            cx,
        );
    }

    fn run_delete(&mut self, action: ConfirmAction, cx: &mut Context<Self>) {
        let ConfirmAction::Delete {
            sessions,
            folders,
            label,
        } = action
        else {
            return;
        };
        // Sessions open in a tab keep their identity (PROD strip, paste guard) after the saved copy is gone.
        if let Some(store) = self.store.as_ref() {
            let gone: Vec<Entry> = store
                .entries()
                .iter()
                .filter(|e| {
                    sessions.contains(&e.id) || folders.iter().any(|f| e.folder.starts_with(f))
                })
                .filter(|e| self.is_open(&e.id))
                .cloned()
                .collect();
            self.detached.extend(gone);
        }
        let mut ops: Vec<Op> = folders.iter().cloned().map(Op::DeleteFolder).collect();
        if !sessions.is_empty() {
            ops.push(Op::DeleteSessions(sessions));
        }
        let done = format!("Deleted {label}.");
        if self.tree_apply_or_say(Op::Batch(ops), done, cx) {
            let gone = folders.clone();
            st::rekey(&mut self.tree.collapsed, |p| {
                (!gone.iter().any(|g| p.starts_with(g))).then(|| p.to_vec())
            });
            self.collapsed_changed();
            if !self.cursor_visible() {
                let parent = folders
                    .first()
                    .map(|f| f[..f.len().saturating_sub(1)].to_vec())
                    .filter(|p| !p.is_empty());
                self.set_cursor(parent.map(Key::Folder));
            }
        }
        cx.notify();
    }

    /// "Ungroup": the folder goes, its sessions and sub-folders move up one level. Destroys nothing, so no question.
    pub(super) fn ungroup(&mut self, path: &[String], cx: &mut Context<Self>) {
        let n = self.tree.index.folder(path).map_or(0, |f| f.total as usize);
        let parent = path[..path.len().saturating_sub(1)].to_vec();
        let done = format!(
            "Ungrouped {}: {} moved to {}.",
            path.last().map(String::as_str).unwrap_or_default(),
            plural(n, "session", "sessions"),
            place(&parent)
        );
        if self.tree_apply_or_say(Op::Ungroup(path.to_vec()), done, cx) {
            let at = path.len() - 1;
            st::rekey(&mut self.tree.collapsed, |p| {
                if p == path {
                    None
                } else if p.starts_with(path) {
                    let mut q = p.to_vec();
                    q.remove(at);
                    Some(q)
                } else {
                    Some(p.to_vec())
                }
            });
            self.collapsed_changed();
            self.set_cursor(if parent.is_empty() {
                None
            } else {
                Some(Key::Folder(parent))
            });
        }
        cx.notify();
    }

    /// Moves sessions (drag and drop, "Move to…") through the store: one write, undo toast.
    pub(super) fn move_session(&mut self, id: &str, folder: &[String], cx: &mut Context<Self>) {
        let name = self
            .store
            .as_ref()
            .and_then(|s| s.get(id))
            .map(|e| e.name.clone())
            .unwrap_or_default();
        let done = format!("Moved {name} to {}.", place(folder));
        self.tree_apply_or_say(
            Op::Move {
                ids: vec![id.to_string()],
                folder: folder.to_vec(),
            },
            done,
            cx,
        );
        cx.notify();
    }

    /// The folder menu's items (R1 §1.5 verbs; every item has an access key).
    pub(super) fn folder_menu_items(
        &self,
        mut items: gpui::Div,
        path: &[String],
        cx: &mut Context<Self>,
    ) -> gpui::Div {
        let n = self.store.as_ref().map_or(0, |s| s.in_folder(path).len());
        let lock = self.tree_lock_reason();
        let sep = || div().h(px(1.0)).my_1().bg(c(color::SEPARATOR));
        let p = path.to_vec();
        items = items.child(
            div()
                .px_3()
                .py_1()
                .text_size(px(size::CAPTION))
                .text_color(c(color::TEXT_TERTIARY))
                .child(format!(
                    "{} · {}",
                    path.join(" / "),
                    plural(n, "session", "sessions")
                )),
        );
        let entry = |id: &'static str,
                     icon_name: &'static str,
                     label: String,
                     key: &'static str,
                     danger: bool,
                     mutation: bool,
                     cx: &mut Context<Self>|
         -> gpui::AnyElement {
            match (mutation, lock) {
                (true, Some(why)) => menu_disabled(id, icon_name, label, why),
                _ => {
                    let p = p.clone();
                    with_access_key(Self::menu_item(id, icon_name, label, danger), key)
                        .on_click(cx.listener(move |ws, _, window, cx| {
                            ws.folder_menu_key(&p, key, window, cx);
                        }))
                        .into_any_element()
                }
            }
        };
        items = items
            .child(entry(
                "f-new",
                "plus",
                "New session here…".into(),
                "s",
                false,
                true,
                cx,
            ))
            .child(entry(
                "f-sub",
                "folder-plus",
                "New subfolder".into(),
                "n",
                false,
                true,
                cx,
            ))
            .child(entry(
                "f-open",
                "plug",
                format!("Open all ({n})"),
                "o",
                false,
                false,
                cx,
            ))
            .child(sep())
            .child(entry(
                "f-rename",
                "gear",
                "Rename".into(),
                "r",
                false,
                true,
                cx,
            ))
            .child(entry(
                "f-ungroup",
                "folder",
                "Ungroup".into(),
                "u",
                false,
                true,
                cx,
            ))
            .child(sep())
            .child(entry(
                "f-delete",
                "trash",
                "Delete folder…".into(),
                "d",
                true,
                true,
                cx,
            ));
        if let Some(why) = lock {
            items = items.child(
                div()
                    .px_3()
                    .py_1()
                    .text_size(px(size::CAPTION))
                    .text_color(c(color::TEXT_TERTIARY))
                    .child(format!("{why}.")),
            );
        }
        items
    }
}

/// A menu row with its access key shown at the right (R1 §1.8).
pub(super) fn with_access_key(
    item: gpui::Stateful<gpui::Div>,
    key: &'static str,
) -> gpui::Stateful<gpui::Div> {
    item.child(
        div()
            .ml_auto()
            .font_family(theme::MONO_FONT)
            .text_size(px(size::CAPTION))
            .text_color(c(color::TEXT_TERTIARY))
            .child(key.to_uppercase()),
    )
}

/// A menu row that can't run now: greyed, no click, the reason in its tooltip.
pub(super) fn menu_disabled(
    id: &'static str,
    icon_name: &'static str,
    label: String,
    why: &'static str,
) -> gpui::AnyElement {
    div()
        .id(id)
        .h(px(28.0))
        .px_2()
        .mx_1()
        .flex()
        .items_center()
        .gap_2()
        .rounded(px(size::R_MD))
        .text_size(px(size::UI_TEXT))
        .text_color(c(color::TEXT_TERTIARY))
        .tooltip(crate::files_panel::tip(format!("{why}."), &[]))
        .child(icon(icon_name, 14.0, color::TEXT_TERTIARY))
        .child(label)
        .into_any_element()
}

/// The selection is one folder and nothing else (the sheet then says "… and its N sessions").
fn sessions_only_in(folders: &[Vec<String>], ids: &[String], store: &Store) -> bool {
    folders.len() == 1
        && ids.iter().all(|id| {
            store
                .get(id)
                .is_some_and(|e| e.folder.starts_with(&folders[0]))
        })
}
