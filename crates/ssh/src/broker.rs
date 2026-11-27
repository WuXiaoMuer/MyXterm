//! The transport-neutral auth broker interface (SSH-013, VAULT_SESSION_EDITOR_R1 §6).
//!
//! The engine never reads a secret from anywhere but [`Broker::prompt`]. Every prompt names the hop it is for (jump hop or
//! target, host, port, user), so a broker can enforce "a stored secret goes only to its scoped host, never to a jump hop".
//! Server-chosen text (keyboard-interactive name, instructions and prompts) arrives wrapped in [`Unverified`].
//!
//! Policy enforced by the engine, whatever the broker does:
//! - each prompt kind is asked at most once per hop per connection (a passphrase once per key file), unless the broker opts
//!   into a retry through [`Broker::allow_retry`], and never more than [`MAX_ATTEMPTS`] times;
//! - a rejected password (or passphrase, or keyboard-interactive answer) is never re-sent automatically;
//! - an answer is used only for the hop and kind it was asked for, then dropped (zeroized);
//! - [`Answer::Cancel`] aborts the whole connection attempt and nothing further is sent.

use std::fmt;
use std::future::Future;
use std::path::PathBuf;
use std::pin::Pin;
use zeroize::Zeroizing;

/// Hard cap on attempts per kind per hop, even when the broker opts into retries.
pub const MAX_ATTEMPTS: u32 = 3;

/// Which hop of a connection something refers to.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct HopLabel {
    /// 0-based position in the chain; the target is `count - 1`.
    pub index: usize,
    /// Total number of hops, jump hosts plus the target.
    pub count: usize,
    pub host: String,
    pub port: u16,
    pub user: String,
}

impl HopLabel {
    pub fn is_target(&self) -> bool {
        self.index + 1 == self.count
    }
}

impl fmt::Display for HopLabel {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.is_target() {
            write!(f, "target ")?;
        } else {
            write!(f, "jump {}/{} ", self.index + 1, self.count - 1)?;
        }
        write!(f, "{}@{}:{}", self.user, self.host, self.port)
    }
}

/// Text chosen by the server. It may imitate anything (another host's password prompt, a MyXterm message), so the UI must
/// show it as the server's words and a broker must never match stored secrets against it.
#[derive(Clone, PartialEq, Eq)]
pub struct Unverified(pub String);

impl Unverified {
    /// Upper bound on server text we keep, so a hostile server cannot make us hold megabytes.
    pub const MAX_LEN: usize = 1024;

    pub(crate) fn new(text: &str) -> Unverified {
        let mut s: String = text
            .chars()
            .filter(|c| !c.is_control() || *c == '\n' || *c == '\t')
            .collect();
        if s.len() > Self::MAX_LEN {
            let mut cut = Self::MAX_LEN;
            while !s.is_char_boundary(cut) {
                cut -= 1;
            }
            s.truncate(cut);
        }
        Unverified(s)
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for Unverified {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Unverified({:?})", self.0)
    }
}

/// One keyboard-interactive question from the server.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KbdPrompt {
    pub text: Unverified,
    /// Whether the answer may be shown while typing (usually false).
    pub echo: bool,
}

/// What is being asked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PromptKind {
    /// The `password` method. Client-generated: the text is ours, not the server's.
    Password,
    /// Passphrase for an encrypted private key file. Never leaves this machine.
    KeyPassphrase {
        path: PathBuf,
        /// SHA256 fingerprint of the key's public half, when readable without the passphrase.
        fingerprint: Option<String>,
    },
    /// A keyboard-interactive round. Everything in it is server-chosen.
    KeyboardInteractive {
        name: Unverified,
        instructions: Unverified,
        prompts: Vec<KbdPrompt>,
    },
    /// The host key is not in known_hosts. Accepting connects this once; persisting it is a separate call
    /// ([`crate::KnownHosts::add`]).
    HostKey {
        algorithm: String,
        fingerprint: String,
    },
}

/// Kind discriminant used for the once-per-connection ledger and for [`Broker::allow_retry`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PromptKindTag {
    Password,
    KeyPassphrase,
    KeyboardInteractive,
    HostKey,
}

impl PromptKind {
    pub fn tag(&self) -> PromptKindTag {
        match self {
            PromptKind::Password => PromptKindTag::Password,
            PromptKind::KeyPassphrase { .. } => PromptKindTag::KeyPassphrase,
            PromptKind::KeyboardInteractive { .. } => PromptKindTag::KeyboardInteractive,
            PromptKind::HostKey { .. } => PromptKindTag::HostKey,
        }
    }
}

/// A question for the user (or a vault acting under the user's policy).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Prompt {
    pub hop: HopLabel,
    pub kind: PromptKind,
    /// 1 for the first time this kind is asked on this hop, 2+ only after the broker opted into a retry.
    pub attempt: u32,
    /// True when the user accepted an unknown host key for this hop during this connection. A vault should not release
    /// a stored secret automatically in that case (VAULT_SESSION_EDITOR_R1 §3.4).
    pub host_key_first_use: bool,
}

/// A secret string that is zeroized on drop and never printed.
#[derive(Clone, PartialEq, Eq)]
pub struct Secret(Zeroizing<String>);

impl Secret {
    pub fn new(s: impl Into<String>) -> Secret {
        Secret(Zeroizing::new(s.into()))
    }

    pub fn expose(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for Secret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Secret(<redacted>)")
    }
}

/// The broker's reply.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Answer {
    /// For [`PromptKind::Password`] and [`PromptKind::KeyPassphrase`].
    Secret(Secret),
    /// For [`PromptKind::KeyboardInteractive`]: one answer per prompt, in order.
    Responses(Vec<Secret>),
    /// For [`PromptKind::HostKey`]: connect this once.
    AcceptHostKey,
    /// Abort the connection attempt; nothing is sent.
    Cancel,
}

/// Supplies answers to prompts. Implemented by the UI (in-pane cards), by a vault adapter, or by tests.
pub trait Broker: Send + Sync + 'static {
    fn prompt(&self, prompt: Prompt) -> impl Future<Output = Answer> + Send;

    /// Called after an answer for `kind` on `hop` was rejected by the server (or a passphrase was wrong). Return true to be
    /// asked again. Default: never, so a wrong password is never retried.
    fn allow_retry(&self, hop: &HopLabel, kind: PromptKindTag, failed_attempts: u32) -> bool {
        let _ = (hop, kind, failed_attempts);
        false
    }
}

/// Object-safe form so connections are not generic over the broker type.
pub(crate) trait DynBroker: Send + Sync {
    fn prompt_dyn(&self, prompt: Prompt) -> Pin<Box<dyn Future<Output = Answer> + Send + '_>>;
    fn allow_retry_dyn(&self, hop: &HopLabel, kind: PromptKindTag, failed_attempts: u32) -> bool;
}

impl<B: Broker> DynBroker for B {
    fn prompt_dyn(&self, prompt: Prompt) -> Pin<Box<dyn Future<Output = Answer> + Send + '_>> {
        Box::pin(self.prompt(prompt))
    }
    fn allow_retry_dyn(&self, hop: &HopLabel, kind: PromptKindTag, failed_attempts: u32) -> bool {
        self.allow_retry(hop, kind, failed_attempts)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hop_labels() {
        let jump = HopLabel {
            index: 0,
            count: 3,
            host: "bastion".into(),
            port: 22,
            user: "u".into(),
        };
        assert!(!jump.is_target());
        assert_eq!(jump.to_string(), "jump 1/2 u@bastion:22");
        let target = HopLabel {
            index: 2,
            count: 3,
            host: "db".into(),
            port: 2222,
            user: "root".into(),
        };
        assert!(target.is_target());
        assert_eq!(target.to_string(), "target root@db:2222");
    }

    #[test]
    fn secrets_are_redacted() {
        let s = Secret::new("hunter2");
        assert_eq!(format!("{s:?}"), "Secret(<redacted>)");
        assert_eq!(
            format!("{:?}", Answer::Secret(s.clone())),
            "Secret(Secret(<redacted>))"
        );
        assert_eq!(s.expose(), "hunter2");
    }

    #[test]
    fn unverified_text_is_bounded_and_stripped() {
        let u = Unverified::new("Pass\x1b[2Jword:\x07");
        assert_eq!(u.as_str(), "Pass[2Jword:");
        let long = "é".repeat(2000);
        assert!(Unverified::new(&long).as_str().len() <= Unverified::MAX_LEN);
    }
}
