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
    /// Sessions-tree folders the user collapsed (paths). View state is per user and machine, never in
    /// `sessions.toml` (SESSION_TREE_R1 §1.1). `None` until the user first collapses or expands a folder.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub collapsed_folders: Option<Vec<Vec<String>>>,
    /// "Lock arrangement" (SESSION_TREE_R1 §2.3): no drag, cut/paste, rename or delete in the Sessions tree.
    #[serde(default)]
    pub lock_arrangement: bool,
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
            recent: Vec::new(),
            collapsed_folders: None,
            lock_arrangement: false,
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

pub fn save(s: &Settings) -> std::io::Result<()> {
    let Some(p) = path() else { return Ok(()) };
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
}
