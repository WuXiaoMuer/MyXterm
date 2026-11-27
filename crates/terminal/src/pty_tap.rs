//! A PTY wrapper that watches the child's output for OSC 7 (TERM-011) on the way to the VT parser.
//!
//! `alacritty_terminal` ignores OSC 7 and exposes no hook for it, so the event loop gets this wrapper instead of the
//! bare PTY: its reader reads from a duplicate of the PTY descriptor (same open file, same non-blocking flag, same
//! readiness) and lets the [`Osc7Scanner`] look at every chunk before the loop parses it. Polling, writing, resizing
//! and child events go to the real PTY unchanged. Unix only: on Windows the ConPTY reader can't be duplicated, and the
//! Files panel (the only consumer) needs the OpenSSH control master there anyway.

// The one `unsafe` item: `EventedReadWrite::register` is an `unsafe fn` in alacritty's trait, so forwarding it needs an
// `unsafe` impl method and block. The safety contract is passed through unchanged (see below).
#![allow(unsafe_code)]

use crate::osc7::{Osc7Scanner, WorkingDir};
use alacritty_terminal::event::{OnResize, WindowSize};
use alacritty_terminal::tty::{ChildEvent, EventedPty, EventedReadWrite, Pty};
use polling::{Event, PollMode, Poller};
use std::fs::File;
use std::io::{self, Read};
use std::sync::Arc;

pub(crate) type CwdSink = Arc<dyn Fn(WorkingDir) + Send + Sync>;

pub(crate) struct TapReader {
    file: File,
    scanner: Osc7Scanner,
    sink: CwdSink,
}

impl Read for TapReader {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let n = self.file.read(buf)?;
        let sink = &self.sink;
        self.scanner.feed(&buf[..n], |wd| sink(wd));
        Ok(n)
    }
}

pub(crate) struct TapPty {
    pty: Pty,
    reader: TapReader,
}

impl TapPty {
    /// Wraps `pty`; `sink` is called on the PTY thread for each valid OSC 7 report (it must be cheap).
    pub(crate) fn new(mut pty: Pty, sink: CwdSink) -> io::Result<TapPty> {
        let file = pty.reader().try_clone()?;
        Ok(TapPty {
            pty,
            reader: TapReader {
                file,
                scanner: Osc7Scanner::new(),
                sink,
            },
        })
    }
}

impl EventedReadWrite for TapPty {
    type Reader = TapReader;
    type Writer = File;

    /// # Safety
    ///
    /// Same contract as the wrapped PTY's `register`: the sources (the PTY's own descriptors, owned by `self.pty`)
    /// must outlive their registration. They live exactly as long as `self`, as for a bare `Pty`.
    unsafe fn register(
        &mut self,
        poll: &Arc<Poller>,
        interest: Event,
        mode: PollMode,
    ) -> io::Result<()> {
        // SAFETY: forwarded verbatim; the caller upholds the trait's contract for `self`, which owns `self.pty`.
        unsafe { self.pty.register(poll, interest, mode) }
    }

    fn reregister(
        &mut self,
        poll: &Arc<Poller>,
        interest: Event,
        mode: PollMode,
    ) -> io::Result<()> {
        self.pty.reregister(poll, interest, mode)
    }

    fn deregister(&mut self, poll: &Arc<Poller>) -> io::Result<()> {
        self.pty.deregister(poll)
    }

    fn reader(&mut self) -> &mut TapReader {
        &mut self.reader
    }

    fn writer(&mut self) -> &mut File {
        self.pty.writer()
    }
}

impl EventedPty for TapPty {
    fn next_child_event(&mut self) -> Option<ChildEvent> {
        self.pty.next_child_event()
    }
}

impl OnResize for TapPty {
    fn on_resize(&mut self, window_size: WindowSize) {
        self.pty.on_resize(window_size)
    }
}
