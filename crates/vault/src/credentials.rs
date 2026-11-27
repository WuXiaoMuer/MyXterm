//! Named, reusable credentials (VAULT-101).
//!
//! Storage is split (Fable DES-005 B1):
//! - **The keychain item is authoritative.** Its value is a small versioned record: kind, user name, host scope and
//!   the secret ([`Record`] encoding below). Release decisions ([`CredentialStore::allows_host`],
//!   [`CredentialStore::release_for_host`]) read the scope from there, never from a file.
//! - **`credentials.toml` is a non-authoritative index**: id, label, kind and the presence flag, so lists and pickers
//!   can be drawn without reading the keychain (no access prompts on listing). It never holds a secret, a user name or
//!   a host. Atomic write, previous version kept as `.bak`, mode 0600 on Unix, `deny_unknown_fields`.
//!
//! If the index and the record disagree (kind or provider), nothing is released ([`Error::Inconsistent`]).
//!
//! A credential may instead name an external source ([`ExternalRef`]: 1Password, Bitwarden, KeePassXC, VAULT-102).
//! Its record then holds the reference and the scope but no secret, and the index only the provider name. The secret
//! is fetched by [`CredentialStore::release_for_host`] after the scope check, never cached, and a provider failure
//! is an error (there is no other secret to fall back to).
//!
//! A credential whose secret a server rejected (askpass saw a second password prompt, Fable DES-005 B3) can be marked
//! with [`CredentialStore::mark_rejected`]; it is then not auto-released by any connection until it is rotated or
//! the user confirms it ([`CredentialStore::confirm`]). The mark lives in memory only.

use crate::external::{BitwardenField, ExternalRef, FetchContext, ProviderKind, Providers};
use crate::{Error, Result, Secret, SecretStore, check_id};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use zeroize::Zeroizing;

/// What the secret is used for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    /// An SSH (or other login) password.
    #[default]
    Password,
    /// The passphrase of a private key file.
    KeyPassphrase,
}

/// The full view of a credential: index fields plus the scope read from the keychain record. No secret.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Credential {
    /// Stable id, assigned by [`CredentialStore::add`]; also the keychain account name.
    pub id: String,
    pub label: String,
    pub username: Option<String>,
    pub kind: Kind,
    /// Host patterns (`*` is the only wildcard, matched ASCII case-insensitively) the secret may be sent to.
    /// Empty = any host (a deliberate, labelled choice in the UI, never the default there).
    pub hosts: Vec<String>,
    /// "Confirm with Touch ID before use": enforced by an app-level LocalAuthentication gate (not implemented yet),
    /// not by a keychain access-control list (that needs a signed build, Fable DES-005 B5).
    pub require_presence: bool,
    /// Where the secret lives when it isn't in the keychain record (fetched at release time, never cached).
    pub source: Option<ExternalRef>,
}

impl Credential {
    /// A new credential (id assigned by [`CredentialStore::add`]).
    pub fn new(label: &str, kind: Kind) -> Credential {
        Credential {
            id: String::new(),
            label: label.to_string(),
            username: None,
            kind,
            hosts: Vec::new(),
            require_presence: false,
            source: None,
        }
    }

    /// Whether `host` is inside this credential's scope. An empty `hosts` list allows any host.
    pub fn allows_host(&self, host: &str) -> bool {
        scope_allows(&self.hosts, host)
    }

    fn index_entry(&self) -> IndexEntry {
        IndexEntry {
            id: self.id.clone(),
            label: self.label.clone(),
            kind: self.kind,
            require_presence: self.require_presence,
            provider: self.source.as_ref().map(ExternalRef::kind),
        }
    }

    fn validate(&self) -> Result<()> {
        self.index_entry().validate()?;
        if let Some(u) = &self.username
            && !text_ok(u, MAX_USERNAME)
        {
            return Err(Error::Invalid(format!(
                "user name must be 1-{MAX_USERNAME} characters without control characters"
            )));
        }
        if self.hosts.len() > MAX_HOSTS {
            return Err(Error::Invalid(format!("at most {MAX_HOSTS} host patterns")));
        }
        for p in &self.hosts {
            if !valid_pattern(p) {
                return Err(Error::Invalid(format!(
                    "host pattern `{}` must be 1-255 characters of letters, digits, . - _ : [ ] % and *",
                    p.escape_debug()
                )));
            }
        }
        if let Some(src) = &self.source {
            src.validate_syntax()?;
        }
        Ok(())
    }
}

/// One row of `credentials.toml`: what lists and pickers show. Not authoritative for anything security-relevant.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct IndexEntry {
    pub id: String,
    pub label: String,
    #[serde(default)]
    pub kind: Kind,
    #[serde(default)]
    pub require_presence: bool,
    /// Display hint only: the password manager that holds the secret (the reference itself is in the keychain).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub provider: Option<ProviderKind>,
}

impl IndexEntry {
    fn validate(&self) -> Result<()> {
        check_id(&self.id)?;
        if !text_ok(&self.label, MAX_LABEL) {
            return Err(Error::Invalid(format!(
                "label must be 1-{MAX_LABEL} characters without control characters"
            )));
        }
        Ok(())
    }
}

/// What [`CredentialStore::release_for_host`] hands out: the user name from the keychain record and the secret.
#[derive(Debug)]
pub struct Release {
    pub username: Option<String>,
    pub secret: Secret,
}

const MAX_LABEL: usize = 128;
const MAX_USERNAME: usize = 256;
const MAX_HOSTS: usize = 64;
const MAX_PATTERN: usize = 255;
/// Largest secret a credential may hold (passwords and passphrases are far smaller; OpenSSH's askpass reader keeps
/// at most 1023 bytes anyway).
pub const MAX_SECRET: usize = 1024;
/// Largest encoded record (secret + scope). Windows Credential Manager blobs are limited to 2560 bytes
/// (`CRED_MAX_CREDENTIAL_BLOB_SIZE`); the same limit applies on every OS so behaviour doesn't differ.
pub const MAX_RECORD: usize = 2560;

fn text_ok(s: &str, max: usize) -> bool {
    !s.trim().is_empty() && s.chars().count() <= max && !s.chars().any(char::is_control)
}

fn valid_pattern(p: &str) -> bool {
    !p.is_empty()
        && p.len() <= MAX_PATTERN
        && p.bytes().all(|b| {
            b.is_ascii_alphanumeric()
                || matches!(b, b'.' | b'-' | b'_' | b':' | b'[' | b']' | b'%' | b'*')
        })
}

fn scope_allows(hosts: &[String], host: &str) -> bool {
    hosts.is_empty() || hosts.iter().any(|p| host_matches(p, host))
}

fn check_credential_secret(secret: &Secret) -> Result<()> {
    if secret.is_empty() {
        Err(Error::Invalid("the secret is empty".into()))
    } else if secret.len() > MAX_SECRET {
        Err(Error::Invalid(format!(
            "the secret is longer than {MAX_SECRET} bytes"
        )))
    } else {
        Ok(())
    }
}

/// Glob match with `*` (any run of characters, including none and dots) as the only wildcard; ASCII
/// case-insensitive. `*.example.com` matches `a.example.com` and `a.b.example.com` but not `example.com`.
pub fn host_matches(pattern: &str, host: &str) -> bool {
    let p = pattern.as_bytes();
    let h = host.as_bytes();
    // Iterative glob with a single backtrack point: O(len(p) * len(h)) worst case, no recursion.
    let (mut pi, mut hi) = (0usize, 0usize);
    let mut star: Option<(usize, usize)> = None;
    while hi < h.len() {
        if pi < p.len() && p[pi] == b'*' {
            star = Some((pi, hi));
            pi += 1;
        } else if pi < p.len() && p[pi].eq_ignore_ascii_case(&h[hi]) {
            pi += 1;
            hi += 1;
        } else if let Some((sp, sh)) = star {
            pi = sp + 1;
            hi = sh + 1;
            star = Some((sp, sh + 1));
        } else {
            return false;
        }
    }
    p[pi..].iter().all(|&b| b == b'*')
}

/// The keychain item value: `"MXK" 0x01 | kind u8 | has_user u8 [| u16 len | user] | u16 n | (u16 len | host)* |
/// u32 len | secret`, all integers big-endian, nothing after the secret. Built and parsed in zeroizing buffers.
///
/// Version 2 (`"MXK" 0x02`, only written for credentials with an external source) inserts the source after the hosts:
/// `source u8` (0 none, 1 1Password, 2 Bitwarden, 3 KeePassXC) followed by its fields: 1Password `u16 len | ref`;
/// Bitwarden `u16 len | id | field u8` (0 = password); KeePassXC `u16 len | database path | u16 len | entry path`.
/// With a source, the secret length is 0.
struct Record {
    kind: Kind,
    username: Option<String>,
    hosts: Vec<String>,
    source: Option<ExternalRef>,
    secret: Secret,
}

const RECORD_MAGIC: &[u8; 4] = b"MXK\x01";
const RECORD_MAGIC_V2: &[u8; 4] = b"MXK\x02";

fn push_text(out: &mut Vec<u8>, s: &str) {
    out.extend_from_slice(&(s.len() as u16).to_be_bytes());
    out.extend_from_slice(s.as_bytes());
}

impl Record {
    fn encode(&self) -> Secret {
        let mut out = Zeroizing::new(Vec::with_capacity(
            64 + self.secret.len() + self.hosts.iter().map(|h| h.len() + 2).sum::<usize>(),
        ));
        out.extend_from_slice(if self.source.is_some() {
            RECORD_MAGIC_V2
        } else {
            RECORD_MAGIC
        });
        out.push(match self.kind {
            Kind::Password => 0,
            Kind::KeyPassphrase => 1,
        });
        match &self.username {
            Some(u) => {
                out.push(1);
                out.extend_from_slice(&(u.len() as u16).to_be_bytes());
                out.extend_from_slice(u.as_bytes());
            }
            None => out.push(0),
        }
        out.extend_from_slice(&(self.hosts.len() as u16).to_be_bytes());
        for h in &self.hosts {
            out.extend_from_slice(&(h.len() as u16).to_be_bytes());
            out.extend_from_slice(h.as_bytes());
        }
        if let Some(src) = &self.source {
            out.push(src.kind().tag());
            match src {
                ExternalRef::OnePassword { item_ref } => push_text(&mut out, item_ref),
                ExternalRef::Bitwarden { item_id, field } => {
                    push_text(&mut out, item_id);
                    out.push(match field {
                        BitwardenField::Password => 0,
                    });
                }
                ExternalRef::KeePassXc {
                    database_path,
                    entry_path,
                } => {
                    // Validated as UTF-8 before a record is ever built.
                    push_text(&mut out, database_path.to_str().unwrap_or_default());
                    push_text(&mut out, entry_path);
                }
            }
        }
        out.extend_from_slice(&(self.secret.len() as u32).to_be_bytes());
        out.extend_from_slice(self.secret.expose());
        Secret::from_slice(&out)
    }

    /// [`Record::encode`], refusing records over [`MAX_RECORD`].
    fn encode_checked(&self) -> Result<Secret> {
        let blob = self.encode();
        if blob.len() > MAX_RECORD {
            return Err(Error::Invalid(format!(
                "secret plus host scope is {} bytes; at most {MAX_RECORD} fit in one OS credential",
                blob.len()
            )));
        }
        Ok(blob)
    }

    fn decode(id: &str, blob: &Secret) -> Result<Record> {
        let bad = |what: &str| {
            Error::Backend(format!("keychain record for `{id}` is malformed ({what})"))
        };
        let mut r = Reader(blob.expose());
        let v2 = match r.take(4).ok_or_else(|| bad("short"))? {
            m if m == RECORD_MAGIC => false,
            m if m == RECORD_MAGIC_V2 => true,
            _ => return Err(bad("unknown format or version")),
        };
        let kind = match r.u8().ok_or_else(|| bad("short"))? {
            0 => Kind::Password,
            1 => Kind::KeyPassphrase,
            _ => return Err(bad("kind")),
        };
        let text = |r: &mut Reader<'_>| -> Result<String> {
            let n = r.u16().ok_or_else(|| bad("short"))? as usize;
            let b = r.take(n).ok_or_else(|| bad("short"))?;
            String::from_utf8(b.to_vec()).map_err(|_| bad("utf-8"))
        };
        let username = match r.u8().ok_or_else(|| bad("short"))? {
            0 => None,
            1 => Some(text(&mut r)?),
            _ => return Err(bad("user flag")),
        };
        let n = r.u16().ok_or_else(|| bad("short"))? as usize;
        if n > MAX_HOSTS {
            return Err(bad("too many hosts"));
        }
        let mut hosts = Vec::with_capacity(n);
        for _ in 0..n {
            hosts.push(text(&mut r)?);
        }
        let source = if v2 {
            match r.u8().ok_or_else(|| bad("short"))? {
                0 => None,
                1 => Some(ExternalRef::OnePassword {
                    item_ref: text(&mut r)?,
                }),
                2 => {
                    let item_id = text(&mut r)?;
                    let field = match r.u8().ok_or_else(|| bad("short"))? {
                        0 => BitwardenField::Password,
                        _ => return Err(bad("bitwarden field")),
                    };
                    Some(ExternalRef::Bitwarden { item_id, field })
                }
                3 => {
                    let database_path = PathBuf::from(text(&mut r)?);
                    let entry_path = text(&mut r)?;
                    Some(ExternalRef::KeePassXc {
                        database_path,
                        entry_path,
                    })
                }
                _ => return Err(bad("source")),
            }
        } else {
            None
        };
        let len = r.u32().ok_or_else(|| bad("short"))? as usize;
        let len_ok = if source.is_some() {
            len == 0
        } else {
            len > 0 && len <= MAX_SECRET
        };
        if !len_ok {
            return Err(bad("secret length"));
        }
        let secret = Secret::from_slice(r.take(len).ok_or_else(|| bad("short"))?);
        if !r.0.is_empty() {
            return Err(bad("trailing data"));
        }
        let rec = Record {
            kind,
            username,
            hosts,
            source,
            secret,
        };
        // The record is authoritative, so it gets the same validation as user input (source: syntax only).
        let mut probe = Credential::new("x", rec.kind);
        probe.id = id.to_string();
        probe.username = rec.username.clone();
        probe.hosts = rec.hosts.clone();
        probe.source = rec.source.clone();
        probe.validate().map_err(|_| bad("invalid scope"))?;
        Ok(rec)
    }
}

struct Reader<'a>(&'a [u8]);

impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        if self.0.len() < n {
            return None;
        }
        let (a, b) = self.0.split_at(n);
        self.0 = b;
        Some(a)
    }
    fn u8(&mut self) -> Option<u8> {
        self.take(1).map(|b| b[0])
    }
    fn u16(&mut self) -> Option<u16> {
        self.take(2).map(|b| u16::from_be_bytes([b[0], b[1]]))
    }
    fn u32(&mut self) -> Option<u32> {
        self.take(4)
            .map(|b| u32::from_be_bytes([b[0], b[1], b[2], b[3]]))
    }
}

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct File {
    #[serde(default)]
    version: u32,
    #[serde(default, rename = "credential")]
    credentials: Vec<IndexEntry>,
}

const FILE_VERSION: u32 = 1;
/// Hard caps (bounded everything): the index is small, so these are generous.
const MAX_FILE_BYTES: u64 = 8 * 1024 * 1024;
const MAX_CREDENTIALS: usize = 10_000;

/// Named credentials: index in `credentials.toml`, records (scope + secret) in `S`.
pub struct CredentialStore<S: SecretStore> {
    path: PathBuf,
    index: Vec<IndexEntry>,
    secrets: S,
    rejected: HashSet<String>,
    providers: Arc<Providers>,
}

impl<S: SecretStore> std::fmt::Debug for CredentialStore<S> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CredentialStore")
            .field("path", &self.path)
            .field("index", &self.index)
            .finish_non_exhaustive()
    }
}

fn new_id() -> Result<String> {
    let mut bytes = [0u8; 8];
    getrandom::fill(&mut bytes).map_err(|e| Error::Backend(format!("random id: {e}")))?;
    let mut id = String::from("c-");
    for b in bytes {
        id.push_str(&format!("{b:02x}"));
    }
    Ok(id)
}

impl<S: SecretStore> CredentialStore<S> {
    /// Loads the index at `path` (no keychain access); a missing file is an empty store. A damaged file is an error
    /// and is never overwritten.
    pub fn load(path: impl Into<PathBuf>, secrets: S) -> Result<CredentialStore<S>> {
        let path = path.into();
        let index = match std::fs::File::open(&path) {
            Ok(f) => {
                let mut text = String::new();
                f.take(MAX_FILE_BYTES + 1)
                    .read_to_string(&mut text)
                    .map_err(|e| Error::Io(path.clone(), e))?;
                if text.len() as u64 > MAX_FILE_BYTES {
                    return Err(Error::Parse(
                        path,
                        format!("file is larger than {MAX_FILE_BYTES} bytes"),
                    ));
                }
                let file: File =
                    toml::from_str(&text).map_err(|e| Error::Parse(path.clone(), e.to_string()))?;
                if file.version > FILE_VERSION {
                    return Err(Error::Parse(
                        path,
                        format!(
                            "file version {} is newer than this MyXterm supports ({FILE_VERSION})",
                            file.version
                        ),
                    ));
                }
                if file.credentials.len() > MAX_CREDENTIALS {
                    return Err(Error::Parse(
                        path,
                        format!("more than {MAX_CREDENTIALS} credentials"),
                    ));
                }
                let mut seen = HashSet::new();
                for c in &file.credentials {
                    c.validate()
                        .map_err(|e| Error::Parse(path.clone(), e.to_string()))?;
                    if !seen.insert(c.id.as_str()) {
                        return Err(Error::Parse(
                            path,
                            format!("duplicate credential id `{}`", c.id),
                        ));
                    }
                }
                file.credentials
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Vec::new(),
            Err(e) => return Err(Error::Io(path, e)),
        };
        Ok(CredentialStore {
            path,
            index,
            secrets,
            rejected: HashSet::new(),
            providers: Arc::new(Providers::system()),
        })
    }

    /// Replaces the external providers (tests, or a policy that pins executables). Default: [`Providers::system`].
    pub fn with_providers(mut self, providers: Arc<Providers>) -> CredentialStore<S> {
        self.providers = providers;
        self
    }

    /// The external providers, e.g. for the UI's Test button.
    pub fn providers(&self) -> &Arc<Providers> {
        &self.providers
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// The index, for lists and pickers. Never touches the keychain.
    pub fn list(&self) -> &[IndexEntry] {
        &self.index
    }

    /// One index row. Never touches the keychain.
    pub fn get(&self, id: &str) -> Option<&IndexEntry> {
        self.index.iter().find(|c| c.id == id)
    }

    pub fn secrets(&self) -> &S {
        &self.secrets
    }

    fn record(&self, id: &str) -> Result<(IndexEntry, Record)> {
        let entry = self
            .get(id)
            .cloned()
            .ok_or_else(|| Error::NotFound(id.to_string()))?;
        let blob = self
            .secrets
            .get(id)?
            .ok_or_else(|| Error::MissingSecret(id.to_string()))?;
        let rec = Record::decode(id, &blob)?;
        if rec.kind != entry.kind || rec.source.as_ref().map(ExternalRef::kind) != entry.provider {
            return Err(Error::Inconsistent(id.to_string()));
        }
        Ok((entry, rec))
    }

    /// The full credential (index fields plus the scope from the keychain record). Reads the keychain; the secret
    /// is decoded and wiped, never returned.
    pub fn details(&self, id: &str) -> Result<Credential> {
        let (e, rec) = self.record(id)?;
        Ok(Credential {
            id: e.id,
            label: e.label,
            username: rec.username,
            kind: rec.kind,
            hosts: rec.hosts,
            require_presence: e.require_presence,
            source: rec.source,
        })
    }

    /// Whether credential `id` may be sent to `host`, judged by the scope in the keychain record (never by a file).
    /// Unknown ids are `Ok(false)`.
    pub fn allows_host(&self, id: &str, host: &str) -> Result<bool> {
        if self.get(id).is_none() {
            return Ok(false);
        }
        let (_, rec) = self.record(id)?;
        Ok(scope_allows(&rec.hosts, host))
    }

    /// The secret, without any host check (e.g. a key passphrase, which never leaves the machine). Use
    /// [`CredentialStore::release_for_host`] for anything sent to a server. An external source is fetched with the
    /// default [`FetchContext`] (no unlock prompt, so KeePassXC fails with [`Error::Locked`]); see
    /// [`CredentialStore::secret_with`].
    pub fn secret(&self, id: &str) -> Result<Secret> {
        self.secret_with(id, &FetchContext::default())
    }

    /// [`CredentialStore::secret`] with a fetch context (timeout, cancel, unlock prompt) for external sources.
    pub fn secret_with(&self, id: &str, ctx: &FetchContext<'_>) -> Result<Secret> {
        let (_, rec) = self.record(id)?;
        self.resolve(rec, ctx)
    }

    /// The user name and secret for an automatic release to `host`. Refused when the host is outside the keychain
    /// record's scope, when the credential is marked rejected, or when index and record disagree.
    /// The caller still enforces `require_presence` (app-level gate) and the askpass prompt checks.
    /// See [`CredentialStore::release_for_host_with`] for external sources that need an unlock prompt.
    pub fn release_for_host(&self, id: &str, host: &str) -> Result<Release> {
        self.release_for_host_with(id, host, &FetchContext::default())
    }

    /// [`CredentialStore::release_for_host`] with a fetch context. The scope is checked first; only then is an
    /// external provider asked. A provider failure is an error, never a fallback to another secret.
    pub fn release_for_host_with(
        &self,
        id: &str,
        host: &str,
        ctx: &FetchContext<'_>,
    ) -> Result<Release> {
        if self.rejected.contains(id) {
            return Err(Error::Rejected(id.to_string()));
        }
        let (_, rec) = self.record(id)?;
        if !scope_allows(&rec.hosts, host) {
            return Err(Error::HostNotAllowed {
                id: id.to_string(),
                host: host.to_string(),
            });
        }
        let username = rec.username.clone();
        let secret = self.resolve(rec, ctx)?;
        Ok(Release { username, secret })
    }

    /// The record's own secret, or the external one fetched now (checked like a stored secret).
    fn resolve(&self, rec: Record, ctx: &FetchContext<'_>) -> Result<Secret> {
        let Some(src) = &rec.source else {
            return Ok(rec.secret);
        };
        let secret = self.providers.fetch(src, ctx)?;
        check_credential_secret(&secret).map_err(|_| {
            Error::Provider(format!(
                "{} returned a value of {} bytes; a password must be 1-{MAX_SECRET} bytes",
                src.kind(),
                secret.len()
            ))
        })?;
        Ok(secret)
    }

    /// Marks the stored secret as rejected by a server (askpass `Event::Rejected`): no automatic release until
    /// [`CredentialStore::rotate`] or [`CredentialStore::confirm`]. In memory only.
    pub fn mark_rejected(&mut self, id: &str) {
        if self.get(id).is_some() {
            self.rejected.insert(id.to_string());
        }
    }

    pub fn is_rejected(&self, id: &str) -> bool {
        self.rejected.contains(id)
    }

    /// The user confirmed a rejected credential again (a deliberate act in the UI).
    pub fn confirm(&mut self, id: &str) {
        self.rejected.remove(id);
    }

    /// Adds a credential (a fresh id is assigned). The keychain record is written first; if that fails, nothing is
    /// saved. If saving the index then fails, the keychain item is deleted again.
    pub fn add(&mut self, credential: Credential, secret: &Secret) -> Result<String> {
        if credential.source.is_some() {
            return Err(Error::Invalid(
                "this credential's secret lives in a password manager; use add_external".into(),
            ));
        }
        check_credential_secret(secret)?;
        self.insert(credential, Secret::from_slice(secret.expose()))
    }

    /// Adds a credential whose secret lives in an external password manager (`credential.source` must be set and
    /// valid; a KeePassXC database must exist). Nothing is fetched: use the provider's Test first.
    pub fn add_external(&mut self, credential: Credential) -> Result<String> {
        let Some(src) = &credential.source else {
            return Err(Error::Invalid("no external source given".into()));
        };
        src.validate()?;
        self.insert(credential, Secret::new(Vec::new()))
    }

    fn insert(&mut self, mut credential: Credential, secret: Secret) -> Result<String> {
        if self.index.len() >= MAX_CREDENTIALS {
            return Err(Error::Invalid(format!(
                "at most {MAX_CREDENTIALS} credentials"
            )));
        }
        let mut id = new_id()?;
        while self.get(&id).is_some() {
            id = new_id()?;
        }
        credential.id = id.clone();
        credential.validate()?;
        let rec = Record {
            kind: credential.kind,
            username: credential.username.clone(),
            hosts: credential.hosts.clone(),
            source: credential.source.clone(),
            secret,
        };
        self.secrets.set(&id, &rec.encode_checked()?)?;
        self.index.push(credential.index_entry());
        if let Err(e) = self.save() {
            self.index.pop();
            let _ = self.secrets.delete(&id);
            return Err(e);
        }
        Ok(id)
    }

    /// Replaces the secret of credential `id`, keeping its scope (every session referencing it uses the new one on
    /// next connect). Clears a rejected mark.
    pub fn rotate(&mut self, id: &str, secret: &Secret) -> Result<()> {
        check_credential_secret(secret)?;
        let (_, mut rec) = self.record(id)?;
        if let Some(src) = &rec.source {
            return Err(Error::Invalid(format!(
                "this secret lives in {}; change it there",
                src.kind()
            )));
        }
        rec.secret = Secret::from_slice(secret.expose());
        self.secrets.set(id, &rec.encode_checked()?)?;
        self.rejected.remove(id);
        Ok(())
    }

    /// Renames (index only; the keychain is not touched).
    pub fn rename(&mut self, id: &str, label: &str) -> Result<()> {
        let pos = self
            .index
            .iter()
            .position(|c| c.id == id)
            .ok_or_else(|| Error::NotFound(id.to_string()))?;
        let mut entry = self.index[pos].clone();
        entry.label = label.to_string();
        entry.validate()?;
        let old = std::mem::replace(&mut self.index[pos], entry);
        if let Err(e) = self.save() {
            self.index[pos] = old;
            return Err(e);
        }
        Ok(())
    }

    /// Replaces the metadata of credential `id` (the id itself and the secret are kept): label, kind and presence go
    /// to the index, user name and hosts (and kind) to the keychain record. If saving the index fails, the previous
    /// keychain record is restored (best effort).
    pub fn update(&mut self, id: &str, mut credential: Credential) -> Result<()> {
        let pos = self
            .index
            .iter()
            .position(|c| c.id == id)
            .ok_or_else(|| Error::NotFound(id.to_string()))?;
        credential.id = id.to_string();
        credential.validate()?;
        let (_, old_rec) = self.record(id)?;
        let secret = match (&old_rec.source, &credential.source) {
            (_, Some(src)) => {
                src.validate()?;
                Secret::new(Vec::new())
            }
            (None, None) => Secret::from_slice(old_rec.secret.expose()),
            (Some(_), None) => {
                return Err(Error::Invalid(
                    "this credential has no stored secret; create a new credential to keep the secret in the keychain".into(),
                ));
            }
        };
        let new_rec = Record {
            kind: credential.kind,
            username: credential.username.clone(),
            hosts: credential.hosts.clone(),
            source: credential.source.clone(),
            secret,
        };
        self.secrets.set(id, &new_rec.encode_checked()?)?;
        let old = std::mem::replace(&mut self.index[pos], credential.index_entry());
        if let Err(e) = self.save() {
            self.index[pos] = old;
            let _ = self.secrets.set(id, &old_rec.encode());
            return Err(e);
        }
        Ok(())
    }

    /// Deletes the credential and its keychain item. The item goes first: if the keychain refuses, nothing changes.
    /// Returns `false` for an unknown id.
    pub fn delete(&mut self, id: &str) -> Result<bool> {
        let Some(pos) = self.index.iter().position(|c| c.id == id) else {
            return Ok(false);
        };
        self.secrets.delete(id)?;
        self.rejected.remove(id);
        let old = self.index.remove(pos);
        if let Err(e) = self.save() {
            // The secret is already gone; keep the row so the UI shows "missing secret" rather than losing it.
            self.index.insert(pos, old);
            return Err(e);
        }
        Ok(true)
    }

    /// Atomic write: a 0600 temp file in the same directory, fsync, then rename; the previous file is kept as `.bak`.
    pub fn save(&self) -> Result<()> {
        let io = |e| Error::Io(self.path.clone(), e);
        if let Some(dir) = self.path.parent() {
            std::fs::create_dir_all(dir).map_err(io)?;
        }
        let file = File {
            version: FILE_VERSION,
            credentials: self.index.clone(),
        };
        let text = toml::to_string_pretty(&file)
            .map_err(|e| Error::Parse(self.path.clone(), e.to_string()))?;
        let header = "# MyXterm credentials index. Not authoritative: user names, host scopes and secrets are kept in the OS keychain, never here.\n\n";
        let tmp = self.path.with_extension("toml.tmp");
        {
            use std::io::Write;
            let mut opts = std::fs::OpenOptions::new();
            opts.write(true).create(true).truncate(true);
            #[cfg(unix)]
            {
                use std::os::unix::fs::OpenOptionsExt;
                opts.mode(0o600);
            }
            let mut f = opts.open(&tmp).map_err(io)?;
            f.write_all(header.as_bytes()).map_err(io)?;
            f.write_all(text.as_bytes()).map_err(io)?;
            f.sync_all().map_err(io)?;
        }
        if self.path.exists() {
            let _ = std::fs::copy(&self.path, self.path.with_extension("toml.bak"));
        }
        std::fs::rename(&tmp, &self.path).map_err(io)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::MemoryStore;
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

    fn tmp(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("myxterm-vault-test-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir.join("credentials.toml")
    }

    fn sample() -> Credential {
        let mut c = Credential::new("Lab admin", Kind::Password);
        c.username = Some("labadmin".into());
        c.hosts = vec!["*.lab.example".into(), "10.0.0.*".into()];
        c.require_presence = true;
        c
    }

    /// A store that counts reads and can fail writes (keychain locked / access denied).
    #[derive(Default)]
    struct TestStore {
        fail_set: AtomicBool,
        gets: AtomicUsize,
        inner: MemoryStore,
    }

    impl SecretStore for TestStore {
        fn get(&self, id: &str) -> Result<Option<Secret>> {
            self.gets.fetch_add(1, Ordering::SeqCst);
            self.inner.get(id)
        }
        fn set(&self, id: &str, secret: &Secret) -> Result<()> {
            if self.fail_set.load(Ordering::SeqCst) {
                Err(Error::Backend("keychain locked".into()))
            } else {
                self.inner.set(id, secret)
            }
        }
        fn delete(&self, id: &str) -> Result<bool> {
            self.inner.delete(id)
        }
    }

    #[test]
    fn round_trip_index_in_file_scope_in_keychain() {
        let p = tmp("roundtrip");
        let store = TestStore::default();
        let mut s = CredentialStore::load(&p, &store).expect("load");
        assert!(s.list().is_empty());
        let id = s
            .add(sample(), &Secret::from_slice(b"s3cr3t-value-123"))
            .expect("add");
        let id2 = s
            .add(
                Credential::new("Deploy key", Kind::KeyPassphrase),
                &Secret::from_slice(b"passphrase-xyz"),
            )
            .expect("add 2");

        // Reload + list never touches the keychain.
        store.gets.store(0, Ordering::SeqCst);
        let s2 = CredentialStore::load(&p, &store).expect("reload");
        assert_eq!(s2.list().len(), 2);
        let e = s2.get(&id).expect("present");
        assert_eq!(e.label, "Lab admin");
        assert_eq!(e.kind, Kind::Password);
        assert!(e.require_presence);
        assert_eq!(s2.get(&id2).expect("present").kind, Kind::KeyPassphrase);
        assert_eq!(
            store.gets.load(Ordering::SeqCst),
            0,
            "listing read the keychain"
        );

        let c = s2.details(&id).expect("details");
        assert_eq!(c.username.as_deref(), Some("labadmin"));
        assert_eq!(c.hosts, vec!["*.lab.example", "10.0.0.*"]);
        assert!(c.require_presence);
        assert_eq!(
            s2.secret(&id).expect("secret").expose(),
            b"s3cr3t-value-123"
        );

        // The file holds the index only: no secret, user name or host.
        let text = std::fs::read_to_string(&p).expect("read");
        assert!(text.starts_with("# MyXterm credentials index"));
        for needle in [
            "s3cr3t-value-123",
            "passphrase-xyz",
            "labadmin",
            "lab.example",
            "10.0.0",
        ] {
            assert!(!text.contains(needle), "{needle} leaked into the index");
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(&p).expect("meta").permissions().mode();
            assert_eq!(mode & 0o777, 0o600);
        }
    }

    #[test]
    fn scope_fields_in_the_file_are_rejected_not_trusted() {
        let p = tmp("forged");
        std::fs::create_dir_all(p.parent().expect("parent")).expect("mkdir");
        for forged in [
            "[[credential]]\nid = \"c-1\"\nlabel = \"x\"\nhosts = [\"*\"]\n",
            "[[credential]]\nid = \"c-1\"\nlabel = \"x\"\nusername = \"root\"\n",
            "[[credential]]\nid = \"c-1\"\nlabel = \"x\"\npassword = \"oops\"\n",
        ] {
            std::fs::write(&p, forged).expect("write");
            assert!(matches!(
                CredentialStore::load(&p, MemoryStore::new()),
                Err(Error::Parse(..))
            ));
            assert_eq!(std::fs::read_to_string(&p).expect("read"), forged);
        }
    }

    #[test]
    fn damaged_and_duplicate_files_are_errors() {
        let p = tmp("damaged");
        std::fs::create_dir_all(p.parent().expect("parent")).expect("mkdir");
        std::fs::write(&p, "not [valid").expect("write");
        assert!(matches!(
            CredentialStore::load(&p, MemoryStore::new()),
            Err(Error::Parse(..))
        ));
        let dup = "[[credential]]\nid = \"c-1\"\nlabel = \"a\"\n[[credential]]\nid = \"c-1\"\nlabel = \"b\"\n";
        std::fs::write(&p, dup).expect("write");
        assert!(matches!(
            CredentialStore::load(&p, MemoryStore::new()),
            Err(Error::Parse(..))
        ));
    }

    #[test]
    fn index_and_record_disagreeing_releases_nothing() {
        let p = tmp("inconsistent");
        let store = MemoryStore::new();
        let mut s = CredentialStore::load(&p, &store).expect("load");
        let id = s.add(sample(), &Secret::from_slice(b"pw")).expect("add");
        // Someone edits the index's kind.
        let text = std::fs::read_to_string(&p).expect("read");
        std::fs::write(
            &p,
            text.replace("kind = \"password\"", "kind = \"key_passphrase\""),
        )
        .expect("write");
        let s2 = CredentialStore::load(&p, &store).expect("reload");
        assert!(matches!(
            s2.release_for_host(&id, "fw1.lab.example"),
            Err(Error::Inconsistent(_))
        ));
        // A garbage keychain value is an error, never a release.
        store
            .set(&id, &Secret::from_slice(b"garbage"))
            .expect("set");
        assert!(matches!(
            s.release_for_host(&id, "fw1.lab.example"),
            Err(Error::Backend(_))
        ));
    }

    #[test]
    fn failed_secret_write_leaves_no_metadata() {
        let p = tmp("rollback");
        let store = TestStore::default();
        store.fail_set.store(true, Ordering::SeqCst);
        let mut s = CredentialStore::load(&p, &store).expect("load");
        assert!(matches!(
            s.add(sample(), &Secret::from_slice(b"pw")),
            Err(Error::Backend(_))
        ));
        assert!(s.list().is_empty());
        assert!(!p.exists(), "no index file may be written");

        // A failing rotate keeps the old secret.
        store.fail_set.store(false, Ordering::SeqCst);
        let id = s.add(sample(), &Secret::from_slice(b"old")).expect("add");
        store.fail_set.store(true, Ordering::SeqCst);
        assert!(s.rotate(&id, &Secret::from_slice(b"new")).is_err());
        assert_eq!(s.secret(&id).expect("secret").expose(), b"old");
    }

    #[test]
    fn failed_index_save_removes_the_secret_again() {
        let p = tmp("savefail");
        // Make the parent "directory" a file so save fails.
        let parent = p.parent().expect("parent").to_path_buf();
        let mut s = CredentialStore::load(&p, MemoryStore::new()).expect("load");
        std::fs::create_dir_all(parent.parent().expect("grandparent")).expect("mkdir");
        std::fs::write(&parent, "not a dir").expect("write");
        assert!(matches!(
            s.add(sample(), &Secret::from_slice(b"pw")),
            Err(Error::Io(..))
        ));
        assert!(s.list().is_empty());
        assert!(
            s.secrets().is_empty(),
            "the keychain item must be rolled back"
        );
        let _ = std::fs::remove_file(&parent);
    }

    #[test]
    fn rotate_rename_update_delete() {
        let p = tmp("crud");
        let mut s = CredentialStore::load(&p, MemoryStore::new()).expect("load");
        let id = s.add(sample(), &Secret::from_slice(b"one")).expect("add");
        s.rotate(&id, &Secret::from_slice(b"two")).expect("rotate");
        assert_eq!(s.secret(&id).expect("secret").expose(), b"two");
        assert_eq!(
            s.details(&id).expect("details").hosts.len(),
            2,
            "rotate keeps the scope"
        );

        s.rename(&id, "Lab admin (new)").expect("rename");
        let mut c = s.details(&id).expect("details");
        c.hosts = vec!["core-*.dc1".into()];
        c.username = Some("ops".into());
        c.id = "ignored".into();
        s.update(&id, c).expect("update");
        let c = s.details(&id).expect("same id kept");
        assert_eq!(c.label, "Lab admin (new)");
        assert_eq!(c.hosts, vec!["core-*.dc1"]);
        assert_eq!(c.username.as_deref(), Some("ops"));
        assert_eq!(
            s.secret(&id).expect("secret").expose(),
            b"two",
            "update keeps the secret"
        );
        assert_eq!(
            CredentialStore::load(&p, MemoryStore::new())
                .expect("reload")
                .get(&id)
                .expect("row")
                .label,
            "Lab admin (new)"
        );

        assert!(matches!(s.rename(&id, "  "), Err(Error::Invalid(_))));
        assert!(matches!(s.rename(&id, "a\nb"), Err(Error::Invalid(_))));
        assert!(matches!(
            s.rotate("c-missing", &Secret::from_slice(b"x")),
            Err(Error::NotFound(_))
        ));
        assert!(matches!(
            s.rotate(&id, &Secret::new(Vec::new())),
            Err(Error::Invalid(_))
        ));

        assert!(s.delete(&id).expect("delete"));
        assert!(s.get(&id).is_none());
        assert!(
            s.secrets().is_empty(),
            "delete removes the keychain item too"
        );
        assert!(!s.delete(&id).expect("delete again"));
        assert!(
            CredentialStore::load(&p, MemoryStore::new())
                .expect("reload")
                .list()
                .is_empty()
        );
        assert!(p.with_extension("toml.bak").exists());
    }

    #[test]
    fn invalid_input_is_rejected() {
        let p = tmp("patterns");
        let mut s = CredentialStore::load(&p, MemoryStore::new()).expect("load");
        for bad in ["", "host name", "a/b", "?x", "x\n"] {
            let mut c = sample();
            c.hosts = vec![bad.into()];
            assert!(
                matches!(s.add(c, &Secret::from_slice(b"x")), Err(Error::Invalid(_))),
                "{bad:?}"
            );
        }
        let mut c = sample();
        c.username = Some("a\u{7}".into());
        assert!(matches!(
            s.add(c, &Secret::from_slice(b"x")),
            Err(Error::Invalid(_))
        ));
        assert!(matches!(
            s.add(sample(), &Secret::new(vec![b'x'; MAX_SECRET + 1])),
            Err(Error::Invalid(_))
        ));
        // 64 long patterns exceed the portable 2560-byte record limit.
        let mut big = sample();
        big.hosts = (0..64)
            .map(|i| format!("{i:02}{}", "h".repeat(60)))
            .collect();
        assert!(matches!(
            s.add(big, &Secret::from_slice(b"x")),
            Err(Error::Invalid(_))
        ));
        assert!(s.secrets().is_empty());
    }

    #[test]
    fn allows_host_and_release_use_the_keychain_scope() {
        let p = tmp("hosts");
        let mut s = CredentialStore::load(&p, MemoryStore::new()).expect("load");
        let id = s.add(sample(), &Secret::from_slice(b"pw")).expect("add");
        let allows = |h: &str| s.allows_host(&id, h).expect("allows_host");
        assert!(allows("fw1.lab.example"));
        assert!(allows("FW1.LAB.EXAMPLE"));
        assert!(allows("a.b.lab.example"));
        assert!(allows("10.0.0.7"));
        assert!(!allows("lab.example"));
        assert!(!allows("fw1.lab.example.evil.com"));
        assert!(!allows("10.0.1.7"));
        assert!(
            !s.allows_host("c-unknown", "fw1.lab.example")
                .expect("unknown")
        );
        assert!(matches!(
            s.release_for_host(&id, "evil.com"),
            Err(Error::HostNotAllowed { .. })
        ));
        let r = s.release_for_host(&id, "fw1.lab.example").expect("allowed");
        assert_eq!(r.secret.expose(), b"pw");
        assert_eq!(r.username.as_deref(), Some("labadmin"));
        assert_eq!(
            format!("{r:?}"),
            "Release { username: Some(\"labadmin\"), secret: Secret(***) }"
        );

        let any = s
            .add(
                Credential::new("Any", Kind::Password),
                &Secret::from_slice(b"x"),
            )
            .expect("add");
        assert!(s.allows_host(&any, "anything.at.all").expect("any"));

        // A keychain item missing behind an index row is reported, never silently replaced.
        s.secrets().delete(&any).expect("delete");
        assert!(matches!(s.secret(&any), Err(Error::MissingSecret(_))));
        assert!(matches!(
            s.allows_host(&any, "x"),
            Err(Error::MissingSecret(_))
        ));
    }

    #[test]
    fn rejected_credentials_are_not_released_until_rotated_or_confirmed() {
        let p = tmp("rejected");
        let mut s = CredentialStore::load(&p, MemoryStore::new()).expect("load");
        let id = s.add(sample(), &Secret::from_slice(b"stale")).expect("add");
        s.mark_rejected(&id);
        assert!(s.is_rejected(&id));
        assert!(matches!(
            s.release_for_host(&id, "fw1.lab.example"),
            Err(Error::Rejected(_))
        ));
        s.confirm(&id);
        assert!(s.release_for_host(&id, "fw1.lab.example").is_ok());
        s.mark_rejected(&id);
        s.rotate(&id, &Secret::from_slice(b"fresh"))
            .expect("rotate");
        assert!(!s.is_rejected(&id));
        assert_eq!(
            s.release_for_host(&id, "fw1.lab.example")
                .expect("release")
                .secret
                .expose(),
            b"fresh"
        );
        s.mark_rejected("c-unknown");
        assert!(!s.is_rejected("c-unknown"));
    }

    // ---------- External sources (VAULT-102) ----------

    use crate::external::{
        BitwardenField, ExternalRef, FetchContext, Provider, ProviderKind, Providers, Version,
    };

    const CANARY: &str = "CANARY-EXT-5eb63bbbe0";

    /// An in-process provider that counts fetches and returns a fixed answer.
    struct FakeProvider {
        kind: ProviderKind,
        calls: Arc<AtomicUsize>,
        answer: fn() -> Result<Secret>,
    }

    impl Provider for FakeProvider {
        fn kind(&self) -> ProviderKind {
            self.kind
        }
        fn available(&self) -> Result<Version> {
            Ok(Version {
                provider: self.kind,
                path: PathBuf::from("/fake"),
                version: "fake".into(),
            })
        }
        fn fetch(&self, r: &ExternalRef, _ctx: &FetchContext<'_>) -> Result<Secret> {
            assert_eq!(r.kind(), self.kind);
            self.calls.fetch_add(1, Ordering::SeqCst);
            (self.answer)()
        }
    }

    fn fake_providers(answer: fn() -> Result<Secret>) -> (Arc<Providers>, Arc<AtomicUsize>) {
        let calls = Arc::new(AtomicUsize::new(0));
        let mk = |kind| -> Box<dyn Provider> {
            Box::new(FakeProvider {
                kind,
                calls: calls.clone(),
                answer,
            })
        };
        (
            Arc::new(Providers::new(
                mk(ProviderKind::OnePassword),
                mk(ProviderKind::Bitwarden),
                mk(ProviderKind::KeePassXc),
            )),
            calls,
        )
    }

    fn op_credential() -> Credential {
        let mut c = Credential::new("Core switches (1Password)", Kind::Password);
        c.username = Some("netops".into());
        c.hosts = vec!["*.core.example".into()];
        c.source = Some(ExternalRef::OnePassword {
            item_ref: "op://Network/core-sw/password".into(),
        });
        c
    }

    #[test]
    fn external_source_lives_in_the_keychain_record_and_the_index_only_names_the_provider() {
        let p = tmp("ext-roundtrip");
        let store = TestStore::default();
        let (providers, _) = fake_providers(|| Ok(Secret::from_slice(CANARY.as_bytes())));
        let mut s = CredentialStore::load(&p, &store)
            .expect("load")
            .with_providers(providers.clone());
        let id = s.add_external(op_credential()).expect("add");
        let mut bw = Credential::new("Bitwarden one", Kind::Password);
        bw.source = Some(ExternalRef::Bitwarden {
            item_id: "0b2c5f3e-1a2b-4c3d-9e8f-0123456789ab".into(),
            field: BitwardenField::Password,
        });
        let id_bw = s.add_external(bw).expect("add bw");

        let text = std::fs::read_to_string(&p).expect("read");
        assert!(text.contains("provider = \"onepassword\""), "{text}");
        assert!(text.contains("provider = \"bitwarden\""), "{text}");
        for needle in ["op://", "core-sw", "Network", "0b2c5f3e", "netops", CANARY] {
            assert!(!text.contains(needle), "{needle} leaked into the index");
        }

        store.gets.store(0, Ordering::SeqCst);
        let s2 = CredentialStore::load(&p, &store)
            .expect("reload")
            .with_providers(providers);
        assert_eq!(
            s2.get(&id).expect("row").provider,
            Some(ProviderKind::OnePassword)
        );
        assert_eq!(
            store.gets.load(Ordering::SeqCst),
            0,
            "listing read the keychain"
        );
        assert_eq!(
            s2.details(&id).expect("details").source,
            op_credential().source
        );
        assert_eq!(
            s2.details(&id_bw)
                .expect("details")
                .source
                .map(|r| r.kind()),
            Some(ProviderKind::Bitwarden)
        );
        // A stored credential keeps the v1 record format (older builds can still read it).
        let plain = s
            .add(sample(), &Secret::from_slice(b"pw"))
            .expect("add plain");
        assert_eq!(
            &store.get(&plain).expect("get").expect("some").expose()[..4],
            b"MXK\x01"
        );
        assert_eq!(
            &store.get(&id).expect("get").expect("some").expose()[..4],
            b"MXK\x02"
        );
    }

    #[test]
    fn scope_is_checked_before_the_provider_is_asked() {
        let p = tmp("ext-scope");
        let (providers, calls) = fake_providers(|| Ok(Secret::from_slice(CANARY.as_bytes())));
        let mut s = CredentialStore::load(&p, MemoryStore::new())
            .expect("load")
            .with_providers(providers);
        let id = s.add_external(op_credential()).expect("add");

        let e = s
            .release_for_host(&id, "evil.example")
            .expect_err("out of scope");
        assert!(matches!(e, Error::HostNotAllowed { .. }));
        assert_eq!(
            calls.load(Ordering::SeqCst),
            0,
            "provider asked for an out-of-scope host"
        );

        s.mark_rejected(&id);
        assert!(matches!(
            s.release_for_host(&id, "sw1.core.example"),
            Err(Error::Rejected(_))
        ));
        assert_eq!(calls.load(Ordering::SeqCst), 0);
        s.confirm(&id);

        let r = s
            .release_for_host(&id, "sw1.core.example")
            .expect("release");
        assert_eq!(r.secret.expose(), CANARY.as_bytes());
        assert_eq!(r.username.as_deref(), Some("netops"));
        assert_eq!(calls.load(Ordering::SeqCst), 1);
        assert!(!format!("{r:?}").contains(CANARY));
        // Never cached: every release asks again.
        drop(r);
        s.release_for_host(&id, "sw1.core.example").expect("again");
        assert_eq!(calls.load(Ordering::SeqCst), 2);
    }

    #[test]
    fn provider_failure_is_an_error_never_a_fallback() {
        let p = tmp("ext-fail");
        let (providers, calls) =
            fake_providers(|| Err(Error::Locked("1Password is locked".into())));
        let mut s = CredentialStore::load(&p, MemoryStore::new())
            .expect("load")
            .with_providers(providers);
        let id = s.add_external(op_credential()).expect("add");
        assert!(matches!(
            s.release_for_host(&id, "sw1.core.example"),
            Err(Error::Locked(_))
        ));
        assert!(matches!(s.secret(&id), Err(Error::Locked(_))));
        assert_eq!(calls.load(Ordering::SeqCst), 2);

        // Oversized or empty answers are refused like a stored secret would be, without echoing the value.
        let (providers, _) = fake_providers(|| {
            Ok(Secret::new(
                CANARY.repeat(MAX_SECRET / CANARY.len() + 1).into_bytes(),
            ))
        });
        let mut s = CredentialStore::load(tmp("ext-big"), MemoryStore::new())
            .expect("load")
            .with_providers(providers);
        let id = s.add_external(op_credential()).expect("add");
        let e = s
            .release_for_host(&id, "sw1.core.example")
            .expect_err("too big");
        assert!(matches!(e, Error::Provider(_)), "{e:?}");
        assert!(!e.to_string().contains(CANARY));
        assert!(!format!("{e:?}").contains(CANARY));

        let (providers, _) = fake_providers(|| Ok(Secret::new(Vec::new())));
        let mut s = CredentialStore::load(tmp("ext-empty"), MemoryStore::new())
            .expect("load")
            .with_providers(providers);
        let id = s.add_external(op_credential()).expect("add");
        assert!(matches!(
            s.release_for_host(&id, "sw1.core.example"),
            Err(Error::Provider(_))
        ));
    }

    #[test]
    fn external_credentials_reject_stored_secret_operations() {
        let p = tmp("ext-ops");
        let (providers, _) = fake_providers(|| Ok(Secret::from_slice(b"x")));
        let mut s = CredentialStore::load(&p, MemoryStore::new())
            .expect("load")
            .with_providers(providers);
        // `add` with a source and `add_external` without one are both mistakes.
        assert!(matches!(
            s.add(op_credential(), &Secret::from_slice(b"pw")),
            Err(Error::Invalid(_))
        ));
        assert!(matches!(s.add_external(sample()), Err(Error::Invalid(_))));
        let mut bad = op_credential();
        bad.source = Some(ExternalRef::OnePassword {
            item_ref: "op://only/two".into(),
        });
        assert!(matches!(s.add_external(bad), Err(Error::Invalid(_))));
        let mut missing_db = op_credential();
        missing_db.source = Some(ExternalRef::KeePassXc {
            database_path: std::env::temp_dir().join("myxterm-no-such-db.kdbx"),
            entry_path: "e".into(),
        });
        assert!(matches!(s.add_external(missing_db), Err(Error::Invalid(_))));
        assert!(s.list().is_empty(), "nothing saved after refused adds");

        let id = s.add_external(op_credential()).expect("add");
        let e = s
            .rotate(&id, &Secret::from_slice(b"new"))
            .expect_err("rotate external");
        assert!(e.to_string().contains("1Password"), "{e}");
        // Switching to keychain storage needs a secret, so it's refused.
        let mut plain = op_credential();
        plain.source = None;
        assert!(matches!(s.update(&id, plain), Err(Error::Invalid(_))));
        // Changing the reference is fine.
        let mut moved = op_credential();
        moved.source = Some(ExternalRef::OnePassword {
            item_ref: "op://Network/core-sw-2/password".into(),
        });
        s.update(&id, moved.clone()).expect("update ref");
        assert_eq!(s.details(&id).expect("details").source, moved.source);

        // A stored credential can be pointed at a password manager; its old secret is dropped.
        let plain_id = s
            .add(sample(), &Secret::from_slice(b"old-stored-secret"))
            .expect("add plain");
        let mut to_ext = sample();
        to_ext.source = op_credential().source;
        s.update(&plain_id, to_ext).expect("to external");
        assert_eq!(
            s.get(&plain_id).expect("row").provider,
            Some(ProviderKind::OnePassword)
        );
        assert_eq!(
            s.release_for_host(&plain_id, "fw1.lab.example")
                .expect("release")
                .secret
                .expose(),
            b"x"
        );
    }

    #[test]
    fn index_provider_hint_disagreeing_with_the_record_releases_nothing() {
        let p = tmp("ext-inconsistent");
        let store = MemoryStore::new();
        let (providers, calls) = fake_providers(|| Ok(Secret::from_slice(b"x")));
        let mut s = CredentialStore::load(&p, &store)
            .expect("load")
            .with_providers(providers.clone());
        let id = s.add_external(op_credential()).expect("add");
        let plain = s.add(sample(), &Secret::from_slice(b"pw")).expect("add");
        let text = std::fs::read_to_string(&p).expect("read");
        // Drop the hint from the external row, and add one to the stored row.
        let edited = text
            .replacen("provider = \"onepassword\"\n", "", 1)
            .replacen(
                &format!("id = \"{plain}\"\n"),
                &format!("id = \"{plain}\"\nprovider = \"bitwarden\"\n"),
                1,
            );
        assert_ne!(edited, text);
        std::fs::write(&p, edited).expect("write");
        let s2 = CredentialStore::load(&p, &store)
            .expect("reload")
            .with_providers(providers);
        for (cid, host) in [(&id, "sw1.core.example"), (&plain, "fw1.lab.example")] {
            assert!(
                matches!(s2.release_for_host(cid, host), Err(Error::Inconsistent(_))),
                "{cid}"
            );
        }
        assert_eq!(calls.load(Ordering::SeqCst), 0);
    }

    #[test]
    fn malformed_v2_records_are_errors() {
        let p = tmp("ext-malformed");
        let store = MemoryStore::new();
        let (providers, calls) = fake_providers(|| Ok(Secret::from_slice(b"x")));
        let mut s = CredentialStore::load(&p, &store)
            .expect("load")
            .with_providers(providers);
        let id = s.add_external(op_credential()).expect("add");
        let good = Secret::from_slice(store.get(&id).expect("get").expect("some").expose());
        let tamper = |f: &dyn Fn(&mut Vec<u8>)| {
            let mut b = good.expose().to_vec();
            f(&mut b);
            store.set(&id, &Secret::new(b)).expect("set");
            s.release_for_host(&id, "sw1.core.example")
        };
        // A secret smuggled next to an external source.
        assert!(matches!(
            tamper(&|b| {
                let n = b.len();
                b[n - 1] = 1;
                b.push(b'z');
            }),
            Err(Error::Backend(_))
        ));
        // Unknown provider tag / a reference that fails validation.
        let tag_at = good.expose().len() - 4 - 2 - "op://Network/core-sw/password".len() - 1;
        assert!(matches!(tamper(&|b| b[tag_at] = 9), Err(Error::Backend(_))));
        assert!(matches!(
            tamper(&|b| {
                let start = tag_at + 3;
                b[start..start + 5].copy_from_slice(b"xx://");
            }),
            Err(Error::Backend(_))
        ));
        assert_eq!(calls.load(Ordering::SeqCst), 0);
    }

    #[test]
    fn glob_matching() {
        assert!(host_matches("*", ""));
        assert!(host_matches("*", "x"));
        assert!(host_matches("a*b*c", "aXXbYYc"));
        assert!(host_matches("a*b*c", "abc"));
        assert!(!host_matches("a*b*c", "abcd"));
        assert!(host_matches("**", "zz"));
        assert!(!host_matches("host", "host2"));
        assert!(host_matches("Host", "hOST"));
        assert!(host_matches("*-sw-*.dc1", "core-sw-02.dc1"));
        // Pathological pattern stays fast (no exponential backtracking).
        let long = "a".repeat(255);
        assert!(!host_matches(&"*a".repeat(100), &format!("{long}b")));
    }
}
