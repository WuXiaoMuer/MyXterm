//! Saved sessions and OpenSSH config import.
//!
//! v0.2 storage is a single TOML file in the platform's app-data directory (written atomically). It holds no secrets:
//! passwords and keys stay in the OS keychain / ssh-agent / key files (CLAUDE.md §5). The SQLite store and linked TOML
//! folders of UI_SPEC §7 replace this file in M07 without changing the `Entry` model.

#![forbid(unsafe_code)]

pub mod demo;
pub mod mobaxterm;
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

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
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
    #[serde(skip)]
    pub origin: Origin,
}

impl Entry {
    /// `user@host:port` for display.
    pub fn label(&self) -> String {
        let mut s = String::new();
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
            "{} {} {} {} {}",
            self.name,
            self.host,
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
        id: String::new(),
        name: name.to_string(),
        folder: Vec::new(),
        host: host.to_string(),
        user: user.map(str::to_string),
        port,
        jump: None,
        identity_file: None,
        environment: None,
        notes: None,
        origin: Origin::Saved,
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
