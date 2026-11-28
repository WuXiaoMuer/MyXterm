//! Resizable splits and the identity strip's pane actions (APP_REVIEW_R1 #4, #5).
//!
//! Every divider between panes is a 1 px line with an 8–9 px grab zone (the halves sit at the edges of the two panes
//! beside it, above their terminals). Dragging moves the shares in [`crate::splits`]; the tab's terminals hold their
//! grid size until the drag settles, so the PTY or SSH channel gets one window change per drag. The keyboard moves
//! the focused pane's divider in 5 % steps. Split and close from the strip run the same paths as the shortcuts:
//! a live pane still gets the close sheet, and a PROD pane never joins multi-input without being included.

use super::*;
use crate::splits::{self, Axis, Dir};
use gpui::{CursorStyle, DragMoveEvent, MouseUpEvent, canvas};

/// A divider being dragged: its tab (by uid, so closing other tabs can't redirect it) and which divider.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct SplitHandle {
    tab: u64,
    axis: Axis,
    /// The row whose panes a column divider separates (unused for row dividers).
    row: usize,
    divider: usize,
}

/// The drag in progress, once the pointer has moved past GPUI's drag threshold.
pub(crate) struct SplitDrag {
    handle: SplitHandle,
    /// Some pane was already narrower than 80 columns when the drag began (no note then).
    narrow_before: bool,
}

/// Which sides of a pane have a divider.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Edges {
    pub left: bool,
    pub right: bool,
    pub top: bool,
    pub bottom: bool,
}

/// Grab zone widths on each side of the 1 px divider: 4 + 1 + 4 = 9 px between columns, 5 + 1 + 2 = 8 px between
/// rows (the lower pane's half is kept small so it stays clear of its identity strip's buttons).
const ZONE_SIDE: f32 = 4.0;
const ZONE_ABOVE: f32 = 5.0;
const ZONE_BELOW: f32 = 2.0;

const NARROW_NOTE: &str =
    "A pane is now narrower than 80 columns: wide output (tables, show commands) may wrap.";
const PROD_EXCLUDED_AGAIN: &str = "The new pane is PROD, so PROD panes are left out of multi-input again. \
                                   Include them in the strip if you mean to type into all of them.";

/// Keys for the keyboard resize, for tooltips.
const RESIZE_CAPS: &[&str] = crate::platform::keys(&["⌃", "⌘", "←→↑↓"], &["Alt", "Shift", "←→↑↓"]);

/// Multi-input after a pane closes and `remaining` are left: with one pane it ends, and so does any PROD inclusion
/// (a later split must ask again; UI_SPEC §5).
pub(crate) fn multi_input_after_close(
    remaining: usize,
    broadcast: bool,
    include_prod: bool,
) -> (bool, bool) {
    if remaining < 2 {
        (false, false)
    } else {
        (broadcast, include_prod)
    }
}

/// Whether PROD panes stay included in multi-input after a pane joins the tab: never when the new pane is PROD (it
/// would receive typing the user never agreed to send it).
pub(crate) fn prod_included_after_join(included: bool, joining_prod: bool) -> bool {
    included && !joining_prod
}

/// The drag preview: nothing (the divider itself moves).
struct NoPreview;

impl Render for NoPreview {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        gpui::Empty
    }
}

/// One grab zone for `h`, sized and placed by `place`.
fn zone(
    id: &'static str,
    i: usize,
    h: SplitHandle,
    cx: &mut Context<Workspace>,
) -> gpui::Stateful<gpui::Div> {
    div()
        .id((id, i))
        .absolute()
        // Above the terminal: its clicks and selection drags never start under the zone.
        .occlude()
        .cursor(match h.axis {
            Axis::Cols => CursorStyle::ResizeLeftRight,
            Axis::Rows => CursorStyle::ResizeUpDown,
        })
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(move |ws, ev: &MouseDownEvent, _, cx| {
                if ev.click_count >= 2 {
                    ws.equal_splits_of(h.tab, cx);
                }
            }),
        )
        .on_drag(h, |_, _, _, cx| cx.new(|_| NoPreview))
        .tooltip(crate::files_panel::tip(
            "Drag to resize · double-click for equal sizes",
            RESIZE_CAPS,
        ))
}

/// Adds the grab zones for pane `i` (row `r`, position `k`) on the sides that have a divider.
pub(crate) fn handles(
    d: gpui::Stateful<gpui::Div>,
    tab: u64,
    i: usize,
    r: usize,
    k: usize,
    edges: Edges,
    cx: &mut Context<Workspace>,
) -> gpui::Stateful<gpui::Div> {
    let h = |axis, row, divider| SplitHandle {
        tab,
        axis,
        row,
        divider,
    };
    d.when(edges.left, |d| {
        d.child(
            zone("split-l", i, h(Axis::Cols, r, k.wrapping_sub(1)), cx)
                .top_0()
                .bottom_0()
                .left_0()
                .w(px(ZONE_SIDE)),
        )
    })
    .when(edges.right, |d| {
        d.child(
            zone("split-r", i, h(Axis::Cols, r, k), cx)
                .top_0()
                .bottom_0()
                .right_0()
                .w(px(ZONE_SIDE)),
        )
    })
    .when(edges.top, |d| {
        d.child(
            zone("split-t", i, h(Axis::Rows, 0, r.wrapping_sub(1)), cx)
                .left_0()
                .right_0()
                .top_0()
                .h(px(ZONE_BELOW)),
        )
    })
    .when(edges.bottom, |d| {
        d.child(
            zone("split-b", i, h(Axis::Rows, 0, r), cx)
                .left_0()
                .right_0()
                .bottom_0()
                .h(px(ZONE_ABOVE)),
        )
    })
}

impl Workspace {
    /// The container of a split tab's rows: the 1 px dividers are its background showing through the gaps. It
    /// follows a divider drag anywhere in the window and ends it on any mouse up.
    pub(super) fn pane_grid(
        &self,
        t: &TermTab,
        cx: &mut Context<Self>,
    ) -> gpui::Stateful<gpui::Div> {
        let area = t.area.clone();
        div()
            .id("pane-grid")
            .relative()
            .size_full()
            .flex()
            .flex_col()
            .gap(px(splits::GAP))
            .bg(c(color::SEPARATOR))
            .on_drag_move(
                cx.listener(|ws, ev: &DragMoveEvent<SplitHandle>, _, cx| ws.drag_split(ev, cx)),
            )
            .capture_any_mouse_up(cx.listener(|ws, _: &MouseUpEvent, _, cx| {
                if ws.settle_split_drag(cx) {
                    cx.notify();
                }
            }))
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|ws, _: &MouseUpEvent, _, cx| {
                    if ws.settle_split_drag(cx) {
                        cx.notify();
                    }
                }),
            )
            // Records the pane area's size for keyboard resize limits (a Cell write, no allocation).
            .child(
                canvas(
                    move |b, _, _| {
                        area.set(Some((f32::from(b.size.width), f32::from(b.size.height))))
                    },
                    |_, _, _, _| {},
                )
                .absolute()
                .size_full(),
            )
    }

    fn tab_by_uid(&self, uid: u64) -> Option<usize> {
        self.tabs
            .iter()
            .position(|t| matches!(t, Tab::Terminal(t) if t.uid == uid))
    }

    /// Holds (or releases) every terminal of tab `ti` at its grid size.
    fn hold_tab(&mut self, ti: usize, hold: bool, cx: &mut Context<Self>) {
        let Some(Tab::Terminal(t)) = self.tabs.get(ti) else {
            return;
        };
        let views: Vec<_> = t.panes.iter().map(|p| p.view.clone()).collect();
        for v in views {
            v.update(cx, |v, cx| v.hold_resize(hold, cx));
        }
    }

    fn drag_split(&mut self, ev: &DragMoveEvent<SplitHandle>, cx: &mut Context<Self>) {
        let h = *ev.drag(cx);
        let Some(ti) = self.tab_by_uid(h.tab) else {
            return;
        };
        if self.split_drag.is_none() {
            let narrow_before = self.any_narrow(ti, cx);
            self.split_drag = Some(SplitDrag {
                handle: h,
                narrow_before,
            });
            self.hold_tab(ti, true, cx);
        }
        let (pos, extent) = match h.axis {
            Axis::Cols => (
                ev.event.position.x - ev.bounds.origin.x,
                ev.bounds.size.width,
            ),
            Axis::Rows => (
                ev.event.position.y - ev.bounds.origin.y,
                ev.bounds.size.height,
            ),
        };
        if let Some(Tab::Terminal(t)) = self.tabs.get_mut(ti) {
            t.fit_splits();
            if t.splits
                .drag_to(h.axis, h.row, h.divider, f32::from(pos), f32::from(extent))
            {
                cx.notify();
            }
        }
    }

    /// Ends a divider drag: the terminals take their final size on the next frame (one window change each).
    /// Returns whether a drag was in progress.
    pub(super) fn settle_split_drag(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(drag) = self.split_drag.take() else {
            return false;
        };
        if let Some(ti) = self.tab_by_uid(drag.handle.tab) {
            self.hold_tab(ti, false, cx);
            self.warn_if_narrowed(ti, drag.narrow_before, cx);
        }
        true
    }

    /// Whether some pane of tab `ti` is narrower than 80 columns at its current share.
    fn any_narrow(&self, ti: usize, cx: &App) -> bool {
        let Some(Tab::Terminal(t)) = self.tabs.get(ti) else {
            return false;
        };
        let Some((w, _)) = t.area.get() else {
            return false;
        };
        t.panes.iter().enumerate().any(|(i, p)| {
            p.view
                .read(cx)
                .cols_at(t.splits.pane_width(i, w))
                .is_some_and(|c| c < splits::WARN_COLS)
        })
    }

    /// UI_SPEC §1: once per tab, say so when a resize takes a pane below 80 columns.
    fn warn_if_narrowed(&mut self, ti: usize, before: bool, cx: &mut Context<Self>) {
        if before || !self.any_narrow(ti, cx) {
            return;
        }
        if let Some(Tab::Terminal(t)) = self.tabs.get_mut(ti)
            && !std::mem::replace(&mut t.narrow_warned, true)
        {
            self.info = Some(NARROW_NOTE.into());
        }
    }

    /// Keyboard resize: moves the focused pane's divider one 5 % step.
    pub(super) fn nudge_split(&mut self, dir: Dir, cx: &mut Context<Self>) {
        let ti = self.active;
        let before = self.any_narrow(ti, cx);
        let Some(Tab::Terminal(t)) = self.tabs.get_mut(ti) else {
            return;
        };
        t.fit_splits();
        let size = t.area.get();
        if t.splits.nudge(t.focused, dir, size) {
            self.warn_if_narrowed(ti, before, cx);
            cx.notify();
        }
    }

    /// "Equal pane sizes" for the active tab.
    pub(super) fn equal_splits(&mut self, cx: &mut Context<Self>) {
        if let Some(Tab::Terminal(t)) = self.tabs.get(self.active) {
            let uid = t.uid;
            self.equal_splits_of(uid, cx);
        }
    }

    fn equal_splits_of(&mut self, uid: u64, cx: &mut Context<Self>) {
        let Some(ti) = self.tab_by_uid(uid) else {
            return;
        };
        if let Some(Tab::Terminal(t)) = self.tabs.get_mut(ti) {
            t.fit_splits();
            if !t.splits.is_equal() {
                t.splits.reset();
                cx.notify();
            }
        }
    }

    /// Adds `pane` to tab `ti` at `at` (after the pane it was split from), focused. Two panes take `layout` when
    /// given; more make a grid. The split pane's space is shared with the new one, and a PROD pane never joins
    /// multi-input on its own: a PROD inclusion ends and must be given again.
    pub(super) fn insert_pane(
        &mut self,
        ti: usize,
        at: usize,
        pane: Pane,
        layout: Option<Layout>,
        cx: &mut Context<Self>,
    ) {
        let joining_prod = self.pane_is_prod(&pane);
        let mut excluded_again = false;
        if let Some(Tab::Terminal(t)) = self.tabs.get_mut(ti) {
            t.fit_splits();
            let at = at.min(t.panes.len());
            t.panes.insert(at, pane);
            t.focused = at;
            if t.panes.len() > 2 {
                t.layout = Layout::Grid;
            } else if let Some(l) = layout {
                t.layout = l;
            }
            let (cols, n) = (t.cols(), t.panes.len());
            t.splits.split(at.saturating_sub(1), cols, n);
            let included = prod_included_after_join(t.broadcast_prod, joining_prod);
            excluded_again = t.broadcast && t.broadcast_prod && !included;
            t.broadcast_prod = included;
        }
        if excluded_again {
            self.broadcast_armed = false;
            self.info = Some(PROD_EXCLUDED_AGAIN.into());
        }
        // New pane follows the tab's multi-input state (PROD excluded unless included).
        self.sync_broadcast_of(ti, cx);
    }

    /// A pane button on an identity strip: acts on that pane (it becomes the tab's focused pane first).
    pub(super) fn pane_action(
        &mut self,
        view: &Entity<TerminalView>,
        action: PaneAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(Tab::Terminal(t)) = self.tabs.get_mut(self.active) else {
            return;
        };
        // Only the visible tab's strips can be clicked; anything else is stale.
        let Some(pi) = t.panes.iter().position(|p| &p.view == view) else {
            return;
        };
        t.focused = pi;
        match action {
            PaneAction::SplitRight => self.split(Layout::Columns, window, cx),
            PaneAction::SplitDown => self.split(Layout::Rows, window, cx),
            PaneAction::Close => self.request_close_pane(view.clone(), window, cx),
        }
    }

    /// Closes the pane holding `view`, asking first while its session is live (the same close sheet as a tab:
    /// it names the host, and a PROD pane has no keyboard default). The only pane of a tab closes the tab.
    pub(super) fn request_close_pane(
        &mut self,
        view: Entity<TerminalView>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(ti) = self.tabs.iter().position(
            |t| matches!(t, Tab::Terminal(tt) if tt.panes.iter().any(|p| p.view == view)),
        ) else {
            return;
        };
        let split = matches!(&self.tabs[ti], Tab::Terminal(t) if t.panes.len() > 1);
        if !split {
            self.request_close(vec![ti], window, cx);
        } else if view.read(cx).exited() {
            self.close_pane_of(&view, window, cx);
        } else {
            self.menu = None;
            self.pending_pane = Some(view);
            self.pending_close = Some(Vec::new());
            self.close_on_confirm = false;
            window.focus(&self.close_focus, cx);
            cx.notify();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The workspace source without its tests, and one function's body from it.
    fn body(name: &str) -> &'static str {
        let src = include_str!("workspace.rs");
        let src = src.split("#[cfg(test)]\nmod tests").next().unwrap_or(src);
        let here = include_str!("pane_split.rs");
        let here = here.split("#[cfg(test)]\nmod tests").next().unwrap_or(here);
        let (src, at) = match src.find(&format!("fn {name}(")) {
            Some(at) => (src, at),
            None => (
                here,
                here.find(&format!("fn {name}("))
                    .unwrap_or_else(|| panic!("fn {name} exists")),
            ),
        };
        let end = src[at..].find("\n    }\n").expect("end of fn");
        &src[at..at + end]
    }

    #[test]
    fn closing_to_one_pane_ends_multi_input_and_any_prod_inclusion() {
        assert_eq!(multi_input_after_close(1, true, true), (false, false));
        assert_eq!(multi_input_after_close(0, true, false), (false, false));
        assert_eq!(multi_input_after_close(2, true, true), (true, true));
        assert_eq!(multi_input_after_close(3, false, false), (false, false));
        assert!(body("close_pane_of").contains("multi_input_after_close("));
    }

    #[test]
    fn a_new_prod_pane_never_joins_multi_input_by_itself() {
        assert!(!prod_included_after_join(true, true));
        assert!(prod_included_after_join(true, false));
        assert!(!prod_included_after_join(false, false));
        // Every way a pane joins a tab goes through insert_pane, which applies the rule and syncs the flags.
        let ins = body("insert_pane");
        assert!(ins.contains("prod_included_after_join("));
        assert!(ins.contains("sync_broadcast_of(ti"));
        assert!(body("split").contains("self.insert_pane("));
        let src = include_str!("workspace.rs");
        let src = src.split("#[cfg(test)]\nmod tests").next().unwrap_or(src);
        assert!(
            !src.contains("panes.insert("),
            "panes join a tab only through insert_pane"
        );
    }

    #[test]
    fn strip_close_asks_like_the_shortcut_and_never_closes_a_live_pane_directly() {
        // ⌘W and the strip's Close button take the same path.
        let src = include_str!("workspace.rs");
        assert!(src.contains("TerminalEvent::Pane(a) => ws.pane_action(view, *a, window, cx)"));
        assert!(body("pane_action").contains("PaneAction::Close => self.request_close_pane("));
        let close = body("request_close_pane");
        // A live pane of a split goes to the close sheet (pending_pane), the only pane closes through the tab's
        // guard; only an exited pane closes at once.
        assert!(close.contains("self.pending_pane = Some(view)"));
        assert!(close.contains("self.request_close(vec![ti]"));
        let direct = close
            .find("self.close_pane_of(")
            .expect("exited panes close");
        let exited = close.find(".exited()").expect("checks exited");
        assert!(exited < direct, "close_pane_of only after the exited check");
        // The close sheet for a PROD target has no keyboard default (UI_SPEC §5).
        assert!(src.contains("PROD: no keyboard default, a click is required."));
    }

    #[test]
    fn the_strip_split_buttons_reuse_the_split_flow() {
        let action = body("pane_action");
        assert!(action.contains("PaneAction::SplitRight => self.split(Layout::Columns"));
        assert!(action.contains("PaneAction::SplitDown => self.split(Layout::Rows"));
        // The clicked pane is the one split or closed.
        assert!(action.contains("t.focused = pi"));
    }

    #[test]
    fn a_drag_resizes_terminals_once_when_it_settles() {
        assert!(body("drag_split").contains("self.hold_tab(ti, true"));
        assert!(body("settle_split_drag").contains("self.hold_tab(ti, false"));
        // A drag that ends outside the grid (or is lost) still settles.
        let src = include_str!("workspace.rs");
        assert!(src.contains("self.split_drag.is_some() && !cx.has_active_drag()"));
        let tv = include_str!("terminal_view.rs");
        assert!(tv.contains("if new != self.session.size() && !self.resize_held {"));
    }

    #[test]
    fn grab_zones_are_seven_to_nine_px() {
        let cols = 2.0 * ZONE_SIDE + splits::GAP;
        let rows = ZONE_ABOVE + ZONE_BELOW + splits::GAP;
        assert!((7.0..=9.0).contains(&cols), "{cols}");
        assert!((7.0..=9.0).contains(&rows), "{rows}");
        assert_eq!(splits::GAP, 1.0, "the visible divider is 1 px");
    }
}
