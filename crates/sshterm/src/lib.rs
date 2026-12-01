//! SSH terminal tabs on MyXterm's built-in engine (SSH-013, VAULT-101, ADR-0004). No UI here: the desktop app renders
//! the [`Request`]s this crate sends and answers them.
//!
//! ```text
//!  UI thread (GPUI)                 session reader thread             shared "myxterm-ssh" runtime (2 workers)
//!  ───────────────                  ─────────────────────             ─────────────────────────────────────────
//!  TerminalView ── Session::spawn_stream(spec) ──▶ spec.connect():
//!    AuthPane ◀── mpsc<Request> (16) ── UiBroker ◀── block_on(connect(cfg, broker)) ──▶ russh session tasks,
//!      card ──── oneshot<Reply> ──────▶ UiBroker            open_shell(pty)                  channel pumps, keepalive
//!                                                     then reads: block_on(reader.recv())
//!                                       writer thread: block_on(writer.write / resize)
//! ```
//!
//! - The connect step, reads and writes block only the session's own reader/writer threads; the network work runs on
//!   one process-wide tokio runtime ([`runtime`]). The UI thread never waits on any of it.
//! - The broker's request queue is bounded. A card's reply is a oneshot: dropping the card (tab closed) answers Cancel,
//!   and dropping the receiver aborts a connect still in progress ([`UiBroker::pane_closed`]).
//! - Stored passwords follow DES-005 / VAULT_SESSION_EDITOR_R1: at most one release per connection, only at a
//!   client-generated password prompt of the target hop on its first attempt with a known host key, only inside the
//!   credential's scope, never to a jump hop or keyboard-interactive. A rejected release is marked rejected and never
//!   re-sent. External password-manager sources are not used at sign-in yet (VAULT_102_R1).

#![forbid(unsafe_code)]

pub mod broker;
pub mod files;
pub mod shell;
pub mod target;

pub use broker::{
    Ask, Card, Connected, CredentialPlan, Failure, HardStop, HopSummary, Note, NoteAction,
    NoteLevel, ProxyCredential, Reply, Request, Step, UiBroker, Vault,
};
pub use files::EngineLink;
pub use shell::{stream_spec, stream_spec_linked};
pub use target::{Hop, Target};

use std::sync::OnceLock;
use tokio::runtime::Runtime;

/// The process-wide runtime that carries every built-in-engine connection: two worker threads that park when idle, so
/// 100 idle tabs cost no CPU and no thread per tab. A panicking task costs only its own connection.
pub fn runtime() -> std::io::Result<&'static Runtime> {
    static RT: OnceLock<Result<Runtime, String>> = OnceLock::new();
    RT.get_or_init(|| {
        tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .thread_name("myxterm-ssh")
            .enable_all()
            .build()
            .map_err(|e| e.to_string())
    })
    .as_ref()
    .map_err(|e| std::io::Error::other(format!("couldn't start the SSH runtime: {e}")))
}
