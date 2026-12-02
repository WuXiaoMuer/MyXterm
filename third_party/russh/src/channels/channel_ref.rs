// Modified by the MyXterm project, 2026-12: consumer-driven window adjustment (WindowCredit); see MYXTERM_PATCH.md.
use tokio::sync::mpsc::Sender;

use super::WindowSizeRef;
use crate::ChannelMsg;

/// A handle to the [`super::Channel`]'s to be able to transmit messages
/// to it and update it's `window_size`.
#[derive(Debug)]
pub struct ChannelRef {
    pub(super) sender: Sender<ChannelMsg>,
    pub(super) window_size: WindowSizeRef,
}

impl ChannelRef {
    pub fn new(sender: Sender<ChannelMsg>) -> Self {
        Self {
            sender,
            window_size: WindowSizeRef::new(0),
        }
    }

    /// MyXterm: a channel whose [`super::WindowCredit`] wakes the client session `wake`.
    pub(crate) fn with_credit_wake(
        sender: Sender<ChannelMsg>,
        wake: std::sync::Arc<tokio::sync::Notify>,
    ) -> Self {
        Self {
            sender,
            window_size: WindowSizeRef::with_credit_wake(0, Some(wake)),
        }
    }

    pub(crate) fn window_size(&self) -> &WindowSizeRef {
        &self.window_size
    }
}

impl std::ops::Deref for ChannelRef {
    type Target = Sender<ChannelMsg>;

    fn deref(&self) -> &Self::Target {
        &self.sender
    }
}
