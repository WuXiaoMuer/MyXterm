//! Small persisted app preferences (`settings.toml` next to `sessions.toml`). No secrets ever.
//! Written atomically; a damaged file is ignored (defaults) and left untouched.

use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// User's theme choice. `System` follows the OS light/dark appearance.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "kebab-case")]
pub enum ThemeChoice {
    #[default]
    System,
    Dark,
    Light,
    HighContrast,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Settings {
    #[serde(default)]
    pub theme: ThemeChoice,
    /// The command bar is a layout row (pinned) or hidden until asked for (unpinned). Pinned on first run.
    #[serde(default = "yes")]
    pub command_bar_pinned: bool,
    /// Words beside the command bar's icons.
    #[serde(default = "yes")]
    pub command_bar_labels: bool,
    /// Ids of the sessions opened most recently, newest first (at most [`RECENT_MAX`]). Ids only, no secrets.
    #[serde(default)]
    pub recent: Vec<String>,
    /// SSH tabs open the Files dock by themselves once SFTP is up on their connection (MobaXterm behaviour). Devices
    /// without SFTP (switches, routers) keep it closed and quiet.
    #[serde(default = "yes")]
    pub files_auto_open: bool,
    /// Keyword highlighting of terminal output (TERM-015): errors, warnings, state changes, quiet timestamps.
    #[serde(default = "yes")]
    pub highlight_output: bool,
    /// The Rich profile (ENV_COLOUR_R1 §4.2): also addresses, interface names, URLs and generic success words.
    #[serde(default)]
    pub highlight_rich: bool,
    /// Session logging (TERM-014), the `[logging]` table.
    #[serde(default)]
    pub logging: LogSettings,
    /// Sessions-tree folders the user collapsed (paths). View state is per user and machine, never in
    /// `sessions.toml` (SESSION_TREE_R1 §1.1). `None` until the user first collapses or expands a folder.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub collapsed_folders: Option<Vec<Vec<String>>>,
    /// "Lock arrangement" (SESSION_TREE_R1 §2.3): no drag, cut/paste, rename or delete in the Sessions tree.
    #[serde(default)]
    pub lock_arrangement: bool,
    /// "Open RDP sessions in a tab (experimental)" (PROTO-003). Off: RDP opens in the system client as before, or in
    /// a tab when no system client is installed and the helper is. A session's own "Open in" choice wins over this.
    #[serde(default)]
    pub rdp_in_tab: bool,
    /// "Clipboard in RDP tabs" (docs/design/RDP_CLIPBOARD.md §6). Off: the clipboard channel isn't registered.
    #[serde(default = "yes")]
    pub rdp_clipboard: bool,
    /// Workspaces (WS-001): reopen the tabs of the last run as cold tabs (nothing connects). Off by default; turning it
    /// off deletes `last-session.toml`.
    #[serde(default)]
    pub restore_last_session: bool,
    /// Restored and bulk-opened cold tabs that are eligible (no PROD, no startup command, saved sessions only) connect
    /// by themselves, a few at a time. Off by default; PROD never connects by itself.
    #[serde(default)]
    pub connect_restored: bool,
    /// "Open all" / "Open selected" (SESS-102) open cold tabs instead of connecting. Off by default.
    #[serde(default)]
    pub open_many_cold: bool,
}

/// Session log format (see `myxterm_sessionlog::Format`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "kebab-case")]
pub enum LogFormat {
    #[default]
    Plain,
    Raw,
}

/// Per-line timestamps in plain logs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "kebab-case")]
pub enum LogStamps {
    #[default]
    Off,
    Local,
    Utc,
}

/// Rotation sizes offered in Settings, in MB (0 = never rotate).
pub const LOG_ROTATE_MB: [u32; 4] = [0, 10, 100, 1000];

/// Session logging preferences. Off by default; nothing here is a secret.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct LogSettings {
    /// Every new terminal pane starts logging (Pane → Start or stop logging works either way).
    pub enabled: bool,
    /// Log folder; empty = `<data dir>/logs`. `~/` means the home folder.
    pub folder: String,
    pub template: String,
    pub format: LogFormat,
    pub timestamps: LogStamps,
    /// Start a new file after this many MB (0 = never).
    pub rotate_mb: u32,
    /// While logging is failed, nothing typed reaches the session until the user retries or stops logging.
    pub lock_input: bool,
    /// When the expanded file name exists: a new numbered file (default) or append (TERM-014, PuTTY parity).
    pub if_exists: myxterm_sessions::LogIfExists,
    /// Plain logs: header and footer lines (session, host, start and end time). Always on for appended logs.
    pub header: bool,
    /// A saved session's own folder inside the log folder (`[session.log] folder`, relative). Never saved here.
    #[serde(skip)]
    pub sub_folder: Option<String>,
    /// Continue this file (a reconnect of an appending pane). Never saved here.
    #[serde(skip)]
    pub resume: Option<PathBuf>,
}

impl Default for LogSettings {
    fn default() -> Self {
        LogSettings {
            enabled: false,
            folder: String::new(),
            template: myxterm_sessionlog::DEFAULT_TEMPLATE.to_string(),
            format: LogFormat::Plain,
            timestamps: LogStamps::Off,
            rotate_mb: 0,
            lock_input: false,
            if_exists: myxterm_sessions::LogIfExists::New,
            header: false,
            sub_folder: None,
            resume: None,
        }
    }
}

/// Where logs go when the folder setting is empty: `<data dir>/logs`, or `data/logs` beside a portable executable.
pub fn default_log_folder() -> Option<PathBuf> {
    myxterm_paths::logs_dir()
}

impl LogSettings {
    /// The log folder: [`LogSettings::base_root`], and inside it a saved session's own relative folder, if any.
    /// The home folder itself is never a log folder (a session file must not aim logs at `~`; review R1 M1).
    pub fn root(&self) -> Result<PathBuf, String> {
        let mut root = self.base_root()?;
        if let Some(sub) = &self.sub_folder {
            for piece in sub.split(['/', '\\']) {
                let p = myxterm_sessionlog::sanitize_piece(
                    piece.trim(),
                    myxterm_sessionlog::Os::CURRENT,
                );
                if !p.is_empty() && p != "." && p != ".." {
                    root.push(p);
                }
            }
        }
        if crate::platform::home_dir().is_some_and(|h| h == root) {
            return Err(
                "The log folder can't be the home folder itself: choose a folder inside it.".into(),
            );
        }
        Ok(root)
    }

    /// The folder the setting names (`~/` expanded; must be a full path) or the default under the data folder.
    pub fn base_root(&self) -> Result<PathBuf, String> {
        let f = self.folder.trim();
        if f.is_empty() {
            if myxterm_paths::ensure_writable().is_err() {
                return Err(
                    "The portable data folder is read-only, so logs can't be written there: choose a log folder in Settings."
                        .into(),
                );
            }
            return default_log_folder()
                .ok_or_else(|| "No home folder: choose a log folder in Settings.".to_string());
        }
        let p = match f.strip_prefix("~/").or_else(|| f.strip_prefix("~\\")) {
            Some(rest) => crate::platform::home_dir()
                .ok_or_else(|| "No home folder to expand ~ in the log folder.".to_string())?
                .join(rest),
            None => PathBuf::from(f),
        };
        if !p.is_absolute() {
            return Err("The log folder must be a full path (or start with ~/).".into());
        }
        Ok(p)
    }

    /// The logger configuration for a pane (the input lock is the pane session's own).
    pub fn config(
        &self,
        input_lock: Option<myxterm_terminal::InputLock>,
    ) -> Result<myxterm_sessionlog::Config, String> {
        myxterm_sessionlog::validate(&self.template).map_err(|e| {
            format!("Can't start logging: the file name template is invalid ({e}).")
        })?;
        Ok(myxterm_sessionlog::Config {
            root: self
                .root()
                .map_err(|e| format!("Can't start logging: {e}"))?,
            template: self.template.clone(),
            format: match self.format {
                LogFormat::Plain => myxterm_sessionlog::Format::Plain,
                LogFormat::Raw => myxterm_sessionlog::Format::Raw,
            },
            timestamps: match self.timestamps {
                LogStamps::Off => myxterm_sessionlog::Timestamps::Off,
                LogStamps::Local => myxterm_sessionlog::Timestamps::Local,
                LogStamps::Utc => myxterm_sessionlog::Timestamps::Utc,
            },
            rotate_bytes: (self.rotate_mb > 0).then(|| u64::from(self.rotate_mb) * 1_000_000),
            input_lock: if self.lock_input { input_lock } else { None },
            if_exists: match self.if_exists {
                myxterm_sessions::LogIfExists::New => myxterm_sessionlog::IfExists::New,
                myxterm_sessions::LogIfExists::Append => myxterm_sessionlog::IfExists::Append,
            },
            header: self.header,
            resume: self.resume.clone(),
        })
    }
}

/// Whether this run may write session logs: demo mode never does.
pub fn logging_allowed() -> Result<(), &'static str> {
    if std::env::var_os("MYXTERM_DEMO").is_some() {
        Err("Demo mode never writes session logs.")
    } else {
        Ok(())
    }
}

/// How many recent sessions the Hosts page shows.
pub const RECENT_MAX: usize = 6;

/// `id` becomes the newest recent session (deduplicated, capped).
pub fn push_recent(list: &mut Vec<String>, id: &str) {
    list.retain(|x| x != id);
    list.insert(0, id.to_string());
    list.truncate(RECENT_MAX);
}

fn yes() -> bool {
    true
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            theme: ThemeChoice::default(),
            command_bar_pinned: true,
            command_bar_labels: true,
            files_auto_open: true,
            highlight_output: true,
            highlight_rich: false,
            recent: Vec::new(),
            logging: LogSettings::default(),
            collapsed_folders: None,
            lock_arrangement: false,
            rdp_in_tab: false,
            rdp_clipboard: true,
            restore_last_session: false,
            connect_restored: false,
            open_many_cold: false,
        }
    }
}

fn path() -> Option<PathBuf> {
    if std::env::var_os("MYXTERM_DEMO").is_some() {
        return None; // demo mode never persists preferences
    }
    myxterm_sessions::data_dir().map(|d| d.join("settings.toml"))
}

pub fn load() -> Settings {
    path()
        .and_then(|p| std::fs::read_to_string(p).ok())
        .and_then(|t| toml::from_str(&t).ok())
        .unwrap_or_default()
}

/// Writes `settings.toml` atomically. A read-only portable folder saves nothing (the startup banner says so).
pub fn save(s: &Settings) -> std::io::Result<()> {
    let Some(p) = path() else { return Ok(()) };
    if myxterm_paths::ensure_writable().is_err() {
        return Ok(());
    }
    if let Some(dir) = p.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let text = toml::to_string_pretty(s).map_err(std::io::Error::other)?;
    let tmp = p.with_extension("toml.tmp");
    std::fs::write(&tmp, format!("# MyXterm preferences\n\n{text}"))?;
    std::fs::rename(tmp, p)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn theme_choice_round_trips_and_defaults_to_system() {
        let s: Settings = toml::from_str("").expect("empty");
        assert_eq!(s.theme, ThemeChoice::System);
        let s: Settings = toml::from_str("theme = \"high-contrast\"").expect("hc");
        assert_eq!(s.theme, ThemeChoice::HighContrast);
        let back = toml::to_string(&s).expect("ser");
        assert!(back.contains("high-contrast"));
    }

    #[test]
    fn recent_sessions_are_newest_first_unique_and_capped() {
        let mut r = Vec::new();
        for id in ["a", "b", "c", "a", "d", "e", "f", "g"] {
            push_recent(&mut r, id);
        }
        assert_eq!(r, ["g", "f", "e", "d", "a", "c"]);
        let s: Settings = toml::from_str("").expect("empty");
        assert!(s.recent.is_empty());
    }

    #[test]
    fn command_bar_is_pinned_with_labels_by_default_and_round_trips() {
        let s: Settings = toml::from_str("theme = \"dark\"").expect("old file");
        assert!(
            s.command_bar_pinned && s.command_bar_labels,
            "files from before the bar keep it visible"
        );
        assert_eq!(Settings::default(), toml::from_str("").expect("empty"));
        let off = Settings {
            command_bar_pinned: false,
            command_bar_labels: false,
            ..Settings::default()
        };
        let back: Settings = toml::from_str(&toml::to_string(&off).expect("ser")).expect("de");
        assert_eq!(back, off);
    }

    #[test]
    fn collapsed_folders_are_absent_until_used_and_round_trip() {
        let old: Settings = toml::from_str("theme = \"dark\"").expect("old file");
        assert_eq!(old.collapsed_folders, None);
        assert!(!toml::to_string(&old).expect("ser").contains("collapsed"));
        let s = Settings {
            collapsed_folders: Some(vec![
                vec!["DC-East".into()],
                vec!["DC-East".into(), "Firewalls".into()],
            ]),
            ..Settings::default()
        };
        let back: Settings = toml::from_str(&toml::to_string(&s).expect("ser")).expect("de");
        assert_eq!(back, s);
    }

    #[test]
    fn files_auto_open_is_on_by_default_and_round_trips() {
        let old: Settings =
            toml::from_str("theme = \"dark\"\ncommand_bar_pinned = false").expect("old file");
        assert!(
            old.files_auto_open,
            "files from before the setting open Files automatically"
        );
        assert!(Settings::default().files_auto_open);
        let off = Settings {
            files_auto_open: false,
            ..Settings::default()
        };
        let text = toml::to_string(&off).expect("ser");
        assert!(text.contains("files_auto_open = false"), "{text}");
        let back: Settings = toml::from_str(&text).expect("de");
        assert_eq!(back, off);
    }

    #[test]
    fn logging_is_off_by_default_and_round_trips() {
        let old: Settings = toml::from_str("theme = \"dark\"").expect("old file");
        assert!(
            !old.logging.enabled,
            "files from before logging never start logging"
        );
        assert_eq!(old.logging, LogSettings::default());
        assert_eq!(old.logging.template, myxterm_sessionlog::DEFAULT_TEMPLATE);
        let on = Settings {
            logging: LogSettings {
                enabled: true,
                folder: "~/MyXterm logs".into(),
                template: "{host}_{date}.log".into(),
                format: LogFormat::Raw,
                timestamps: LogStamps::Utc,
                rotate_mb: 100,
                lock_input: true,
                if_exists: myxterm_sessions::LogIfExists::Append,
                header: true,
                ..LogSettings::default()
            },
            ..Settings::default()
        };
        let text = toml::to_string(&on).expect("ser");
        assert!(text.contains("[logging]"), "{text}");
        let back: Settings = toml::from_str(&text).expect("de");
        assert_eq!(back, on);
        // A partial table keeps the defaults for the rest.
        let partial: Settings = toml::from_str("[logging]\nenabled = true").expect("partial");
        assert!(partial.logging.enabled);
        assert_eq!(
            partial.logging.template,
            myxterm_sessionlog::DEFAULT_TEMPLATE
        );
    }

    #[test]
    fn the_log_folder_is_a_full_path_and_the_config_follows_the_settings() {
        let mut l = LogSettings {
            folder: "relative/logs".into(),
            ..LogSettings::default()
        };
        assert!(l.root().is_err());
        if crate::platform::home_dir().is_some() {
            l.folder = "~/logs".into();
            assert!(l.root().expect("home").ends_with("logs"));
        }
        let abs = std::env::temp_dir().join("myxterm-logs");
        l.folder = abs.to_string_lossy().into_owned();
        assert_eq!(l.root().expect("abs"), abs);
        let lock = myxterm_terminal::InputLock::default();
        let c = l.config(Some(lock.clone())).expect("config");
        assert!(c.input_lock.is_none(), "lock only when asked for");
        assert_eq!(c.rotate_bytes, None);
        l.lock_input = true;
        l.rotate_mb = 10;
        l.format = LogFormat::Raw;
        let c = l.config(Some(lock)).expect("config");
        assert!(c.input_lock.is_some());
        assert_eq!(c.rotate_bytes, Some(10_000_000));
        assert_eq!(c.format, myxterm_sessionlog::Format::Raw);
        l.template = "{nope}".into();
        assert!(
            l.config(None)
                .expect_err("bad template")
                .contains("template")
        );
    }

    /// A saved session's relative folder lands inside the log folder and can't climb out; the home folder itself is
    /// refused (SESSION_LOGGING_R1 M1).
    #[test]
    fn a_session_folder_stays_inside_the_log_folder() {
        let abs = std::env::temp_dir().join("myxterm-logs");
        let mut l = LogSettings {
            folder: abs.to_string_lossy().into_owned(),
            sub_folder: Some("../../DC-East/./Core/..".into()),
            ..LogSettings::default()
        };
        assert_eq!(l.root().expect("root"), abs.join("DC-East").join("Core"));
        if let Some(h) = crate::platform::home_dir() {
            l.folder = h.to_string_lossy().into_owned();
            l.sub_folder = None;
            assert!(l.root().is_err(), "the home folder itself");
            l.sub_folder = Some("logs".into());
            assert_eq!(l.root().expect("inside home"), h.join("logs"));
        }
    }
}
