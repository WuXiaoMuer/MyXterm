//! Connection setup: TCP or jump channel, key exchange with host-key verification, authentication through the broker.

use crate::broker::{
    Answer, DynBroker, HopLabel, KbdPrompt, MAX_ATTEMPTS, Prompt, PromptKind, PromptKindTag,
    Unverified,
};
use crate::config::{AgentSource, ConnectConfig, HopConfig};
use crate::error::{Error, Result};
use crate::known_hosts::{HostKey, HostKeyCheck, KnownHosts};
use russh::client::{self, AuthResult, KeyboardInteractiveAuthResponse};
use russh::keys::agent::AgentIdentity;
use russh::keys::agent::client::{AgentClient, AgentStream};
use russh::keys::ssh_key::{Algorithm, EcdsaCurve, HashAlg, PrivateKey};
use russh::keys::{PrivateKeyWithHashAlg, PublicKeyOrCertificate};
use russh::{MethodKind, MethodSet, Preferred};
use std::borrow::Cow;
use std::collections::HashMap;
use std::future::Future;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::sync::watch;
use tokio::time::Instant;
use zeroize::Zeroizing;

/// Upper bound on keyboard-interactive rounds in one attempt (a hostile server could otherwise ask forever).
const MAX_KBD_ROUNDS: usize = 16;
/// Private key files larger than this are not keys.
const MAX_KEY_FILE_BYTES: u64 = 1024 * 1024;
/// Server banners are kept up to this size.
const MAX_BANNER_BYTES: usize = 8 * 1024;

pub(crate) type SshHandle = client::Handle<ClientHandler>;

/// How a hop's host key was trusted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HostKeyStatus {
    /// Found in known_hosts.
    Known,
    /// Not in known_hosts; the broker accepted it for this connection. Not persisted: call [`KnownHosts::add`].
    AcceptedFirstUse,
}

/// What is known about one hop after it connected.
#[derive(Debug, Clone)]
pub struct HopInfo {
    pub label: HopLabel,
    pub host_key: HostKey,
    pub host_key_status: HostKeyStatus,
    /// Pre-authentication banner, if the server sent one (server-chosen text).
    pub banner: Option<Unverified>,
}

// ---------------------------------------------------------------------------------------------------------------------
// Prompt gate: lets timeouts exclude the time a human spends answering.

#[derive(Clone)]
pub(crate) struct PromptGate(Arc<watch::Sender<bool>>);

impl PromptGate {
    fn new() -> PromptGate {
        PromptGate(Arc::new(watch::channel(false).0))
    }

    async fn ask(&self, broker: &dyn DynBroker, prompt: Prompt) -> Answer {
        struct Reset<'a>(&'a watch::Sender<bool>);
        impl Drop for Reset<'_> {
            fn drop(&mut self) {
                self.0.send_replace(false);
            }
        }
        self.0.send_replace(true);
        let _reset = Reset(&self.0);
        broker.prompt_dyn(prompt).await
    }

    /// Runs `fut` with a timeout that is paused while a broker prompt is open and restarts when it closes.
    async fn timeout<F: Future>(&self, limit: Duration, fut: F) -> Option<F::Output> {
        let mut rx = self.0.subscribe();
        tokio::pin!(fut);
        let mut deadline = Instant::now() + limit;
        loop {
            let prompting = *rx.borrow_and_update();
            tokio::select! {
                out = &mut fut => return Some(out),
                _ = tokio::time::sleep_until(deadline), if !prompting => return None,
                changed = rx.changed() => {
                    if changed.is_err() {
                        // Cannot happen while `self` holds the sender; never spin.
                        return Some(fut.await);
                    }
                    deadline = Instant::now() + limit;
                }
            }
        }
    }
}

// ---------------------------------------------------------------------------------------------------------------------
// russh handler: host-key verification.

#[derive(Default)]
struct HopShared {
    host_key: Option<(HostKey, HostKeyStatus)>,
    refusal: Option<Error>,
    banner: Option<Unverified>,
}

pub(crate) struct ClientHandler {
    label: HopLabel,
    broker: Arc<dyn DynBroker>,
    known: Arc<KnownHosts>,
    gate: PromptGate,
    shared: Arc<Mutex<HopShared>>,
}

impl ClientHandler {
    fn refuse(&self, e: Error) {
        if let Ok(mut s) = self.shared.lock() {
            s.refusal = Some(e);
        }
    }
}

impl client::Handler for ClientHandler {
    type Error = russh::Error;

    async fn auth_banner(
        &mut self,
        banner: &str,
        _session: &mut client::Session,
    ) -> std::result::Result<(), Self::Error> {
        let mut text = banner.to_string();
        if text.len() > MAX_BANNER_BYTES {
            let mut cut = MAX_BANNER_BYTES;
            while !text.is_char_boundary(cut) {
                cut -= 1;
            }
            text.truncate(cut);
        }
        if let Ok(mut s) = self.shared.lock() {
            s.banner = Some(Unverified(
                text.chars()
                    .filter(|c| !c.is_control() || *c == '\n' || *c == '\t')
                    .collect(),
            ));
        }
        Ok(())
    }

    async fn check_server_key(
        &mut self,
        presented: &PublicKeyOrCertificate,
    ) -> std::result::Result<bool, Self::Error> {
        let key = match presented {
            PublicKeyOrCertificate::PublicKey { key, .. } => HostKey::new(key.clone()),
            PublicKeyOrCertificate::Certificate(cert) => {
                // We never advertise certificate host-key algorithms, so this is unexpected; refuse rather than guess.
                let fp = HostKey::new(russh::keys::PublicKey::new(cert.public_key().clone(), ""))
                    .fingerprint();
                self.refuse(Error::HostKeyUnsupported {
                    hop: self.label.clone().into(),
                    fingerprint: fp,
                    reason: "the server presented a host certificate, which is not supported yet",
                });
                return Ok(false);
            }
        };
        let hop: Box<HopLabel> = Box::new(self.label.clone());
        match self.known.check(&hop.host, hop.port, &key) {
            HostKeyCheck::Known => {
                if let Ok(mut s) = self.shared.lock() {
                    s.host_key = Some((key, HostKeyStatus::Known));
                }
                Ok(true)
            }
            HostKeyCheck::Unknown(fingerprint) => {
                let prompt = Prompt {
                    hop: (*hop).clone(),
                    kind: PromptKind::HostKey {
                        algorithm: key.algorithm(),
                        fingerprint: fingerprint.clone(),
                    },
                    attempt: 1,
                    host_key_first_use: false,
                };
                match self.gate.ask(&*self.broker, prompt).await {
                    Answer::AcceptHostKey => {
                        if let Ok(mut s) = self.shared.lock() {
                            s.host_key = Some((key, HostKeyStatus::AcceptedFirstUse));
                        }
                        Ok(true)
                    }
                    Answer::Cancel => {
                        self.refuse(Error::Cancelled { hop });
                        Ok(false)
                    }
                    _ => {
                        self.refuse(Error::HostKeyNotAccepted { hop, fingerprint });
                        Ok(false)
                    }
                }
            }
            HostKeyCheck::Changed {
                expected,
                got,
                line,
            } => {
                self.refuse(Error::HostKeyChanged {
                    hop,
                    expected,
                    got,
                    line,
                });
                Ok(false)
            }
            HostKeyCheck::Revoked(fingerprint) => {
                self.refuse(Error::HostKeyRevoked { hop, fingerprint });
                Ok(false)
            }
            HostKeyCheck::CertAuthorityUnsupported(fingerprint) => {
                self.refuse(Error::HostKeyUnsupported {
                    hop,
                    fingerprint,
                    reason: "known_hosts trusts a @cert-authority for this host, and host certificates are not supported yet",
                });
                Ok(false)
            }
        }
    }
}

// ---------------------------------------------------------------------------------------------------------------------
// Algorithm preferences.

/// Host-key algorithms we offer: russh's defaults minus SHA-1 `ssh-rsa` (legacy, opt-in only: SSH-015).
const HOST_KEY_ALGS: &[Algorithm] = &[
    Algorithm::Ed25519,
    Algorithm::Ecdsa {
        curve: EcdsaCurve::NistP256,
    },
    Algorithm::Ecdsa {
        curve: EcdsaCurve::NistP384,
    },
    Algorithm::Ecdsa {
        curve: EcdsaCurve::NistP521,
    },
    Algorithm::Rsa {
        hash: Some(HashAlg::Sha512),
    },
    Algorithm::Rsa {
        hash: Some(HashAlg::Sha256),
    },
];

/// Puts algorithms we already have keys for first, so a genuine server presents a key we can compare (as OpenSSH does).
pub(crate) fn host_key_preference(known: &[Algorithm]) -> Vec<Algorithm> {
    let is_known = |a: &Algorithm| {
        known.iter().any(|k| match (k, a) {
            (Algorithm::Rsa { .. }, Algorithm::Rsa { .. }) => true,
            _ => k == a,
        })
    };
    let mut out: Vec<Algorithm> = HOST_KEY_ALGS
        .iter()
        .filter(|a| is_known(a))
        .cloned()
        .collect();
    out.extend(HOST_KEY_ALGS.iter().filter(|a| !is_known(a)).cloned());
    out
}

fn russh_config(cfg: &ConnectConfig, known_algs: &[Algorithm]) -> Arc<client::Config> {
    let preferred = Preferred {
        key: Cow::Owned(host_key_preference(known_algs)),
        ..Preferred::DEFAULT
    };
    Arc::new(client::Config {
        client_id: russh::SshId::Standard(Cow::Borrowed(concat!(
            "SSH-2.0-MyXterm_",
            env!("CARGO_PKG_VERSION")
        ))),
        preferred,
        inactivity_timeout: None,
        keepalive_interval: cfg.keepalive.map(|k| k.interval),
        keepalive_max: cfg.keepalive.map(|k| k.max_missed).unwrap_or(3),
        channel_buffer_size: cfg.channel_buffer.max(1),
        nodelay: true,
        ..Default::default()
    })
}

// ---------------------------------------------------------------------------------------------------------------------
// Connecting.

pub(crate) struct ConnectedHop {
    pub handle: SshHandle,
    pub info: HopInfo,
}

pub(crate) async fn connect_chain(
    cfg: &ConnectConfig,
    broker: Arc<dyn DynBroker>,
) -> Result<Vec<ConnectedHop>> {
    let hops: Vec<&HopConfig> = cfg.hops().collect();
    for h in &hops {
        h.validate().map_err(Error::Config)?;
    }
    if cfg.known_hosts.is_empty() {
        return Err(Error::Config(
            "no known_hosts file given; host keys can't be verified".into(),
        ));
    }
    let count = hops.len();
    let labels: Vec<HopLabel> = hops
        .iter()
        .enumerate()
        .map(|(index, h)| HopLabel {
            index,
            count,
            host: h.host.clone(),
            port: h.port,
            user: h.user.clone(),
        })
        .collect();
    let known =
        Arc::new(
            KnownHosts::load(&cfg.known_hosts).map_err(|source| Error::KnownHosts {
                hop: labels[0].clone().into(),
                source,
            })?,
        );

    let mut done: Vec<ConnectedHop> = Vec::with_capacity(count);
    for (i, hop_cfg) in hops.iter().enumerate() {
        let label = labels[i].clone();
        let prev = done.last().map(|c| &c.handle);
        let hop = connect_hop(cfg, hop_cfg, label, prev, broker.clone(), known.clone()).await;
        match hop {
            Ok(h) => done.push(h),
            Err(e) => {
                // Tear down the hops already up, innermost first; their sockets close with their session tasks.
                for c in done.into_iter().rev() {
                    let _ = c
                        .handle
                        .disconnect(russh::Disconnect::ByApplication, "", "en")
                        .await;
                }
                return Err(e);
            }
        }
    }
    Ok(done)
}

async fn connect_hop(
    cfg: &ConnectConfig,
    hop_cfg: &HopConfig,
    label: HopLabel,
    prev: Option<&SshHandle>,
    broker: Arc<dyn DynBroker>,
    known: Arc<KnownHosts>,
) -> Result<ConnectedHop> {
    let gate = PromptGate::new();
    let shared = Arc::new(Mutex::new(HopShared::default()));
    let handler = ClientHandler {
        label: label.clone(),
        broker: broker.clone(),
        known: known.clone(),
        gate: gate.clone(),
        shared: shared.clone(),
    };
    let rcfg = russh_config(cfg, &known.known_algorithms(&hop_cfg.host, hop_cfg.port));

    let handshake = match prev {
        None => {
            let tcp = tokio::time::timeout(
                cfg.timeout,
                tokio::net::TcpStream::connect((hop_cfg.host.as_str(), hop_cfg.port)),
            )
            .await
            .map_err(|_| Error::Timeout {
                hop: label.clone().into(),
                phase: "TCP connect",
                timeout: cfg.timeout,
            })?
            .map_err(|source| Error::Network {
                hop: label.clone().into(),
                source,
            })?;
            let _ = tcp.set_nodelay(true);
            gate.timeout(cfg.timeout, client::connect_stream(rcfg, tcp, handler))
                .await
        }
        Some(outer) => {
            let ch = tokio::time::timeout(
                cfg.timeout,
                outer.channel_open_direct_tcpip(
                    hop_cfg.host.clone(),
                    u32::from(hop_cfg.port),
                    "127.0.0.1",
                    0,
                ),
            )
            .await
            .map_err(|_| Error::Timeout {
                hop: label.clone().into(),
                phase: "jump channel open",
                timeout: cfg.timeout,
            })?
            .map_err(|e| Error::JumpRefused {
                hop: label.clone().into(),
                to: format!("{}:{}", hop_cfg.host, hop_cfg.port),
                reason: e.to_string(),
            })?;
            gate.timeout(
                cfg.timeout,
                client::connect_stream(rcfg, ch.into_stream(), handler),
            )
            .await
        }
    };

    let take_refusal = || shared.lock().ok().and_then(|mut s| s.refusal.take());
    let mut handle = match handshake {
        None => {
            return Err(Error::Timeout {
                hop: label.into(),
                phase: "key exchange",
                timeout: cfg.timeout,
            });
        }
        Some(Err(source)) => {
            return Err(take_refusal().unwrap_or(Error::Protocol {
                hop: label.into(),
                source: Box::new(source),
            }));
        }
        Some(Ok(h)) => h,
    };

    let (host_key, host_key_status) = shared
        .lock()
        .ok()
        .and_then(|s| s.host_key.clone())
        .ok_or_else(|| Error::Protocol {
            hop: label.clone().into(),
            source: Box::new(russh::Error::UnknownKey),
        })?;

    let mut asker = Asker {
        label: label.clone(),
        broker,
        gate: gate.clone(),
        first_use: host_key_status == HostKeyStatus::AcceptedFirstUse,
        counts: HashMap::new(),
    };
    let auth = gate
        .timeout(
            cfg.timeout,
            authenticate(&mut handle, cfg, hop_cfg, &mut asker),
        )
        .await;
    let fail = |e: Error| async {
        let _ = handle
            .disconnect(russh::Disconnect::ByApplication, "", "en")
            .await;
        Err(e)
    };
    match auth {
        None => {
            return fail(Error::Timeout {
                hop: label.into(),
                phase: "authentication",
                timeout: cfg.timeout,
            })
            .await;
        }
        Some(Err(e)) => return fail(e).await,
        Some(Ok(())) => {}
    }

    let banner = shared.lock().ok().and_then(|mut s| s.banner.take());
    Ok(ConnectedHop {
        handle,
        info: HopInfo {
            label,
            host_key,
            host_key_status,
            banner,
        },
    })
}

// ---------------------------------------------------------------------------------------------------------------------
// Authentication.

struct Asker {
    label: HopLabel,
    broker: Arc<dyn DynBroker>,
    gate: PromptGate,
    first_use: bool,
    /// Attempts per (kind, key path): enforces "at most once per kind per connection" unless the broker opted in.
    counts: HashMap<(PromptKindTag, Option<PathBuf>), u32>,
}

impl Asker {
    fn ledger_key(kind: &PromptKind) -> (PromptKindTag, Option<PathBuf>) {
        let path = match kind {
            PromptKind::KeyPassphrase { path, .. } => Some(path.clone()),
            _ => None,
        };
        (kind.tag(), path)
    }

    /// Asks the broker. `new_attempt` is false for the 2nd+ keyboard-interactive round of the same attempt.
    async fn ask(&mut self, kind: PromptKind, new_attempt: bool) -> Answer {
        let key = Self::ledger_key(&kind);
        let n = self.counts.entry(key).or_insert(0);
        if new_attempt || *n == 0 {
            *n += 1;
        }
        if *n > MAX_ATTEMPTS {
            return Answer::Cancel;
        }
        let prompt = Prompt {
            hop: self.label.clone(),
            kind,
            attempt: *n,
            host_key_first_use: self.first_use,
        };
        self.gate.ask(&*self.broker, prompt).await
    }

    /// After a rejected answer: may we ask this kind again?
    fn may_retry(&self, tag: PromptKindTag, path: Option<&Path>) -> bool {
        let n = self
            .counts
            .get(&(tag, path.map(Path::to_path_buf)))
            .copied()
            .unwrap_or(0);
        n < MAX_ATTEMPTS && self.broker.allow_retry_dyn(&self.label, tag, n)
    }
}

struct AuthState {
    remaining: MethodSet,
    tried: Vec<String>,
}

impl AuthState {
    fn offers(&self, m: MethodKind) -> bool {
        self.remaining.contains(&m)
    }

    /// Records a failed attempt: the server's updated list of acceptable methods.
    fn failed(&mut self, remaining: MethodSet, _partial: bool) {
        self.remaining = remaining;
    }
}

enum Step {
    Done,
    Continue,
}

fn method_names(m: &MethodSet) -> String {
    let names: Vec<&str> = m.iter().map(<&str>::from).collect();
    if names.is_empty() {
        "nothing".into()
    } else {
        names.join(", ")
    }
}

fn protocol(label: &HopLabel) -> impl Fn(russh::Error) -> Error + '_ {
    move |source| Error::Protocol {
        hop: label.clone().into(),
        source: Box::new(source),
    }
}

async fn authenticate(
    handle: &mut SshHandle,
    cfg: &ConnectConfig,
    hop: &HopConfig,
    asker: &mut Asker,
) -> Result<()> {
    let label = asker.label.clone();
    let user = hop.user.clone();
    let mut st = match handle
        .authenticate_none(user.clone())
        .await
        .map_err(protocol(&label))?
    {
        AuthResult::Success => return Ok(()),
        AuthResult::Failure {
            remaining_methods, ..
        } => AuthState {
            remaining: remaining_methods,
            tried: Vec::new(),
        },
    };

    if hop.methods.agent
        && st.offers(MethodKind::PublicKey)
        && let Step::Done = auth_agent(handle, cfg, &user, &mut st).await?
    {
        return Ok(());
    }
    if hop.methods.key_files {
        for path in &hop.identity_files {
            if !st.offers(MethodKind::PublicKey) {
                break;
            }
            if let Step::Done = auth_key_file(handle, &user, path, asker, &mut st).await? {
                return Ok(());
            }
        }
    }
    if hop.methods.password
        && st.offers(MethodKind::Password)
        && let Step::Done = auth_password(handle, &user, asker, &mut st).await?
    {
        return Ok(());
    }
    if hop.methods.keyboard_interactive
        && st.offers(MethodKind::KeyboardInteractive)
        && let Step::Done = auth_kbd(handle, &user, asker, &mut st).await?
    {
        return Ok(());
    }
    Err(Error::AuthFailed {
        hop: label.into(),
        tried: if st.tried.is_empty() {
            "nothing usable".into()
        } else {
            st.tried.join(", ")
        },
        remaining: method_names(&st.remaining),
    })
}

type DynAgent = AgentClient<Box<dyn AgentStream + Send + Unpin + 'static>>;

async fn agent_client(src: &AgentSource) -> Option<DynAgent> {
    match src {
        AgentSource::Disabled => None,
        #[cfg(unix)]
        AgentSource::Env => {
            let path = std::env::var_os("SSH_AUTH_SOCK")?;
            AgentClient::connect_uds(path)
                .await
                .ok()
                .map(|a| a.dynamic())
        }
        #[cfg(unix)]
        AgentSource::Path(p) => AgentClient::connect_uds(p).await.ok().map(|a| a.dynamic()),
        #[cfg(windows)]
        AgentSource::Env => {
            if let Ok(a) = AgentClient::connect_named_pipe(r"\\.\pipe\openssh-ssh-agent").await {
                return Some(a.dynamic());
            }
            AgentClient::connect_pageant()
                .await
                .ok()
                .map(|a| a.dynamic())
        }
        #[cfg(windows)]
        AgentSource::Path(p) => AgentClient::connect_named_pipe(p)
            .await
            .ok()
            .map(|a| a.dynamic()),
        #[cfg(not(any(unix, windows)))]
        _ => None,
    }
}

async fn rsa_hash(handle: &SshHandle, alg: &Algorithm) -> Option<HashAlg> {
    if !matches!(alg, Algorithm::Rsa { .. }) {
        return None;
    }
    match handle.best_supported_rsa_hash().await {
        Ok(Some(h)) => h,
        // No server-sig-algs: assume a modern server rather than fall back to SHA-1.
        _ => Some(HashAlg::Sha256),
    }
}

async fn auth_agent(
    handle: &mut SshHandle,
    cfg: &ConnectConfig,
    user: &str,
    st: &mut AuthState,
) -> Result<Step> {
    let Some(mut agent) = agent_client(&cfg.agent).await else {
        return Ok(Step::Continue);
    };
    let Ok(ids) = agent.request_identities().await else {
        st.tried.push("agent (unavailable)".into());
        return Ok(Step::Continue);
    };
    if ids.is_empty() {
        return Ok(Step::Continue);
    }
    st.tried.push("agent".into());
    for id in ids.into_iter().take(cfg.max_agent_identities) {
        if !st.offers(MethodKind::PublicKey) {
            break;
        }
        let alg = id.public_key().algorithm();
        let hash = rsa_hash(handle, &alg).await;
        let res = match id {
            AgentIdentity::PublicKey { key, .. } => {
                handle
                    .authenticate_publickey_with(user.to_string(), key, hash, &mut agent)
                    .await
            }
            AgentIdentity::Certificate { certificate, .. } => {
                handle
                    .authenticate_certificate_with(user.to_string(), certificate, hash, &mut agent)
                    .await
            }
        };
        match res {
            Ok(AuthResult::Success) => return Ok(Step::Done),
            Ok(AuthResult::Failure {
                remaining_methods,
                partial_success,
            }) => {
                st.failed(remaining_methods, partial_success);
                if partial_success {
                    break;
                }
            }
            // The agent declined to sign (locked, confirmation refused, key gone): try the next identity.
            Err(_) => continue,
        }
    }
    Ok(Step::Continue)
}

fn read_key_file(path: &Path) -> std::io::Result<Zeroizing<String>> {
    let meta = std::fs::metadata(path)?;
    if !meta.is_file() || meta.len() > MAX_KEY_FILE_BYTES {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            "not a key file",
        ));
    }
    let bytes = Zeroizing::new(std::fs::read(path)?);
    std::str::from_utf8(&bytes)
        .map(|s| Zeroizing::new(s.to_string()))
        .map_err(|_| std::io::Error::new(std::io::ErrorKind::InvalidData, "not UTF-8"))
}

fn display_name(path: &Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.display().to_string())
}

async fn auth_key_file(
    handle: &mut SshHandle,
    user: &str,
    path: &Path,
    asker: &mut Asker,
    st: &mut AuthState,
) -> Result<Step> {
    let Ok(text) = read_key_file(path) else {
        // Missing or unreadable key files are skipped, as OpenSSH does for default identities.
        return Ok(Step::Continue);
    };
    let key: PrivateKey = match russh::keys::decode_secret_key(&text, None) {
        Ok(k) => k,
        Err(russh::keys::Error::KeyIsEncrypted) => {
            let fingerprint = PrivateKey::from_openssh(text.as_bytes())
                .ok()
                .map(|k| k.public_key().fingerprint(HashAlg::Sha256).to_string());
            loop {
                let kind = PromptKind::KeyPassphrase {
                    path: path.to_path_buf(),
                    fingerprint: fingerprint.clone(),
                };
                let pass = match asker.ask(kind, true).await {
                    Answer::Secret(s) => s,
                    _ => {
                        return Err(Error::Cancelled {
                            hop: asker.label.clone().into(),
                        });
                    }
                };
                match russh::keys::decode_secret_key(&text, Some(pass.expose())) {
                    Ok(k) => break k,
                    Err(_) => {
                        drop(pass);
                        if asker.may_retry(PromptKindTag::KeyPassphrase, Some(path)) {
                            continue;
                        }
                        return Err(Error::WrongPassphrase {
                            hop: asker.label.clone().into(),
                            path: display_name(path),
                        });
                    }
                }
            }
        }
        Err(_) => {
            st.tried
                .push(format!("key {} (unsupported format)", display_name(path)));
            return Ok(Step::Continue);
        }
    };
    let key = Arc::new(key);
    st.tried.push(format!("key {}", display_name(path)));

    // `<key>-cert.pub` next to the key, as OpenSSH does.
    let mut cert_path = path.as_os_str().to_owned();
    cert_path.push("-cert.pub");
    if let Ok(cert) = russh::keys::load_openssh_certificate(&cert_path) {
        match handle
            .authenticate_openssh_cert(user.to_string(), key.clone(), cert)
            .await
            .map_err(protocol(&asker.label))?
        {
            AuthResult::Success => return Ok(Step::Done),
            AuthResult::Failure {
                remaining_methods,
                partial_success,
            } => {
                st.failed(remaining_methods, partial_success);
                if partial_success || !st.offers(MethodKind::PublicKey) {
                    return Ok(Step::Continue);
                }
            }
        }
    }

    let hash = rsa_hash(handle, &key.algorithm()).await;
    match handle
        .authenticate_publickey(user.to_string(), PrivateKeyWithHashAlg::new(key, hash))
        .await
        .map_err(protocol(&asker.label))?
    {
        AuthResult::Success => Ok(Step::Done),
        AuthResult::Failure {
            remaining_methods,
            partial_success,
        } => {
            st.failed(remaining_methods, partial_success);
            Ok(Step::Continue)
        }
    }
}

async fn auth_password(
    handle: &mut SshHandle,
    user: &str,
    asker: &mut Asker,
    st: &mut AuthState,
) -> Result<Step> {
    st.tried.push("password".into());
    loop {
        let secret = match asker.ask(PromptKind::Password, true).await {
            Answer::Secret(s) => s,
            _ => {
                return Err(Error::Cancelled {
                    hop: asker.label.clone().into(),
                });
            }
        };
        let res = handle
            .authenticate_password(user.to_string(), secret.expose().to_string())
            .await
            .map_err(protocol(&asker.label))?;
        drop(secret);
        match res {
            AuthResult::Success => return Ok(Step::Done),
            AuthResult::Failure {
                remaining_methods,
                partial_success,
            } => {
                st.failed(remaining_methods, partial_success);
                // Never re-send automatically; only a fresh answer, and only if the broker opted in.
                if partial_success
                    || !st.offers(MethodKind::Password)
                    || !asker.may_retry(PromptKindTag::Password, None)
                {
                    return Ok(Step::Continue);
                }
            }
        }
    }
}

async fn auth_kbd(
    handle: &mut SshHandle,
    user: &str,
    asker: &mut Asker,
    st: &mut AuthState,
) -> Result<Step> {
    st.tried.push("keyboard-interactive".into());
    loop {
        let mut resp = handle
            .authenticate_keyboard_interactive_start(user.to_string(), None)
            .await
            .map_err(protocol(&asker.label))?;
        let mut first_round = true;
        let mut rounds = 0usize;
        let failed = loop {
            rounds += 1;
            if rounds > MAX_KBD_ROUNDS {
                return Err(Error::AuthFailed {
                    hop: asker.label.clone().into(),
                    tried: st.tried.join(", "),
                    remaining: "the server kept asking keyboard-interactive questions".into(),
                });
            }
            match resp {
                KeyboardInteractiveAuthResponse::Success => return Ok(Step::Done),
                KeyboardInteractiveAuthResponse::Failure {
                    remaining_methods,
                    partial_success,
                } => break (remaining_methods, partial_success),
                KeyboardInteractiveAuthResponse::InfoRequest {
                    name,
                    instructions,
                    prompts,
                } => {
                    let answers: Vec<String> = if prompts.is_empty() {
                        // An empty round needs no user input (OpenSSH answers it silently too).
                        Vec::new()
                    } else {
                        let kind = PromptKind::KeyboardInteractive {
                            name: Unverified::new(&name),
                            instructions: Unverified::new(&instructions),
                            prompts: prompts
                                .iter()
                                .map(|p| KbdPrompt {
                                    text: Unverified::new(&p.prompt),
                                    echo: p.echo,
                                })
                                .collect(),
                        };
                        match asker.ask(kind, first_round).await {
                            Answer::Responses(r) if r.len() == prompts.len() => {
                                r.iter().map(|s| s.expose().to_string()).collect()
                            }
                            _ => {
                                return Err(Error::Cancelled {
                                    hop: asker.label.clone().into(),
                                });
                            }
                        }
                    };
                    first_round = false;
                    resp = handle
                        .authenticate_keyboard_interactive_respond(answers)
                        .await
                        .map_err(protocol(&asker.label))?;
                }
            }
        };
        let (remaining, partial) = failed;
        st.failed(remaining, partial);
        if partial
            || !st.offers(MethodKind::KeyboardInteractive)
            || !asker.may_retry(PromptKindTag::KeyboardInteractive, None)
        {
            return Ok(Step::Continue);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn host_key_preference_puts_known_first_and_drops_sha1_rsa() {
        let def = host_key_preference(&[]);
        assert_eq!(def[0], Algorithm::Ed25519);
        assert!(!def.contains(&Algorithm::Rsa { hash: None }));
        let rsa_known = host_key_preference(&[Algorithm::Rsa { hash: None }]);
        assert_eq!(
            rsa_known[0],
            Algorithm::Rsa {
                hash: Some(HashAlg::Sha512)
            }
        );
        assert_eq!(rsa_known.len(), HOST_KEY_ALGS.len());
    }

    #[tokio::test(start_paused = true)]
    async fn timeout_pauses_while_prompting() {
        let gate = PromptGate::new();
        let g2 = gate.clone();
        // The work takes 10 s, 8 s of which are a "prompt"; the limit is 5 s. It must not time out.
        let work = async move {
            tokio::time::sleep(Duration::from_secs(1)).await;
            g2.0.send_replace(true);
            tokio::time::sleep(Duration::from_secs(8)).await;
            g2.0.send_replace(false);
            tokio::time::sleep(Duration::from_secs(1)).await;
            42
        };
        assert_eq!(gate.timeout(Duration::from_secs(5), work).await, Some(42));
        // Without a prompt it does time out.
        let slow = tokio::time::sleep(Duration::from_secs(10));
        assert_eq!(gate.timeout(Duration::from_secs(5), slow).await, None);
    }
}
