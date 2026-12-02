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
//! - Stored passwords follow DES-005 / VAULT_SESSION_EDITOR_R1 / VAULT_R1 §5: each hop only its own credential (the
//!   target's never to a jump hop), at most one release per hop per connection, only at a client-generated password
//!   prompt or a keyboard-interactive round that is the attempt's first question with exactly one no-echo question,
//!   first attempt, known host key, inside the credential's scope; never an any-host credential to PROD. A rejected
//!   release is marked rejected and never re-sent. External password-manager sources are not used at sign-in yet
//!   (VAULT_102_R1). "Remember this password" stores a typed answer only after that hop signed in ([`broker`]).

#![forbid(unsafe_code)]

pub mod broker;
pub mod files;
pub mod shell;
#[cfg(unix)]
pub mod system;
pub mod target;

pub use broker::{
    Ask, Card, Connected, CredentialPlan, Failure, HardStop, HopSummary, JumpCredential, Note,
    NoteAction, NoteLevel, ProxyCredential, RememberOffer, RememberSlot, Reply, Request, SignIn,
    Step, UiBroker, Vault,
};
pub use files::EngineLink;
pub use shell::{stream_spec, stream_spec_linked};
pub use target::{Hop, Target};

use std::sync::OnceLock;
use tokio::runtime::Runtime;

/// Threads in the SSH runtime's blocking pool (PERFORMANCE_BUDGET §7).
pub const BLOCKING_THREADS: usize = 8;

/// The process-wide runtime that carries every built-in-engine connection: two worker threads that park when idle, so
/// 100 idle tabs cost no CPU and no thread per tab. A panicking task costs only its own connection.
pub fn runtime() -> std::io::Result<&'static Runtime> {
    static RT: OnceLock<Result<Runtime, String>> = OnceLock::new();
    RT.get_or_init(|| {
        tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            // PERFORMANCE_BUDGET §7: the blocking pool is capped at 8 (tokio's default is 512). It runs key-file
            // reads, the key-passphrase KDF (F-PERF-4), known_hosts loads and keychain reads; more work queues.
            .max_blocking_threads(BLOCKING_THREADS)
            .thread_name("myxterm-ssh")
            .enable_all()
            .build()
            .map_err(|e| e.to_string())
    })
    .as_ref()
    .map_err(|e| std::io::Error::other(format!("couldn't start the SSH runtime: {e}")))
}
