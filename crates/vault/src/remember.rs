//! "Remember this password" for every protocol (VAULT_R1 §5): when the checkbox is offered, and how a typed secret
//! is held until the sign-in outcome is known.
//!
//! The rules, the same for SSH, FTP/FTPS, RDP and whatever comes next:
//! - The checkbox is real and **never ticked by default** ([`DEFAULT_TICKED`]), PROD included.
//! - It is offered only for a **saved session** (the new credential is assigned to it in one write of the sessions
//!   file, which never holds a secret).
//! - The typed secret is held in one [`Held`] during the attempt and stored only after the protocol reported a
//!   successful sign-in with it. Dropping the [`Held`] (failure, cancel, card change, timeout) wipes it.
//! - The new credential is scoped to **exactly that host** ([`crate::CredentialStore::remember`]); never any-host.
//! - Over an unencrypted channel (plain FTP) it is offered only together with the explicit per-credential choice
//!   "may be sent unencrypted", and never for a PROD session.
//! - Telnet and serial consoles have no sign-in card (the password is typed into the remote's own text), and the
//!   system VNC viewer can't be handed a password safely (not via its URL or argv): no checkbox there.

use crate::credentials::{CredentialStore, Remember};
use crate::{Result, Secret, SecretStore};

/// The checkbox starts unticked, on every protocol and environment (PROD included).
pub const DEFAULT_TICKED: bool = false;

/// What protects the channel a typed secret was sent over.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Channel {
    /// Encrypted and the server authenticated: SSH (host key verified), FTPS with a verified or pinned certificate,
    /// RDP with NLA after the certificate check.
    Authenticated,
    /// TLS whose certificate was not verified or pinned: nothing is remembered.
    Unverified,
    /// Plain FTP: only with the explicit "may be sent unencrypted" choice, never for PROD.
    Unencrypted,
    /// Telnet and serial consoles: the password is answered to the remote's own text; there is no sign-in card.
    RemoteText,
    /// A launch path that can't take a password safely (the system VNC viewer: URL or argv only).
    NoSafePath,
}

/// Whether the sign-in card offers "Remember this password".
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Offer {
    /// Show the checkbox (unticked). `needs_unencrypted_consent`: also show "may be sent unencrypted", which must be
    /// ticked by the user for anything to be stored.
    Offered { needs_unencrypted_consent: bool },
    /// No checkbox; the reason is MyXterm's own text for the card or the session editor.
    NotOffered(&'static str),
}

impl Offer {
    pub fn is_offered(&self) -> bool {
        matches!(self, Offer::Offered { .. })
    }
}

/// When a sign-in card offers the checkbox.
pub fn offer(channel: Channel, saved_session: bool, prod: bool) -> Offer {
    match channel {
        Channel::RemoteText => Offer::NotOffered(
            "This protocol has no sign-in card: the password is typed into the remote's own prompt. Add a \
             credential for this host with \u{201c}May be sent unencrypted\u{201d} and use Send saved password.",
        ),
        Channel::NoSafePath => Offer::NotOffered(
            "The system viewer can't be given a password safely (only through its URL or command line), so \
             MyXterm doesn't remember one. The viewer asks for it.",
        ),
        Channel::Unverified => Offer::NotOffered(
            "The server's certificate wasn't verified, so the password isn't remembered.",
        ),
        _ if !saved_session => {
            Offer::NotOffered("Save this connection as a session to remember its password.")
        }
        Channel::Unencrypted if prod => {
            Offer::NotOffered("PROD: passwords are never remembered for an unencrypted connection.")
        }
        Channel::Unencrypted => Offer::Offered {
            needs_unencrypted_consent: true,
        },
        Channel::Authenticated => Offer::Offered {
            needs_unencrypted_consent: false,
        },
    }
}

/// A typed secret held for "Remember this password" until the sign-in outcome is known. Zeroized on drop; no
/// `Clone`, `Debug` shows no secret.
pub struct Held {
    secret: Secret,
    username: Option<String>,
    host: String,
    label: String,
    allow_unencrypted: bool,
}

impl std::fmt::Debug for Held {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Held")
            .field("host", &self.host)
            .field("label", &self.label)
            .finish_non_exhaustive()
    }
}

impl Held {
    /// Holds `secret` (typed for `username`@`host`) under the credential label `label`. `allow_unencrypted` is the
    /// user's explicit "may be sent unencrypted" tick (plain FTP), false everywhere else.
    pub fn new(
        secret: Secret,
        username: Option<&str>,
        host: &str,
        label: &str,
        allow_unencrypted: bool,
    ) -> Held {
        Held {
            secret,
            username: username.map(str::to_string),
            host: host.to_string(),
            label: label.to_string(),
            allow_unencrypted,
        }
    }

    pub fn host(&self) -> &str {
        &self.host
    }

    pub fn label(&self) -> &str {
        &self.label
    }

    pub fn username(&self) -> Option<&str> {
        self.username.as_deref()
    }

    /// The sign-in succeeded: store the held secret as a new credential scoped to exactly its host. Returns the new
    /// credential's (id, label). Consumes (and wipes) the held copy either way; a failure is never retried.
    pub fn store<S: SecretStore>(self, store: &mut CredentialStore<S>) -> Result<(String, String)> {
        let id = store.remember(
            &Remember {
                label: &self.label,
                username: self.username.as_deref(),
                host: &self.host,
                allow_unencrypted: self.allow_unencrypted,
            },
            &self.secret,
        )?;
        let label = store
            .get(&id)
            .map(|e| e.label.clone())
            .unwrap_or(self.label.clone());
        Ok((id, label))
    }
}

/// The pane message after a "Remember" write: (text, is an error). `store_name` is the OS store ("macOS Keychain").
pub fn notice(
    saved: &std::result::Result<(String, String), String>,
    store_name: &str,
) -> (String, bool) {
    match saved {
        Ok((_, label)) => (
            format!("Password saved as credential \u{201c}{label}\u{201d} in the {store_name}."),
            false,
        ),
        Err(e) => {
            let reason = e.trim().trim_end_matches('.');
            let reason = if reason.is_empty() {
                "unknown error"
            } else {
                reason
            };
            (
                format!(
                    "Couldn't save the password: {reason}. You're signed in anyway; nothing was stored."
                ),
                true,
            )
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Destination, Error, MemoryStore};

    fn tmp(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "myxterm-vault-remember-{}-{name}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        dir.join("credentials.toml")
    }

    #[test]
    fn never_ticked_by_default_and_offered_only_where_it_is_safe() {
        const { assert!(!DEFAULT_TICKED) };
        assert_eq!(
            offer(Channel::Authenticated, true, false),
            Offer::Offered {
                needs_unencrypted_consent: false
            }
        );
        // PROD: still offered on an authenticated channel (unticked), never for plain FTP.
        assert!(offer(Channel::Authenticated, true, true).is_offered());
        assert_eq!(
            offer(Channel::Unencrypted, true, false),
            Offer::Offered {
                needs_unencrypted_consent: true
            }
        );
        assert!(!offer(Channel::Unencrypted, true, true).is_offered());
        // A quick connection without a saved session, an unverified certificate, Telnet/serial and the VNC viewer.
        for (ch, saved) in [
            (Channel::Authenticated, false),
            (Channel::Unencrypted, false),
            (Channel::Unverified, true),
            (Channel::RemoteText, true),
            (Channel::NoSafePath, true),
        ] {
            assert!(!offer(ch, saved, false).is_offered(), "{ch:?} {saved}");
        }
    }

    #[test]
    fn held_secret_is_stored_scoped_to_exactly_its_host() {
        let p = tmp("scope");
        let mut s = CredentialStore::load(&p, MemoryStore::new()).expect("load");
        let held = Held::new(
            Secret::from_slice(b"typed-pw-1"),
            Some("ops"),
            "db1.lab.example",
            "ops@db1.lab.example",
            false,
        );
        assert!(!format!("{held:?}").contains("typed-pw"));
        let (id, label) = held.store(&mut s).expect("store");
        assert_eq!(label, "ops@db1.lab.example");
        let c = s.details(&id).expect("details");
        assert_eq!(c.hosts, vec!["db1.lab.example"]);
        assert_eq!(c.username.as_deref(), Some("ops"));
        assert!(!c.allow_unencrypted);
        assert!(s.allows_host(&id, "db1.lab.example").expect("own host"));
        for other in ["db2.lab.example", "lab.example", "x.db1.lab.example", ""] {
            assert!(!s.allows_host(&id, other).expect("scope"), "{other}");
        }
        // The secret never goes into the index file. (The label is display text, `user@host` by default as agreed in
        // VAULT_R1 §5; the authoritative scope stays in the keychain record.)
        let text = std::fs::read_to_string(&p).expect("index");
        assert!(!text.contains("typed-pw-1"));
        assert!(!text.contains("hosts") && !text.contains("username"));
    }

    #[test]
    fn a_wildcard_or_empty_host_is_never_a_remembered_scope() {
        let p = tmp("wild");
        let mut s = CredentialStore::load(&p, MemoryStore::new()).expect("load");
        for host in ["*", "db*.lab", "", "  ", "a b", "x/y"] {
            let held = Held::new(Secret::from_slice(b"pw"), Some("u"), host, "u@x", false);
            assert!(
                matches!(held.store(&mut s), Err(Error::Invalid(_))),
                "{host:?}"
            );
        }
        assert!(s.list().is_empty() && s.secrets().is_empty());
    }

    #[test]
    fn unencrypted_and_prod_release_rules() {
        let p = tmp("unenc");
        let mut s = CredentialStore::load(&p, MemoryStore::new()).expect("load");
        let ftp = Held::new(
            Secret::from_slice(b"ftp-pw"),
            Some("u"),
            "ftp.lab",
            "u@ftp.lab",
            true,
        )
        .store(&mut s)
        .expect("store")
        .0;
        let ssh = Held::new(
            Secret::from_slice(b"ssh-pw"),
            Some("u"),
            "ftp.lab",
            "u@ftp.lab",
            false,
        )
        .store(&mut s)
        .expect("store")
        .0;
        let plain = |prod| Destination {
            host: "ftp.lab",
            encrypted: false,
            prod,
            exact_scope: false,
        };
        assert_eq!(
            s.release_to(&ftp, &plain(false))
                .expect("flagged")
                .secret
                .expose(),
            b"ftp-pw"
        );
        assert!(matches!(
            s.release_to(&ssh, &plain(false)),
            Err(Error::Unencrypted { prod: false, .. })
        ));
        assert!(matches!(
            s.release_to(&ftp, &plain(true)),
            Err(Error::Unencrypted { prod: true, .. })
        ));
        assert!(matches!(
            s.release_to(
                &ftp,
                &Destination {
                    host: "other.lab",
                    encrypted: false,
                    prod: false,
                    exact_scope: false,
                }
            ),
            Err(Error::HostNotAllowed { .. })
        ));
        // The flag survives a reload (keychain record, v3) and shows in the index as a hint.
        let s2 = CredentialStore::load(&p, s.secrets()).expect("reload");
        assert!(s2.get(&ftp).expect("row").unencrypted);
        assert!(!s2.get(&ssh).expect("row").unencrypted);
        assert!(s2.details(&ftp).expect("details").allow_unencrypted);

        // An any-host credential: fine for an encrypted non-PROD session, never for PROD.
        let any = s
            .add(
                crate::Credential::new("any", crate::Kind::Password),
                &Secret::from_slice(b"any-pw"),
            )
            .expect("add");
        assert!(s.release_for_host(&any, "prod-db1").is_ok());
        assert!(matches!(
            s.release_to(
                &any,
                &Destination {
                    host: "prod-db1",
                    encrypted: true,
                    prod: true,
                    exact_scope: false,
                }
            ),
            Err(Error::AnyHostToProd(_))
        ));
        // A scoped one is released to PROD over an encrypted channel.
        assert!(
            s.release_to(
                &ssh,
                &Destination {
                    host: "ftp.lab",
                    encrypted: true,
                    prod: true,
                    exact_scope: false,
                }
            )
            .is_ok()
        );
        // "May be sent unencrypted" needs an explicit host.
        let mut c = crate::Credential::new("x", crate::Kind::Password);
        c.allow_unencrypted = true;
        assert!(matches!(
            s.add(c, &Secret::from_slice(b"x")),
            Err(Error::Invalid(_))
        ));
    }

    #[test]
    fn a_tampered_flag_in_the_index_releases_nothing() {
        let p = tmp("tamper");
        let store = MemoryStore::new();
        let mut s = CredentialStore::load(&p, &store).expect("load");
        let id = Held::new(Secret::from_slice(b"pw"), Some("u"), "h1", "u@h1", false)
            .store(&mut s)
            .expect("store")
            .0;
        let text = std::fs::read_to_string(&p).expect("read");
        let forged = text.replace(
            &format!("id = \"{id}\""),
            &format!("id = \"{id}\"\nunencrypted = true"),
        );
        assert_ne!(forged, text);
        std::fs::write(&p, forged).expect("write");
        let s2 = CredentialStore::load(&p, &store).expect("reload");
        assert!(matches!(
            s2.release_to(
                &id,
                &Destination {
                    host: "h1",
                    encrypted: false,
                    prod: false,
                    exact_scope: false,
                }
            ),
            Err(Error::Inconsistent(_))
        ));
    }

    #[test]
    fn malformed_v3_flags_are_errors_never_a_release() {
        let p = tmp("v3");
        let store = MemoryStore::new();
        let mut s = CredentialStore::load(&p, &store).expect("load");
        let id = Held::new(Secret::from_slice(b"pw"), Some("u"), "h1", "u@h1", true)
            .store(&mut s)
            .expect("store");
        let id = id.0;
        let good = store.get(&id).expect("get").expect("some");
        assert_eq!(&good.expose()[..4], b"MXK\x03");
        let plain = Destination {
            host: "h1",
            encrypted: false,
            prod: false,
            exact_scope: false,
        };
        assert!(s.release_to(&id, &plain).is_ok());
        // The flags byte sits right before the 4-byte secret length and the 2-byte secret.
        let flags_at = good.len() - 4 - 2 - 1;
        assert_eq!(good.expose()[flags_at], 0x01);
        for bad in [0x00u8, 0x02, 0x81] {
            let mut b = good.expose().to_vec();
            b[flags_at] = bad;
            store.set(&id, &Secret::new(b)).expect("set");
            assert!(
                matches!(s.release_to(&id, &plain), Err(Error::Backend(_))),
                "flags {bad:#x}"
            );
        }
        // Rewriting v3 as v2 (flag dropped) disagrees with the index hint: nothing is released.
        let mut v2 = good.expose().to_vec();
        v2[3] = 0x02;
        v2.remove(flags_at);
        store.set(&id, &Secret::new(v2)).expect("set");
        assert!(matches!(
            s.release_to(
                &id,
                &Destination {
                    host: "h1",
                    encrypted: true,
                    prod: false,
                    exact_scope: false,
                }
            ),
            Err(Error::Inconsistent(_))
        ));
    }

    #[test]
    fn wildcard_scopes_are_any_host_for_prod_and_never_exact() {
        let p = tmp("wild-prod");
        let mut s = CredentialStore::load(&p, MemoryStore::new()).expect("load");
        let mut add = |hosts: &[&str]| {
            let mut c = crate::Credential::new("c", crate::Kind::Password);
            c.hosts = hosts.iter().map(|h| h.to_string()).collect();
            s.add(c, &Secret::from_slice(b"pw")).expect("add")
        };
        let star = add(&["*"]);
        let domain = add(&["*.lab"]);
        let exact = add(&["db1.lab"]);
        let to = |prod, exact_scope| Destination {
            host: "db1.lab",
            encrypted: true,
            prod,
            exact_scope,
        };
        // `*` is any host: never to PROD.
        assert!(matches!(
            s.release_to(&star, &to(true, false)),
            Err(Error::AnyHostToProd(_))
        ));
        assert!(s.release_to(&star, &to(false, false)).is_ok());
        // A real pattern is fine for PROD; a jump hop needs the exact name.
        assert!(s.release_to(&domain, &to(true, false)).is_ok());
        assert!(matches!(
            s.release_to(&domain, &to(false, true)),
            Err(Error::ScopeNotExact { .. })
        ));
        assert!(s.release_to(&exact, &to(true, true)).is_ok());
        // "May be sent unencrypted" with only a wildcard is refused at creation.
        let mut c = crate::Credential::new("u", crate::Kind::Password);
        c.hosts = vec!["*.lab".into()];
        c.allow_unencrypted = true;
        assert!(matches!(
            s.add(c, &Secret::from_slice(b"x")),
            Err(Error::Invalid(_))
        ));
    }

    #[test]
    fn notices_name_the_credential_or_the_failure() {
        let (t, err) = notice(&Ok(("c-1".into(), "ops@db1".into())), "macOS Keychain");
        assert!(!err && t.contains("ops@db1") && t.contains("macOS Keychain"));
        let (t, err) = notice(&Err("keychain locked.".into()), "macOS Keychain");
        assert!(err && t.contains("keychain locked") && t.contains("nothing was stored"));
        let (t, _) = notice(&Err(" ".into()), "x");
        assert!(t.contains("unknown error"));
    }
}
