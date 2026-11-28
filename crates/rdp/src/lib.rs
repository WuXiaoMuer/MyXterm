//! MyXterm RDP sessions, app side (PROTO-003 first slice, RDP_EMBED_R1).
//!
//! The protocol engine (IronRDP) does **not** run in the app: each session is a `myxterm-rdp-engine` helper process
//! (`engines/rdp-engine`, RDP_EMBED_R1 B1). That is also forced by the dependency graph: IronRDP's sspi/picky pin
//! pre-release `rsa`/`pkcs1` versions that cannot share one lockfile with russh. This crate is what the app links:
//!
//! - [`proto`]: the versioned, length-capped pipe protocol (the helper links it too).
//! - [`Client`]: spawns and supervises one helper; frames land in a bounded [`Framebuffer`] with damage.
//! - [`input`]: GPUI key names and mouse positions → RDP scancodes, Unicode events and absolute pointer moves.
//! - Pin decisions use `myxterm-tlstrust`, shared with FTPS (B2): the helper runs the TLS handshake with MyXterm's
//!   own verifier, so a changed certificate on a pinned host is a hard stop before CredSSP sends anything.
//!
//! Security invariants this slice keeps: Standard RDP Security is never offered; NLA is required unless the session
//! explicitly chooses TLS-only, and then no password is sent unless the caller explicitly asks for it
//! ([`proto::ConnectRequest::send_password_without_nla`]); the helper asks for the password only after the
//! certificate is verified and the app checks the order of everything the helper says ([`Sequence`]); no clipboard,
//! drive, audio or printer channel is registered in the helper. Smart-card sign-in code is in the helper's build
//! (IronRDP's connector enables `sspi`'s `scard` feature) but unreachable: it only runs with smart-card credentials,
//! which the helper never creates.

#![forbid(unsafe_code)]

pub mod client;
pub mod framebuffer;
pub mod input;
pub mod proto;
pub mod sequence;

pub use client::{Client, ENGINE_NAME, Update, engine_path};
pub use framebuffer::{Damage, Framebuffer, Rect};
pub use proto::{ConnectRequest, Event, FailKind, Security, Stage};
pub use sequence::Sequence;

/// Scope of RDP pins in the shared pin file (`myxterm_tlstrust::pins`).
pub const PIN_SCOPE: &str = "rdp";

/// The error text a card shows for a typed failure.
pub fn fail_text(kind: FailKind, detail: &str) -> String {
    let head = match kind {
        FailKind::Network => "Couldn't reach the computer",
        FailKind::NlaNotOffered => {
            "The server doesn't offer Network Level Authentication (NLA), which this session requires. \
             No password was sent"
        }
        FailKind::StandardSecurityOnly => {
            "The server only offers Standard RDP Security, which MyXterm refuses (no real server \
             authentication). No password was sent"
        }
        FailKind::Authentication => "Sign-in failed",
        FailKind::Tls => "The secure connection failed",
        FailKind::Protocol => "The server sent something MyXterm can't use",
        FailKind::Engine => "The RDP engine failed",
    };
    if detail.is_empty() {
        format!("{head}.")
    } else {
        format!("{head}: {detail}")
    }
}
