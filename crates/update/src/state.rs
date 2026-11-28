//! The persisted update state (`<data dir>/updates/state.json`). No secrets, no identifiers. A missing or damaged
//! file is the default state: consent undecided, so nothing automatic happens.
//!
//! The last verified offer is kept as the raw signed bytes and re-verified on load, so editing this file can't
//! make the app offer something unsigned.

use crate::Secs;
use crate::decision::Decisions;
use crate::schedule::{Consent, Frequency, Schedule};
use crate::verify::{KeyRecord, KeyState};
use serde::{Deserialize, Serialize};
use std::path::Path;

/// Largest state file read.
const STATE_MAX: u64 = 512 * 1024;

/// The outcome of the last check, for the Updates page ("Checked 14:02, verified").
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LastResult {
    pub at: Secs,
    /// One line, shown as is.
    pub text: String,
    pub ok: bool,
    /// Where the answer came from (host).
    pub source: String,
    /// Signed data was refused, expired or older than seen, or the clock is wrong: "Update check needs attention".
    #[serde(default)]
    pub attention: bool,
}

/// The signed bytes of the last offer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SavedOffer {
    pub metadata: String,
    pub signature: String,
    pub source: String,
    pub verified_at: Secs,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct State {
    pub consent: Consent,
    pub frequency: Frequency,
    /// "Include preview builds" (owner decision 3). Off by default.
    pub include_previews: bool,
    /// "When an update is found: download it, install when I quit". Off by default ("Tell me").
    pub auto_download: bool,
    /// Launch counter for the first-run question (stops counting at 1000).
    pub launches: u32,
    pub schedule: Schedule,
    pub decisions: Decisions,
    /// Remembered key rotations. Kept in its own file (`keys.json`, [`load_keys`]) so a damaged state file can't
    /// make this client forget a rotation.
    #[serde(skip)]
    pub keys: KeyRecord,
    /// The newest signed metadata seen (signing date, version): an older file from any source is "older
    /// information", never an offer (replay of a superseded `latest.json`).
    pub newest_seen: Option<(Secs, String)>,
    pub last_result: Option<LastResult>,
    pub offer: Option<SavedOffer>,
    /// When the build-age notice was last shown.
    pub build_notice_at: Option<Secs>,
}

impl State {
    /// One more launch (call once per process start).
    pub fn count_launch(&mut self) {
        self.launches = self.launches.saturating_add(1).min(1000);
    }
}

/// Loads the state; anything unreadable is the default.
pub fn load(path: &Path) -> State {
    let Ok(m) = std::fs::metadata(path) else {
        return State::default();
    };
    if m.len() > STATE_MAX {
        return State::default();
    }
    std::fs::read(path)
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default()
}

/// Saves the state atomically.
pub fn save(path: &Path, s: &State) -> std::io::Result<()> {
    let b = serde_json::to_vec_pretty(s).map_err(std::io::Error::other)?;
    crate::swap::write_atomic(path, &b)
}

/// The key-rotation record: missing → none; present but unreadable, oversized or not JSON → damaged (fail closed).
/// Its root signature is checked where it is used ([`crate::verify::verify`]).
pub fn load_keys(path: &Path) -> KeyRecord {
    match std::fs::symlink_metadata(path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => KeyRecord::None,
        Err(_) => KeyRecord::Damaged,
        Ok(m) if !m.is_file() || m.len() > 16 * 1024 => KeyRecord::Damaged,
        Ok(_) => std::fs::read(path)
            .ok()
            .and_then(|b| serde_json::from_slice::<KeyState>(&b).ok())
            .map_or(KeyRecord::Damaged, KeyRecord::Known),
    }
}

/// Writes the key-rotation record (atomically; before the state file, so a crash between the two keeps the key).
pub fn save_keys(path: &Path, k: &KeyState) -> std::io::Result<()> {
    let b = serde_json::to_vec_pretty(k).map_err(std::io::Error::other)?;
    crate::swap::write_atomic(path, &b)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_damaged_and_oversized_files_are_the_undecided_default() {
        let dir = tempfile::tempdir().expect("d");
        let p = dir.path().join("state.json");
        assert_eq!(load(&p), State::default());
        assert_eq!(load(&p).consent, Consent::Undecided);
        std::fs::write(&p, "{not json").expect("w");
        assert_eq!(load(&p), State::default());
        std::fs::write(&p, vec![b' '; 600 * 1024]).expect("w");
        assert_eq!(load(&p), State::default());
    }

    #[test]
    fn state_round_trips_and_old_files_keep_defaults() {
        let dir = tempfile::tempdir().expect("d");
        let p = dir.path().join("updates/state.json");
        let mut s = State {
            consent: Consent::On,
            frequency: Frequency::Weekly,
            include_previews: true,
            ..State::default()
        };
        s.count_launch();
        s.schedule.last_success = Some(5);
        save(&p, &s).expect("save");
        assert_eq!(load(&p), s);
        std::fs::write(&p, r#"{"consent":"off"}"#).expect("w");
        let old = load(&p);
        assert_eq!(old.consent, Consent::Off);
        assert_eq!(old.frequency, Frequency::LaunchAndDaily);
        assert!(!old.include_previews && !old.auto_download);
    }

    #[test]
    fn the_key_record_survives_a_damaged_state_file_and_fails_closed_itself() {
        let dir = tempfile::tempdir().expect("d");
        let (st, keys) = (dir.path().join("state.json"), dir.path().join("keys.json"));
        assert_eq!(load_keys(&keys), KeyRecord::None);
        let k = KeyState {
            seq: 3,
            release: "RWQ".into(),
            statement: "s".into(),
            signature: "g".into(),
        };
        save_keys(&keys, &k).expect("save");
        std::fs::write(&st, "{not json").expect("w");
        assert_eq!(load(&st), State::default());
        assert_eq!(
            load_keys(&keys),
            KeyRecord::Known(k),
            "the state file can't take it along"
        );
        std::fs::write(&keys, "{oops").expect("w");
        assert_eq!(load_keys(&keys), KeyRecord::Damaged);
        std::fs::write(&keys, vec![b' '; 20 * 1024]).expect("w");
        assert_eq!(load_keys(&keys), KeyRecord::Damaged);
    }

    #[test]
    fn launch_counter_saturates() {
        let mut s = State {
            launches: 999,
            ..State::default()
        };
        s.count_launch();
        s.count_launch();
        assert_eq!(s.launches, 1000);
    }
}
