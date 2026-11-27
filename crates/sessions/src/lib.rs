//! Saved sessions and OpenSSH config import.
//!
//! v0.2 storage is a single TOML file in the platform's app-data directory (written atomically). It holds no secrets:
//! passwords and keys stay in the OS keychain / ssh-agent / key files (CLAUDE.md §5). The SQLite store and linked TOML
//! folders of UI_SPEC §7 replace this file in M07 without changing the `Entry` model.

#![forbid(unsafe_code)]

pub mod demo;
pub mod mobaxterm;
pub mod putty;
pub mod securecrt;
pub mod ssh_config;

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// Where a session comes from; imported entries are read-only.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Origin {
    #[default]
    Saved,
    SshConfig,
}

/// Session type (the icon row of the session editor). Only types that really work are listed; new ones are
/// added together with their transport.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    #[default]
    Ssh,
    /// Local shell on this machine (`host` unused).
    Local,
    /// Serial console (`serial` holds the port and line settings; `host` unused).
    Serial,
    /// Telnet (cleartext): `host`, and `port` (default 23).
    Telnet,
    /// Remote Desktop, opened in the system client (SESS-111): `host`, `user`, `port` (default 3389), `desktop`.
    Rdp,
    /// VNC, opened in the system viewer (SESS-111): `host`, `port` (default 5900), `desktop`.
    Vnc,
    /// Mosh through the external `mosh` client (PROTO-002): `host`, `user`, `port` (the SSH port, default 22).
    Mosh,
}

impl Kind {
    pub fn is_default(&self) -> bool {
        *self == Kind::Ssh
    }

    /// Display name ("SSH", "RDP" …).
    pub fn name(self) -> &'static str {
        match self {
            Kind::Ssh => "SSH",
            Kind::Local => "Local shell",
            Kind::Serial => "Serial",
            Kind::Telnet => "Telnet",
            Kind::Rdp => "RDP",
            Kind::Vnc => "VNC",
            Kind::Mosh => "Mosh",
        }
    }

    /// RDP or VNC: opened in an external client, never in a terminal tab.
    pub fn is_remote_desktop(self) -> bool {
        matches!(self, Kind::Rdp | Kind::Vnc)
    }
}

fn is_false(b: &bool) -> bool {
    !*b
}

/// Default telnet port.
pub const TELNET_PORT: u16 = 23;
/// Default Remote Desktop port.
pub const RDP_PORT: u16 = 3389;
/// Default VNC port (display :0).
pub const VNC_PORT: u16 = 5900;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Parity {
    #[default]
    None,
    Odd,
    Even,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Flow {
    #[default]
    None,
    /// Hardware flow control.
    RtsCts,
    /// Software flow control.
    XonXoff,
}

fn default_baud() -> u32 {
    9600
}
fn is_default_baud(b: &u32) -> bool {
    *b == 9600
}
fn default_data_bits() -> u8 {
    8
}
fn is_default_data_bits(b: &u8) -> bool {
    *b == 8
}
fn default_stop_bits() -> u8 {
    1
}
fn is_default_stop_bits(b: &u8) -> bool {
    *b == 1
}
fn is_default<T: Default + PartialEq>(v: &T) -> bool {
    *v == T::default()
}

/// Serial port and line settings (SER-001). Defaults are 9600 8N1 without flow control; only what differs is
/// written.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SerialOptions {
    /// `/dev/cu.usbserial-1410`, `/dev/ttyUSB0`, `COM3`.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub port: String,
    #[serde(default = "default_baud", skip_serializing_if = "is_default_baud")]
    pub baud: u32,
    #[serde(
        default = "default_data_bits",
        skip_serializing_if = "is_default_data_bits"
    )]
    pub data_bits: u8,
    #[serde(default, skip_serializing_if = "is_default")]
    pub parity: Parity,
    #[serde(
        default = "default_stop_bits",
        skip_serializing_if = "is_default_stop_bits"
    )]
    pub stop_bits: u8,
    #[serde(default, skip_serializing_if = "is_default")]
    pub flow: Flow,
    /// BREAK length in milliseconds; `None` = 250 ms.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub break_ms: Option<u32>,
}

impl Default for SerialOptions {
    fn default() -> Self {
        SerialOptions {
            port: String::new(),
            baud: default_baud(),
            data_bits: default_data_bits(),
            parity: Parity::None,
            stop_bits: default_stop_bits(),
            flow: Flow::None,
            break_ms: None,
        }
    }
}

impl SerialOptions {
    pub fn is_default(&self) -> bool {
        *self == SerialOptions::default()
    }

    /// "9600 8N1", with the flow control when it isn't none: "115200 8N1 RTS/CTS".
    pub fn summary(&self) -> String {
        let p = match self.parity {
            Parity::None => 'N',
            Parity::Odd => 'O',
            Parity::Even => 'E',
        };
        let flow = match self.flow {
            Flow::None => "",
            Flow::RtsCts => " RTS/CTS",
            Flow::XonXoff => " XON/XOFF",
        };
        format!(
            "{} {}{p}{}{flow}",
            self.baud, self.data_bits, self.stop_bits
        )
    }
}

/// "Advanced SSH settings" of the session editor. Every option maps to one structured `ssh -o` argument;
/// nothing is passed through a shell.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct SshOptions {
    #[serde(default, skip_serializing_if = "is_false")]
    pub compression: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub x11: bool,
    /// Agent forwarding (`ForwardAgent`): off by default, shown with a warning in the editor.
    #[serde(default, skip_serializing_if = "is_false")]
    pub agent_forwarding: bool,
    /// `ServerAliveInterval` in seconds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub keepalive_secs: Option<u32>,
    /// Command run on the remote instead of the login shell (`RemoteCommand`), e.g. `sudo -i`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub remote_command: Option<String>,
    /// `ConnectTimeout` in seconds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub connect_timeout_secs: Option<u32>,
    /// Which SSH implementation opens the terminal. Written only when it differs from this platform's default.
    #[serde(default, skip_serializing_if = "Engine::is_platform_default")]
    pub engine: Engine,
}

/// The SSH implementation behind a session's terminal (ADR-0004).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Engine {
    /// The system OpenSSH client in a PTY (reads `~/.ssh/config`; ControlMaster shares the connection with Files).
    System,
    /// MyXterm's built-in engine (russh): in-pane sign-in cards and stored passwords.
    Builtin,
}

impl Engine {
    /// System OpenSSH on macOS and Linux; the built-in engine on Windows, whose OpenSSH has no ControlMaster.
    pub const fn platform_default() -> Engine {
        if cfg!(windows) {
            Engine::Builtin
        } else {
            Engine::System
        }
    }

    pub fn is_platform_default(&self) -> bool {
        *self == Engine::platform_default()
    }
}

impl Default for Engine {
    fn default() -> Engine {
        Engine::platform_default()
    }
}

impl SshOptions {
    pub fn is_default(&self) -> bool {
        *self == SshOptions::default()
    }
}

/// RDP / VNC settings (SESS-111). The client asks for the password itself: MyXterm never writes one to a file or a
/// command line.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct DesktopOptions {
    /// Id of a saved SSH session whose connection carries a local forward to `host:port`; the client then connects
    /// to `127.0.0.1:<local port>`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tunnel_via: Option<String>,
    /// RDP: full screen instead of a window.
    #[serde(default, skip_serializing_if = "is_false")]
    pub fullscreen: bool,
    /// FreeRDP clients only: accept the server certificate on first use (`/cert:tofu`). Off unless ticked.
    #[serde(default, skip_serializing_if = "is_false")]
    pub cert_tofu: bool,
}

impl DesktopOptions {
    pub fn is_default(&self) -> bool {
        *self == DesktopOptions::default()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct Entry {
    /// Stable id (kept across renames and moves).
    pub id: String,
    pub name: String,
    /// Folder path, e.g. ["DC-East", "Firewalls"]; empty = top level.
    #[serde(default)]
    pub folder: Vec<String>,
    pub host: String,
    #[serde(default)]
    pub user: Option<String>,
    #[serde(default)]
    pub port: Option<u16>,
    /// ProxyJump chain, comma-separated like OpenSSH.
    #[serde(default)]
    pub jump: Option<String>,
    #[serde(default)]
    pub identity_file: Option<String>,
    /// prod | staging | lab | custom tag (≤ 5 chars), UI_SPEC §5.
    #[serde(default)]
    pub environment: Option<String>,
    #[serde(default)]
    pub notes: Option<String>,
    #[serde(default, skip_serializing_if = "Kind::is_default")]
    pub kind: Kind,
    /// Id of a named credential (username + secret held in the OS keychain), shared by many sessions.
    /// The secret itself is never in this file.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub credential: Option<String>,
    #[serde(default, skip_serializing_if = "SshOptions::is_default")]
    pub ssh: SshOptions,
    /// Serial sessions: port and line settings.
    #[serde(default, skip_serializing_if = "SerialOptions::is_default")]
    pub serial: SerialOptions,
    /// Local shell sessions: start directory.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub working_dir: Option<String>,
    /// Local shell sessions: absolute path of the shell (TERM-111); `None` = the platform default.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shell: Option<String>,
    /// Local shell sessions on Windows: a WSL distribution, opened as `wsl.exe -d <name>`; wins over `shell`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wsl_distro: Option<String>,
    /// RDP / VNC sessions.
    #[serde(default, skip_serializing_if = "DesktopOptions::is_default")]
    pub desktop: DesktopOptions,
    #[serde(default, skip_serializing_if = "is_false")]
    pub favorite: bool,
    #[serde(skip)]
    pub origin: Origin,
}

impl Entry {
    /// `user@host:port` for display; "COM3 · 9600 8N1" for serial, "telnet host:23" for telnet.
    pub fn label(&self) -> String {
        match self.kind {
            Kind::Local => {
                let shell = match (&self.wsl_distro, &self.shell) {
                    (Some(d), _) => Some(format!("WSL {d}")),
                    (None, Some(s)) => Some(
                        s.rsplit(['/', '\\'])
                            .next()
                            .unwrap_or(s)
                            .trim_end_matches(".exe")
                            .to_string(),
                    ),
                    (None, None) => None,
                };
                return match (shell, &self.working_dir) {
                    (Some(s), Some(d)) => format!("{s} · {d}"),
                    (Some(s), None) => s,
                    (None, Some(d)) => format!("local · {d}"),
                    (None, None) => "local shell".into(),
                };
            }
            Kind::Rdp | Kind::Vnc => {
                let (scheme, default) = if self.kind == Kind::Rdp {
                    ("rdp", RDP_PORT)
                } else {
                    ("vnc", VNC_PORT)
                };
                let user = match (&self.user, self.kind) {
                    (Some(u), Kind::Rdp) => format!("{u}@"),
                    _ => String::new(),
                };
                let via = if self.desktop.tunnel_via.is_some() {
                    " · via SSH"
                } else {
                    ""
                };
                return format!(
                    "{scheme} {user}{}:{}{via}",
                    self.host,
                    self.port.unwrap_or(default)
                );
            }
            Kind::Serial => {
                let port = if self.serial.port.is_empty() {
                    "(no port)"
                } else {
                    &self.serial.port
                };
                return format!("{port} · {}", self.serial.summary());
            }
            Kind::Telnet => {
                return format!("telnet {}:{}", self.host, self.port.unwrap_or(TELNET_PORT));
            }
            Kind::Ssh | Kind::Mosh => {}
        }
        let mut s = String::new();
        if self.kind == Kind::Mosh {
            s.push_str("mosh ");
        }
        if let Some(u) = &self.user {
            s.push_str(u);
            s.push('@');
        }
        s.push_str(&self.host);
        if let Some(p) = self.port.filter(|p| *p != 22) {
            s.push_str(&format!(":{p}"));
        }
        s
    }

    /// Case-insensitive match against name, host, user, folder and environment (the sidebar filter).
    pub fn matches(&self, query: &str) -> bool {
        let q = query.trim().to_lowercase();
        if q.is_empty() {
            return true;
        }
        let hay = format!(
            "{} {} {} {} {} {}",
            self.name,
            self.host,
            self.serial.port,
            self.user.as_deref().unwrap_or(""),
            self.folder.join("/"),
            self.environment.as_deref().unwrap_or("")
        )
        .to_lowercase();
        q.split_whitespace().all(|w| hay.contains(w))
    }
}

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct File {
    #[serde(default)]
    version: u32,
    #[serde(default, rename = "session")]
    sessions: Vec<Entry>,
}

/// The saved-session store.
#[derive(Debug)]
pub struct Store {
    path: PathBuf,
    entries: Vec<Entry>,
}

#[derive(Debug)]
pub enum Error {
    Io(PathBuf, std::io::Error),
    Parse(PathBuf, String),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::Io(p, e) => write!(f, "{}: {e}", p.display()),
            Error::Parse(p, e) => write!(f, "{}: {e}", p.display()),
        }
    }
}

impl std::error::Error for Error {}

/// Per-user data directory: macOS `~/Library/Application Support/MyXterm`, Windows `%APPDATA%\MyXterm`,
/// Linux `$XDG_CONFIG_HOME/myxterm` (default `~/.config/myxterm`).
pub fn data_dir() -> Option<PathBuf> {
    let home = std::env::var_os("HOME").map(PathBuf::from);
    if cfg!(target_os = "macos") {
        home.map(|h| h.join("Library/Application Support/MyXterm"))
    } else if cfg!(target_os = "windows") {
        std::env::var_os("APPDATA").map(|a| PathBuf::from(a).join("MyXterm"))
    } else {
        std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .or_else(|| home.map(|h| h.join(".config")))
            .map(|c| c.join("myxterm"))
    }
}

fn new_id() -> String {
    use std::sync::atomic::{AtomicU64, Ordering};
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    format!("s-{nanos:x}-{:x}", COUNTER.fetch_add(1, Ordering::Relaxed))
}

impl Store {
    /// Loads `path`; a missing file is an empty store. A damaged file is an error (never silently overwritten, REG-013).
    pub fn load(path: impl Into<PathBuf>) -> Result<Store, Error> {
        let path = path.into();
        let entries = match std::fs::read_to_string(&path) {
            Ok(text) => {
                toml::from_str::<File>(&text)
                    .map_err(|e| Error::Parse(path.clone(), e.to_string()))?
                    .sessions
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Vec::new(),
            Err(e) => return Err(Error::Io(path, e)),
        };
        Ok(Store { path, entries })
    }

    pub fn entries(&self) -> &[Entry] {
        &self.entries
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Adds a session (a fresh id is assigned) and saves. Returns the id.
    pub fn add(&mut self, mut entry: Entry) -> Result<String, Error> {
        entry.id = new_id();
        entry.origin = Origin::Saved;
        let id = entry.id.clone();
        self.entries.push(entry);
        self.save()?;
        Ok(id)
    }

    /// Adds imported entries keeping their stable ids, skipping ids already present (re-import is idempotent).
    /// Returns (added, already_present).
    pub fn import(&mut self, entries: Vec<Entry>) -> Result<(usize, usize), Error> {
        let mut added = 0;
        let mut dup = 0;
        for mut e in entries {
            if e.id.is_empty() {
                e.id = new_id();
            }
            if self.entries.iter().any(|x| x.id == e.id) {
                dup += 1;
                continue;
            }
            e.origin = Origin::Saved;
            self.entries.push(e);
            added += 1;
        }
        if added > 0 {
            self.save()?;
        }
        Ok((added, dup))
    }

    pub fn get(&self, id: &str) -> Option<&Entry> {
        self.entries.iter().find(|e| e.id == id)
    }

    /// Replaces the entry with the same id and saves. Returns false (nothing written) if the id is unknown.
    pub fn update(&mut self, entry: Entry) -> Result<bool, Error> {
        let Some(slot) = self.entries.iter_mut().find(|e| e.id == entry.id) else {
            return Ok(false);
        };
        *slot = Entry {
            origin: Origin::Saved,
            ..entry
        };
        self.save()?;
        Ok(true)
    }

    /// Copies a session as "<name> (copy)" next to the original. Returns the new id.
    pub fn duplicate(&mut self, id: &str) -> Result<Option<String>, Error> {
        let Some(mut e) = self.get(id).cloned() else {
            return Ok(None);
        };
        e.name = format!("{} (copy)", e.name);
        self.add(e).map(Some)
    }

    /// Distinct folder paths (every prefix included), sorted, for folder pickers and the tree.
    pub fn folders(&self) -> Vec<Vec<String>> {
        let mut out: Vec<Vec<String>> = Vec::new();
        for e in &self.entries {
            for n in 1..=e.folder.len() {
                let p = e.folder[..n].to_vec();
                if !out.contains(&p) {
                    out.push(p);
                }
            }
        }
        out.sort();
        out
    }

    /// Renames the folder at `path` (last component) for every session inside it, sub-folders included.
    /// Returns how many sessions moved.
    pub fn rename_folder(&mut self, path: &[String], new_name: &str) -> Result<usize, Error> {
        let new_name = new_name.trim();
        if path.is_empty() || new_name.is_empty() || new_name.contains('/') {
            return Ok(0);
        }
        let mut n = 0;
        for e in &mut self.entries {
            if e.folder.starts_with(path) {
                e.folder[path.len() - 1] = new_name.to_string();
                n += 1;
            }
        }
        if n > 0 {
            self.save()?;
        }
        Ok(n)
    }

    /// Moves sessions into `folder` (drag and drop, "Move to…").
    pub fn move_to(&mut self, ids: &[String], folder: &[String]) -> Result<usize, Error> {
        let mut n = 0;
        for e in &mut self.entries {
            if ids.contains(&e.id) && e.folder != folder {
                e.folder = folder.to_vec();
                n += 1;
            }
        }
        if n > 0 {
            self.save()?;
        }
        Ok(n)
    }

    /// Ids of every session in `path` and its sub-folders (for "Open all" and folder delete confirmation).
    pub fn in_folder(&self, path: &[String]) -> Vec<String> {
        self.entries
            .iter()
            .filter(|e| e.folder.starts_with(path))
            .map(|e| e.id.clone())
            .collect()
    }

    pub fn remove(&mut self, id: &str) -> Result<bool, Error> {
        let before = self.entries.len();
        self.entries.retain(|e| e.id != id);
        let removed = self.entries.len() != before;
        if removed {
            self.save()?;
        }
        Ok(removed)
    }

    /// Atomic write: temp file in the same directory, then rename; the previous file is kept as `.bak`.
    pub fn save(&self) -> Result<(), Error> {
        let io = |e| Error::Io(self.path.clone(), e);
        if let Some(dir) = self.path.parent() {
            std::fs::create_dir_all(dir).map_err(io)?;
        }
        let file = File {
            version: 1,
            sessions: self.entries.clone(),
        };
        let text = toml::to_string_pretty(&file)
            .map_err(|e| Error::Parse(self.path.clone(), e.to_string()))?;
        let header = "# MyXterm saved sessions. No passwords or keys are stored here.\n\n";
        let tmp = self.path.with_extension("toml.tmp");
        std::fs::write(&tmp, format!("{header}{text}")).map_err(io)?;
        if self.path.exists() {
            let _ = std::fs::copy(&self.path, self.path.with_extension("toml.bak"));
        }
        std::fs::rename(&tmp, &self.path).map_err(io)
    }
}

/// A new saved-session entry (id assigned by [`Store::add`]).
pub fn entry(name: &str, host: &str, user: Option<&str>, port: Option<u16>) -> Entry {
    Entry {
        name: name.to_string(),
        host: host.to_string(),
        user: user.map(str::to_string),
        port,
        ..Entry::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "myxterm-sessions-test-{}-{name}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        dir.join("sessions.toml")
    }

    #[test]
    fn ssh_engine_defaults_per_platform_and_is_written_only_when_chosen() {
        assert_eq!(SshOptions::default().engine, Engine::platform_default());
        assert_eq!(
            Engine::platform_default(),
            if cfg!(windows) {
                Engine::Builtin
            } else {
                Engine::System
            }
        );
        // Old files have no `engine`: they get this platform's default.
        let o: SshOptions = toml::from_str("compression = true").expect("parse");
        assert_eq!(o.engine, Engine::platform_default());
        assert!(
            !toml::to_string(&SshOptions::default())
                .unwrap()
                .contains("engine")
        );
        let other = if cfg!(windows) {
            Engine::System
        } else {
            Engine::Builtin
        };
        let o = SshOptions {
            engine: other,
            ..SshOptions::default()
        };
        let text = toml::to_string(&o).unwrap();
        assert!(!o.is_default());
        let back: SshOptions = toml::from_str(&text).expect("reparse");
        assert_eq!(back.engine, other);
        assert!(toml::from_str::<SshOptions>("engine = \"putty\"").is_err());
    }

    #[test]
    fn missing_file_is_empty_and_add_round_trips() {
        let p = tmp("roundtrip");
        let mut s = Store::load(&p).expect("load");
        assert!(s.entries().is_empty());
        let mut e = entry("fw-edge-01", "10.20.0.1", Some("admin"), Some(2222));
        e.folder = vec!["DC-East".into(), "Firewalls".into()];
        e.environment = Some("prod".into());
        let id = s.add(e).expect("add");
        let s2 = Store::load(&p).expect("reload");
        assert_eq!(s2.entries().len(), 1);
        assert_eq!(s2.entries()[0].id, id);
        assert_eq!(s2.entries()[0].label(), "admin@10.20.0.1:2222");
        assert_eq!(s2.entries()[0].folder, vec!["DC-East", "Firewalls"]);
        assert!(
            std::fs::read_to_string(&p)
                .expect("read")
                .starts_with("# MyXterm saved sessions")
        );
    }

    #[test]
    fn damaged_file_is_an_error_not_silently_replaced() {
        let p = tmp("damaged");
        std::fs::create_dir_all(p.parent().expect("parent")).expect("mkdir");
        std::fs::write(&p, "this is [not valid toml").expect("write");
        assert!(matches!(Store::load(&p), Err(Error::Parse(..))));
        assert_eq!(
            std::fs::read_to_string(&p).expect("read"),
            "this is [not valid toml"
        );
    }

    #[test]
    fn remove_and_backup() {
        let p = tmp("remove");
        let mut s = Store::load(&p).expect("load");
        let a = s.add(entry("a", "host-a", None, None)).expect("add");
        s.add(entry("b", "host-b", None, None)).expect("add");
        assert!(s.remove(&a).expect("remove"));
        assert_eq!(Store::load(&p).expect("reload").entries().len(), 1);
        assert!(p.with_extension("toml.bak").exists());
    }

    #[test]
    fn import_keeps_ids_and_is_idempotent() {
        let p = tmp("import");
        let mut s = Store::load(&p).expect("load");
        let mut a = entry("a", "host-a", None, None);
        a.id = "moba:1".into();
        let mut b = entry("b", "host-b", None, None);
        b.id = "moba:2".into();
        assert_eq!(
            s.import(vec![a.clone(), b.clone()]).expect("import"),
            (2, 0)
        );
        assert_eq!(s.import(vec![a, b]).expect("re-import"), (0, 2));
        assert_eq!(Store::load(&p).expect("reload").entries().len(), 2);
    }

    #[test]
    fn update_duplicate_and_folder_ops() {
        let p = tmp("folders");
        let mut s = Store::load(&p).expect("load");
        let mut a = entry("a", "host-a", None, None);
        a.folder = vec!["DC".into(), "FW".into()];
        let a = s.add(a).expect("add");
        let mut b = entry("b", "host-b", None, None);
        b.folder = vec!["DC".into()];
        let b = s.add(b).expect("add");
        assert_eq!(
            s.folders(),
            vec![vec!["DC".to_string()], vec!["DC".into(), "FW".into()]]
        );

        let mut e = s.get(&a).cloned().expect("get");
        e.ssh.compression = true;
        e.credential = Some("cred-1".into());
        assert!(s.update(e).expect("update"));
        let c = s.duplicate(&a).expect("dup").expect("id");
        assert_eq!(s.get(&c).expect("copy").name, "a (copy)");
        assert!(s.get(&c).expect("copy").ssh.compression);

        assert_eq!(s.rename_folder(&["DC".into()], "East").expect("rename"), 3);
        assert_eq!(s.in_folder(&["East".into(), "FW".into()]).len(), 2);
        assert_eq!(s.move_to(std::slice::from_ref(&b), &[]).expect("move"), 1);

        let r = Store::load(&p).expect("reload");
        assert!(r.get(&b).expect("b").folder.is_empty());
        assert_eq!(r.get(&a).expect("a").credential.as_deref(), Some("cred-1"));
        let text = std::fs::read_to_string(&p).expect("read");
        assert!(text.contains("compression = true"));
        assert!(!text.contains("x11"), "defaults are not written");
        assert!(!text.contains("kind"), "ssh is the default kind");
    }

    #[test]
    fn v1_files_without_new_fields_still_load() {
        let p = tmp("v1");
        std::fs::create_dir_all(p.parent().expect("parent")).expect("mkdir");
        std::fs::write(
            &p,
            "version = 1\n[[session]]\nid = \"s-1\"\nname = \"x\"\nhost = \"h\"\n",
        )
        .expect("write");
        let s = Store::load(&p).expect("load");
        assert_eq!(s.entries()[0].kind, Kind::Ssh);
        assert!(s.entries()[0].ssh.is_default());
    }

    #[test]
    fn serial_and_telnet_round_trip_and_stay_clean() {
        let p = tmp("serial-telnet");
        let mut s = Store::load(&p).expect("load");
        let mut ser = entry("core-sw console", "", None, None);
        ser.kind = Kind::Serial;
        ser.serial.port = "/dev/cu.usbserial-1410".into();
        let ser_id = s.add(ser).expect("add");
        let mut fast = entry("lab-router console", "", None, None);
        fast.kind = Kind::Serial;
        fast.serial = SerialOptions {
            port: "COM3".into(),
            baud: 115_200,
            data_bits: 7,
            parity: Parity::Even,
            stop_bits: 2,
            flow: Flow::RtsCts,
            break_ms: Some(500),
        };
        let fast_id = s.add(fast.clone()).expect("add");
        let mut tel = entry("term-server", "ts1.lab.example", None, None);
        tel.kind = Kind::Telnet;
        let tel_id = s.add(tel).expect("add");

        let text = std::fs::read_to_string(&p).expect("read");
        assert!(text.contains("kind = \"serial\""));
        assert!(text.contains("kind = \"telnet\""));
        assert!(text.contains("port = \"/dev/cu.usbserial-1410\""));
        // Defaults (9600 8N1, no flow) are not written for the first serial session.
        let first = &text[text.find("core-sw console").expect("first")
            ..text.find("lab-router").expect("second")];
        assert!(
            !first.contains("baud") && !first.contains("parity"),
            "{first}"
        );
        assert!(text.contains("baud = 115200") && text.contains("flow = \"rts_cts\""));
        assert!(text.contains("parity = \"even\""));

        let r = Store::load(&p).expect("reload");
        let ser = r.get(&ser_id).expect("serial");
        assert_eq!(ser.kind, Kind::Serial);
        assert!(ser.serial.port.ends_with("usbserial-1410"));
        assert_eq!(ser.label(), "/dev/cu.usbserial-1410 · 9600 8N1");
        let fast2 = r.get(&fast_id).expect("fast");
        assert_eq!(fast2.serial, fast.serial);
        assert_eq!(fast2.label(), "COM3 · 115200 7E2 RTS/CTS");
        let tel = r.get(&tel_id).expect("telnet");
        assert_eq!(tel.kind, Kind::Telnet);
        assert_eq!(tel.port, None);
        assert_eq!(tel.label(), "telnet ts1.lab.example:23");
        let mut tel2 = tel.clone();
        tel2.port = Some(2001);
        assert_eq!(tel2.label(), "telnet ts1.lab.example:2001");
        assert!(r.get(&ser_id).expect("s").matches("usbserial"));
    }

    #[test]
    fn desktop_mosh_and_shell_fields_round_trip_and_stay_clean() {
        let p = tmp("desktop-mosh-shell");
        let mut s = Store::load(&p).expect("load");
        let mut rdp = entry("jump-win", "win01.lab.example", Some("ops"), None);
        rdp.kind = Kind::Rdp;
        rdp.desktop.tunnel_via = Some("s-bastion".into());
        rdp.desktop.fullscreen = true;
        let rdp_id = s.add(rdp).expect("add");
        let mut vnc = entry("kvm", "192.0.2.30", None, Some(5901));
        vnc.kind = Kind::Vnc;
        let vnc_id = s.add(vnc).expect("add");
        let mut mosh = entry("roam", "dev.example", Some("me"), Some(2222));
        mosh.kind = Kind::Mosh;
        let mosh_id = s.add(mosh).expect("add");
        let mut fish = entry("fish", "", None, None);
        fish.kind = Kind::Local;
        fish.shell = Some("/opt/homebrew/bin/fish".into());
        let fish_id = s.add(fish).expect("add");
        let mut wsl = entry("ubuntu", "", None, None);
        wsl.kind = Kind::Local;
        wsl.wsl_distro = Some("Ubuntu-24.04".into());
        wsl.working_dir = Some("~/src".into());
        let wsl_id = s.add(wsl).expect("add");

        let text = std::fs::read_to_string(&p).expect("read");
        assert!(text.contains("kind = \"rdp\"") && text.contains("kind = \"vnc\""));
        assert!(text.contains("kind = \"mosh\""));
        assert!(text.contains("tunnel_via = \"s-bastion\""));
        assert!(!text.contains("cert_tofu"), "defaults are not written");
        assert!(
            !text
                .lines()
                .any(|l| l.to_lowercase().starts_with("password")),
            "{text}"
        );

        let r = Store::load(&p).expect("reload");
        let rdp = r.get(&rdp_id).expect("rdp");
        assert_eq!(rdp.kind, Kind::Rdp);
        assert!(rdp.desktop.fullscreen && !rdp.desktop.cert_tofu);
        assert_eq!(rdp.label(), "rdp ops@win01.lab.example:3389 · via SSH");
        assert_eq!(r.get(&vnc_id).expect("vnc").label(), "vnc 192.0.2.30:5901");
        assert_eq!(
            r.get(&mosh_id).expect("mosh").label(),
            "mosh me@dev.example:2222"
        );
        assert_eq!(r.get(&fish_id).expect("fish").label(), "fish");
        assert_eq!(
            r.get(&wsl_id).expect("wsl").label(),
            "WSL Ubuntu-24.04 · ~/src"
        );
        assert!(Kind::Rdp.is_remote_desktop() && !Kind::Mosh.is_remote_desktop());
    }

    #[test]
    fn a_partial_serial_table_fills_in_defaults() {
        let p = tmp("serial-partial");
        std::fs::create_dir_all(p.parent().expect("parent")).expect("mkdir");
        std::fs::write(
            &p,
            "version = 1\n[[session]]\nid = \"s-1\"\nname = \"x\"\nhost = \"\"\nkind = \"serial\"\n[session.serial]\nport = \"COM7\"\nbaud = 19200\n",
        )
        .expect("write");
        let s = Store::load(&p).expect("load");
        let e = &s.entries()[0];
        assert_eq!(e.serial.baud, 19200);
        assert_eq!((e.serial.data_bits, e.serial.stop_bits), (8, 1));
        assert_eq!(e.label(), "COM7 · 19200 8N1");
    }

    #[test]
    fn filter_matches_all_words_anywhere() {
        let mut e = entry("core-sw-2", "10.0.0.2", Some("ops"), None);
        e.folder = vec!["DC-West".into()];
        e.environment = Some("staging".into());
        assert!(e.matches(""));
        assert!(e.matches("core"));
        assert!(e.matches("west ops"));
        assert!(e.matches("STAGING"));
        assert!(!e.matches("east"));
    }
}
