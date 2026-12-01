//! The in-pane auth broker (SSH-013) with stored-credential release (VAULT-101).
//!
//! [`UiBroker`] implements the engine's [`Broker`]. Every question becomes a [`Card`] sent to the pane over a bounded
//! queue; the pane answers through the card's oneshot. Progress, the server banner, notes, the connected summary and
//! the failure reason are non-blocking [`Request`]s on the same queue.
//!
//! Release policy (DES-005 B3, VAULT_SESSION_EDITOR_R1 §2, SSH_ENGINE_R1 M2, VAULT_102_R1), enforced here on top of
//! the engine's [`Prompt::may_release_stored_secret`]:
//! - only the client-generated **password** prompt of the **target** hop, first attempt, host key already known;
//! - only to the session's own target (host, port and user equal the plan this broker was built for) and only inside
//!   the credential's scope, which the vault reads from the keychain record;
//! - **at most once per connection**, decided before the vault is read, so a failed read never leads to a second try;
//! - never to a jump hop, never for keyboard-interactive (server-chosen text), never for an external password-manager
//!   source (not enabled at sign-in yet);
//! - a released password the server rejects is marked rejected in the vault ([`Vault::mark_rejected`]) and never
//!   re-sent; the manual card follows, once, with the reason.
//!
//! Secrets typed into cards arrive as [`Secret`]s; nothing in this module formats a secret.

use myxterm_ssh::{
    Answer, AuthOutcome, Broker, ConnectPhase, Connection, Error as SshError, HopLabel, HostKey,
    HostKeyStatus, KnownHosts, MAX_ATTEMPTS, Notice, Prompt, PromptKind, PromptKindTag, Secret,
    Unverified,
};
use myxterm_vault::{CredentialStore, ProviderKind, Release, SecretStore};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use tokio::sync::{mpsc, oneshot};

/// Requests queued for the pane at most. Cards are sequential (the engine asks one question at a time), so this
/// only bounds progress and notes from a pane that is not drawing (background tab).
pub const REQUEST_QUEUE: usize = 16;

/// Where stored passwords come from. Implemented for a locked [`CredentialStore`]; the app adds its own process-wide
/// rejected marks.
pub trait Vault: Send + Sync + 'static {
    /// The user name and secret of a keychain-stored credential for `host`: refused outside the keychain record's
    /// scope, for a credential marked rejected, and for a credential whose secret lives in an external password
    /// manager. Runs off the UI thread and off the runtime workers (blocking pool).
    fn release(&self, id: &str, host: &str) -> Result<Release, myxterm_vault::Error>;
    /// A released secret was rejected by the server: no automatic release until it is rotated or confirmed.
    fn mark_rejected(&self, id: &str);
}

impl<S: SecretStore + 'static> Vault for Mutex<CredentialStore<S>> {
    fn release(&self, id: &str, host: &str) -> Result<Release, myxterm_vault::Error> {
        let store = self.lock().unwrap_or_else(|p| p.into_inner());
        release_stored(&store, id, host)
    }

    fn mark_rejected(&self, id: &str) {
        self.lock()
            .unwrap_or_else(|p| p.into_inner())
            .mark_rejected(id);
    }
}

/// [`CredentialStore::release_for_host`] for keychain-stored credentials only: an external source (index hint or
/// keychain record) is refused before any provider could run.
pub fn release_stored<S: SecretStore>(
    store: &CredentialStore<S>,
    id: &str,
    host: &str,
) -> Result<Release, myxterm_vault::Error> {
    let external = store.get(id).and_then(|e| e.provider);
    let external = match external {
        Some(p) => Some(p),
        None => store.details(id)?.source.map(|s| s.kind()),
    };
    if let Some(p) = external {
        return Err(myxterm_vault::Error::Invalid(format!(
            "the secret comes from {}; using it at sign-in is not enabled yet",
            p.name()
        )));
    }
    store.release_for_host(id, host)
}

/// The credential a session signs in with, read before connecting (no secret).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CredentialPlan {
    pub id: String,
    pub label: String,
    /// The credential's user name from the keychain record. A release goes only to a hop with this user.
    pub username: Option<String>,
    /// Ask in the pane before each release (the app-level presence gate; Touch ID is not wired yet).
    pub require_presence: bool,
    /// The secret lives in a password manager: never fetched at sign-in yet (VAULT_102_R1).
    pub external: Option<ProviderKind>,
}

/// What a card asks.
#[derive(Debug)]
pub enum Ask {
    /// An engine prompt: host key (first use), password, key passphrase or keyboard-interactive.
    Ssh(Box<Prompt>),
    /// "Send the stored password of `credential` to `hop`?" (credentials that require presence).
    ConfirmRelease { hop: HopLabel, credential: String },
    /// "Send the stored password of `credential` to the proxy?" (SSH-010; credentials that require presence). The
    /// proxy sign-in (SOCKS5 user/password, HTTP Basic) is not encrypted.
    ConfirmProxyRelease {
        /// `socks5 host:port` or `http host:port`.
        proxy: String,
        user: String,
        credential: String,
    },
}

/// The stored credential a session's proxy signs in with (SSH-010), read before connecting (no secret).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProxyCredential {
    pub plan: CredentialPlan,
    /// The credential lists hosts it may be sent to. An unscoped credential ("any host") is never sent to a proxy:
    /// a session file could otherwise name any proxy host and receive it in clear text (SSH_PROXIES_R1 B6).
    pub scoped: bool,
    /// The credential is a login password. A key passphrase is never sent to a proxy (SSH_PROXIES_R2 N1).
    pub password: bool,
}

/// The pane's answer to a card.
#[derive(Debug)]
pub enum Reply {
    Answer(Answer),
    /// Host key, first use: connect and append the key to known_hosts once the key exchange is verified.
    TrustAndSave,
    /// For [`Ask::ConfirmRelease`].
    Confirm(bool),
}

/// A question waiting for the user. Dropping it answers Cancel.
#[derive(Debug)]
pub struct Card {
    pub ask: Ask,
    /// Why this card is shown, when the reason matters ("the stored password was rejected", "host key trusted just
    /// now, so the stored password wasn't sent", ...). Ours, never server text.
    pub note: Option<String>,
    reply: oneshot::Sender<Reply>,
}

impl Card {
    pub fn answer(self, reply: Reply) {
        let _ = self.reply.send(reply);
    }

    /// Test and UI helper: whether the broker still waits for this card.
    pub fn is_live(&self) -> bool {
        !self.reply.is_closed()
    }
}

/// Connection progress, for the pane's progress line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Step {
    Connecting,
    /// Key exchange and host-key verification.
    KeyExchange,
    /// Host key verified; signing in.
    Authenticating,
    /// The agent signs with this key and may be waiting for a touch or a confirmation.
    AgentSigning {
        fingerprint: String,
    },
    Authenticated,
    OpeningShell,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoteLevel {
    Info,
    Warn,
}

/// What a note's button does, when it has one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoteAction {
    /// macOS: XQuartz is installed but not running (SSH-018): start it (`open -a XQuartz`).
    StartXQuartz,
}

/// A non-blocking line for the pane (dismissible). Never contains a secret.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Note {
    pub level: NoteLevel,
    pub text: String,
    pub action: Option<NoteAction>,
}

/// One hop of an established connection, for the identity strip.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HopSummary {
    pub label: HopLabel,
    pub algorithm: String,
    pub fingerprint: String,
    /// True when the key was in known_hosts; false when the user trusted it on this connection.
    pub known: bool,
    pub method: &'static str,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Connected {
    /// Nearest hop first; the target is last.
    pub hops: Vec<HopSummary>,
}

/// Host-key hard stops: always refused before any credential is sent. Disconnect is the only action (UI_SPEC §5,
/// P0 has no replace path).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HardStop {
    Changed {
        expected: String,
        got: String,
        line: usize,
    },
    Revoked {
        fingerprint: String,
    },
    Unverifiable {
        got: String,
        line: usize,
        reason: String,
    },
    Unsupported {
        fingerprint: String,
        reason: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Failure {
    HostKey {
        hop: HopLabel,
        stop: HardStop,
    },
    /// Any other failure: the engine's text (it names the hop) and its category.
    Other {
        message: String,
        category: &'static str,
    },
}

impl Failure {
    pub fn from_error(e: &SshError) -> Failure {
        let host_key = |hop: &HopLabel, stop| Failure::HostKey {
            hop: hop.clone(),
            stop,
        };
        match e {
            SshError::HostKeyChanged {
                hop,
                expected,
                got,
                line,
            } => host_key(
                hop,
                HardStop::Changed {
                    expected: expected.clone(),
                    got: got.clone(),
                    line: *line,
                },
            ),
            SshError::HostKeyRevoked { hop, fingerprint } => host_key(
                hop,
                HardStop::Revoked {
                    fingerprint: fingerprint.clone(),
                },
            ),
            SshError::HostKeyUnverifiable {
                hop,
                got,
                line,
                reason,
            } => host_key(
                hop,
                HardStop::Unverifiable {
                    got: got.clone(),
                    line: *line,
                    reason: reason.clone(),
                },
            ),
            SshError::HostKeyUnsupported {
                hop,
                fingerprint,
                reason,
            } => host_key(
                hop,
                HardStop::Unsupported {
                    fingerprint: fingerprint.clone(),
                    reason: (*reason).to_string(),
                },
            ),
            other => Failure::Other {
                message: other.to_string(),
                category: other.category(),
            },
        }
    }
}

#[derive(Debug)]
pub enum Request {
    Card(Card),
    Progress {
        hop: HopLabel,
        step: Step,
    },
    /// The pre-authentication banner: server-chosen, shown under a "from the server, unverified" label.
    Banner {
        hop: HopLabel,
        text: Unverified,
    },
    Note(Note),
    Connected(Connected),
    Failed(Failure),
}

/// The hop a stored credential may be released to: the session's own target.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Scope {
    host: String,
    port: u16,
    user: String,
}

#[derive(Default)]
struct State {
    /// The one release of this connection has been decided (made or attempted).
    released: bool,
    /// A released secret was sent; its outcome is pending.
    in_flight: bool,
    /// The server rejected the released secret.
    stored_rejected: bool,
    /// Host keys to append once their hop's key exchange is verified ("Trust and save").
    pending_save: Vec<(HopLabel, HostKey)>,
}

/// The broker of one connection attempt. Build a new one per connection: the once-per-connection rule lives here.
pub struct UiBroker {
    tx: mpsc::Sender<Request>,
    scope: Scope,
    credential: Option<CredentialPlan>,
    vault: Option<Arc<dyn Vault>>,
    save_file: Option<PathBuf>,
    state: Mutex<State>,
}

impl std::fmt::Debug for UiBroker {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("UiBroker")
            .field("scope", &self.scope)
            .field("credential", &self.credential.as_ref().map(|c| &c.id))
            .finish_non_exhaustive()
    }
}

impl UiBroker {
    /// A broker for one connection to `target`, signing in with `credential` from `vault` if given. Returns the
    /// receiving end of the pane's queue.
    pub fn new(
        target: &crate::Target,
        credential: Option<CredentialPlan>,
        vault: Option<Arc<dyn Vault>>,
    ) -> (Arc<UiBroker>, mpsc::Receiver<Request>) {
        let (tx, rx) = mpsc::channel(REQUEST_QUEUE);
        let broker = UiBroker {
            tx,
            scope: Scope {
                host: target.hop.host.clone(),
                port: target.hop.port,
                user: target.hop.user.clone(),
            },
            credential,
            vault,
            save_file: target.save_file().cloned(),
            state: Mutex::new(State::default()),
        };
        (Arc::new(broker), rx)
    }

    fn state(&self) -> std::sync::MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|p| p.into_inner())
    }

    /// Resolves when the pane is gone (its queue receiver dropped): the connect attempt is abandoned.
    pub async fn pane_closed(&self) {
        self.tx.closed().await
    }

    fn send(&self, r: Request) {
        // Non-blocking: progress and notes are dropped if a background pane let the queue fill.
        let _ = self.tx.try_send(r);
    }

    pub fn note(&self, level: NoteLevel, text: impl Into<String>) {
        self.note_with(level, text, None);
    }

    /// A note with a button.
    pub fn note_with(&self, level: NoteLevel, text: impl Into<String>, action: Option<NoteAction>) {
        self.send(Request::Note(Note {
            level,
            text: text.into(),
            action,
        }));
    }

    pub fn progress(&self, hop: HopLabel, step: Step) {
        self.send(Request::Progress { hop, step });
    }

    /// The engine connected; reports the hops for the identity strip.
    pub fn connected(&self, conn: &Connection) {
        let hops = conn
            .hops()
            .iter()
            .map(|h| HopSummary {
                label: h.label.clone(),
                algorithm: h.host_key.algorithm(),
                fingerprint: h.host_key.fingerprint(),
                known: h.host_key_status == HostKeyStatus::Known,
                method: h.authenticated_with,
            })
            .collect();
        self.send(Request::Connected(Connected { hops }));
    }

    pub fn failed(&self, e: &SshError) {
        self.send(Request::Failed(Failure::from_error(e)));
    }

    async fn ask(&self, ask: Ask, note: Option<String>) -> Reply {
        let (reply, rx) = oneshot::channel();
        if self
            .tx
            .send(Request::Card(Card { ask, note, reply }))
            .await
            .is_err()
        {
            return Reply::Answer(Answer::Cancel);
        }
        rx.await.unwrap_or(Reply::Answer(Answer::Cancel))
    }

    /// The stored password for `p`, or why not (a note for the manual card; `None` = nothing worth saying).
    async fn try_release(&self, p: &Prompt) -> Result<Secret, Option<String>> {
        let Some(plan) = &self.credential else {
            return Err(None);
        };
        let label = &plan.label;
        if p.attempt != 1 {
            return Err(None);
        }
        if !p.hop.is_target() {
            return Err(Some(format!(
                "Stored credentials are never sent to a jump host. Type the password for {}@{}.",
                p.hop.user, p.hop.host
            )));
        }
        if let Some(provider) = plan.external {
            return Err(Some(format!(
                "\"{label}\" comes from {}; using it at sign-in is not enabled yet. Type the password.",
                provider.name()
            )));
        }
        if p.host_key_first_use || p.host_key_status != Some(HostKeyStatus::Known) {
            return Err(Some(format!(
                "\"{label}\" wasn't sent automatically because this host's key was trusted just now. Type the password this time."
            )));
        }
        if !p.may_release_stored_secret() {
            return Err(None);
        }
        let s = &self.scope;
        if p.hop.host != s.host || p.hop.port != s.port || p.hop.user != s.user {
            return Err(Some(format!(
                "\"{label}\" belongs to {}@{}; this prompt is for {}@{}.",
                s.user, s.host, p.hop.user, p.hop.host
            )));
        }
        if let Some(u) = &plan.username
            && *u != p.hop.user
        {
            return Err(Some(format!(
                "\"{label}\" is for user {u}; this sign-in is for {}.",
                p.hop.user
            )));
        }
        let Some(vault) = self.vault.clone() else {
            return Err(Some(format!(
                "The credential store isn't available, so \"{label}\" can't be used."
            )));
        };
        {
            let mut st = self.state();
            if st.released {
                return Err(Some(format!(
                    "\"{label}\" was already used on this connection."
                )));
            }
            st.released = true;
        }
        if plan.require_presence {
            let ask = Ask::ConfirmRelease {
                hop: p.hop.clone(),
                credential: label.clone(),
            };
            match self.ask(ask, None).await {
                Reply::Confirm(true) => {}
                _ => return Err(None),
            }
        }
        let id = plan.id.clone();
        let host = p.hop.host.clone();
        let res = match tokio::runtime::Handle::try_current() {
            Ok(rt) => match rt.spawn_blocking(move || vault.release(&id, &host)).await {
                Ok(r) => r,
                Err(_) => {
                    return Err(Some(format!(
                        "Reading \"{label}\" failed unexpectedly. Type the password."
                    )));
                }
            },
            Err(_) => vault.release(&id, &host),
        };
        match res {
            Ok(rel) => match std::str::from_utf8(rel.secret.expose()) {
                Ok(text) => {
                    let secret = Secret::new(text);
                    self.state().in_flight = true;
                    Ok(secret)
                }
                Err(_) => Err(Some(format!(
                    "\"{label}\" isn't valid text, so it can't be sent as a password. Type the password."
                ))),
            },
            Err(myxterm_vault::Error::Rejected(_)) => Err(Some(rejected_text(label))),
            Err(myxterm_vault::Error::HostNotAllowed { host, .. }) => Err(Some(format!(
                "\"{label}\" isn't allowed for {host} (its host list doesn't include it). Type the password or edit the credential."
            ))),
            Err(e) => Err(Some(format!("\"{label}\" couldn't be used: {e}."))),
        }
    }

    /// Proxy sign-in with a stored credential (SSH-010, SSH_PROXIES_R1 B6), under the same gates as the SSH
    /// release: keychain-stored only (no password manager yet), the credential must be scoped and its scope must
    /// allow the proxy host (checked by the vault at release), its login must equal the proxy user, at most one
    /// release per connection, a presence card when the credential asks for one, and a refused password is marked
    /// rejected and never re-sent. Refusals here stop the connection before anything is sent.
    pub fn proxy_auth(
        self: &Arc<Self>,
        cred: ProxyCredential,
        proxy_user: Option<&str>,
        proxy: &myxterm_ssh::ProxyServer,
    ) -> Result<myxterm_ssh::ProxyAuth, String> {
        let plan = cred.plan;
        let label = plan.label.clone();
        if let Some(provider) = plan.external {
            return Err(format!(
                "\"{label}\" comes from {}; proxy sign-in with it is not enabled yet",
                provider.name()
            ));
        }
        if !cred.password {
            return Err(format!(
                "\"{label}\" is a key passphrase, not a password, so it is never sent to a proxy"
            ));
        }
        if !cred.scoped {
            return Err(format!(
                "\"{label}\" may be sent to any host, so it isn't used for a proxy: add the proxy host {} to its hosts in Credentials",
                proxy.host
            ));
        }
        let user = match (proxy_user, plan.username.as_deref()) {
            (Some(p), Some(c)) if p != c => {
                return Err(format!(
                    "\"{label}\" is for user {c}; the proxy user is {p}"
                ));
            }
            (Some(p), _) => p.to_string(),
            (None, Some(c)) => c.to_string(),
            (None, None) => {
                return Err(format!("\"{label}\" has no login name: set the proxy user"));
            }
        };
        let Some(vault) = self.vault.clone() else {
            return Err(format!(
                "The credential store isn't available, so \"{label}\" can't be used for the proxy."
            ));
        };
        let what = format!("{} {}:{}", proxy.kind.name(), proxy.host, proxy.port);
        let used = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let me = self.clone();
        let (id, host, presence) = (plan.id.clone(), proxy.host.clone(), plan.require_presence);
        let (l2, u2, w2, v2) = (label.clone(), user.clone(), what.clone(), vault.clone());
        let fetch = move || -> myxterm_ssh::proxy::PasswordFuture {
            let (me, used, id, host) = (me.clone(), used.clone(), id.clone(), host.clone());
            let (label, user, what, vault) = (l2.clone(), u2.clone(), w2.clone(), v2.clone());
            Box::pin(async move {
                if used.swap(true, std::sync::atomic::Ordering::SeqCst) {
                    return Err(format!("\"{label}\" was already used on this connection"));
                }
                if presence {
                    let ask = Ask::ConfirmProxyRelease {
                        proxy: what,
                        user,
                        credential: label.clone(),
                    };
                    match me.ask(ask, None).await {
                        Reply::Confirm(true) => {}
                        _ => return Err("proxy sign-in was not confirmed".into()),
                    }
                }
                let res = match tokio::runtime::Handle::try_current() {
                    Ok(rt) => rt
                        .spawn_blocking(move || vault.release(&id, &host))
                        .await
                        .map_err(|_| format!("reading \"{label}\" failed unexpectedly"))?,
                    Err(_) => vault.release(&id, &host),
                };
                match res {
                    Ok(rel) => std::str::from_utf8(rel.secret.expose())
                        .map(|t| zeroize::Zeroizing::new(t.to_string()))
                        .map_err(|_| format!("\"{label}\" isn't valid text")),
                    Err(myxterm_vault::Error::Rejected(_)) => Err(rejected_text(&label)),
                    Err(myxterm_vault::Error::HostNotAllowed { host, .. }) => Err(format!(
                        "\"{label}\" isn't allowed for the proxy host {host} (its host list doesn't include it)"
                    )),
                    Err(e) => Err(format!("\"{label}\" couldn't be used: {e}")),
                }
            })
        };
        let me = self.clone();
        let id = plan.id.clone();
        Ok(myxterm_ssh::ProxyAuth::new(user, fetch).with_on_rejected(move || {
            vault.mark_rejected(&id);
            me.note(
                NoteLevel::Warn,
                format!("The proxy rejected the stored password for \"{label}\"; it won't be sent again until it is updated in Credentials."),
            );
        }))
    }

    fn save_host_keys(&self, hop: &HopLabel) {
        let keys: Vec<(HopLabel, HostKey)> = {
            let mut st = self.state();
            let (mine, rest) = std::mem::take(&mut st.pending_save)
                .into_iter()
                .partition(|(h, _)| h.index == hop.index);
            st.pending_save = rest;
            mine
        };
        let Some(path) = self.save_file.clone() else {
            if !keys.is_empty() {
                self.note(
                    NoteLevel::Warn,
                    "No known_hosts file to save the host key to; it was trusted for this connection only.",
                );
            }
            return;
        };
        for (hop, key) in keys {
            let tx = self.tx.clone();
            let path = path.clone();
            let work = move || {
                let r = save_key(&path, &hop, &key);
                let text = match r {
                    Ok(()) => Note {
                        level: NoteLevel::Info,
                        text: format!("Saved the host key of {} to {}.", hop.host, path.display()),
                        action: None,
                    },
                    Err(e) => Note {
                        level: NoteLevel::Warn,
                        text: format!(
                            "Couldn't save the host key of {} to {}: {e}. It was trusted for this connection only.",
                            hop.host,
                            path.display()
                        ),
                        action: None,
                    },
                };
                let _ = tx.try_send(Request::Note(text));
            };
            match tokio::runtime::Handle::try_current() {
                Ok(rt) => drop(rt.spawn_blocking(work)),
                Err(_) => work(),
            }
        }
    }
}

fn save_key(path: &std::path::Path, hop: &HopLabel, key: &HostKey) -> std::io::Result<()> {
    if let Some(dir) = path.parent()
        && !dir.exists()
    {
        let mut b = std::fs::DirBuilder::new();
        b.recursive(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            b.mode(0o700);
        }
        b.create(dir)?;
    }
    KnownHosts::add(path, &hop.host, hop.port, key, false).map(|_| ())
}

fn rejected_text(label: &str) -> String {
    format!(
        "Stored password for \"{label}\" was rejected; enter it manually or update it in Credentials."
    )
}

impl Broker for UiBroker {
    async fn prompt(&self, p: Prompt) -> Answer {
        let mut note = None;
        if p.kind == PromptKind::Password {
            match self.try_release(&p).await {
                Ok(secret) => return Answer::Secret(secret),
                Err(n) => note = n,
            }
        }
        if note.is_none() && p.attempt > 1 {
            note = Some(
                if p.kind == PromptKind::Password && self.state().stored_rejected {
                    rejected_text(
                        self.credential
                            .as_ref()
                            .map(|c| c.label.as_str())
                            .unwrap_or(""),
                    )
                } else {
                    format!(
                        "The server didn't accept that. Attempt {} of {MAX_ATTEMPTS}.",
                        p.attempt
                    )
                },
            );
        }
        let save = (p.hop.clone(), p.host_key.clone());
        let tag = p.kind.tag();
        match self.ask(Ask::Ssh(Box::new(p)), note).await {
            Reply::Answer(a) => a,
            Reply::TrustAndSave if tag == PromptKindTag::HostKey => {
                self.state().pending_save.push(save);
                Answer::AcceptHostKey
            }
            _ => Answer::Cancel,
        }
    }

    fn allow_retry(&self, _hop: &HopLabel, kind: PromptKindTag, failed_attempts: u32) -> bool {
        // A fresh answer typed in a card, never a re-send (a released secret is never offered twice: attempt 2+
        // never releases). The engine caps attempts at MAX_ATTEMPTS.
        kind != PromptKindTag::HostKey && failed_attempts < MAX_ATTEMPTS
    }

    fn outcome(&self, hop: &HopLabel, kind: PromptKindTag, outcome: AuthOutcome) {
        if kind != PromptKindTag::Password || !hop.is_target() {
            return;
        }
        {
            let mut st = self.state();
            if !std::mem::take(&mut st.in_flight) {
                return;
            }
            if outcome != AuthOutcome::Rejected {
                return;
            }
            st.stored_rejected = true;
        }
        if let (Some(plan), Some(vault)) = (&self.credential, &self.vault) {
            vault.mark_rejected(&plan.id);
            self.note(NoteLevel::Warn, rejected_text(&plan.label));
        }
    }

    fn notice(&self, hop: &HopLabel, notice: Notice) {
        match notice {
            Notice::Banner(text) => self.send(Request::Banner {
                hop: hop.clone(),
                text,
            }),
            Notice::AgentSigning { fingerprint } => {
                self.progress(hop.clone(), Step::AgentSigning { fingerprint })
            }
            Notice::AgentDone => self.progress(hop.clone(), Step::Authenticating),
            Notice::Phase(phase) => {
                let step = match phase {
                    ConnectPhase::Connecting => Step::Connecting,
                    ConnectPhase::KeyExchange => Step::KeyExchange,
                    ConnectPhase::Authenticating => Step::Authenticating,
                    ConnectPhase::Authenticated => Step::Authenticated,
                };
                if phase == ConnectPhase::Authenticating {
                    // The key exchange with this hop's key is verified: a "Trust and save" can be written now.
                    self.save_host_keys(hop);
                }
                self.progress(hop.clone(), step);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Hop, Target};
    use myxterm_vault::{Credential, Kind, MemoryStore, Secret as VaultSecret};

    const CANARY: &str = "CANARY-unit-4b1d";

    fn prompt(index: usize, count: usize, attempt: u32) -> Prompt {
        Prompt {
            hop: HopLabel {
                index,
                count,
                host: "db.lab".into(),
                port: 22,
                user: "root".into(),
            },
            kind: PromptKind::Password,
            attempt,
            host_key: HostKey::from_openssh(
                "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIIM8/1OxuVJfoJwfOegTJmVYKog1p11Ojnp0PmCJDhdF",
            )
            .unwrap(),
            host_key_status: Some(HostKeyStatus::Known),
            host_key_first_use: false,
        }
    }

    type Store = Arc<Mutex<CredentialStore<MemoryStore>>>;

    fn setup(tag: &str) -> (Arc<UiBroker>, mpsc::Receiver<Request>, Store) {
        let dir =
            std::env::temp_dir().join(format!("myxterm-sshterm-unit-{}-{tag}", std::process::id()));
        let mut store = CredentialStore::load(dir.join("c.toml"), MemoryStore::new()).unwrap();
        let mut c = Credential::new("db-root", Kind::Password);
        c.hosts = vec!["db.lab".into()];
        let id = store
            .add(c, &VaultSecret::from(CANARY.to_string()))
            .unwrap();
        let store = Arc::new(Mutex::new(store));
        let t = Target::new(
            Hop::new("db.lab", 22, "root"),
            vec!["/nonexistent/kh".into()],
        );
        let plan = CredentialPlan {
            id,
            label: "db-root".into(),
            username: None,
            require_presence: false,
            external: None,
        };
        let (b, rx) = UiBroker::new(&t, Some(plan), Some(store.clone()));
        (b, rx, store)
    }

    /// A pane that answers the next card with Cancel and returns its note.
    fn cancel_next(mut rx: mpsc::Receiver<Request>) -> std::thread::JoinHandle<Option<String>> {
        std::thread::spawn(move || {
            loop {
                match rx.blocking_recv()? {
                    Request::Card(c) => {
                        let n = c.note.clone();
                        c.answer(Reply::Answer(Answer::Cancel));
                        return n;
                    }
                    _ => continue,
                }
            }
        })
    }

    fn rt() -> tokio::runtime::Runtime {
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap()
    }

    #[test]
    fn released_at_most_once_per_connection() {
        let rt = rt();
        let (b, rx, _store) = setup("once");
        match rt.block_on(b.prompt(prompt(0, 1, 1))) {
            Answer::Secret(s) => assert_eq!(s.expose(), CANARY),
            other => panic!("expected a release, got {other:?}"),
        }
        b.outcome(
            &prompt(0, 1, 1).hop,
            PromptKindTag::Password,
            AuthOutcome::Accepted,
        );
        // Even another first-attempt prompt on the same connection never gets it again.
        let pane = cancel_next(rx);
        assert!(matches!(
            rt.block_on(b.prompt(prompt(0, 1, 1))),
            Answer::Cancel
        ));
        let note = pane.join().unwrap().unwrap();
        assert!(note.contains("already used on this connection"), "{note}");
        assert!(!note.contains(CANARY));
        assert!(!format!("{b:?}").contains(CANARY));
    }

    #[test]
    fn never_for_jump_hops_or_retries() {
        let rt = rt();
        for (tag, p) in [("jump", prompt(0, 2, 1)), ("retry", prompt(0, 1, 2))] {
            let (b, rx, _store) = setup(tag);
            let pane = cancel_next(rx);
            assert!(
                matches!(rt.block_on(b.prompt(p)), Answer::Cancel),
                "{tag}: went to the card"
            );
            let _ = pane.join();
        }
    }

    #[test]
    fn rejected_release_is_marked_in_the_vault() {
        let rt = rt();
        let (b, mut rx, store) = setup("rejected");
        let p = prompt(0, 1, 1);
        let hop = p.hop.clone();
        assert!(matches!(rt.block_on(b.prompt(p)), Answer::Secret(_)));
        b.outcome(&hop, PromptKindTag::Password, AuthOutcome::Rejected);
        let id = b.credential.as_ref().unwrap().id.clone();
        assert!(store.lock().unwrap().is_rejected(&id));
        assert!(
            b.allow_retry(&hop, PromptKindTag::Password, 1),
            "manual card follows"
        );
        assert!(!b.allow_retry(&hop, PromptKindTag::HostKey, 1));
        match rx.try_recv() {
            Ok(Request::Note(n)) => assert!(n.text.contains("was rejected")),
            other => panic!("expected the rejected note, got {other:?}"),
        }
        // The retry is a card with the reason, never the stored secret.
        let pane = cancel_next(rx);
        assert!(matches!(
            rt.block_on(b.prompt(prompt(0, 1, 2))),
            Answer::Cancel
        ));
        assert!(pane.join().unwrap().unwrap().contains("was rejected"));
    }
}
