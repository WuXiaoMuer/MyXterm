//! The desktop side of the update system (UPD-001, UPD-002): `myxterm-update` decides, this module wires it to this
//! process (paths, the install probe, the policy file, staging with the OS's own archive tools, the quit-time swap,
//! the Windows helper) and keeps the state the Updates page shows. The GPUI parts are in `update_view.rs`.
//!
//! Nothing here runs before the first frame except [`early_start`] (file reads only, no network): it finishes an
//! interrupted swap and rolls back a version that failed to start twice, before the session store is read.
// The Flatpak build (no `update-checker`) keeps the page and the state but has no network or install path.
#![cfg_attr(not(feature = "update-checker"), allow(dead_code, unused_imports))]

use crate::about;
use myxterm_update::boot::{self, Layout, Notice, Start};
use myxterm_update::decision::{self, Offer, Snooze};
use myxterm_update::schedule::{self, Consent, Environment, Frequency, Trigger};
use myxterm_update::source::Policy;
use myxterm_update::state::{self, State};
use myxterm_update::target::{self, InstallKind, Method, Os, Probe};
use myxterm_update::{Secs, now_secs, version};
use std::path::{Path, PathBuf};

/// `<data dir>/updates`. Portable mode (another branch) moves the data dir next to the exe; this follows it through
/// `myxterm_sessions::data_dir()` (hook: once portable mode lands, the resolver there decides).
pub fn dir() -> Option<PathBuf> {
    if std::env::var_os("MYXTERM_DEMO").is_some() {
        return None; // demo mode never persists anything and never checks
    }
    myxterm_sessions::data_dir().map(|d| d.join("updates"))
}

pub fn layout() -> Option<Layout> {
    dir().map(Layout::new)
}

/// The machine-wide policy file, `[updates]` table (admin-owned; optional):
/// macOS `/Library/Application Support/MyXterm/policy.toml`, Windows `%ProgramData%\MyXterm\policy.toml`, Linux
/// `/etc/myxterm/policy.toml`.
pub fn policy_path() -> Option<PathBuf> {
    if crate::platform::IS_MAC {
        Some("/Library/Application Support/MyXterm/policy.toml".into())
    } else if crate::platform::IS_WINDOWS {
        std::env::var_os("ProgramData")
            .map(|p| PathBuf::from(p).join("MyXterm").join("policy.toml"))
    } else {
        Some("/etc/myxterm/policy.toml".into())
    }
}

/// Parses the `[updates]` table of a policy file (unknown keys ignored; a damaged file is "no policy").
pub fn parse_policy(text: &str) -> Policy {
    #[derive(serde::Deserialize, Default)]
    struct File {
        #[serde(default)]
        updates: Policy,
    }
    toml::from_str::<File>(text)
        .map(|f| f.updates)
        .unwrap_or_default()
}

fn load_policy() -> Policy {
    policy_path()
        .filter(|p| std::fs::metadata(p).is_ok_and(|m| m.len() < 64 * 1024))
        .and_then(|p| std::fs::read_to_string(p).ok())
        .map(|t| parse_policy(&t))
        .unwrap_or_default()
}

/// [`probe`] without the write test (what start-up uses: no file is created).
fn probe_paths() -> Probe {
    let exe = std::env::current_exe().unwrap_or_default();
    Probe {
        portable_marker: exe
            .parent()
            .is_some_and(|d| d.join(target::PORTABLE_MARKER).is_file()),
        appimage: std::env::var_os("APPIMAGE")
            .map(PathBuf::from)
            .filter(|p| p.is_file()),
        flatpak: Path::new("/.flatpak-info").exists(),
        dpkg_owns: Path::new("/var/lib/dpkg/info/myxterm.list").exists(),
        program_files: crate::platform::program_files(),
        writable: false,
        exe,
    }
}

/// What this process looks like on disk (for [`target::detect`]).
pub fn probe() -> Probe {
    let exe = std::env::current_exe().unwrap_or_default();
    let appimage = std::env::var_os("APPIMAGE")
        .map(PathBuf::from)
        .filter(|p| p.is_file());
    let replaced: Option<PathBuf> = match (&appimage, target::mac_bundle(&exe)) {
        (Some(a), _) => a.parent().map(Path::to_path_buf),
        (None, Some(b)) => b.parent().map(Path::to_path_buf),
        (None, None) => exe.parent().map(Path::to_path_buf),
    };
    let file_ok = appimage
        .as_ref()
        .is_none_or(|a| std::fs::metadata(a).is_ok_and(|m| !m.permissions().readonly()));
    Probe {
        portable_marker: exe
            .parent()
            .is_some_and(|d| d.join(target::PORTABLE_MARKER).is_file()),
        writable: file_ok && replaced.as_deref().is_some_and(dir_writable),
        exe,
        appimage,
        flatpak: Path::new("/.flatpak-info").exists(),
        dpkg_owns: Path::new("/var/lib/dpkg/info/myxterm.list").exists(),
        program_files: crate::platform::program_files(),
    }
}

/// Whether this user can create files in `dir` (tried, then removed).
fn dir_writable(dir: &Path) -> bool {
    let probe = dir.join(format!(".myxterm-write-test-{}", std::process::id()));
    match std::fs::File::create(&probe) {
        Ok(_) => {
            let _ = std::fs::remove_file(&probe);
            true
        }
        Err(_) => false,
    }
}

/// Runs once in `main`, before the window and before the session store is read.
pub enum Early {
    /// Go on; show this line (if any) once the window is up.
    Continue(Option<Notice>),
    /// The previous version was restored and relaunched: exit now.
    Exit,
}

pub fn early_start() -> Early {
    let Some(l) = layout() else {
        return Early::Continue(None);
    };
    let now = now_secs();
    let mut notice = None;
    match boot::on_start(&l, about::version()) {
        Start::Rollback(rec) => {
            let data = myxterm_sessions::data_dir().unwrap_or_default();
            if boot::go_back(&l, &data, &rec, boot::Back::Rollback, now).is_ok() {
                let mut st = state::load(&l.state());
                st.decisions.mark_failed(&rec.to);
                st.offer = None;
                let _ = state::save(&l.state(), &st);
                if relaunch().is_ok() {
                    return Early::Exit;
                }
            }
        }
        Start::FirstAfterUpdate { from, to } => notice = Some(Notice::Updated { from, to }),
        Start::Probation { .. } | Start::Normal => {}
    }
    boot::prune(&l, now);
    Early::Continue(boot::take_notice(&l).or(notice))
}

/// Starts this install's executable again (after an update or a rollback), detached.
pub fn relaunch() -> std::io::Result<()> {
    let exe = std::env::current_exe()?;
    let mut cmd = match target::mac_bundle(&exe) {
        Some(bundle) => {
            let mut c = std::process::Command::new("/usr/bin/open");
            c.arg("-n").arg(bundle);
            c
        }
        None => std::process::Command::new(exe),
    };
    cmd.stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .map(|_| ())
}

/// Where an update is in its life.
#[derive(Debug, Clone)]
pub enum Phase {
    Idle,
    Checking {
        since: Secs,
    },
    Downloading {
        bytes: u64,
        total: u64,
    },
    Verifying,
    /// Staged: installs when the app quits.
    Ready {
        version: String,
    },
    Failed(String),
}

/// What the status-bar indicator says (DES-002 §5.2).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Indicator {
    Available(String),
    Security(String),
    BelowMinSafe,
    Downloading(u64),
    Ready(String),
    Attention,
}

impl Indicator {
    pub fn text(&self) -> String {
        match self {
            Indicator::Available(v) => format!("{v} available"),
            Indicator::Security(v) => format!("Security update {v}"),
            Indicator::BelowMinSafe => "This version has a known security issue".into(),
            Indicator::Downloading(p) => format!("Update · {p}%"),
            Indicator::Ready(v) => format!("{v} installs when you quit"),
            Indicator::Attention => "Update check needs attention".into(),
        }
    }

    /// Accessible name (UI_SPEC: the full sentence).
    pub fn accessible(&self) -> String {
        match self {
            Indicator::Security(v) => format!("Security update {v} available, high severity"),
            other => other.text(),
        }
    }

    pub fn warning(&self) -> bool {
        matches!(
            self,
            Indicator::Security(_) | Indicator::BelowMinSafe | Indicator::Attention
        )
    }
}

/// A verified file ready to install, and how.
#[derive(Debug, Clone)]
pub enum Prepared {
    /// (install path, staged new copy) pairs for the journaled swap.
    Swap { pairs: Vec<(PathBuf, PathBuf)> },
    /// A verified MSI and its signed hash/size (re-checked right before `msiexec` runs).
    Msi {
        file: PathBuf,
        target: myxterm_update::metadata::Target,
    },
}

/// The restart sheet's buttons (DES-002 §5.4).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SheetButton {
    InstallOnQuit,
    RestartNow,
    Cancel,
}

/// What a key does on the restart sheet.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SheetAction {
    InstallOnQuit,
    RestartNow,
    Cancel,
    Focus(SheetButton),
    Nothing,
}

/// The sheet's keyboard rules: Esc cancels; **Enter always means "Install when I quit"**, whatever has focus; the
/// restart button is reached with Tab and pressed with Space (or a click). Unsaved work disables restart.
pub fn sheet_key(key: &str, focus: SheetButton, restart_enabled: bool) -> SheetAction {
    use SheetButton as B;
    let order: &[B] = if restart_enabled {
        &[B::InstallOnQuit, B::RestartNow, B::Cancel]
    } else {
        &[B::InstallOnQuit, B::Cancel]
    };
    let pos = order.iter().position(|b| *b == focus).unwrap_or(0);
    match key {
        "escape" => SheetAction::Cancel,
        "enter" => SheetAction::InstallOnQuit,
        "space" => match focus {
            B::InstallOnQuit => SheetAction::InstallOnQuit,
            B::RestartNow if restart_enabled => SheetAction::RestartNow,
            B::RestartNow => SheetAction::Nothing,
            B::Cancel => SheetAction::Cancel,
        },
        "tab" | "right" | "down" => SheetAction::Focus(order[(pos + 1) % order.len()]),
        "shift-tab" | "left" | "up" => {
            SheetAction::Focus(order[(pos + order.len() - 1) % order.len()])
        }
        _ => SheetAction::Nothing,
    }
}

/// The app's update controller (one per window).
pub struct Updater {
    pub state: State,
    layout: Option<Layout>,
    pub kind: InstallKind,
    pub policy: Policy,
    /// Why this build can't check (no checker, no keys, demo, no data dir); `None` = it can.
    pub unavailable: Option<&'static str>,
    pub phase: Phase,
    /// The first-run strip is showing (this launch).
    pub strip: bool,
    pub notice: Option<Notice>,
    #[cfg(feature = "update-checker")]
    pub found: Option<Box<myxterm_update::check::Found>>,
    #[cfg(feature = "update-checker")]
    ctx: Option<myxterm_update::check::Context>,
    pub prepared: Option<Prepared>,
    /// Restart right after installing at quit ("Restart now").
    pub restart_after: bool,
    /// A revert to the previous version is armed for quit.
    pub revert_on_quit: bool,
    /// The running check was "Check now" (only those show their failure as the current state; automatic ones
    /// fail silently into "Last check").
    manual: bool,
    /// Download cancel flag.
    pub cancel: std::sync::Arc<std::sync::atomic::AtomicBool>,
}

impl Updater {
    pub fn new(notice: Option<Notice>) -> Updater {
        let layout = layout();
        let mut state = layout
            .as_ref()
            .map(|l| state::load(&l.state()))
            .unwrap_or_default();
        state.count_launch();
        let policy = load_policy();
        let kind = target::detect(
            Os::current(),
            target::PACKAGE_MARKER,
            &Probe {
                writable: true,
                ..probe_paths()
            },
        );
        let mut u = Updater {
            unavailable: None,
            strip: false,
            phase: Phase::Idle,
            notice,
            #[cfg(feature = "update-checker")]
            found: None,
            #[cfg(feature = "update-checker")]
            ctx: None,
            prepared: None,
            restart_after: false,
            revert_on_quit: false,
            manual: false,
            cancel: Default::default(),
            state,
            layout,
            kind,
            policy,
        };
        u.unavailable = u.why_unavailable();
        match u.policy.checks.as_deref() {
            Some("on") if u.state.consent == Consent::Undecided => u.state.consent = Consent::On,
            Some("manual") => u.state.frequency = Frequency::OnlyWhenAsked,
            _ => {}
        }
        let preset = u.policy.checks.is_some()
            || matches!(
                u.kind,
                InstallKind::Deb | InstallKind::Rpm | InstallKind::Flatpak
            );
        u.strip = u.unavailable.is_none()
            && schedule::show_consent_strip(u.state.consent, u.state.launches, preset);
        #[cfg(feature = "update-checker")]
        {
            u.ctx = u.context();
            if let Some(ctx) = &u.ctx {
                u.found = myxterm_update::check::restore(&u.state, ctx, now_secs()).map(Box::new);
            }
        }
        u.save();
        u
    }

    /// Re-detects the install kind with the write test (only before a check or a download, never at start).
    pub fn refresh_kind(&mut self) {
        self.kind = target::detect(Os::current(), target::PACKAGE_MARKER, &probe());
        #[cfg(feature = "update-checker")]
        {
            self.ctx = self.context();
        }
    }

    fn why_unavailable(&self) -> Option<&'static str> {
        if self.layout.is_none() {
            return Some("Update checks are off in demo mode and without a home folder.");
        }
        if !myxterm_update::has_checker() || self.kind == InstallKind::Flatpak {
            return Some("Updates are delivered by Flatpak.");
        }
        if myxterm_update::keys::compiled().is_err() {
            return Some("Updates are not configured for this build (no signing keys yet).");
        }
        None
    }

    #[cfg(feature = "update-checker")]
    fn context(&self) -> Option<myxterm_update::check::Context> {
        if self.unavailable.is_some() {
            return None;
        }
        Some(myxterm_update::check::Context {
            installed: version::parse(about::version()).ok()?,
            os: Os::current(),
            arch: target::Arch::current(),
            kind: self.kind.clone(),
            anchors: myxterm_update::keys::compiled().ok()?,
            policy: self.policy.clone(),
            previews: self.previews(),
        })
    }

    pub fn save(&self) {
        if let Some(l) = &self.layout {
            let _ = state::save(&l.state(), &self.state);
        }
    }

    pub fn layout(&self) -> Option<&Layout> {
        self.layout.as_ref()
    }

    /// "Include preview builds" in effect (owner decision 3; policy can lock it off).
    pub fn previews(&self) -> bool {
        self.state.include_previews && self.policy.allow_previews != Some(false)
    }

    pub fn env(&self) -> Environment {
        Environment {
            offline: false,
            policy_off: self.policy.checks.as_deref() == Some("off"),
            unavailable: self.unavailable.is_some(),
        }
    }

    /// The first-run answer (1 step). "Turn on" schedules the first check 10 s later, never instantly.
    pub fn answer(&mut self, on: bool) {
        self.state.consent = if on { Consent::On } else { Consent::Off };
        self.strip = false;
        self.save();
    }

    pub fn dismiss_strip(&mut self) {
        self.strip = false;
    }

    pub fn set_frequency(&mut self, f: Frequency) {
        self.state.frequency = f;
        if f == Frequency::Off {
            self.state.consent = Consent::Off;
        } else if self.state.consent != Consent::On {
            self.state.consent = Consent::On;
        }
        self.save();
    }

    pub fn set_previews(&mut self, on: bool) {
        self.state.include_previews = on;
        #[cfg(feature = "update-checker")]
        {
            self.ctx = self.context();
        }
        self.save();
    }

    /// The offer as the decision logic sees it.
    pub fn offer(&self) -> Option<Offer> {
        #[cfg(feature = "update-checker")]
        {
            let f = self.found.as_ref()?;
            let installed = version::parse(about::version()).ok()?;
            let r = &f.verified.release;
            Some(decision::offer(
                &installed,
                &r.version,
                r.severity,
                r.min_safe_version.as_ref(),
            ))
        }
        #[cfg(not(feature = "update-checker"))]
        None
    }

    /// The status-bar indicator, if any.
    pub fn indicator(&self) -> Option<Indicator> {
        match &self.phase {
            Phase::Downloading { bytes, total } if *total > 0 => {
                return Some(Indicator::Downloading(bytes * 100 / total));
            }
            Phase::Ready { version } => return Some(Indicator::Ready(version.clone())),
            _ => {}
        }
        if self
            .state
            .last_result
            .as_ref()
            .is_some_and(|r| !r.ok && r.text.contains("Do not install"))
        {
            return Some(Indicator::Attention);
        }
        let offer = self.offer()?;
        if !self.state.decisions.indicator_visible(&offer, now_secs()) {
            return None;
        }
        Some(if offer.installed_unsafe {
            Indicator::BelowMinSafe
        } else if offer.severity.is_high() {
            Indicator::Security(offer.version.to_string())
        } else {
            Indicator::Available(offer.version.to_string())
        })
    }

    /// How this copy installs the current offer.
    pub fn method(&self) -> Method {
        #[cfg(feature = "update-checker")]
        if let Some(f) = &self.found {
            return f.method(&self.kind);
        }
        target::method(&self.kind, None)
    }

    pub fn skip(&mut self) -> Option<decision::SkipOutcome> {
        let o = self.offer()?;
        let r = self.state.decisions.skip(&o, now_secs());
        self.save();
        Some(r)
    }

    pub fn remind_later(&mut self, s: Snooze) -> Option<Secs> {
        let o = self.offer()?;
        let r = self.state.decisions.remind_later(&o, s, now_secs());
        self.save();
        Some(r)
    }

    /// UI thread: may a check run now? On yes the attempt is stamped and saved before the request leaves.
    #[cfg(feature = "update-checker")]
    pub fn begin(
        &mut self,
        trigger: Trigger,
    ) -> Option<(
        myxterm_update::schedule::Permit,
        myxterm_update::check::Context,
        State,
    )> {
        if self.ctx.is_some() {
            self.refresh_kind();
        }
        let ctx = self.ctx.clone()?;
        if matches!(
            self.phase,
            Phase::Checking { .. } | Phase::Downloading { .. }
        ) {
            return None;
        }
        let env = self.env();
        let now = now_secs();
        match myxterm_update::check::begin(&mut self.state, env, trigger, now) {
            Ok(p) => {
                self.save();
                self.phase = Phase::Checking { since: now };
                self.manual = trigger == Trigger::Manual;
                Some((p, ctx, self.state.clone()))
            }
            Err(schedule::Gate::NotYet(t)) if trigger == Trigger::Manual => {
                self.phase = Phase::Failed(format!(
                    "Checked moments ago; you can check again in {} s.",
                    (t - now).max(1)
                ));
                None
            }
            Err(schedule::Gate::Refused(why)) if trigger == Trigger::Manual => {
                self.phase = Phase::Failed(why.to_string());
                None
            }
            Err(_) => None,
        }
    }

    /// UI thread: the check's result.
    #[cfg(feature = "update-checker")]
    pub fn finish(&mut self, outcome: myxterm_update::check::Outcome) {
        use myxterm_update::check::Outcome;
        let now = now_secs();
        myxterm_update::check::finish(&mut self.state, &outcome, now);
        self.phase = match &outcome {
            Outcome::Failed(f) if self.manual => Phase::Failed(f.to_string()),
            _ => Phase::Idle,
        };
        match outcome {
            Outcome::Available(f) => {
                // A newer version replaces a snooze of an older one.
                if self
                    .found
                    .as_ref()
                    .is_some_and(|old| old.version() != f.version())
                {
                    self.state.decisions.update_now();
                }
                self.found = Some(f);
            }
            Outcome::UpToDate { .. } => self.found = None,
            Outcome::Failed(_) => {}
        }
        self.save();
    }

    /// When the daily timer should fire next (`None`: no automatic checks).
    pub fn next_due(&self) -> Option<Secs> {
        schedule::next_due(
            self.state.consent,
            self.state.frequency,
            &self.state.schedule,
            self.env(),
        )
    }

    /// The staging folder for `version`.
    pub fn staging(&self, version: &str) -> Option<PathBuf> {
        self.layout.as_ref().map(|l| l.staging(version))
    }

    /// Runs at quit: installs a staged update (or a revert), then relaunches if asked. Never elevates.
    pub fn apply_at_quit(&mut self) {
        let Some(l) = self.layout.clone() else { return };
        let data = myxterm_sessions::data_dir().unwrap_or_default();
        let now = now_secs();
        if self.revert_on_quit {
            if let Some(rec) = boot::read_installed(&l)
                && boot::go_back(&l, &data, &rec, boot::Back::Revert, now).is_ok()
                && self.restart_after
            {
                let _ = relaunch();
            }
            return;
        }
        let Some(prepared) = self.prepared.take() else {
            return;
        };
        let Phase::Ready { version: to } = self.phase.clone() else {
            return;
        };
        match prepared {
            Prepared::Swap { pairs } => {
                if cfg!(windows) {
                    let _ = spawn_helper(&l, &data, &pairs, &to, self.restart_after);
                    return;
                }
                let Ok(plan) = boot::prepare(&to, &pairs) else {
                    return;
                };
                if boot::apply(&l, &data, about::version(), &to, plan, now, &mut |_| false).is_ok()
                    && self.restart_after
                {
                    let _ = relaunch();
                }
            }
            Prepared::Msi { file, target } => {
                // Re-verified right before it runs; Windows shows its own UAC prompt for the per-machine install.
                if myxterm_update::download::verify_file(&file, &target).is_ok() {
                    let _ = std::process::Command::new("msiexec.exe")
                        .arg("/i")
                        .arg(&file)
                        .spawn();
                }
            }
        }
    }
}

/// Extracts / prepares a verified download for the swap, with the OS's own tools (structured arguments only).
pub fn stage(
    kind: &InstallKind,
    file: &Path,
    staging: &Path,
) -> Result<Vec<(PathBuf, PathBuf)>, String> {
    let out = staging.join("x");
    let _ = myxterm_update::swap::remove_tree(&out);
    std::fs::create_dir_all(&out).map_err(|e| e.to_string())?;
    let run = |cmd: &mut std::process::Command| -> Result<(), String> {
        let s = cmd
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .map_err(|e| e.to_string())?;
        s.success()
            .then_some(())
            .ok_or_else(|| format!("unpacking failed ({s})"))
    };
    match kind {
        InstallKind::MacApp { bundle } => {
            run(std::process::Command::new("/usr/bin/ditto")
                .args(["-x", "-k"])
                .arg(file)
                .arg(&out))?;
            let app = find_named(&out, "MyXterm.app", 2).ok_or("the archive has no MyXterm.app")?;
            if !app.join("Contents/MacOS/MyXterm").is_file() {
                return Err("the new MyXterm.app is incomplete".into());
            }
            Ok(vec![(bundle.clone(), app)])
        }
        InstallKind::AppImage { file: installed } => {
            let name = installed.file_name().ok_or("no file name")?;
            let new = out.join(name);
            std::fs::copy(file, &new).map_err(|e| e.to_string())?;
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                std::fs::set_permissions(&new, std::fs::Permissions::from_mode(0o755))
                    .map_err(|e| e.to_string())?;
            }
            Ok(vec![(installed.clone(), new)])
        }
        InstallKind::WindowsPortable { dir } | InstallKind::WindowsZip { dir } => {
            let tar = crate::platform::system32()
                .map(|s| s.join("tar.exe"))
                .ok_or("no System32")?;
            run(std::process::Command::new(tar)
                .arg("-xf")
                .arg(file)
                .arg("-C")
                .arg(&out))?;
            let exe = find_named(&out, "myxterm.exe", 2).ok_or("the archive has no myxterm.exe")?;
            let folder = exe.parent().ok_or("no folder")?.to_path_buf();
            let mut pairs = Vec::new();
            for e in std::fs::read_dir(&folder).map_err(|e| e.to_string())? {
                let e = e.map_err(|e| e.to_string())?;
                if e.file_type().map_err(|e| e.to_string())?.is_file() {
                    pairs.push((dir.join(e.file_name()), e.path()));
                }
            }
            Ok(pairs)
        }
        _ => Err("this copy does not update itself".into()),
    }
}

fn find_named(dir: &Path, name: &str, depth: u32) -> Option<PathBuf> {
    for e in std::fs::read_dir(dir).ok()?.flatten() {
        let p = e.path();
        if e.file_name() == name {
            return Some(p);
        }
        if depth > 0
            && e.file_type().is_ok_and(|t| t.is_dir())
            && let Some(f) = find_named(&p, name, depth - 1)
        {
            return Some(f);
        }
    }
    None
}

/// The Windows swap helper's job file.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct HelperJob {
    pub layout: PathBuf,
    pub data: PathBuf,
    pub pairs: Vec<(PathBuf, PathBuf)>,
    pub from: String,
    pub to: String,
    /// The executable that must have exited first.
    pub wait_for: PathBuf,
    pub relaunch: bool,
}

/// Windows: the swap runs after this process exits, from a copy of the new executable, unelevated.
fn spawn_helper(
    l: &Layout,
    data: &Path,
    pairs: &[(PathBuf, PathBuf)],
    to: &str,
    relaunch: bool,
) -> std::io::Result<()> {
    let exe = std::env::current_exe()?;
    let new_exe = pairs
        .iter()
        .find(|(i, _)| i.file_name() == exe.file_name())
        .map(|(_, n)| n.clone())
        .ok_or_else(|| std::io::Error::other("no new executable"))?;
    let helper_dir = l.staging(to).join("helper");
    std::fs::create_dir_all(&helper_dir)?;
    let helper = helper_dir.join("myxterm-update-helper.exe");
    std::fs::copy(&new_exe, &helper)?;
    let job = HelperJob {
        layout: l.dir.clone(),
        data: data.to_path_buf(),
        pairs: pairs.to_vec(),
        from: about::version().into(),
        to: to.into(),
        wait_for: exe,
        relaunch,
    };
    let job_path = helper_dir.join("job.json");
    let text = serde_json::to_vec_pretty(&job).map_err(std::io::Error::other)?;
    myxterm_update::swap::write_atomic(&job_path, &text)?;
    std::process::Command::new(helper)
        .arg("--apply-update")
        .arg(job_path)
        .stdin(std::process::Stdio::null())
        .spawn()
        .map(|_| ())
}

/// `myxterm --apply-update <job.json>`: the Windows helper. Waits (≤ 60 s) until the old executable can be opened
/// exclusively (the app has exited), swaps, relaunches if asked. Returns the exit code.
pub fn helper_main(job_path: &Path) -> i32 {
    let Ok(text) = std::fs::read(job_path) else {
        return 2;
    };
    let Ok(job) = serde_json::from_slice::<HelperJob>(&text) else {
        return 2;
    };
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(60);
    while !exited(&job.wait_for) {
        if std::time::Instant::now() > deadline {
            return 3;
        }
        std::thread::sleep(std::time::Duration::from_millis(250));
    }
    let l = Layout::new(&job.layout);
    let Ok(plan) = boot::prepare(&job.to, &job.pairs) else {
        return 4;
    };
    if boot::apply(
        &l,
        &job.data,
        &job.from,
        &job.to,
        plan,
        now_secs(),
        &mut |_| false,
    )
    .is_err()
    {
        return 5;
    }
    if job.relaunch {
        let _ = std::process::Command::new(&job.wait_for).spawn();
    }
    0
}

#[cfg(windows)]
fn exited(exe: &Path) -> bool {
    use std::os::windows::fs::OpenOptionsExt;
    // A running image can't be opened for writing with no sharing.
    std::fs::OpenOptions::new()
        .write(true)
        .share_mode(0)
        .open(exe)
        .is_ok()
}

#[cfg(not(windows))]
fn exited(_exe: &Path) -> bool {
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    /// UPD-002 §3: with live sessions, pressing Enter any number of times, from any focus, never restarts.
    #[test]
    fn repeat_enter_on_the_restart_sheet_never_restarts() {
        for start in [
            SheetButton::InstallOnQuit,
            SheetButton::RestartNow,
            SheetButton::Cancel,
        ] {
            let mut focus = start;
            for i in 0..200 {
                // Interleave Tab presses so every focus position sees Enter.
                let key = if i % 3 == 2 { "tab" } else { "enter" };
                match sheet_key(key, focus, true) {
                    SheetAction::RestartNow => panic!("restart from {start:?} at step {i}"),
                    SheetAction::Focus(f) => focus = f,
                    SheetAction::InstallOnQuit | SheetAction::Cancel | SheetAction::Nothing => {}
                }
            }
        }
        assert_eq!(
            sheet_key("enter", SheetButton::RestartNow, true),
            SheetAction::InstallOnQuit
        );
    }

    #[test]
    fn restart_needs_tab_then_space_and_is_disabled_by_unsaved_work() {
        let f = match sheet_key("tab", SheetButton::InstallOnQuit, true) {
            SheetAction::Focus(f) => f,
            other => panic!("{other:?}"),
        };
        assert_eq!(f, SheetButton::RestartNow);
        assert_eq!(
            sheet_key("space", f, true),
            SheetAction::RestartNow,
            "floor 2: Tab, Space"
        );
        assert_eq!(sheet_key("escape", f, true), SheetAction::Cancel);
        // Unsaved editor: the restart button is skipped by Tab and Space on it does nothing.
        assert_eq!(
            sheet_key("tab", SheetButton::InstallOnQuit, false),
            SheetAction::Focus(SheetButton::Cancel)
        );
        assert_eq!(
            sheet_key("space", SheetButton::RestartNow, false),
            SheetAction::Nothing
        );
    }

    #[test]
    fn every_restart_sheet_button_is_opaque_so_the_focus_ring_cannot_wash_it_out() {
        use crate::workspace::ButtonKind;
        // Install-on-quit = Primary, restart = Danger (opaque), Cancel = this.
        assert!(crate::workspace::update_view_sheet_cancel() != ButtonKind::Ghost);
    }

    #[test]
    fn indicator_wording_follows_the_spec() {
        assert_eq!(
            Indicator::Available("1.3.0".into()).text(),
            "1.3.0 available"
        );
        assert_eq!(
            Indicator::Ready("1.3.0".into()).text(),
            "1.3.0 installs when you quit"
        );
        assert!(Indicator::Security("1.3.1".into()).warning());
        assert_eq!(
            Indicator::Security("1.3.1".into()).accessible(),
            "Security update 1.3.1 available, high severity"
        );
        assert!(!Indicator::Downloading(42).warning());
        assert_eq!(Indicator::Downloading(42).text(), "Update · 42%");
    }

    #[test]
    fn the_policy_file_sets_mirrors_and_checks() {
        let p = parse_policy(
            "[updates]\nmirrors = [\"https://mirror.corp.test/myxterm/\"]\nchecks = \"manual\"\nallow_previews = false\n[other]\nx = 1\n",
        );
        assert_eq!(p.mirrors, ["https://mirror.corp.test/myxterm/"]);
        assert_eq!(p.checks.as_deref(), Some("manual"));
        assert_eq!(p.allow_previews, Some(false));
        assert_eq!(parse_policy("not toml ["), Policy::default());
        assert_eq!(parse_policy(""), Policy::default());
    }

    #[test]
    fn the_helper_job_round_trips() {
        let job = HelperJob {
            layout: "C:/Users/me/AppData/Roaming/MyXterm/updates".into(),
            data: "C:/Users/me/AppData/Roaming/MyXterm".into(),
            pairs: vec![("D:/MyXterm/myxterm.exe".into(), "D:/s/myxterm.exe".into())],
            from: "1.2.4".into(),
            to: "1.3.0".into(),
            wait_for: "D:/MyXterm/myxterm.exe".into(),
            relaunch: false,
        };
        let back: HelperJob =
            serde_json::from_str(&serde_json::to_string(&job).expect("ser")).expect("de");
        assert_eq!(back, job);
        assert_eq!(helper_main(Path::new("/nonexistent/job.json")), 2);
    }
}
