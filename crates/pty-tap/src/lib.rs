//! A PTY wrapper that lets an [`Observer`] see every chunk of the child's output on its way to alacritty's VT parser.
//!
//! `alacritty_terminal` 0.26 ignores OSC 7 and exposes no hook for it, and its `EventLoop` is generic only over the
//! PTY. So the loop gets [`TapPty`] instead of the bare PTY: its reader reads from a duplicate of the PTY descriptor
//! (same open file description, so the same non-blocking flag and readiness) and hands each chunk to the observer
//! before returning it. Polling, writing, resizing and child events go to the real PTY unchanged; bytes reach the
//! parser unchanged unless the observer takes some out (in-band file transfers). Unix only: on Windows the ConPTY
//! reader can't be duplicated.
//!
//! This crate exists so that the one `unsafe` item it needs, forwarding alacritty's `unsafe fn register`, lives in
//! ~100 reviewed lines and `myxterm-terminal` stays `#![forbid(unsafe_code)]` (design review PTY_TAP_AND_FILES_R1,
//! minor 1). The long-term replacement is an own PTY loop (ADR-0001), which needs no `unsafe` at all.

#![deny(unsafe_code)]

#[cfg(unix)]
mod unix {
    use alacritty_terminal::event::{OnResize, WindowSize};
    use alacritty_terminal::tty::{ChildEvent, EventedPty, EventedReadWrite, Pty};
    use polling::{Event, PollMode, Poller};
    use std::fs::File;
    use std::io::{self, Read};
    use std::sync::Arc;

    /// Sees the PTY output, chunk by chunk, in stream order, exactly once, before the VT parser does.
    ///
    /// Contract: runs on the PTY thread, possibly while alacritty holds the terminal lock. It must be cheap, must not
    /// block, must not allocate per byte, and must never lock the terminal.
    ///
    /// It may rewrite the chunk in place (an in-band file transfer takes its protocol bytes out) and returns how many
    /// leading bytes of it the parser gets; returning `bytes.len()` passes the chunk unchanged.
    pub trait Observer: Send + 'static {
        fn observe(&mut self, bytes: &mut [u8]) -> usize;
    }

    pub struct TapReader<O> {
        file: File,
        observer: O,
    }

    impl<O: Observer> Read for TapReader<O> {
        fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
            // Errors (EAGAIN, Linux EIO at hang-up) pass through untouched, before the observer sees anything.
            let n = self.file.read(buf)?;
            if n == 0 {
                return Ok(0);
            }
            let keep = self.observer.observe(&mut buf[..n]).min(n);
            if keep == 0 {
                // The observer took the whole chunk. `Ok(0)` would mean end of file, and reading on here would keep
                // alacritty's loop (and the terminal lease it holds) busy for as long as the remote keeps sending,
                // with no chance to write our replies or a cancel. "Would block" hands control back to the loop;
                // its poller is level-triggered, so pending data wakes it again at once.
                return Err(io::ErrorKind::WouldBlock.into());
            }
            Ok(keep)
        }
    }

    pub struct TapPty<O> {
        pty: Pty,
        reader: TapReader<O>,
    }

    impl<O: Observer> TapPty<O> {
        /// Wraps `pty`. The duplicate descriptor is close-on-exec and is never registered with the poller.
        pub fn new(mut pty: Pty, observer: O) -> io::Result<TapPty<O>> {
            let file = pty.reader().try_clone()?;
            Ok(TapPty {
                pty,
                reader: TapReader { file, observer },
            })
        }
    }

    impl<O: Observer> EventedReadWrite for TapPty<O> {
        type Reader = TapReader<O>;
        type Writer = File;

        /// # Safety
        ///
        /// Same contract as the wrapped PTY's `register`: the registered sources (the PTY's own descriptors, owned
        /// by `self.pty`) must outlive their registration. They live exactly as long as `self`, as for a bare `Pty`.
        #[expect(
            unsafe_code,
            reason = "forwards alacritty's unsafe trait method; contract unchanged"
        )]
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

        fn reader(&mut self) -> &mut TapReader<O> {
            &mut self.reader
        }

        fn writer(&mut self) -> &mut File {
            self.pty.writer()
        }
    }

    impl<O: Observer> EventedPty for TapPty<O> {
        fn next_child_event(&mut self) -> Option<ChildEvent> {
            self.pty.next_child_event()
        }
    }

    impl<O: Observer> OnResize for TapPty<O> {
        fn on_resize(&mut self, window_size: WindowSize) {
            self.pty.on_resize(window_size)
        }
    }
}

#[cfg(unix)]
pub use unix::{Observer, TapPty, TapReader};
