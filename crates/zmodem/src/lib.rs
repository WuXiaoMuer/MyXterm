//! In-band file transfers through a terminal session's byte stream (XFER-101): `sz file` on the remote end
//! downloads into a local folder, `rz` on the remote end uploads local files. Works on any session whose output can
//! be filtered: SSH (both engines), telnet, serial and local shells on macOS/Linux.
//!
//! - [`detect`]: finds the header a waiting `sz`/`rz` announces itself with (cheap per chunk; header + CRC).
//! - [`engine`]: the output filter, the transfer worker and the UI handle. The protocol state machines are
//!   `zmodem2`'s; everything around them (consent, files, limits, aborts, the hand-back to the terminal) is ours.
//! - [`guard`]: extra escaping so a terminal client in the chain (OpenSSH `~`, `telnet` `^]`) can't act on file data.
//! - [`name`]: remote file names become one safe local name.
//!
//! Design review: docs/reviews/terminal/ZMODEM_R1.md (local).

#![forbid(unsafe_code)]

pub mod detect;
pub mod engine;
pub mod guard;
pub mod name;
mod sink;

pub use detect::Offer;
pub use engine::{
    ABORT, Direction, FileResult, MAX_FILES, Outcome, Pane, Progress, Status, Summary, Wire,
    ZmodemFilter, pane,
};
