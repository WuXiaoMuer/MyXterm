//! Applying a staged update at quit, and what happens at the next starts (UPDATE_SYSTEM.md "Apply", DES-002 §5.5):
//!
//! - **apply** (by the old version, at quit): snapshot the session store, run the journaled [`swap`], keep the
//!   replaced copy for 14 days, record a pending first start.
//! - **on_start** (by whatever version starts next, before it reads the session store): finish or undo an
//!   interrupted swap; count starts of the new version. "Started" = first frame + 10 s alive ([`mark_started`]).
//!   After **two failed starts** the third returns [`Start::Rollback`]: the previous version and the pre-update
//!   snapshot come back, and the failed version is never offered again.
//! - **revert**: the user can go back to the previous version for 14 days (same mechanism, at quit).
//!
//! Files under the updates folder (`<data dir>/updates`): `swap.json` (journal), `pending.json`, `installed.json`,
//! `notice.json`, `previous/<version>/…`, `snapshot/<version>/…`, `staging/<version>/…`.

use crate::Secs;
use crate::schedule::DAY;
use crate::swap::{self, Item, Phase, Plan, Recovery, SwapError};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// How long the previous version is kept for "Revert".
pub const KEEP: Secs = 14 * DAY;
/// Starts of a new version before it is rolled back (the third start rolls back after two failed ones).
pub const FAILED_STARTS: u32 = 2;
/// Seconds after the first frame that count as "started".
pub const ALIVE_SECS: u64 = 10;

/// Paths under the updates folder.
#[derive(Debug, Clone)]
pub struct Layout {
    pub dir: PathBuf,
}

impl Layout {
    pub fn new(dir: impl Into<PathBuf>) -> Layout {
        Layout { dir: dir.into() }
    }
    pub fn state(&self) -> PathBuf {
        self.dir.join("state.json")
    }
    pub fn journal(&self) -> PathBuf {
        self.dir.join("swap.json")
    }
    pub fn pending(&self) -> PathBuf {
        self.dir.join("pending.json")
    }
    pub fn installed(&self) -> PathBuf {
        self.dir.join("installed.json")
    }
    pub fn notice(&self) -> PathBuf {
        self.dir.join("notice.json")
    }
    pub fn staging(&self, version: &str) -> PathBuf {
        self.dir.join("staging").join(safe(version))
    }
    pub fn previous(&self, version: &str) -> PathBuf {
        self.dir.join("previous").join(safe(version))
    }
    pub fn snapshot(&self, version: &str) -> PathBuf {
        self.dir.join("snapshot").join(safe(version))
    }
}

/// A version as a file name (SemVer is already safe; anything else is replaced).
fn safe(v: &str) -> String {
    v.chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '+') {
                c
            } else {
                '_'
            }
        })
        .collect()
}

/// A new version waiting to prove it starts.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Pending {
    pub from: String,
    pub to: String,
    pub attempts: u32,
    pub at: Secs,
}

/// The last applied update, for revert and rollback.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Installed {
    pub from: String,
    pub to: String,
    pub at: Secs,
    /// (installed path, kept previous copy, the path existed before the update)
    pub items: Vec<(PathBuf, PathBuf, bool)>,
    pub snapshot: PathBuf,
}

/// A line for the restore bar at the next start.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum Notice {
    Updated { from: String, to: String },
    RolledBack { from: String, to: String },
    Reverted { from: String, to: String },
    SwapFailed { reason: String },
}

impl Notice {
    pub fn text(&self) -> String {
        match self {
            Notice::Updated { to, from } => format!("Updated to {to} (from {from})."),
            Notice::RolledBack { from, to } => format!(
                "{to} failed to start twice. You are back on {from} and your sessions were restored from the snapshot taken before the update (changes made during the failed starts are lost). {to} will not be offered again."
            ),
            Notice::Reverted { from, to } => format!(
                "Reverted to {from}. Session changes made since the update to {to} were replaced by the pre-update snapshot."
            ),
            Notice::SwapFailed { reason } => {
                format!("The update could not be installed: {reason}.")
            }
        }
    }

    /// Rollback and failure lines stay until dismissed and are announced assertively.
    pub fn is_warning(&self) -> bool {
        !matches!(self, Notice::Updated { .. })
    }
}

fn read<T: for<'de> Deserialize<'de>>(p: &Path) -> Option<T> {
    let b = std::fs::read(p).ok()?;
    (b.len() <= 1024 * 1024)
        .then(|| serde_json::from_slice(&b).ok())
        .flatten()
}

fn write<T: Serialize>(p: &Path, v: &T) -> Result<(), SwapError> {
    let b = serde_json::to_vec_pretty(v).map_err(|e| SwapError::Io(e.to_string()))?;
    swap::write_atomic(p, &b).map_err(|e| SwapError::Io(e.to_string()))
}

pub fn read_installed(l: &Layout) -> Option<Installed> {
    read(&l.installed())
}

pub fn read_pending(l: &Layout) -> Option<Pending> {
    read(&l.pending())
}

/// Takes (and clears) the notice for this start.
pub fn take_notice(l: &Layout) -> Option<Notice> {
    let n = read(&l.notice());
    let _ = std::fs::remove_file(l.notice());
    n
}

pub fn set_notice(l: &Layout, n: &Notice) {
    let _ = write(&l.notice(), n);
}

/// The sibling folder next to an installed path where new and old copies wait (same volume: renames are atomic).
pub fn sibling_area(install: &Path, id: &str) -> PathBuf {
    let parent = install.parent().unwrap_or(Path::new("."));
    parent.join(format!(".myxterm-update-{}", safe(id)))
}

/// Builds a swap plan for `(install path, staged new copy)` pairs: each new copy is moved next to its install
/// path first, so the swap itself is renames only.
pub fn prepare(id: &str, pairs: &[(PathBuf, PathBuf)]) -> Result<Plan, SwapError> {
    let mut items = Vec::new();
    for (install, staged) in pairs {
        let name = install
            .file_name()
            .ok_or_else(|| SwapError::NotReady("install path has no name".into()))?;
        let area = sibling_area(install, id);
        let new = area.join("new").join(name);
        let backup = area.join("old").join(name);
        swap::remove_tree(&new).map_err(|e| SwapError::NotReady(e.to_string()))?;
        swap::remove_tree(&backup).map_err(|e| SwapError::NotReady(e.to_string()))?;
        std::fs::create_dir_all(area.join("old"))
            .map_err(|e| SwapError::NotReady(e.to_string()))?;
        swap::move_path(staged, &new).map_err(|e| SwapError::NotReady(e.to_string()))?;
        items.push(Item {
            had_old: std::fs::symlink_metadata(install).is_ok(),
            install: install.clone(),
            new,
            backup,
            new_id: None,
        });
    }
    Ok(Plan {
        id: id.to_string(),
        items,
        phase: Phase::Ready,
    })
}

/// Copies the session-store files into `dest` (missing files are skipped).
pub fn snapshot(data_dir: &Path, files: &[&str], dest: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(dest)?;
    for f in files {
        let src = data_dir.join(f);
        if src.is_file() {
            std::fs::copy(&src, dest.join(f))?;
        }
    }
    Ok(())
}

/// Puts snapshot files back (atomically each), removing files the snapshot didn't have.
pub fn restore(snapshot: &Path, data_dir: &Path, files: &[&str]) -> std::io::Result<()> {
    for f in files {
        let src = snapshot.join(f);
        let dst = data_dir.join(f);
        if src.is_file() {
            swap::write_atomic(&dst, &std::fs::read(&src)?)?;
        } else {
            let _ = std::fs::remove_file(&dst);
        }
    }
    Ok(())
}

/// The session-store files a snapshot covers.
pub const DATA_FILES: [&str; 2] = ["sessions.toml", "settings.toml"];

/// Applies a prepared plan (at quit, by the old version). `kill` is a test failpoint.
pub fn apply(
    l: &Layout,
    data_dir: &Path,
    from: &str,
    to: &str,
    mut plan: Plan,
    now: Secs,
    kill: &mut dyn FnMut(swap::Step) -> bool,
) -> Result<(), SwapError> {
    // Snapshot before the new version can open the session store.
    let snap = l.snapshot(to);
    let _ = swap::remove_tree(&snap);
    snapshot(data_dir, &DATA_FILES, &snap).map_err(|e| SwapError::NotReady(e.to_string()))?;
    // The records go first: a kill after the commit still leaves the new version on probation and revertible.
    let items = plan
        .items
        .iter()
        .map(|it| {
            let kept = l
                .previous(from)
                .join(it.install.file_name().unwrap_or_default());
            (it.install.clone(), kept, it.had_old)
        })
        .collect();
    write(
        &l.installed(),
        &Installed {
            from: from.into(),
            to: to.into(),
            at: now,
            items,
            snapshot: snap,
        },
    )?;
    write(
        &l.pending(),
        &Pending {
            from: from.into(),
            to: to.into(),
            attempts: 0,
            at: now,
        },
    )?;
    let journal = l.journal();
    if let Err(e) = swap::execute(&journal, &mut plan, kill) {
        if !matches!(e, SwapError::Killed) {
            let _ = std::fs::remove_file(l.pending());
            let _ = std::fs::remove_file(l.installed());
            set_notice(
                l,
                &Notice::SwapFailed {
                    reason: e.to_string(),
                },
            );
        }
        return Err(e);
    }
    settle(l, &plan.id);
    let _ = std::fs::remove_file(&journal);
    Ok(())
}

/// After a committed swap: the replaced copies move to `previous/<version>` (off the install volume if needed) and
/// the sibling folders go. Also run at start, in case the app was killed right after the commit.
fn settle(l: &Layout, id: &str) {
    let Some(rec) = read_installed(l) else {
        return;
    };
    for (install, kept, had) in &rec.items {
        let backup = sibling_area(install, id)
            .join("old")
            .join(install.file_name().unwrap_or_default());
        if *had
            && std::fs::symlink_metadata(kept).is_err()
            && std::fs::symlink_metadata(&backup).is_ok()
        {
            let _ = swap::move_path(&backup, kept);
        }
    }
    for (install, ..) in &rec.items {
        let _ = swap::remove_tree(&sibling_area(install, id));
    }
}

/// What this start should do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Start {
    Normal,
    /// The first start of a new version ("Updated to 1.3.0").
    FirstAfterUpdate {
        from: String,
        to: String,
    },
    /// A later start of a new version that hasn't proven itself yet.
    Probation {
        attempt: u32,
    },
    /// Two failed starts: roll back now.
    Rollback(Installed),
}

/// Run first thing at start, before the session store is read.
pub fn on_start(l: &Layout, my_version: &str) -> Start {
    match swap::recover(&l.journal()) {
        Ok(Recovery::RolledBack) => {
            set_notice(
                l,
                &Notice::SwapFailed {
                    reason: "it was interrupted; the previous version was kept".into(),
                },
            );
            let _ = std::fs::remove_file(l.journal());
            let _ = std::fs::remove_file(l.pending());
            let _ = std::fs::remove_file(l.installed());
        }
        Ok(Recovery::Nothing) => {
            if let Ok(Some(plan)) = swap::read_journal(&l.journal())
                && plan.phase == Phase::Committed
            {
                settle(l, &plan.id);
                let _ = std::fs::remove_file(l.journal());
            }
        }
        Err(_) => {}
    }
    let Some(mut p) = read_pending(l) else {
        return Start::Normal;
    };
    if p.to != my_version {
        // Not the new version (an old copy started, or a revert happened): nothing to track.
        let _ = std::fs::remove_file(l.pending());
        return Start::Normal;
    }
    p.attempts += 1;
    if write(&l.pending(), &p).is_err() {
        return Start::Normal;
    }
    if p.attempts > FAILED_STARTS {
        if let Some(rec) = read_installed(l).filter(|r| r.to == p.to) {
            return Start::Rollback(rec);
        }
        let _ = std::fs::remove_file(l.pending());
        return Start::Normal;
    }
    if p.attempts == 1 {
        Start::FirstAfterUpdate {
            from: p.from,
            to: p.to,
        }
    } else {
        Start::Probation {
            attempt: p.attempts,
        }
    }
}

/// First frame + 10 s alive: this version works.
pub fn mark_started(l: &Layout) {
    let _ = std::fs::remove_file(l.pending());
}

/// Why the previous version comes back.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Back {
    /// Two failed starts.
    Rollback,
    /// The user chose "Revert to …".
    Revert,
}

/// Whether "Revert to <from>" is offered: within 14 days and the kept copy is still there.
pub fn can_revert(rec: &Installed, now: Secs) -> bool {
    now >= rec.at
        && now - rec.at <= KEEP
        && rec
            .items
            .iter()
            .all(|(_, kept, had)| !*had || std::fs::symlink_metadata(kept).is_ok())
}

/// Puts the previous version and the pre-update snapshot back.
pub fn go_back(
    l: &Layout,
    data_dir: &Path,
    rec: &Installed,
    why: Back,
    now: Secs,
) -> Result<(), SwapError> {
    if why == Back::Revert && !can_revert(rec, now) {
        return Err(SwapError::NotReady(
            "the previous version is no longer kept (14 days)".into(),
        ));
    }
    let id = format!("back-{}", rec.from);
    let mut items = Vec::new();
    for (install, kept, had) in &rec.items {
        let name = install.file_name().unwrap_or_default();
        let area = sibling_area(install, &id);
        let backup = area.join("old").join(name);
        let _ = swap::remove_tree(&area);
        std::fs::create_dir_all(area.join("old"))
            .map_err(|e| SwapError::NotReady(e.to_string()))?;
        if *had {
            let new = area.join("new").join(name);
            swap::move_path(kept, &new).map_err(|e| SwapError::NotReady(e.to_string()))?;
            items.push(Item {
                install: install.clone(),
                new,
                backup,
                had_old: std::fs::symlink_metadata(install).is_ok(),
                new_id: None,
            });
        } else if std::fs::symlink_metadata(install).is_ok() {
            // A file the update added: move it aside.
            let _ = swap::move_path(install, &backup);
        }
    }
    let mut plan = Plan {
        id: id.clone(),
        items,
        phase: Phase::Ready,
    };
    swap::execute(&l.journal(), &mut plan, &mut |_| false)?;
    for (install, ..) in &rec.items {
        let _ = swap::remove_tree(&sibling_area(install, &id));
    }
    let _ = swap::remove_tree(&l.previous(&rec.from));
    restore(&rec.snapshot, data_dir, &DATA_FILES).map_err(|e| SwapError::Io(e.to_string()))?;
    let _ = std::fs::remove_file(l.pending());
    let _ = std::fs::remove_file(l.installed());
    let _ = std::fs::remove_file(l.journal());
    let (from, to) = (rec.from.clone(), rec.to.clone());
    set_notice(
        l,
        &match why {
            Back::Rollback => Notice::RolledBack { from, to },
            Back::Revert => Notice::Reverted { from, to },
        },
    );
    Ok(())
}

/// Removes the kept previous version and snapshot after 14 days, and stale staging folders.
pub fn prune(l: &Layout, now: Secs) {
    if let Some(rec) = read_installed(l)
        && now - rec.at > KEEP
        && read_pending(l).is_none()
    {
        let _ = swap::remove_tree(&l.previous(&rec.from));
        let _ = swap::remove_tree(&rec.snapshot);
        let _ = std::fs::remove_file(l.installed());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::swap::tests::{fake_install, version_of};

    const T0: Secs = 1_800_000_000;

    struct Env {
        _dir: tempfile::TempDir,
        layout: Layout,
        data: PathBuf,
        app: PathBuf,
        root: PathBuf,
    }

    fn env() -> Env {
        let dir = tempfile::tempdir().expect("d");
        let root = dir.path().join("Applications");
        let app = fake_install(&root, "1.2.4");
        let data = dir.path().join("data");
        std::fs::create_dir_all(&data).expect("data");
        std::fs::write(data.join("sessions.toml"), "sessions before").expect("w");
        std::fs::write(data.join("settings.toml"), "settings before").expect("w");
        Env {
            layout: Layout::new(data.join("updates")),
            _dir: dir,
            data,
            app,
            root,
        }
    }

    fn update_to_130(e: &Env, now: Secs) {
        let staged = fake_install(&e.layout.staging("1.3.0").join("x"), "1.3.0");
        let plan = prepare("1.3.0", &[(e.app.clone(), staged)]).expect("prepare");
        apply(&e.layout, &e.data, "1.2.4", "1.3.0", plan, now, &mut |_| {
            false
        })
        .expect("apply");
    }

    #[test]
    fn apply_installs_keeps_the_previous_copy_and_snapshots_the_store() {
        let e = env();
        update_to_130(&e, T0);
        assert_eq!(version_of(&e.app).as_deref(), Some("1.3.0"));
        let rec = read_installed(&e.layout).expect("record");
        assert_eq!(version_of(&rec.items[0].1).as_deref(), Some("1.2.4"));
        assert_eq!(
            std::fs::read_to_string(rec.snapshot.join("sessions.toml")).expect("snap"),
            "sessions before"
        );
        assert!(!sibling_area(&e.app, "1.3.0").exists(), "tidied");
        assert!(
            std::fs::read_dir(&e.root).expect("ls").count() == 1,
            "nothing else left in the install folder"
        );
    }

    /// Crash at start → rollback with snapshot restore: the new version's store changes are replaced.
    #[test]
    fn two_failed_starts_roll_back_with_the_snapshot() {
        let e = env();
        update_to_130(&e, T0);
        assert_eq!(
            on_start(&e.layout, "1.3.0"),
            Start::FirstAfterUpdate {
                from: "1.2.4".into(),
                to: "1.3.0".into()
            }
        );
        // The new version writes the store, then crashes before "started".
        std::fs::write(e.data.join("sessions.toml"), "written by 1.3.0").expect("w");
        assert_eq!(
            on_start(&e.layout, "1.3.0"),
            Start::Probation { attempt: 2 }
        );
        let Start::Rollback(rec) = on_start(&e.layout, "1.3.0") else {
            panic!("third start must roll back");
        };
        go_back(&e.layout, &e.data, &rec, Back::Rollback, T0 + 60).expect("rollback");
        assert_eq!(version_of(&e.app).as_deref(), Some("1.2.4"));
        assert_eq!(
            std::fs::read_to_string(e.data.join("sessions.toml")).expect("r"),
            "sessions before"
        );
        let n = take_notice(&e.layout).expect("notice");
        assert!(matches!(n, Notice::RolledBack { .. }) && n.is_warning());
        assert!(n.text().contains("failed to start twice"));
        assert_eq!(on_start(&e.layout, "1.2.4"), Start::Normal);
        assert_eq!(take_notice(&e.layout), None, "shown once");
    }

    #[test]
    fn a_version_that_starts_is_never_rolled_back() {
        let e = env();
        update_to_130(&e, T0);
        assert!(matches!(
            on_start(&e.layout, "1.3.0"),
            Start::FirstAfterUpdate { .. }
        ));
        mark_started(&e.layout);
        for _ in 0..5 {
            assert_eq!(on_start(&e.layout, "1.3.0"), Start::Normal);
        }
        assert_eq!(version_of(&e.app).as_deref(), Some("1.3.0"));
    }

    #[test]
    fn revert_works_for_14_days_and_is_refused_afterwards() {
        let e = env();
        update_to_130(&e, T0);
        mark_started(&e.layout);
        let rec = read_installed(&e.layout).expect("rec");
        assert!(can_revert(&rec, T0 + 13 * DAY));
        assert!(can_revert(&rec, T0 + KEEP));
        assert!(!can_revert(&rec, T0 + KEEP + 1));
        assert!(matches!(
            go_back(&e.layout, &e.data, &rec, Back::Revert, T0 + 15 * DAY),
            Err(SwapError::NotReady(_))
        ));
        assert_eq!(version_of(&e.app).as_deref(), Some("1.3.0"));
        go_back(&e.layout, &e.data, &rec, Back::Revert, T0 + 3 * DAY).expect("revert");
        assert_eq!(version_of(&e.app).as_deref(), Some("1.2.4"));
        assert!(matches!(
            take_notice(&e.layout),
            Some(Notice::Reverted { .. })
        ));
        assert!(read_installed(&e.layout).is_none());
    }

    #[test]
    fn prune_drops_the_previous_copy_after_14_days() {
        let e = env();
        update_to_130(&e, T0);
        mark_started(&e.layout);
        prune(&e.layout, T0 + 10 * DAY);
        assert!(read_installed(&e.layout).is_some());
        prune(&e.layout, T0 + 15 * DAY);
        assert!(read_installed(&e.layout).is_none());
        assert!(!e.layout.previous("1.2.4").exists());
    }

    #[test]
    fn an_interrupted_swap_is_undone_at_the_next_start_with_a_notice() {
        for at in [
            swap::Step::Swap(0),
            swap::Step::Settle(0),
            swap::Step::Commit,
        ] {
            let e = env();
            let staged = fake_install(&e.layout.staging("1.3.0").join("x"), "1.3.0");
            let plan = prepare("1.3.0", &[(e.app.clone(), staged)]).expect("prepare");
            let r = apply(&e.layout, &e.data, "1.2.4", "1.3.0", plan, T0, &mut |s| {
                s == at
            });
            if r.is_ok() {
                continue; // no exchange on this file system: Settle doesn't exist
            }
            assert_eq!(r, Err(SwapError::Killed));
            assert!(
                version_of(&e.app).is_some(),
                "{at:?}: launchable even before recovery"
            );
            // Whichever copy the user starts next recovers first.
            assert_eq!(on_start(&e.layout, "1.2.4"), Start::Normal, "{at:?}");
            assert_eq!(version_of(&e.app).as_deref(), Some("1.2.4"), "{at:?}");
            assert!(matches!(
                take_notice(&e.layout),
                Some(Notice::SwapFailed { .. })
            ));
            assert!(read_pending(&e.layout).is_none() && read_installed(&e.layout).is_none());
        }
    }

    #[test]
    fn a_kill_right_after_the_commit_still_settles_and_tracks_the_new_version() {
        let e = env();
        let staged = fake_install(&e.layout.staging("1.3.0").join("x"), "1.3.0");
        let plan = prepare("1.3.0", &[(e.app.clone(), staged)]).expect("prepare");
        // apply() up to and including the commit, then "killed" before its tail (settle) ran.
        let mut tail_ran = true;
        let r = apply_until_commit(&e, plan, &mut tail_ran);
        assert!(r.is_ok() && !tail_ran);
        assert!(matches!(
            on_start(&e.layout, "1.3.0"),
            Start::FirstAfterUpdate { .. }
        ));
        let rec = read_installed(&e.layout).expect("rec");
        assert_eq!(
            version_of(&rec.items[0].1).as_deref(),
            Some("1.2.4"),
            "settled at start"
        );
        assert!(!sibling_area(&e.app, "1.3.0").exists());
        assert!(can_revert(&rec, T0 + DAY));
    }

    /// The first half of `apply` (records + committed swap) without `settle`.
    fn apply_until_commit(e: &Env, mut plan: Plan, tail_ran: &mut bool) -> Result<(), SwapError> {
        snapshot(&e.data, &DATA_FILES, &e.layout.snapshot("1.3.0")).expect("snap");
        let items = plan
            .items
            .iter()
            .map(|it| {
                (
                    it.install.clone(),
                    e.layout.previous("1.2.4").join("MyXterm.app"),
                    it.had_old,
                )
            })
            .collect();
        write(
            &e.layout.installed(),
            &Installed {
                from: "1.2.4".into(),
                to: "1.3.0".into(),
                at: T0,
                items,
                snapshot: e.layout.snapshot("1.3.0"),
            },
        )?;
        write(
            &e.layout.pending(),
            &Pending {
                from: "1.2.4".into(),
                to: "1.3.0".into(),
                attempts: 0,
                at: T0,
            },
        )?;
        swap::execute(&e.layout.journal(), &mut plan, &mut |_| false)?;
        *tail_ran = false;
        Ok(())
    }
}
