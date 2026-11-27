//! External password managers as credential sources (VAULT-102): 1Password, Bitwarden and KeePassXC, read-only,
//! through their official CLIs.
//!
//! A named credential may say "my secret lives in 1Password" ([`ExternalRef`]). The reference is kept in the
//! keychain record next to the scope (DES-005 B1); `credentials.toml` only gets the provider name as a display hint.
//! The secret is fetched only at release time, after the scope check, held only in a [`Secret`] and never cached.
//!
//! Rules for every provider ([`CliProvider`]):
//! - The vendor CLI runs with structured args (never a shell), a cleared environment plus a short allowlist, and a
//!   timeout with cancellation. On Unix the child gets its own process group and the whole group is killed on
//!   timeout, cancel or overflow (no orphans).
//! - The executable is found in the vendor's standard install directories first, then in absolute `PATH` entries;
//!   relative `PATH` entries and world-writable files are skipped. The path is pinned after the first successful
//!   lookup and shown by [`Provider::available`] (the UI's Test button), so a later `PATH` change can't swap it.
//! - stdout is the secret: read into a zeroizing buffer, capped at [`MAX_STDOUT`] (larger is rejected), one trailing
//!   newline trimmed, never logged. stderr is untrusted: control and bidi characters are stripped, known secrets are
//!   redacted and the length is capped before any of it reaches an error message.
//! - MyXterm never sees a provider's master password: 1Password unlocks through its desktop app (biometric
//!   integration); Bitwarden only works with a `BW_SESSION` the user already created with `bw unlock`. KeePassXC asks
//!   for the database password, which comes from the caller's one-time masked prompt ([`FetchContext::unlock`]) and
//!   goes to the child's stdin only (never argv or env), then is wiped.

use crate::{Error, Result, Secret};
use serde::{Deserialize, Serialize};
use std::ffi::{OsStr, OsString};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use zeroize::Zeroizing;

/// Largest stdout accepted from a provider CLI; anything larger is rejected (a password is far smaller).
pub const MAX_STDOUT: usize = 4 * 1024;
/// stderr bytes kept for the error message (the rest is drained and dropped).
const MAX_STDERR: usize = 16 * 1024;
/// Longest provider text that reaches an error message, in characters.
pub const MAX_MESSAGE: usize = 300;
/// Default time a fetch may take (1Password may wait for a Touch ID / Windows Hello confirmation).
pub const DEFAULT_TIMEOUT: Duration = Duration::from_secs(60);
/// Time a `--version` probe may take.
pub const VERSION_TIMEOUT: Duration = Duration::from_secs(10);

const MAX_OP_REF: usize = 512;
const MAX_DB_PATH: usize = 1024;
const MAX_ENTRY_PATH: usize = 512;

/// Which password manager holds the secret.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ProviderKind {
    #[serde(rename = "onepassword")]
    OnePassword,
    #[serde(rename = "bitwarden")]
    Bitwarden,
    #[serde(rename = "keepassxc")]
    KeePassXc,
}

impl ProviderKind {
    pub const ALL: [ProviderKind; 3] = [
        ProviderKind::OnePassword,
        ProviderKind::Bitwarden,
        ProviderKind::KeePassXc,
    ];

    /// Product name for the UI.
    pub fn name(self) -> &'static str {
        match self {
            ProviderKind::OnePassword => "1Password",
            ProviderKind::Bitwarden => "Bitwarden",
            ProviderKind::KeePassXc => "KeePassXC",
        }
    }

    /// The CLI's product name, for messages.
    pub fn cli_name(self) -> &'static str {
        match self {
            ProviderKind::OnePassword => "1Password CLI (op)",
            ProviderKind::Bitwarden => "Bitwarden CLI (bw)",
            ProviderKind::KeePassXc => "keepassxc-cli",
        }
    }

    /// Executable base names, in preference order (`keepassxc.cli` is the Snap name).
    pub fn executables(self) -> &'static [&'static str] {
        match self {
            ProviderKind::OnePassword => &["op"],
            ProviderKind::Bitwarden => &["bw"],
            ProviderKind::KeePassXc => &["keepassxc-cli", "keepassxc.cli"],
        }
    }

    /// How to install the CLI.
    pub fn install_hint(self) -> &'static str {
        match self {
            ProviderKind::OnePassword => {
                "install the 1Password CLI (developer.1password.com/docs/cli) and turn on Settings > Developer > Integrate with 1Password CLI in the 1Password app"
            }
            ProviderKind::Bitwarden => {
                "install the Bitwarden CLI (bitwarden.com/help/cli), then run `bw login` and `bw unlock` in a terminal"
            }
            ProviderKind::KeePassXc => "install KeePassXC (keepassxc.org); it ships keepassxc-cli",
        }
    }

    pub(crate) fn tag(self) -> u8 {
        match self {
            ProviderKind::OnePassword => 1,
            ProviderKind::Bitwarden => 2,
            ProviderKind::KeePassXc => 3,
        }
    }
}

impl std::fmt::Display for ProviderKind {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.name())
    }
}

/// Which Bitwarden field to read. Only the password in P0 (TOTP is a later increment).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum BitwardenField {
    #[default]
    Password,
}

/// Where an external secret lives. Contains references only, never secret bytes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ExternalRef {
    /// A 1Password secret reference, `op://vault/item/field` (or `op://vault/item/section/field`).
    OnePassword { item_ref: String },
    /// A Bitwarden item id (UUID).
    Bitwarden {
        item_id: String,
        field: BitwardenField,
    },
    /// A KeePassXC entry: an existing `.kdbx` file and the entry's path inside it (`Group/Entry`).
    KeePassXc {
        database_path: PathBuf,
        entry_path: String,
    },
}

fn has_control(s: &str) -> bool {
    s.chars().any(is_unsafe_char)
}

/// Control characters plus the bidi overrides/isolates (Trojan-source style display tricks).
fn is_unsafe_char(ch: char) -> bool {
    ch.is_control() || matches!(ch, '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}')
}

/// `op://[^/]+/[^/]+/[^/]+` (an optional section segment allowed), no control characters, at most 512 bytes.
pub fn valid_op_ref(s: &str) -> bool {
    let Some(rest) = s.strip_prefix("op://") else {
        return false;
    };
    if s.len() > MAX_OP_REF || has_control(s) {
        return false;
    }
    let parts: Vec<&str> = rest.split('/').collect();
    (3..=4).contains(&parts.len()) && parts.iter().all(|p| !p.trim().is_empty())
}

/// A UUID: 8-4-4-4-12 hex digits (Bitwarden item ids).
pub fn valid_bitwarden_id(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() == 36
        && b.iter().enumerate().all(|(i, &c)| match i {
            8 | 13 | 18 | 23 => c == b'-',
            _ => c.is_ascii_hexdigit(),
        })
}

/// A KeePassXC entry path: 1-512 characters, no control characters, not starting with `-` (never an option).
pub fn valid_entry_path(s: &str) -> bool {
    !s.trim().is_empty()
        && s.chars().count() <= MAX_ENTRY_PATH
        && !has_control(s)
        && !s.starts_with('-')
}

/// Database path syntax: absolute, UTF-8, `.kdbx`, no control characters, at most 1024 bytes. Not the existence.
fn valid_db_path_syntax(p: &Path) -> bool {
    let Some(s) = p.to_str() else {
        return false;
    };
    !s.is_empty()
        && s.len() <= MAX_DB_PATH
        && !has_control(s)
        && p.is_absolute()
        && p.extension()
            .and_then(OsStr::to_str)
            .is_some_and(|e| e.eq_ignore_ascii_case("kdbx"))
}

impl ExternalRef {
    pub fn kind(&self) -> ProviderKind {
        match self {
            ExternalRef::OnePassword { .. } => ProviderKind::OnePassword,
            ExternalRef::Bitwarden { .. } => ProviderKind::Bitwarden,
            ExternalRef::KeePassXc { .. } => ProviderKind::KeePassXc,
        }
    }

    /// Syntax only (used for records read back from the keychain): no file-system access.
    pub fn validate_syntax(&self) -> Result<()> {
        match self {
            ExternalRef::OnePassword { item_ref } => {
                if !valid_op_ref(item_ref) {
                    return Err(Error::Invalid(
                        "a 1Password reference looks like op://vault/item/field (no control characters, at most 512 characters)".into(),
                    ));
                }
            }
            ExternalRef::Bitwarden { item_id, .. } => {
                if !valid_bitwarden_id(item_id) {
                    return Err(Error::Invalid(
                        "a Bitwarden item id is a UUID like 0b2c5f3e-1a2b-4c3d-9e8f-0123456789ab (see `bw list items`)".into(),
                    ));
                }
            }
            ExternalRef::KeePassXc {
                database_path,
                entry_path,
            } => {
                if !valid_db_path_syntax(database_path) {
                    return Err(Error::Invalid(
                        "the KeePassXC database must be an absolute path to a .kdbx file".into(),
                    ));
                }
                if !valid_entry_path(entry_path) {
                    return Err(Error::Invalid(
                        "the KeePassXC entry is its path in the database, e.g. Network/core-switch (no control characters, not starting with -)".into(),
                    ));
                }
            }
        }
        Ok(())
    }

    /// Full validation for new input and before every fetch: syntax, and the KeePassXC database must exist.
    pub fn validate(&self) -> Result<()> {
        self.validate_syntax()?;
        if let ExternalRef::KeePassXc { database_path, .. } = self
            && !database_path.is_file()
        {
            return Err(Error::Invalid(format!(
                "the KeePassXC database {} doesn't exist or isn't a file",
                database_path.display()
            )));
        }
        Ok(())
    }

    /// The CLI arguments (after the executable) that read this secret. Structured: each value is one argument.
    pub fn argv(&self) -> Vec<OsString> {
        match self {
            ExternalRef::OnePassword { item_ref } => {
                vec!["read".into(), "--no-newline".into(), item_ref.into()]
            }
            ExternalRef::Bitwarden { item_id, field } => {
                let field = match field {
                    BitwardenField::Password => "password",
                };
                vec![
                    "get".into(),
                    field.into(),
                    item_id.into(),
                    // Never prompt (a master-password prompt must never reach this process).
                    "--nointeraction".into(),
                ]
            }
            ExternalRef::KeePassXc {
                database_path,
                entry_path,
            } => vec![
                "show".into(),
                "-s".into(),
                "-a".into(),
                "password".into(),
                database_path.into(),
                entry_path.into(),
            ],
        }
    }

    /// A one-line description for the UI (references only, no secret).
    pub fn summary(&self) -> String {
        match self {
            ExternalRef::OnePassword { item_ref } => item_ref.clone(),
            ExternalRef::Bitwarden { item_id, .. } => format!("item {item_id}"),
            ExternalRef::KeePassXc {
                database_path,
                entry_path,
            } => format!("{entry_path} in {}", database_path.display()),
        }
    }
}

/// What [`Provider::available`] found: the executable that will run and the version it reported.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Version {
    pub provider: ProviderKind,
    /// The executable that runs (symlinks resolved), shown in the UI so a hijacked `PATH` is visible.
    pub path: PathBuf,
    /// First line of `--version`, sanitized.
    pub version: String,
}

/// A cancellation flag shared with whoever may abort a fetch (tab closed, connect cancelled).
#[derive(Debug, Clone, Default)]
pub struct Cancel(Arc<AtomicBool>);

impl Cancel {
    pub fn new() -> Cancel {
        Cancel::default()
    }
    pub fn cancel(&self) {
        self.0.store(true, Ordering::SeqCst);
    }
    pub fn is_cancelled(&self) -> bool {
        self.0.load(Ordering::SeqCst)
    }
}

/// The broker's one-time masked prompt: `(provider, what is asked)` → the typed secret, or `None` if the user
/// cancelled. Called at most once per fetch.
pub type UnlockPrompt<'a> = &'a (dyn Fn(ProviderKind, &str) -> Option<Secret> + Sync);

/// Per-fetch options.
pub struct FetchContext<'a> {
    pub timeout: Duration,
    pub cancel: Option<&'a Cancel>,
    /// Needed by KeePassXC (database password). Without it a KeePassXC fetch fails with [`Error::Locked`].
    pub unlock: Option<UnlockPrompt<'a>>,
}

impl Default for FetchContext<'_> {
    fn default() -> Self {
        FetchContext {
            timeout: DEFAULT_TIMEOUT,
            cancel: None,
            unlock: None,
        }
    }
}

impl FetchContext<'_> {
    fn cancelled(&self) -> bool {
        self.cancel.is_some_and(Cancel::is_cancelled)
    }
}

/// A password manager that can hand out one secret.
pub trait Provider: Send + Sync {
    fn kind(&self) -> ProviderKind;
    /// Whether the CLI is installed: its resolved path and version. Never touches a vault.
    fn available(&self) -> Result<Version>;
    /// Reads the secret `r` points to. The caller has already checked the credential's host scope.
    fn fetch(&self, r: &ExternalRef, ctx: &FetchContext<'_>) -> Result<Secret>;
}

/// What the UI's Test button reports. Never the value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TestReport {
    pub version: Version,
    /// Length of the received secret in characters (bytes if it isn't UTF-8).
    pub chars: usize,
}

/// Checks the CLI is installed and fetches once; the secret is wiped before this returns.
pub fn test_source(
    provider: &dyn Provider,
    r: &ExternalRef,
    ctx: &FetchContext<'_>,
) -> Result<TestReport> {
    let version = provider.available()?;
    let secret = provider.fetch(r, ctx)?;
    let chars = std::str::from_utf8(secret.expose())
        .map(|s| s.chars().count())
        .unwrap_or(secret.len());
    drop(secret);
    Ok(TestReport { version, chars })
}

/// The three providers, by kind.
pub struct Providers {
    one_password: Box<dyn Provider>,
    bitwarden: Box<dyn Provider>,
    keepassxc: Box<dyn Provider>,
}

impl std::fmt::Debug for Providers {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Providers")
    }
}

impl Default for Providers {
    fn default() -> Self {
        Providers::system()
    }
}

impl Providers {
    /// The real CLIs. Nothing is looked up or run until first use.
    pub fn system() -> Providers {
        Providers {
            one_password: Box::new(CliProvider::system(ProviderKind::OnePassword)),
            bitwarden: Box::new(CliProvider::system(ProviderKind::Bitwarden)),
            keepassxc: Box::new(CliProvider::system(ProviderKind::KeePassXc)),
        }
    }

    pub fn new(
        one_password: Box<dyn Provider>,
        bitwarden: Box<dyn Provider>,
        keepassxc: Box<dyn Provider>,
    ) -> Providers {
        Providers {
            one_password,
            bitwarden,
            keepassxc,
        }
    }

    pub fn get(&self, kind: ProviderKind) -> &dyn Provider {
        match kind {
            ProviderKind::OnePassword => self.one_password.as_ref(),
            ProviderKind::Bitwarden => self.bitwarden.as_ref(),
            ProviderKind::KeePassXc => self.keepassxc.as_ref(),
        }
    }

    /// Fetches `r` with the matching provider.
    pub fn fetch(&self, r: &ExternalRef, ctx: &FetchContext<'_>) -> Result<Secret> {
        self.get(r.kind()).fetch(r, ctx)
    }
}

/// Where the Bitwarden session key comes from.
enum Session {
    /// `BW_SESSION` of this process, read at fetch time (the user ran `bw unlock` and started MyXterm from there).
    ProcessEnv,
    /// A fixed value (tests).
    Fixed(Option<Secret>),
}

/// A provider that runs the vendor CLI.
pub struct CliProvider {
    kind: ProviderKind,
    /// A fixed executable (tests, or a path the user chose).
    pinned: Option<PathBuf>,
    /// The executable found by the first successful lookup; reused until it disappears.
    resolved: Mutex<Option<PathBuf>>,
    session: Session,
}

impl std::fmt::Debug for CliProvider {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CliProvider")
            .field("kind", &self.kind)
            .field("pinned", &self.pinned)
            .finish_non_exhaustive()
    }
}

impl CliProvider {
    /// The installed CLI, found in the standard install directories, then `PATH`.
    pub fn system(kind: ProviderKind) -> CliProvider {
        CliProvider {
            kind,
            pinned: None,
            resolved: Mutex::new(None),
            session: Session::ProcessEnv,
        }
    }

    /// A specific executable (no lookup).
    pub fn with_executable(kind: ProviderKind, path: impl Into<PathBuf>) -> CliProvider {
        CliProvider {
            pinned: Some(path.into()),
            ..CliProvider::system(kind)
        }
    }

    /// Bitwarden only: use this session key instead of the process's `BW_SESSION` (`None` = locked).
    pub fn with_bitwarden_session(mut self, session: Option<Secret>) -> CliProvider {
        self.session = Session::Fixed(session);
        self
    }

    /// The executable that will run, or [`Error::NotInstalled`].
    pub fn executable(&self) -> Result<PathBuf> {
        if let Some(p) = &self.pinned {
            return if acceptable_executable(p) {
                Ok(p.clone())
            } else {
                Err(self.not_installed())
            };
        }
        let mut cached = self.resolved.lock().unwrap_or_else(|p| p.into_inner());
        if let Some(p) = cached.as_ref()
            && acceptable_executable(p)
        {
            return Ok(p.clone());
        }
        let found = locate(
            self.kind.executables(),
            &standard_dirs(self.kind),
            std::env::var_os("PATH").as_deref(),
        )
        .ok_or_else(|| self.not_installed())?;
        *cached = Some(found.clone());
        Ok(found)
    }

    fn not_installed(&self) -> Error {
        Error::NotInstalled(format!(
            "{} was not found; {}",
            self.kind.cli_name(),
            self.kind.install_hint()
        ))
    }

    fn command(&self, exe: &Path) -> Command {
        let mut cmd = Command::new(exe);
        cmd.env_clear();
        for (k, v) in std::env::vars_os() {
            if keep_env(self.kind, &k) {
                cmd.env(k, v);
            }
        }
        cmd.stdout(Stdio::piped()).stderr(Stdio::piped());
        #[cfg(unix)]
        {
            use std::os::unix::process::CommandExt;
            // Own process group, so timeout/cancel kills the CLI and anything it started.
            cmd.process_group(0);
        }
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            cmd.creation_flags(CREATE_NO_WINDOW);
        }
        cmd
    }

    fn bitwarden_session(&self) -> Option<Secret> {
        match &self.session {
            Session::ProcessEnv => std::env::var_os("BW_SESSION")
                .filter(|v| !v.is_empty())
                .map(|v| Secret::new(v.into_encoded_bytes())),
            Session::Fixed(s) => s.as_ref().map(|s| Secret::from_slice(s.expose())),
        }
    }
}

impl Provider for CliProvider {
    fn kind(&self) -> ProviderKind {
        self.kind
    }

    fn available(&self) -> Result<Version> {
        let exe = self.executable()?;
        let mut cmd = self.command(&exe);
        cmd.arg("--version").stdin(Stdio::null());
        let ctx = FetchContext {
            timeout: VERSION_TIMEOUT,
            ..FetchContext::default()
        };
        let out = run(cmd, None, &ctx, self.kind, &[])?;
        if !out.status.success() {
            return Err(failure(self.kind, out.status, &out.stderr));
        }
        let first = out.stdout.split(|b| *b == b'\n').next().unwrap_or(&[]);
        let text = sanitize(first, &[]);
        let version: String = text
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
            .chars()
            .take(64)
            .collect();
        Ok(Version {
            provider: self.kind,
            path: std::fs::canonicalize(&exe).unwrap_or(exe),
            version: if version.is_empty() {
                "unknown version".into()
            } else {
                version
            },
        })
    }

    fn fetch(&self, r: &ExternalRef, ctx: &FetchContext<'_>) -> Result<Secret> {
        if r.kind() != self.kind {
            return Err(Error::Invalid(format!(
                "a {} reference was sent to {}",
                r.kind(),
                self.kind
            )));
        }
        r.validate()?;
        if ctx.cancelled() {
            return Err(Error::Cancelled);
        }
        let exe = self.executable()?;
        let mut cmd = self.command(&exe);
        cmd.args(r.argv());
        let mut stdin_secret: Option<Secret> = None;
        match r {
            ExternalRef::OnePassword { .. } => {
                cmd.stdin(Stdio::null());
            }
            ExternalRef::Bitwarden { .. } => {
                let Some(session) = self.bitwarden_session() else {
                    return Err(Error::Locked(
                        "Bitwarden is locked: run `bw unlock` in a terminal and start MyXterm from that shell with the BW_SESSION it prints; MyXterm never asks for your Bitwarden master password".into(),
                    ));
                };
                cmd.env(
                    "BW_SESSION",
                    OsStr::new(std::str::from_utf8(session.expose()).map_err(|_| {
                        Error::Locked("BW_SESSION is not valid text; run `bw unlock` again".into())
                    })?),
                );
                cmd.stdin(Stdio::null());
            }
            ExternalRef::KeePassXc { database_path, .. } => {
                let Some(ask) = ctx.unlock else {
                    return Err(Error::Locked(
                        "KeePassXC needs the database password, and no password prompt is available here".into(),
                    ));
                };
                let file = database_path
                    .file_name()
                    .map(|f| f.to_string_lossy().into_owned())
                    .unwrap_or_default();
                let what = format!("Password for the KeePassXC database {file}");
                let Some(pw) = ask(self.kind, &what) else {
                    return Err(Error::Cancelled);
                };
                stdin_secret = Some(pw);
                cmd.stdin(Stdio::piped());
            }
        }
        let redact: Vec<&[u8]> = stdin_secret.iter().map(Secret::expose).collect();
        let out = run(cmd, stdin_secret.as_ref(), ctx, self.kind, &redact)?;
        drop(stdin_secret);
        if !out.status.success() {
            return Err(failure(self.kind, out.status, &out.stderr));
        }
        let mut bytes = out.stdout;
        trim_one_newline(&mut bytes);
        if bytes.is_empty() {
            return Err(Error::Provider(format!(
                "{} returned an empty secret",
                self.kind.cli_name()
            )));
        }
        Ok(Secret::new(std::mem::take(&mut *bytes)))
    }
}

/// Removes one trailing `\n` (or `\r\n`), nothing else.
pub(crate) fn trim_one_newline(b: &mut Vec<u8>) {
    if b.last() == Some(&b'\n') {
        b.pop();
        if b.last() == Some(&b'\r') {
            b.pop();
        }
    }
}

/// Environment variables passed to a provider CLI. Everything else is dropped: no `NODE_OPTIONS` (bw is a Node
/// program), `LD_PRELOAD`, `DYLD_*`, `SSH_ASKPASS*` or `MYXTERM_*`. `BW_SESSION` is added explicitly for Bitwarden.
const ENV_KEEP: &[&str] = &[
    "HOME",
    "USER",
    "LOGNAME",
    "PATH",
    "TMPDIR",
    "TMP",
    "TEMP",
    "LANG",
    "LC_ALL",
    "LC_CTYPE",
    "XDG_CONFIG_HOME",
    "XDG_DATA_HOME",
    "XDG_CACHE_HOME",
    "XDG_RUNTIME_DIR",
    "DBUS_SESSION_BUS_ADDRESS",
    "DISPLAY",
    "WAYLAND_DISPLAY",
    "HTTPS_PROXY",
    "HTTP_PROXY",
    "NO_PROXY",
    "NODE_EXTRA_CA_CERTS",
    "SSL_CERT_FILE",
    "SSL_CERT_DIR",
    // Windows
    "SYSTEMROOT",
    "WINDIR",
    "USERPROFILE",
    "APPDATA",
    "LOCALAPPDATA",
    "PROGRAMDATA",
    "PROGRAMFILES",
    "HOMEDRIVE",
    "HOMEPATH",
    "USERNAME",
    "COMPUTERNAME",
];

pub(crate) fn keep_env(kind: ProviderKind, name: &OsStr) -> bool {
    let Some(name) = name.to_str() else {
        return false;
    };
    // Proxy variables are conventionally lower case too; Windows names are case-insensitive.
    let upper = name.to_ascii_uppercase();
    let exact_or_folded = |k: &str| {
        if cfg!(windows) || k.ends_with("_PROXY") {
            upper == k
        } else {
            name == k
        }
    };
    if ENV_KEEP.iter().any(|k| exact_or_folded(k)) {
        return true;
    }
    match kind {
        // OP_ACCOUNT, OP_BIOMETRIC_UNLOCK_ENABLED, OP_SERVICE_ACCOUNT_TOKEN, ...
        ProviderKind::OnePassword => name.starts_with("OP_"),
        // BITWARDENCLI_APPDATA_DIR (BW_SESSION is set explicitly, from the session source).
        ProviderKind::Bitwarden => name.starts_with("BITWARDENCLI_"),
        ProviderKind::KeePassXc => false,
    }
}

/// The vendors' standard install directories for this OS, searched before `PATH`.
pub fn standard_dirs(kind: ProviderKind) -> Vec<PathBuf> {
    let mut dirs: Vec<PathBuf> = Vec::new();
    #[cfg(target_os = "macos")]
    {
        dirs.push("/opt/homebrew/bin".into());
        dirs.push("/usr/local/bin".into());
        if kind == ProviderKind::KeePassXc {
            dirs.push("/Applications/KeePassXC.app/Contents/MacOS".into());
        }
    }
    #[cfg(target_os = "linux")]
    {
        let _ = kind;
        dirs.push("/usr/bin".into());
        dirs.push("/usr/local/bin".into());
        dirs.push("/snap/bin".into());
    }
    #[cfg(windows)]
    {
        let env = |k: &str, d: &str| {
            std::env::var_os(k)
                .map(PathBuf::from)
                .unwrap_or_else(|| PathBuf::from(d))
        };
        let pf = env("ProgramFiles", r"C:\Program Files");
        dirs.push(pf.join(match kind {
            ProviderKind::OnePassword => "1Password CLI",
            ProviderKind::Bitwarden => "Bitwarden CLI",
            ProviderKind::KeePassXc => "KeePassXC",
        }));
        dirs.push(env("ProgramData", r"C:\ProgramData").join(r"chocolatey\bin"));
        if let Some(l) = std::env::var_os("LOCALAPPDATA") {
            dirs.push(PathBuf::from(l).join(r"Microsoft\WinGet\Links"));
        }
        if let Some(u) = std::env::var_os("USERPROFILE") {
            dirs.push(PathBuf::from(u).join(r"scoop\shims"));
        }
    }
    #[cfg(not(any(target_os = "macos", target_os = "linux", windows)))]
    {
        let _ = kind;
        dirs.push("/usr/local/bin".into());
        dirs.push("/usr/bin".into());
    }
    dirs
}

/// First acceptable executable named one of `names` in `dirs`, then in the absolute entries of `path` (relative and
/// empty entries, e.g. `.`, are skipped: a classic hijack). On Windows only `.exe` files are considered (never a
/// `.cmd`/`.bat`, which would run through `cmd.exe`).
pub fn locate(names: &[&str], dirs: &[PathBuf], path: Option<&OsStr>) -> Option<PathBuf> {
    let from_path: Vec<PathBuf> = path
        .map(|p| {
            std::env::split_paths(p)
                .filter(|d| d.is_absolute())
                .collect()
        })
        .unwrap_or_default();
    for dir in dirs.iter().chain(from_path.iter()) {
        for name in names {
            let mut candidate = dir.join(name);
            if cfg!(windows) {
                candidate.set_extension("exe");
            }
            if acceptable_executable(&candidate) {
                return Some(candidate);
            }
        }
    }
    None
}

/// A regular file (symlinks followed); on Unix executable and not world-writable.
pub(crate) fn acceptable_executable(p: &Path) -> bool {
    let Ok(meta) = std::fs::metadata(p) else {
        return false;
    };
    if !meta.is_file() || !p.is_absolute() {
        return false;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = meta.permissions().mode();
        mode & 0o111 != 0 && mode & 0o002 == 0
    }
    #[cfg(not(unix))]
    {
        true
    }
}

struct RawOutput {
    status: ExitStatus,
    stdout: Zeroizing<Vec<u8>>,
    /// Already sanitized.
    stderr: String,
}

fn kill_tree(child: &mut Child) {
    #[cfg(unix)]
    {
        if let Ok(pid) = i32::try_from(child.id()) {
            let _ = nix::sys::signal::killpg(
                nix::unistd::Pid::from_raw(pid),
                nix::sys::signal::Signal::SIGKILL,
            );
        }
    }
    let _ = child.kill();
    let _ = child.wait();
}

/// Reads at most `cap` bytes into a zeroizing buffer that never reallocates; sets `overflow` and stops if there's
/// more.
fn read_capped(mut r: impl Read, cap: usize, overflow: &AtomicBool) -> Zeroizing<Vec<u8>> {
    let mut buf = Zeroizing::new(Vec::with_capacity(cap));
    let mut chunk = Zeroizing::new([0u8; 1024]);
    loop {
        match r.read(&mut chunk[..]) {
            Ok(0) => break,
            Ok(n) => {
                if buf.len() + n > cap {
                    overflow.store(true, Ordering::SeqCst);
                    break;
                }
                buf.extend_from_slice(&chunk[..n]);
            }
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
            Err(_) => break,
        }
    }
    buf
}

/// Keeps the first `cap` bytes, drains the rest so the child never blocks on a full pipe.
fn read_drain(mut r: impl Read, cap: usize) -> Zeroizing<Vec<u8>> {
    let mut buf = Zeroizing::new(Vec::with_capacity(cap));
    let mut chunk = Zeroizing::new([0u8; 1024]);
    loop {
        match r.read(&mut chunk[..]) {
            Ok(0) => break,
            Ok(n) => {
                let room = cap - buf.len();
                buf.extend_from_slice(&chunk[..n.min(room)]);
            }
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
            Err(_) => break,
        }
    }
    buf
}

fn spawn(cmd: &mut Command, kind: ProviderKind) -> Result<Child> {
    let mut tries = 0;
    loop {
        match cmd.spawn() {
            Ok(c) => return Ok(c),
            // ETXTBSY: the executable was just written (tests, or an updater mid-install); retry briefly.
            Err(e) if e.raw_os_error() == Some(26) && cfg!(unix) && tries < 5 => {
                tries += 1;
                std::thread::sleep(Duration::from_millis(20));
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                return Err(Error::NotInstalled(format!(
                    "{} was not found; {}",
                    kind.cli_name(),
                    kind.install_hint()
                )));
            }
            Err(e) => {
                return Err(Error::Provider(format!(
                    "couldn't start {}: {}",
                    kind.cli_name(),
                    sanitize(e.to_string().as_bytes(), &[])
                )));
            }
        }
    }
}

/// Runs `cmd` to completion under `ctx`'s timeout and cancel flag. `stdin_secret` (plus a newline) is written to the
/// child's stdin, which is then closed. `redact` is removed from stderr before it's sanitized.
fn run(
    mut cmd: Command,
    stdin_secret: Option<&Secret>,
    ctx: &FetchContext<'_>,
    kind: ProviderKind,
    redact: &[&[u8]],
) -> Result<RawOutput> {
    let mut child = spawn(&mut cmd, kind)?;
    if let Some(mut stdin) = child.stdin.take() {
        if let Some(pw) = stdin_secret {
            let mut line = Zeroizing::new(Vec::with_capacity(pw.len() + 1));
            line.extend_from_slice(pw.expose());
            line.push(b'\n');
            // A tiny write into an empty pipe never blocks; a child that already exited (EPIPE) is reported below.
            let _ = stdin.write_all(&line);
        }
        drop(stdin);
    }
    let overflow = Arc::new(AtomicBool::new(false));
    let (Some(out), Some(err)) = (child.stdout.take(), child.stderr.take()) else {
        kill_tree(&mut child);
        return Err(Error::Provider("internal error: pipes not set up".into()));
    };
    let of = overflow.clone();
    let out_t = std::thread::spawn(move || read_capped(out, MAX_STDOUT, &of));
    let err_t = std::thread::spawn(move || read_drain(err, MAX_STDERR));
    let deadline = Instant::now() + ctx.timeout;
    let too_large = || {
        Error::Provider(format!(
            "{} printed more than {MAX_STDOUT} bytes; that isn't a password, nothing was used",
            kind.cli_name()
        ))
    };
    let timed_out = || {
        Error::Timeout(format!(
            "{} didn't answer within {} s",
            kind.cli_name(),
            ctx.timeout.as_secs_f32()
        ))
    };
    // Poll for exit (this runs only during a fetch, never while idle). The reader threads are not joined on the
    // error paths: they end when the killed group's pipes close.
    let mut status: Option<ExitStatus> = None;
    loop {
        if status.is_none() {
            match child.try_wait() {
                Ok(s) => status = s,
                Err(e) => {
                    kill_tree(&mut child);
                    return Err(Error::Provider(format!(
                        "waiting for {}: {}",
                        kind.cli_name(),
                        sanitize(e.to_string().as_bytes(), &[])
                    )));
                }
            }
        }
        if overflow.load(Ordering::SeqCst) {
            kill_tree(&mut child);
            return Err(too_large());
        }
        if status.is_some() && out_t.is_finished() && err_t.is_finished() {
            break;
        }
        if ctx.cancelled() {
            kill_tree(&mut child);
            return Err(Error::Cancelled);
        }
        if Instant::now() >= deadline {
            kill_tree(&mut child);
            return Err(timed_out());
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    let stdout = out_t
        .join()
        .map_err(|_| Error::Provider("internal error reading the CLI output".into()))?;
    let stderr = err_t.join().unwrap_or_default();
    if overflow.load(Ordering::SeqCst) {
        return Err(too_large());
    }
    let status = status.ok_or_else(|| Error::Provider("internal error: no exit status".into()))?;
    // Never let a secret printed on stdout (or the typed database password) reach a message via stderr.
    let mut needles: Vec<&[u8]> = redact.to_vec();
    if !status.success() && !stdout.is_empty() {
        needles.push(&stdout);
    }
    let stderr = sanitize(&stderr, &needles);
    Ok(RawOutput {
        status,
        stdout,
        stderr,
    })
}

/// Untrusted CLI text → a message fragment: `redact` needles replaced by `***`, control and bidi characters turned
/// into spaces, whitespace collapsed, at most [`MAX_MESSAGE`] characters.
pub fn sanitize(raw: &[u8], redact: &[&[u8]]) -> String {
    let mut bytes = Zeroizing::new(raw.to_vec());
    for needle in redact {
        let needle = trim_ws(needle);
        if needle.is_empty() {
            continue;
        }
        let mut out = Zeroizing::new(Vec::with_capacity(bytes.len()));
        let mut i = 0;
        while i < bytes.len() {
            if bytes[i..].starts_with(needle) {
                out.extend_from_slice(b"***");
                i += needle.len();
            } else {
                out.push(bytes[i]);
                i += 1;
            }
        }
        bytes = out;
    }
    let text = String::from_utf8_lossy(&bytes);
    let mut out = String::new();
    let mut count = 0;
    let mut space = false;
    for ch in text.chars() {
        let ch = if is_unsafe_char(ch) || ch.is_whitespace() {
            ' '
        } else {
            ch
        };
        if ch == ' ' {
            if space || out.is_empty() {
                continue;
            }
            space = true;
        } else {
            space = false;
        }
        if count == MAX_MESSAGE {
            out.push('\u{2026}');
            break;
        }
        out.push(ch);
        count += 1;
    }
    out.truncate(out.trim_end().len());
    out
}

fn trim_ws(b: &[u8]) -> &[u8] {
    let start = b
        .iter()
        .position(|c| !c.is_ascii_whitespace())
        .unwrap_or(b.len());
    let end = b
        .iter()
        .rposition(|c| !c.is_ascii_whitespace())
        .map_or(start, |e| e + 1);
    &b[start..end.max(start)]
}

/// Maps a non-zero exit to an error. `stderr` is already sanitized; it only shapes the hint, never a decision.
fn failure(kind: ProviderKind, status: ExitStatus, stderr: &str) -> Error {
    let code = status
        .code()
        .map_or_else(|| "a signal".to_string(), |c| format!("status {c}"));
    let detail = if stderr.is_empty() {
        String::from("no message")
    } else {
        stderr.to_string()
    };
    let lower = stderr.to_ascii_lowercase();
    match kind {
        ProviderKind::Bitwarden
            if lower.contains("locked")
                || lower.contains("not logged in")
                || lower.contains("session") =>
        {
            Error::Locked(format!(
                "Bitwarden is locked or not logged in ({detail}); run `bw unlock` in a terminal and start MyXterm from that shell"
            ))
        }
        ProviderKind::OnePassword
            if lower.contains("not currently signed in")
                || lower.contains("not signed in")
                || lower.contains("authorization")
                || lower.contains("app integration") =>
        {
            Error::Locked(format!(
                "1Password CLI isn't signed in ({detail}); unlock the 1Password app and turn on Settings > Developer > Integrate with 1Password CLI"
            ))
        }
        ProviderKind::KeePassXc
            if lower.contains("invalid credentials") || lower.contains("wrong password") =>
        {
            Error::Provider(format!(
                "KeePassXC couldn't open the database: wrong password or key file ({detail})"
            ))
        }
        _ => Error::Provider(format!("{} exited with {code}: {detail}", kind.cli_name())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const UUID: &str = "0b2c5f3e-1a2b-4c3d-9e8f-0123456789ab";

    #[test]
    fn op_refs_are_validated() {
        for ok in [
            "op://Private/Core switch/password",
            "op://vault/item/section/field",
            "op://v/i/f",
        ] {
            assert!(valid_op_ref(ok), "{ok}");
        }
        for bad in [
            "",
            "op://",
            "op://vault/item",
            "op://vault//field",
            "op://vault/item/ /",
            "op://a/b/c/d/e",
            "op:/vault/item/field",
            "https://vault/item/field",
            "-op://v/i/f",
            "op://v/i/f\n--account=evil",
            "op://v/i/f\u{0007}",
            "op://v/i/\u{202E}f",
        ] {
            assert!(!valid_op_ref(bad), "{bad:?}");
        }
        assert!(!valid_op_ref(&format!("op://v/i/{}", "f".repeat(600))));
    }

    #[test]
    fn bitwarden_ids_are_uuids() {
        assert!(valid_bitwarden_id(UUID));
        assert!(valid_bitwarden_id(&UUID.to_uppercase()));
        for bad in [
            "",
            "github.com",
            "--session=x",
            "0b2c5f3e1a2b4c3d9e8f0123456789ab",
            "0b2c5f3e-1a2b-4c3d-9e8f-0123456789a",
            "0b2c5f3e-1a2b-4c3d-9e8f-0123456789abc",
            "0b2c5f3e-1a2b-4c3d-9e8f-0123456789ag",
            "0b2c5f3e_1a2b-4c3d-9e8f-0123456789ab",
        ] {
            assert!(!valid_bitwarden_id(bad), "{bad:?}");
        }
    }

    #[test]
    fn keepassxc_refs_are_validated() {
        let dir = tmpdir("kdbx");
        let db = dir.join("lab.kdbx");
        std::fs::write(&db, b"not a real database").expect("write");
        let ok = ExternalRef::KeePassXc {
            database_path: db.clone(),
            entry_path: "Network/core-switch".into(),
        };
        ok.validate().expect("valid");
        let upper = dir.join("LAB.KDBX");
        std::fs::write(&upper, b"x").expect("write");
        ExternalRef::KeePassXc {
            database_path: upper,
            entry_path: "e".into(),
        }
        .validate()
        .expect("case-insensitive extension");

        let bad = |p: PathBuf, e: &str| {
            ExternalRef::KeePassXc {
                database_path: p,
                entry_path: e.into(),
            }
            .validate()
            .is_err()
        };
        assert!(bad(dir.join("missing.kdbx"), "e"), "missing file");
        assert!(bad(PathBuf::from("lab.kdbx"), "e"), "relative path");
        let txt = dir.join("lab.txt");
        std::fs::write(&txt, b"x").expect("write");
        assert!(bad(txt, "e"), "not .kdbx");
        assert!(bad(dir.clone(), "e"), "directory");
        assert!(bad(db.clone(), ""), "empty entry");
        assert!(bad(db.clone(), "   "), "blank entry");
        assert!(
            bad(db.clone(), "--key-file=/etc/passwd"),
            "option-like entry"
        );
        assert!(bad(db.clone(), "a\nb"), "control char");
        assert!(bad(db.clone(), &"x".repeat(MAX_ENTRY_PATH + 1)), "too long");
        // Syntax-only validation never touches the file system.
        ExternalRef::KeePassXc {
            database_path: dir.join("missing.kdbx"),
            entry_path: "e".into(),
        }
        .validate_syntax()
        .expect("syntax ok");
    }

    #[test]
    fn argv_is_structured_one_value_per_argument() {
        let op = ExternalRef::OnePassword {
            item_ref: "op://Private/Core switch/password".into(),
        };
        assert_eq!(
            op.argv(),
            ["read", "--no-newline", "op://Private/Core switch/password"]
                .map(OsString::from)
                .to_vec()
        );
        let bw = ExternalRef::Bitwarden {
            item_id: UUID.into(),
            field: BitwardenField::Password,
        };
        assert_eq!(
            bw.argv(),
            ["get", "password", UUID, "--nointeraction"]
                .map(OsString::from)
                .to_vec()
        );
        let kp = ExternalRef::KeePassXc {
            database_path: "/home/me/My Vault.kdbx".into(),
            entry_path: "Network/core switch; rm -rf ~".into(),
        };
        assert_eq!(
            kp.argv(),
            [
                "show",
                "-s",
                "-a",
                "password",
                "/home/me/My Vault.kdbx",
                "Network/core switch; rm -rf ~"
            ]
            .map(OsString::from)
            .to_vec()
        );
        assert_eq!(op.kind(), ProviderKind::OnePassword);
        assert_eq!(bw.kind(), ProviderKind::Bitwarden);
        assert_eq!(kp.kind(), ProviderKind::KeePassXc);
    }

    #[test]
    fn sanitize_strips_controls_redacts_and_caps() {
        assert_eq!(
            sanitize(b"\x1b[31merror:\x1b[0m item\r\n\tnot found\x07", &[]),
            "[31merror: [0m item not found"
        );
        assert_eq!(sanitize("a\u{202E}b\u{2066}c".as_bytes(), &[]), "a b c");
        assert_eq!(
            sanitize(b"bad password hunter2 given", &[b"hunter2\n"]),
            "bad password *** given"
        );
        let long = sanitize(&[b'x'; 5000], &[]);
        assert_eq!(long.chars().count(), MAX_MESSAGE + 1);
        assert!(long.ends_with('\u{2026}'));
        assert_eq!(
            sanitize(&[0xff, 0xfe, b'o', b'k'], &[]),
            "\u{fffd}\u{fffd}ok"
        );
        assert_eq!(sanitize(b"   \n\n ", &[]), "");
    }

    #[test]
    fn trims_exactly_one_newline() {
        let t = |s: &[u8]| {
            let mut v = s.to_vec();
            trim_one_newline(&mut v);
            v
        };
        assert_eq!(t(b"abc\n"), b"abc");
        assert_eq!(t(b"abc\r\n"), b"abc");
        assert_eq!(t(b"abc\n\n"), b"abc\n");
        assert_eq!(t(b" abc "), b" abc ");
        assert_eq!(t(b"abc"), b"abc");
    }

    #[test]
    fn environment_is_an_allowlist() {
        let k = |kind, n: &str| keep_env(kind, OsStr::new(n));
        assert!(k(ProviderKind::OnePassword, "HOME"));
        assert!(k(ProviderKind::OnePassword, "PATH"));
        assert!(k(ProviderKind::OnePassword, "OP_ACCOUNT"));
        assert!(k(ProviderKind::Bitwarden, "https_proxy"));
        assert!(k(ProviderKind::Bitwarden, "BITWARDENCLI_APPDATA_DIR"));
        for (kind, name) in [
            (ProviderKind::Bitwarden, "NODE_OPTIONS"),
            (ProviderKind::Bitwarden, "BW_SESSION"),
            (ProviderKind::Bitwarden, "OP_SERVICE_ACCOUNT_TOKEN"),
            (ProviderKind::KeePassXc, "OP_ACCOUNT"),
            (ProviderKind::KeePassXc, "LD_PRELOAD"),
            (ProviderKind::OnePassword, "DYLD_INSERT_LIBRARIES"),
            (ProviderKind::OnePassword, "SSH_ASKPASS"),
            (ProviderKind::OnePassword, "MYXTERM_DEV_KEYCHAIN"),
        ] {
            assert!(!k(kind, name), "{name} passed to {kind}");
        }
    }

    #[test]
    fn canary_never_in_debug_or_display() {
        let canary = "CANARY-7f3a9c";
        let s = Secret::from_slice(canary.as_bytes());
        assert!(!format!("{s:?}").contains(canary));
        let e = failure_for_test(canary);
        assert!(!format!("{e:?}").contains(canary));
        assert!(!e.to_string().contains(canary));
    }

    fn failure_for_test(canary: &str) -> Error {
        // A stderr that echoed the secret, redacted the way `run` does it.
        let stderr = sanitize(format!("oops {canary}").as_bytes(), &[canary.as_bytes()]);
        #[cfg(unix)]
        let status = {
            use std::os::unix::process::ExitStatusExt;
            ExitStatus::from_raw(1 << 8)
        };
        #[cfg(windows)]
        let status = {
            use std::os::windows::process::ExitStatusExt;
            ExitStatus::from_raw(1)
        };
        failure(ProviderKind::OnePassword, status, &stderr)
    }

    fn tmpdir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("myxterm-ext-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("mkdir");
        dir
    }

    #[cfg(unix)]
    mod fake_cli {
        //! Fake provider CLIs: small `/bin/sh` scripts in a temp dir. They never touch a real vault.
        use super::*;
        use std::os::unix::fs::PermissionsExt;

        const CANARY: &str = "CANARY-SECRET-d41d8cd9";
        const DB_PASS: &str = "CANARY-DBPASS-8f00b204";

        fn script(dir: &Path, name: &str, body: &str) -> PathBuf {
            let p = dir.join(name);
            std::fs::write(&p, format!("#!/bin/sh\n{body}\n")).expect("write script");
            std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).expect("chmod");
            p
        }

        fn op_ref() -> ExternalRef {
            ExternalRef::OnePassword {
                item_ref: "op://Lab/Core switch/password".into(),
            }
        }

        fn quick() -> FetchContext<'static> {
            FetchContext {
                timeout: Duration::from_secs(10),
                ..FetchContext::default()
            }
        }

        fn assert_clean(e: &Error) {
            for s in [format!("{e:?}"), e.to_string()] {
                assert!(!s.contains(CANARY), "secret leaked: {s}");
                assert!(!s.contains(DB_PASS), "db password leaked: {s}");
            }
        }

        #[test]
        fn op_stdout_is_the_secret_and_argv_is_exact() {
            let dir = tmpdir("op-ok");
            let argv = dir.join("argv");
            let exe = script(
                &dir,
                "op",
                &format!(
                    "printf '%s\\n' \"$@\" > '{}'\nprintf '%s\\n' '{CANARY}'",
                    argv.display()
                ),
            );
            let p = CliProvider::with_executable(ProviderKind::OnePassword, &exe);
            let s = p.fetch(&op_ref(), &quick()).expect("fetch");
            assert_eq!(
                s.expose(),
                CANARY.as_bytes(),
                "one trailing newline trimmed"
            );
            assert_eq!(format!("{s:?}"), "Secret(***)");
            assert_eq!(
                std::fs::read_to_string(&argv).expect("argv"),
                "read\n--no-newline\nop://Lab/Core switch/password\n"
            );
        }

        #[test]
        fn version_probe_reports_path_and_sanitized_version() {
            let dir = tmpdir("op-version");
            let exe = script(&dir, "op", "printf '2.30.0\\033[0m\\n'");
            let v = CliProvider::with_executable(ProviderKind::OnePassword, &exe)
                .available()
                .expect("available");
            assert_eq!(v.version, "2.30.0 [0m");
            assert_eq!(v.path, std::fs::canonicalize(&exe).expect("canon"));
            let missing = CliProvider::with_executable(ProviderKind::OnePassword, dir.join("nope"));
            assert!(matches!(missing.available(), Err(Error::NotInstalled(_))));
            assert!(
                missing
                    .available()
                    .unwrap_err()
                    .to_string()
                    .contains("not found")
            );
        }

        #[test]
        fn oversized_stdout_is_rejected() {
            let dir = tmpdir("op-big");
            let exe = script(
                &dir,
                "op",
                &format!(
                    "i=0; while [ $i -lt 100 ]; do printf '%s' '{}'; i=$((i+1)); done",
                    "A".repeat(100)
                ),
            );
            let e = CliProvider::with_executable(ProviderKind::OnePassword, &exe)
                .fetch(&op_ref(), &quick())
                .expect_err("too large");
            assert!(matches!(e, Error::Provider(_)), "{e:?}");
            assert!(e.to_string().contains("more than 4096 bytes"));
            // Exactly at the cap is fine.
            let exe = script(
                &dir,
                "op2",
                &format!("printf '%s' '{}'", "B".repeat(MAX_STDOUT)),
            );
            let s = CliProvider::with_executable(ProviderKind::OnePassword, &exe)
                .fetch(&op_ref(), &quick())
                .expect("at cap");
            assert_eq!(s.len(), MAX_STDOUT);
        }

        #[test]
        fn timeout_kills_the_cli_and_its_children() {
            let dir = tmpdir("op-slow");
            let pidfile = dir.join("child.pid");
            let exe = script(
                &dir,
                "op",
                &format!("sleep 30 &\necho $! > '{}'\nwait", pidfile.display()),
            );
            let started = Instant::now();
            let e = CliProvider::with_executable(ProviderKind::OnePassword, &exe)
                .fetch(
                    &op_ref(),
                    &FetchContext {
                        // Long enough for a freshly written script to start (first exec of a new file is slow
                        // on macOS), short against the script's 30 s sleep.
                        timeout: Duration::from_secs(3),
                        ..FetchContext::default()
                    },
                )
                .expect_err("timeout");
            assert!(matches!(e, Error::Timeout(_)), "{e:?}");
            assert!(started.elapsed() < Duration::from_secs(10));
            // The grandchild (`sleep`) was in the killed process group.
            let pid: i32 = std::fs::read_to_string(&pidfile)
                .expect("pid")
                .trim()
                .parse()
                .expect("int");
            let mut gone = false;
            for _ in 0..100 {
                if nix::sys::signal::kill(nix::unistd::Pid::from_raw(pid), None).is_err() {
                    gone = true;
                    break;
                }
                std::thread::sleep(Duration::from_millis(20));
            }
            assert!(gone, "orphaned grandchild {pid}");
        }

        #[test]
        fn cancel_stops_a_running_fetch() {
            let dir = tmpdir("op-cancel");
            let exe = script(&dir, "op", "sleep 30");
            let cancel = Cancel::new();
            let c2 = cancel.clone();
            let t = std::thread::spawn(move || {
                std::thread::sleep(Duration::from_millis(150));
                c2.cancel();
            });
            let started = Instant::now();
            let e = CliProvider::with_executable(ProviderKind::OnePassword, &exe)
                .fetch(
                    &op_ref(),
                    &FetchContext {
                        cancel: Some(&cancel),
                        ..FetchContext::default()
                    },
                )
                .expect_err("cancelled");
            t.join().expect("join");
            assert!(matches!(e, Error::Cancelled), "{e:?}");
            assert!(started.elapsed() < Duration::from_secs(5));
        }

        #[test]
        fn nonzero_exit_maps_and_sanitizes_stderr_without_leaking_stdout() {
            let dir = tmpdir("op-fail");
            let exe = script(
                &dir,
                "op",
                &format!(
                    "printf '%s' '{CANARY}'\nprintf '\\033[2J[ERROR] item {CANARY} \\342\\200\\256not found\\n%s' \"$(printf 'x%.0s' $(seq 1 400))\" >&2\nexit 3"
                ),
            );
            let e = CliProvider::with_executable(ProviderKind::OnePassword, &exe)
                .fetch(&op_ref(), &quick())
                .expect_err("fails");
            let msg = e.to_string();
            assert!(matches!(e, Error::Provider(_)), "{e:?}");
            assert!(msg.contains("exited with status 3"), "{msg}");
            assert!(msg.contains("[ERROR] item *** not found"), "{msg}");
            assert!(!msg.chars().any(is_unsafe_char), "{msg:?}");
            assert!(
                msg.chars().count() < MAX_MESSAGE + 200,
                "uncapped: {}",
                msg.len()
            );
            assert_clean(&e);

            let exe = script(
                &dir,
                "op-locked",
                "echo '[ERROR] You are not currently signed in.' >&2; exit 1",
            );
            let e = CliProvider::with_executable(ProviderKind::OnePassword, &exe)
                .fetch(&op_ref(), &quick())
                .expect_err("locked");
            assert!(matches!(e, Error::Locked(_)), "{e:?}");

            let exe = script(&dir, "op-empty", "exit 0");
            let e = CliProvider::with_executable(ProviderKind::OnePassword, &exe)
                .fetch(&op_ref(), &quick())
                .expect_err("empty");
            assert!(e.to_string().contains("empty secret"));
        }

        #[test]
        fn bitwarden_needs_an_existing_session_and_gets_it_via_env_only() {
            let dir = tmpdir("bw");
            let log = dir.join("log");
            let exe = script(
                &dir,
                "bw",
                &format!(
                    "printf 'argv=%s\\n' \"$*\" > '{l}'\nprintf 'session=%s\\n' \"$BW_SESSION\" >> '{l}'\nprintf 'node=%s\\n' \"$NODE_OPTIONS\" >> '{l}'\nprintf '%s' '{CANARY}'",
                    l = log.display()
                ),
            );
            let r = ExternalRef::Bitwarden {
                item_id: UUID.into(),
                field: BitwardenField::Password,
            };
            let locked = CliProvider::with_executable(ProviderKind::Bitwarden, &exe)
                .with_bitwarden_session(None);
            let e = locked.fetch(&r, &quick()).expect_err("locked");
            assert!(matches!(e, Error::Locked(_)), "{e:?}");
            assert!(e.to_string().contains("bw unlock"));
            assert!(!log.exists(), "the CLI must not run without a session");

            let p = CliProvider::with_executable(ProviderKind::Bitwarden, &exe)
                .with_bitwarden_session(Some(Secret::from_slice(b"fake-session-key")));
            let s = p.fetch(&r, &quick()).expect("fetch");
            assert_eq!(s.expose(), CANARY.as_bytes());
            let log = std::fs::read_to_string(&log).expect("log");
            assert!(
                log.contains(&format!("argv=get password {UUID} --nointeraction")),
                "{log}"
            );
            assert!(log.contains("session=fake-session-key"), "{log}");
            assert!(log.contains("node=\n"), "NODE_OPTIONS must not pass: {log}");
            assert!(!log.contains("fake-session-key --"), "session not in argv");

            let exe = script(&dir, "bw-locked", "echo 'Vault is locked.' >&2; exit 1");
            let e = CliProvider::with_executable(ProviderKind::Bitwarden, &exe)
                .with_bitwarden_session(Some(Secret::from_slice(b"stale")))
                .fetch(&r, &quick())
                .expect_err("locked");
            assert!(matches!(e, Error::Locked(_)), "{e:?}");
        }

        #[test]
        fn keepassxc_password_goes_to_stdin_never_argv_or_env() {
            let dir = tmpdir("kpxc");
            let db = dir.join("lab.kdbx");
            std::fs::write(&db, b"fake").expect("db");
            let report = dir.join("report");
            // Exit 9 if the password shows up in argv, 8 if in the environment; 1 if stdin didn't carry it.
            let exe = script(
                &dir,
                "keepassxc-cli",
                &format!(
                    "for a in \"$@\"; do case \"$a\" in *{DB_PASS}*) exit 9;; esac; done\n\
                     env | grep -q '{DB_PASS}' && exit 8\n\
                     printf '%s\\n' \"$@\" > '{r}'\n\
                     printf 'Enter password to unlock %s: ' \"$5\" >&2\n\
                     IFS= read -r pw\n\
                     if [ \"$pw\" = '{DB_PASS}' ]; then printf '%s\\n' '{CANARY}'; else echo \"Error: Invalid credentials were provided ($pw)\" >&2; exit 1; fi",
                    r = report.display()
                ),
            );
            let r = ExternalRef::KeePassXc {
                database_path: db.clone(),
                entry_path: "Network/core switch".into(),
            };
            let p = CliProvider::with_executable(ProviderKind::KeePassXc, &exe);

            // No prompt available: refused before anything runs.
            let e = p.fetch(&r, &quick()).expect_err("no prompt");
            assert!(matches!(e, Error::Locked(_)), "{e:?}");
            assert!(!report.exists());

            // The user cancels the prompt.
            let cancel_prompt = |_: ProviderKind, _: &str| -> Option<Secret> { None };
            let e = p
                .fetch(
                    &r,
                    &FetchContext {
                        unlock: Some(&cancel_prompt),
                        ..quick()
                    },
                )
                .expect_err("cancelled");
            assert!(matches!(e, Error::Cancelled));

            // The right password, asked exactly once, delivered on stdin.
            let asked = std::sync::atomic::AtomicUsize::new(0);
            let prompt = |k: ProviderKind, what: &str| -> Option<Secret> {
                assert_eq!(k, ProviderKind::KeePassXc);
                assert!(what.contains("lab.kdbx"), "{what}");
                asked.fetch_add(1, Ordering::SeqCst);
                Some(Secret::from_slice(DB_PASS.as_bytes()))
            };
            let s = p
                .fetch(
                    &r,
                    &FetchContext {
                        unlock: Some(&prompt),
                        ..quick()
                    },
                )
                .expect("fetch");
            assert_eq!(s.expose(), CANARY.as_bytes());
            assert_eq!(asked.load(Ordering::SeqCst), 1);
            assert_eq!(
                std::fs::read_to_string(&report).expect("argv"),
                format!(
                    "show\n-s\n-a\npassword\n{}\nNetwork/core switch\n",
                    db.display()
                )
            );

            // A wrong password: the CLI echoes it on stderr; the message must not.
            let wrong = |_: ProviderKind, _: &str| -> Option<Secret> {
                Some(Secret::from_slice(b"wrong-pass-123"))
            };
            let e = p
                .fetch(
                    &r,
                    &FetchContext {
                        unlock: Some(&wrong),
                        ..quick()
                    },
                )
                .expect_err("wrong password");
            assert!(e.to_string().contains("wrong password"), "{e}");
            assert!(!e.to_string().contains("wrong-pass-123"), "{e}");
            assert_clean(&e);

            // A database that vanished is reported before the CLI runs.
            let gone = ExternalRef::KeePassXc {
                database_path: dir.join("gone.kdbx"),
                entry_path: "e".into(),
            };
            assert!(matches!(
                p.fetch(
                    &gone,
                    &FetchContext {
                        unlock: Some(&prompt),
                        ..quick()
                    }
                ),
                Err(Error::Invalid(_))
            ));
        }

        #[test]
        fn test_source_reports_length_never_the_value() {
            let dir = tmpdir("test-source");
            let exe = script(
                &dir,
                "op",
                &format!(
                    "if [ \"$1\" = --version ]; then echo 2.30.0; else printf '%s' '{CANARY}'; fi"
                ),
            );
            let p = CliProvider::with_executable(ProviderKind::OnePassword, &exe);
            let r = test_source(&p, &op_ref(), &quick()).expect("test");
            assert_eq!(r.chars, CANARY.chars().count());
            assert_eq!(r.version.version, "2.30.0");
            assert!(!format!("{r:?}").contains(CANARY));
        }

        #[test]
        fn a_reference_for_another_provider_is_refused() {
            let dir = tmpdir("mismatch");
            let exe = script(&dir, "bw", "exit 0");
            let e = CliProvider::with_executable(ProviderKind::Bitwarden, &exe)
                .fetch(&op_ref(), &quick())
                .expect_err("mismatch");
            assert!(matches!(e, Error::Invalid(_)));
        }

        #[test]
        fn locate_prefers_standard_dirs_and_skips_unsafe_candidates() {
            let root = tmpdir("locate");
            let std_dir = root.join("std");
            let path_dir = root.join("path");
            let ww = root.join("ww");
            for d in [&std_dir, &path_dir, &ww] {
                std::fs::create_dir_all(d).expect("mkdir");
            }
            let in_path = script(&path_dir, "op", "exit 0");
            let joined =
                std::env::join_paths([PathBuf::from("."), PathBuf::from(""), path_dir.clone()])
                    .expect("join");
            assert_eq!(
                locate(
                    &["op"],
                    std::slice::from_ref(&std_dir),
                    Some(joined.as_os_str())
                ),
                Some(in_path.clone())
            );
            let in_std = script(&std_dir, "op", "exit 0");
            assert_eq!(
                locate(
                    &["op"],
                    std::slice::from_ref(&std_dir),
                    Some(joined.as_os_str())
                ),
                Some(in_std),
                "standard install dir wins over PATH"
            );
            // World-writable or non-executable files are never picked.
            let bad = script(&ww, "bw", "exit 0");
            std::fs::set_permissions(&bad, std::fs::Permissions::from_mode(0o777)).expect("chmod");
            let noexec = ww.join("keepassxc-cli");
            std::fs::write(&noexec, "x").expect("write");
            std::fs::set_permissions(&noexec, std::fs::Permissions::from_mode(0o644))
                .expect("chmod");
            assert_eq!(locate(&["bw"], std::slice::from_ref(&ww), None), None);
            assert_eq!(
                locate(&["keepassxc-cli"], std::slice::from_ref(&ww), None),
                None
            );
            // A relative PATH entry is never searched, even if it holds the tool.
            let rel = std::env::join_paths([PathBuf::from("path")]).expect("join");
            assert_eq!(locate(&["op"], &[], Some(&rel)), None);
            // Alternate names (Snap's keepassxc.cli).
            let snap = script(&path_dir, "keepassxc.cli", "exit 0");
            assert_eq!(
                locate(
                    ProviderKind::KeePassXc.executables(),
                    &[],
                    Some(path_dir.as_os_str())
                ),
                Some(snap)
            );
        }

        /// Read-only `--version` checks against real CLIs, if installed. Never reads a vault.
        #[test]
        fn real_cli_version_probe_if_installed() {
            for kind in ProviderKind::ALL {
                match CliProvider::system(kind).available() {
                    Ok(v) => eprintln!("{kind}: {} at {}", v.version, v.path.display()),
                    Err(e) => eprintln!("{kind}: {e}"),
                }
            }
        }
    }
}
