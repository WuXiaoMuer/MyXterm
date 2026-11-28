//! A copy of a session's received bytes for an observer outside the terminal (session logging, TERM-014), and the
//! input lock that goes with it.
//!
//! The UI installs or removes the observer through a mailbox ([`Tee`]); the I/O thread owns the active observer
//! ([`TeeReader`]) and picks up a change at its next chunk. The UI therefore never waits for the I/O thread, and the
//! I/O thread never takes a lock the UI could hold for long (one uncontended mutex only when the flag says a change
//! is waiting). Per chunk the cost is one relaxed atomic load plus the observer call: no allocation, no copy here.
//! The observer gets exactly the chunk the VT parser gets next, in order. Locally drawn status lines (connecting,
//! disconnected, a reconnect prelude) are not received bytes and are never passed on.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

/// Gets every chunk of received output. Runs on the session's I/O thread, possibly while the VT engine holds the
/// terminal: it must not block and must not allocate per byte.
pub type OutputSink = Box<dyn FnMut(&[u8]) + Send>;

/// The UI side: a mailbox for the next observer.
#[derive(Default)]
pub(crate) struct Tee {
    changed: AtomicBool,
    pending: Mutex<Option<Option<OutputSink>>>,
}

impl Tee {
    pub(crate) fn set(&self, sink: Option<OutputSink>) {
        *self.pending.lock().unwrap_or_else(|e| e.into_inner()) = Some(sink);
        self.changed.store(true, Ordering::Release);
    }
}

/// The I/O thread's side.
pub(crate) struct TeeReader {
    tee: Arc<Tee>,
    sink: Option<OutputSink>,
}

impl TeeReader {
    pub(crate) fn new(tee: Arc<Tee>) -> TeeReader {
        TeeReader { tee, sink: None }
    }

    pub(crate) fn observe(&mut self, bytes: &[u8]) {
        if self.tee.changed.load(Ordering::Relaxed)
            && self.tee.changed.swap(false, Ordering::AcqRel)
        {
            let next = self
                .tee
                .pending
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .take();
            if let Some(next) = next {
                self.sink = next;
            }
        }
        if let Some(s) = self.sink.as_mut() {
            s(bytes);
        }
    }
}

/// While set, nothing is written to the child or stream: user input, pastes and the terminal's own replies are
/// dropped. Shared with whoever decides (the session log's "lock input on failure").
pub type InputLock = Arc<AtomicBool>;

pub(crate) fn locked(lock: &AtomicBool) -> bool {
    lock.load(Ordering::Acquire)
}
