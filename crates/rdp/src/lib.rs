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

/// The plain-language line a card shows above the raw error, when the failure has a well-known cause. NTSTATUS
/// codes from CredSSP: logon failure, wrong password, no such user all mean "wrong user name or password" to the
/// user (the server doesn't say which, on purpose). A server that needs the graphics pipeline gets the way out.
pub fn friendly_failure(kind: FailKind, detail: &str) -> Option<&'static str> {
    if kind == FailKind::GraphicsPipelineRequired {
        return Some(
            "This server requires the RDP graphics pipeline (GFX), which MyXterm's RDP tab doesn't support yet. \
             Open it in the system client instead.",
        );
    }
    if kind != FailKind::Authentication {
        return None;
    }
    let d = detail.to_ascii_lowercase();
    const WRONG_CREDENTIALS: &[&str] = &[
        "status_logon_failure",
        "0xc000006d",
        "status_wrong_password",
        "0xc000006a",
        "status_no_such_user",
        "0xc0000064",
    ];
    WRONG_CREDENTIALS
        .iter()
        .any(|code| d.contains(code))
        .then_some("Wrong user name or password. Check the keyboard layout and Caps Lock.")
}

/// Whether the ended card's first button is "Open in system client" (the tab can't do what this server needs).
pub fn prefers_system_client(kind: FailKind) -> bool {
    kind == FailKind::GraphicsPipelineRequired
}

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
        FailKind::GraphicsPipelineRequired => "The server ended the connection during setup",
    };
    if detail.is_empty() {
        format!("{head}.")
    } else {
        format!("{head}: {detail}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const WRONG: &str = "Wrong user name or password. Check the keyboard layout and Caps Lock.";

    #[test]
    fn wrong_credentials_get_a_plain_line() {
        // The owner's failure, as the engine reports it.
        let detail = "[CredSSP] server error: STATUS_LOGON_FAILURE [0xc000006d]";
        assert_eq!(
            friendly_failure(FailKind::Authentication, detail),
            Some(WRONG)
        );
        assert_eq!(
            fail_text(FailKind::Authentication, detail),
            format!("Sign-in failed: {detail}")
        );
        // The code alone, other spellings and the sibling statuses.
        for d in [
            "error 0xC000006D",
            "status_logon_failure",
            "STATUS_WRONG_PASSWORD [0xc000006a]",
            "STATUS_NO_SUCH_USER",
        ] {
            assert_eq!(
                friendly_failure(FailKind::Authentication, d),
                Some(WRONG),
                "{d}"
            );
        }
    }

    #[test]
    fn other_failures_keep_only_their_own_text() {
        // Locked or expired accounts are not "wrong password": no misleading hint.
        for d in [
            "STATUS_ACCOUNT_LOCKED_OUT [0xc0000234]",
            "STATUS_PASSWORD_EXPIRED [0xc0000071]",
            "access denied",
            "",
        ] {
            assert_eq!(friendly_failure(FailKind::Authentication, d), None, "{d}");
        }
        assert!(!prefers_system_client(FailKind::Authentication));
        // The same words under another kind (a network error quoting a code) are not a sign-in verdict.
        assert_eq!(
            friendly_failure(FailKind::Network, "STATUS_LOGON_FAILURE"),
            None
        );
    }

    #[test]
    fn a_server_that_needs_the_graphics_pipeline_is_sent_to_the_system_client() {
        let detail =
            "[decode error] decode_send_data_indication: received disconnect provider ultimatum";
        let kind = FailKind::GraphicsPipelineRequired;
        assert_eq!(
            friendly_failure(kind, detail),
            Some(
                "This server requires the RDP graphics pipeline (GFX), which MyXterm's RDP tab doesn't support \
                 yet. Open it in the system client instead."
            )
        );
        assert!(prefers_system_client(kind));
        // The raw error stays available (shown under Details).
        assert_eq!(
            fail_text(kind, detail),
            format!("The server ended the connection during setup: {detail}")
        );
        // The same ultimatum text under another kind is not this verdict.
        assert_eq!(friendly_failure(FailKind::Protocol, detail), None);
        assert!(!prefers_system_client(FailKind::Protocol));
    }
}
