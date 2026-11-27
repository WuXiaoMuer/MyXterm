//! Toasts (APP-005, DES-007 §5.10): short confirmations ("Saved…", "Moved to…", "Opened … in Windows App") appear
//! bottom-right above the status bar and go away by themselves; warnings and errors stay banners until dismissed.
//! At most three; each has one one-shot timer (nothing polls, idle stays at 0 %).

use super::*;
use std::time::Duration;

/// How long a toast stays.
const TOAST_TTL: Duration = Duration::from_secs(4);
pub(super) const TOAST_MAX: usize = 3;

pub(crate) struct Toast {
    pub id: u64,
    pub text: String,
}

/// Whether a banner text is a warning (stays a banner) rather than a confirmation (becomes a toast).
pub(crate) fn is_warning(text: &str) -> bool {
    let lower = text.to_lowercase();
    [
        "couldn't",
        "can't",
        "cannot",
        "failed",
        "error",
        "not saved",
        "refused",
        "denied",
        "invalid",
        "no ",
        "isn't",
        "doesn't",
        "won't",
    ]
    .iter()
    .any(|w| lower.contains(w))
}

impl Workspace {
    pub(crate) fn push_toast(&mut self, text: String, cx: &mut Context<Self>) {
        self.toast_seq += 1;
        let id = self.toast_seq;
        self.toasts.push(Toast { id, text });
        while self.toasts.len() > TOAST_MAX {
            self.toasts.remove(0);
        }
        cx.spawn(async move |ws, cx| {
            cx.background_executor().timer(TOAST_TTL).await;
            let _ = ws.update(cx, |ws, cx| {
                ws.toasts.retain(|t| t.id != id);
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    pub(crate) fn toast_stack(&self, cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        if self.toasts.is_empty() {
            return None;
        }
        let mut stack = div()
            .absolute()
            .right(px(16.0))
            .bottom(px(size::STATUS_BAR + 12.0))
            .flex()
            .flex_col()
            .gap_2()
            .items_end();
        for t in &self.toasts {
            let id = t.id;
            stack = stack.child(
                div()
                    .id(("toast", id as usize))
                    .w(px(320.0))
                    .px_3()
                    .py(px(10.0))
                    .rounded(px(size::R_LG))
                    .bg(c(color::RAISED))
                    .border_1()
                    .border_color(c(color::BORDER))
                    .shadow(theme::elevation(2))
                    .occlude()
                    .flex()
                    .items_center()
                    .gap_2()
                    .text_size(px(size::UI_SECONDARY))
                    .text_color(c(color::TEXT))
                    .child(icon("status-ok", 14.0, color::OK))
                    .child(div().flex_1().min_w_0().child(t.text.clone()))
                    .child(
                        focusable(div().id(("toast-close", id as usize)))
                            .size(px(20.0))
                            .flex()
                            .flex_none()
                            .items_center()
                            .justify_center()
                            .rounded(px(size::R_SM))
                            .cursor_pointer()
                            .hover(|s| s.bg(c(color::HOVER)))
                            .on_click(cx.listener(move |ws, _, _, cx| {
                                ws.toasts.retain(|t| t.id != id);
                                cx.notify();
                            }))
                            .child(icon("close", 12.0, color::TEXT_TERTIARY)),
                    ),
            );
        }
        Some(stack)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn confirmations_become_toasts_and_problems_stay_banners() {
        for ok in [
            "Saved \"rdp-via-db\".",
            "Moved to DC-East.",
            "Opened \"win-lab\" in Windows App.",
            "Updated \"x\".",
        ] {
            assert!(!is_warning(ok), "{ok}");
        }
        for warn in [
            "Couldn't save the session: disk full",
            "Can't open: no terminal",
            "Import failed: bad file",
            "Host key refused",
        ] {
            assert!(is_warning(warn), "{warn}");
        }
    }
}
