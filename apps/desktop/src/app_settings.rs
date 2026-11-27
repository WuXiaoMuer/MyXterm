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

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Settings {
    #[serde(default)]
    pub theme: ThemeChoice,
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
}
