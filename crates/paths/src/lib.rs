//! Where MyXterm keeps its files (APP-101, ADR-0010): the **one** place that knows the per-user profile directories
//! and portable mode. Every other crate asks this one; `crates/paths/tests/only_resolver.rs` fails the build when
//! code elsewhere reads `APPDATA`, `XDG_CONFIG_HOME`, `HOME` and friends directly.
//!
//! **Installed** (the default):
//!
//! | | macOS | Windows | Linux |
//! |---|---|---|---|
//! | config (settings, sessions, tunnels, credential index, pins) | `~/Library/Application Support/MyXterm` | `%APPDATA%\MyXterm` | `$XDG_CONFIG_HOME/myxterm` (`~/.config/myxterm`) |
//! | logs | `<config>/logs` | same | same |
//! | cache (temporary `.rdp` launch files) | `~/Library/Caches/MyXterm` | `%LOCALAPPDATA%\MyXterm` | `$XDG_CACHE_HOME/myxterm` (`~/.cache/myxterm`) |
//! | SSH known_hosts | `~/.ssh/known_hosts` (shared with OpenSSH) | `%USERPROFILE%\.ssh\known_hosts` | `~/.ssh/known_hosts` |
//!
//! **Portable**: a file named [`MARKER`] (`MyXterm.portable`) next to the executable. Everything then lives in
//! `<exe dir>/data/`: `config/`, `logs/`, `cache/`, `ssh/known_hosts`, and later `vault/` (VAULT-002). Nothing is
//! read from or written to the profile directories above. The marker's contents are ignored. A `data/` folder on its
//! own does **not** turn portable mode on: a stray folder next to an installed binary must never redirect its data.
//!
//! **Microsoft Store (MSIX)** (ADR-0012): [`Layout::is_store_build`] is the one answer to "is this the Store copy",
//! used by every caller (portable marker, updater, About): Windows reports a package identity, or (should that
//! answer ever be missing) the executable sits exactly at `%ProgramFiles%\WindowsApps\<package>\<exe>`, a folder only
//! Windows' installer can write. Any other folder named `WindowsApps` (the per-user alias folder, `D:\Tools\WindowsApps`)
//! is not the Store. The Store copy gets always the installed layout above, whatever is next to the executable. The
//! package's folder is read-only and Microsoft-signed, so a marker can't be there by accident, and portable mode makes
//! no sense for a Store install; a marker is ignored even if one appears. The package turns off MSIX's file-system
//! write virtualization (`desktop6:FileSystemWriteVirtualization`), so `%APPDATA%\MyXterm` is the real per-user folder,
//! shared with the MSI and zip builds and kept when the app is uninstalled (docs/user/DATA_LOCATIONS.md).
//!
//! If the portable `data/` folder can't be created or written (read-only medium, no permission), the layout stays
//! portable and is marked read-only ([`Layout::read_only`]): the app shows why, loads what is there, and refuses to
//! save. It never falls back to the profile directories.
//!
//! Every MyXterm store file in these directories is written through [`store`] (atomic, durable, private, with a
//! change check against a second running MyXterm; F-SEC-1).
//!
//! Secrets are never in any of these directories: they stay in the OS keychain, which is per computer, so saved
//! passwords do not travel with a portable folder.

#![forbid(unsafe_code)]

pub mod crash;
pub mod store;

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

/// The marker file next to the executable that turns portable mode on.
pub const MARKER: &str = "MyXterm.portable";
/// The portable data folder, next to the executable.
pub const DATA: &str = "data";

/// The operating-system conventions to resolve for (a parameter, so every OS's layout is unit-tested on every OS).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Os {
    Mac,
    Windows,
    /// Linux and the other Unix desktops (XDG).
    Linux,
}

impl Os {
    pub const fn current() -> Os {
        if cfg!(target_os = "macos") {
            Os::Mac
        } else if cfg!(windows) {
            Os::Windows
        } else {
            Os::Linux
        }
    }
}

/// Installed or portable.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Mode {
    Installed,
    /// `root` = `<exe dir>/data`.
    Portable {
        root: PathBuf,
    },
}

/// What [`Layout::resolve`] looks at: the OS rules, the executable's path and the environment.
pub struct Probe<'a> {
    pub os: Os,
    /// The running executable (`std::env::current_exe`); `None` = unknown, never portable.
    pub exe: Option<PathBuf>,
    pub var: &'a dyn Fn(&str) -> Option<OsString>,
    /// The Windows package (MSIX) this process runs from: its full name; `None` = not packaged.
    pub package: Option<String>,
}

impl Probe<'static> {
    /// This process: the real OS, executable and environment.
    pub fn system() -> Probe<'static> {
        Probe {
            os: Os::current(),
            exe: std::env::current_exe().ok(),
            var: &|k| std::env::var_os(k),
            package: myxterm_package_identity::current().map(|p| p.display_name().to_owned()),
        }
    }
}

/// Every directory MyXterm uses, resolved once.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Layout {
    mode: Mode,
    read_only: Option<String>,
    package: Option<String>,
    store: bool,
    home: Option<PathBuf>,
    config: Option<PathBuf>,
    logs: Option<PathBuf>,
    cache: Option<PathBuf>,
    known_hosts: Option<PathBuf>,
    vault: Option<PathBuf>,
}

impl Layout {
    /// Resolves the layout for `p`. Touches the disk only to look for the marker and, in portable mode, to create
    /// `data/` and check that it can be written.
    pub fn resolve(p: &Probe) -> Layout {
        let var = |k: &str| (p.var)(k).filter(|v| !v.is_empty());
        let home = match p.os {
            Os::Windows => var("USERPROFILE").or_else(|| var("HOME")),
            Os::Mac | Os::Linux => var("HOME"),
        }
        .map(PathBuf::from);
        // The Store copy never looks for the marker (ADR-0012).
        let store = p.package.is_some()
            || (p.os == Os::Windows
                && p.exe.as_deref().is_some_and(|exe| {
                    var("ProgramFiles").is_some_and(|pf| in_store_folder(exe, Path::new(&pf)))
                }));
        let exe_dir = p.exe.as_deref().and_then(Path::parent).filter(|_| !store);
        if let Some(dir) = exe_dir.filter(|d| d.join(MARKER).is_file()) {
            let root = dir.join(DATA);
            let read_only = check_writable(&root).err().map(|e| {
                format!(
                    "The portable data folder {} can't be written ({e}). MyXterm is running read-only: changes to settings, sessions and logs are not saved, and nothing is written to this computer's profile instead.",
                    root.display()
                )
            });
            return Layout {
                read_only,
                package: None,
                store: false,
                home,
                config: Some(root.join("config")),
                logs: Some(root.join("logs")),
                cache: Some(root.join("cache")),
                known_hosts: Some(root.join("ssh").join("known_hosts")),
                vault: Some(root.join("vault")),
                mode: Mode::Portable { root },
            };
        }
        let abs = |v: OsString| Some(PathBuf::from(v)).filter(|p| p.is_absolute());
        let (config, cache) = match p.os {
            Os::Mac => (
                home.as_ref()
                    .map(|h| h.join("Library/Application Support/MyXterm")),
                home.as_ref().map(|h| h.join("Library/Caches/MyXterm")),
            ),
            Os::Windows => (
                var("APPDATA").and_then(abs).map(|a| a.join("MyXterm")),
                var("LOCALAPPDATA").and_then(abs).map(|a| a.join("MyXterm")),
            ),
            // XDG: a relative value is invalid and ignored (XDG Base Directory spec).
            Os::Linux => (
                var("XDG_CONFIG_HOME")
                    .and_then(abs)
                    .or_else(|| home.as_ref().map(|h| h.join(".config")))
                    .map(|c| c.join("myxterm")),
                var("XDG_CACHE_HOME")
                    .and_then(abs)
                    .or_else(|| home.as_ref().map(|h| h.join(".cache")))
                    .map(|c| c.join("myxterm")),
            ),
        };
        Layout {
            mode: Mode::Installed,
            read_only: None,
            package: p.package.clone(),
            store,
            logs: config.as_ref().map(|c| c.join("logs")),
            vault: config.as_ref().map(|c| c.join("vault")),
            known_hosts: None,
            home,
            config,
            cache,
        }
    }

    pub fn mode(&self) -> &Mode {
        &self.mode
    }

    pub fn is_portable(&self) -> bool {
        matches!(self.mode, Mode::Portable { .. })
    }

    /// The Windows package (MSIX, Microsoft Store) this process runs from, by full name; `None` = Windows reports
    /// no package identity. For "is this the Store copy" ask [`Layout::is_store_build`].
    pub fn package(&self) -> Option<&str> {
        self.package.as_deref()
    }

    /// Whether this is the Microsoft Store copy (ADR-0012): the one predicate every caller uses (the portable marker
    /// here, the updater, the update helpers, About). A package identity, or the exe exactly at
    /// `%ProgramFiles%\WindowsApps\<package>\`.
    pub fn is_store_build(&self) -> bool {
        self.store
    }

    /// `<exe dir>/data` in portable mode.
    pub fn portable_root(&self) -> Option<&Path> {
        match &self.mode {
            Mode::Portable { root } => Some(root),
            Mode::Installed => None,
        }
    }

    /// Why nothing may be written (portable `data/` not writable); `None` = writable.
    pub fn read_only(&self) -> Option<&str> {
        self.read_only.as_deref()
    }

    /// `Err(reason)` when the layout is read-only: call before every write.
    pub fn ensure_writable(&self) -> Result<(), String> {
        match &self.read_only {
            Some(why) => Err(why.clone()),
            None => Ok(()),
        }
    }

    /// The user's home directory (`HOME`; `USERPROFILE` on Windows). The same in both modes: it is where `~/` in a
    /// path the user typed points and where OpenSSH's own files are, not where MyXterm writes.
    pub fn home_dir(&self) -> Option<&Path> {
        self.home.as_deref()
    }

    /// Settings, saved sessions, tunnels, the credential index (ids and labels, never secrets) and certificate pins.
    pub fn config_dir(&self) -> Option<&Path> {
        self.config.as_deref()
    }

    /// The default session-log folder.
    pub fn logs_dir(&self) -> Option<&Path> {
        self.logs.as_deref()
    }

    /// Disposable files (temporary `.rdp` launch files).
    pub fn cache_dir(&self) -> Option<&Path> {
        self.cache.as_deref()
    }

    /// The known_hosts file MyXterm's own SSH engine reads and writes **instead of** `~/.ssh/known_hosts`:
    /// `data/ssh/known_hosts` in portable mode, `None` when installed (use the OpenSSH default). A portable copy
    /// never reads the host computer's known_hosts: a key planted there must not be trusted without a prompt.
    pub fn known_hosts(&self) -> Option<&Path> {
        self.known_hosts.as_deref()
    }

    /// Where the opt-in encrypted vault file (VAULT-002) will live: `data/vault` in portable mode, `<config>/vault`
    /// when installed. Nothing creates or uses it yet.
    pub fn vault_dir(&self) -> Option<&Path> {
        self.vault.as_deref()
    }

    /// One line for About and the status bar: "Portable: <data dir>" or "Installed".
    pub fn summary(&self) -> String {
        match (&self.mode, &self.read_only) {
            (Mode::Installed, _) if self.store => "Installed (Microsoft Store)".into(),
            (Mode::Installed, _) => "Installed".into(),
            (Mode::Portable { root }, None) => format!("Portable: {}", root.display()),
            (Mode::Portable { root }, Some(_)) => {
                format!("Portable, read-only: {}", root.display())
            }
        }
    }
}

/// `exe` is `<program_files>\WindowsApps\<one folder>\<file>`, compared without case and with either separator (a
/// string test, so every OS runs it). That folder is writable only by Windows' package installer; a folder that is
/// merely named `WindowsApps` anywhere else is not the Store.
pub fn in_store_folder(exe: &Path, program_files: &Path) -> bool {
    let norm = |p: &Path| {
        p.to_string_lossy()
            .replace('\\', "/")
            .trim_end_matches('/')
            .to_lowercase()
    };
    let (exe, pf) = (norm(exe), norm(program_files));
    if pf.is_empty() {
        return false;
    }
    let Some(rest) = exe.strip_prefix(&format!("{pf}/windowsapps/")) else {
        return false;
    };
    let mut parts = rest.split('/');
    matches!(
        (parts.next(), parts.next(), parts.next()),
        (Some(pkg), Some(file), None) if !pkg.is_empty() && !file.is_empty() && pkg != "." && pkg != ".."
    )
}

/// Creates `dir` if needed and proves a file can be created, written and removed in it. No fsync: this runs once
/// before the first frame, and a USB stick's flush can take far longer than the check is worth.
fn check_writable(dir: &Path) -> std::io::Result<()> {
    use std::io::Write;
    std::fs::create_dir_all(dir)?;
    let probe = dir.join(format!(".myxterm-write-test-{}", std::process::id()));
    let _ = std::fs::remove_file(&probe); // a leftover of a crashed run with the same pid
    let written = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&probe)
        .and_then(|mut f| f.write_all(b"ok"));
    let removed = std::fs::remove_file(&probe);
    written?;
    removed
}

/// This process's layout, resolved on first use and fixed for the life of the process.
pub fn layout() -> &'static Layout {
    static LAYOUT: OnceLock<Layout> = OnceLock::new();
    LAYOUT.get_or_init(|| Layout::resolve(&Probe::system()))
}

/// [`Layout::config_dir`] of this process.
pub fn config_dir() -> Option<PathBuf> {
    layout().config_dir().map(Path::to_path_buf)
}

/// [`Layout::logs_dir`] of this process.
pub fn logs_dir() -> Option<PathBuf> {
    layout().logs_dir().map(Path::to_path_buf)
}

/// [`Layout::cache_dir`] of this process.
pub fn cache_dir() -> Option<PathBuf> {
    layout().cache_dir().map(Path::to_path_buf)
}

/// [`Layout::home_dir`] of this process.
pub fn home_dir() -> Option<PathBuf> {
    layout().home_dir().map(Path::to_path_buf)
}

/// [`Layout::known_hosts`] of this process.
pub fn known_hosts_override() -> Option<PathBuf> {
    layout().known_hosts().map(Path::to_path_buf)
}

/// [`Layout::package`] of this process.
pub fn package() -> Option<String> {
    layout().package().map(str::to_owned)
}

/// [`Layout::is_store_build`] of this process.
pub fn is_store_build() -> bool {
    layout().is_store_build()
}

/// [`Layout::is_portable`] of this process.
pub fn is_portable() -> bool {
    layout().is_portable()
}

/// [`Layout::ensure_writable`] of this process.
pub fn ensure_writable() -> Result<(), String> {
    layout().ensure_writable()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn env(pairs: &[(&str, &str)]) -> HashMap<String, OsString> {
        pairs
            .iter()
            .map(|(k, v)| (k.to_string(), OsString::from(v)))
            .collect()
    }

    fn resolve(os: Os, exe: Option<&Path>, vars: &HashMap<String, OsString>) -> Layout {
        resolve_in(os, exe, vars, None)
    }

    fn resolve_in(
        os: Os,
        exe: Option<&Path>,
        vars: &HashMap<String, OsString>,
        package: Option<&str>,
    ) -> Layout {
        Layout::resolve(&Probe {
            os,
            exe: exe.map(Path::to_path_buf),
            var: &|k| vars.get(k).cloned(),
            package: package.map(str::to_owned),
        })
    }

    /// A folder with an executable in it, and the marker when `portable`.
    fn folder(name: &str, portable: bool) -> (tempfile::TempDir, PathBuf) {
        let t = tempfile::tempdir().expect("tempdir");
        let dir = t.path().join(name);
        std::fs::create_dir_all(&dir).expect("mkdir");
        let exe = dir.join(if cfg!(windows) {
            "myxterm.exe"
        } else {
            "myxterm"
        });
        std::fs::write(&exe, b"").expect("exe");
        if portable {
            std::fs::write(dir.join(MARKER), b"").expect("marker");
        }
        (t, exe)
    }

    #[test]
    fn installed_layout_follows_each_os_convention() {
        let mac = resolve(
            Os::Mac,
            None,
            &env(&[("HOME", "/Users/u"), ("APPDATA", "/nope")]),
        );
        assert_eq!(mac.mode(), &Mode::Installed);
        assert_eq!(
            mac.config_dir(),
            Some(Path::new("/Users/u/Library/Application Support/MyXterm"))
        );
        assert_eq!(
            mac.logs_dir(),
            Some(Path::new(
                "/Users/u/Library/Application Support/MyXterm/logs"
            ))
        );
        assert_eq!(
            mac.cache_dir(),
            Some(Path::new("/Users/u/Library/Caches/MyXterm"))
        );
        assert_eq!(mac.known_hosts(), None, "installed: OpenSSH's own file");
        assert_eq!(mac.read_only(), None);

        let linux = resolve(Os::Linux, None, &env(&[("HOME", "/home/u")]));
        assert_eq!(
            linux.config_dir(),
            Some(Path::new("/home/u/.config/myxterm"))
        );
        assert_eq!(linux.cache_dir(), Some(Path::new("/home/u/.cache/myxterm")));
        // "Absolute" is judged by the host's path rules (a drive letter on Windows).
        let root = if cfg!(windows) { r"C:\" } else { "/" };
        let (cfg, cache) = (format!("{root}cfg"), format!("{root}cache"));
        let xdg = resolve(
            Os::Linux,
            None,
            &env(&[
                ("HOME", "/home/u"),
                ("XDG_CONFIG_HOME", &cfg),
                ("XDG_CACHE_HOME", &cache),
            ]),
        );
        assert_eq!(
            xdg.config_dir(),
            Some(Path::new(&cfg).join("myxterm").as_path())
        );
        assert_eq!(
            xdg.cache_dir(),
            Some(Path::new(&cache).join("myxterm").as_path())
        );
        let relative = resolve(
            Os::Linux,
            None,
            &env(&[("HOME", "/home/u"), ("XDG_CONFIG_HOME", "rel")]),
        );
        assert_eq!(
            relative.config_dir(),
            Some(Path::new("/home/u/.config/myxterm")),
            "a relative XDG value is ignored"
        );

        // Windows paths only parse as absolute on Windows, so the Windows rules are checked by shape elsewhere.
        if cfg!(windows) {
            let win = resolve(
                Os::Windows,
                None,
                &env(&[
                    ("USERPROFILE", r"C:\Users\u"),
                    ("APPDATA", r"C:\Users\u\AppData\Roaming"),
                    ("LOCALAPPDATA", r"C:\Users\u\AppData\Local"),
                ]),
            );
            assert_eq!(
                win.config_dir(),
                Some(Path::new(r"C:\Users\u\AppData\Roaming\MyXterm"))
            );
            assert_eq!(
                win.cache_dir(),
                Some(Path::new(r"C:\Users\u\AppData\Local\MyXterm"))
            );
            assert_eq!(win.home_dir(), Some(Path::new(r"C:\Users\u")));
        }
        let no_appdata = resolve(Os::Windows, None, &env(&[("USERPROFILE", "/u")]));
        assert_eq!(no_appdata.config_dir(), None, "no APPDATA: no guess");
        assert_eq!(no_appdata.home_dir(), Some(Path::new("/u")));
    }

    #[test]
    fn no_marker_means_installed_even_with_a_data_folder() {
        let (_t, exe) = folder("plain", false);
        std::fs::create_dir_all(exe.parent().expect("dir").join(DATA)).expect("data");
        let l = resolve(Os::current(), Some(&exe), &env(&[("HOME", "/h")]));
        assert_eq!(l.mode(), &Mode::Installed);
        assert!(!l.is_portable());
        assert_eq!(l.summary(), "Installed");
    }

    #[test]
    fn marker_puts_everything_under_data_and_creates_it() {
        let (_t, exe) = folder("stick", true);
        let dir = exe.parent().expect("dir");
        let vars = env(&[
            ("HOME", "/home/u"),
            ("USERPROFILE", "/home/u"),
            ("APPDATA", "/home/u/roaming"),
            ("XDG_CONFIG_HOME", "/home/u/cfg"),
        ]);
        for os in [Os::Mac, Os::Windows, Os::Linux] {
            let l = resolve(os, Some(&exe), &vars);
            let root = dir.join(DATA);
            assert_eq!(l.mode(), &Mode::Portable { root: root.clone() });
            assert_eq!(l.read_only(), None);
            assert!(l.ensure_writable().is_ok());
            assert!(root.is_dir(), "data/ is created");
            for (got, want) in [
                (l.config_dir(), root.join("config")),
                (l.logs_dir(), root.join("logs")),
                (l.cache_dir(), root.join("cache")),
                (l.known_hosts(), root.join("ssh").join("known_hosts")),
                (l.vault_dir(), root.join("vault")),
            ] {
                assert_eq!(got, Some(want.as_path()), "{os:?}");
            }
            // The home directory is still the user's (for ~/ in typed paths), but nothing points into the profile.
            assert_eq!(l.home_dir(), Some(Path::new("/home/u")));
            assert!(l.summary().starts_with("Portable: "));
            // The writability probe leaves nothing behind.
            let left: Vec<_> = std::fs::read_dir(&root)
                .expect("read")
                .flatten()
                .map(|e| e.file_name())
                .collect();
            assert!(left.is_empty(), "{left:?}");
        }
    }

    #[test]
    fn paths_with_spaces_and_non_ascii_work() {
        let (_t, exe) = folder("My Stick/Ünïcødé 工具 ü", true);
        let l = resolve(Os::current(), Some(&exe), &env(&[]));
        let root = exe.parent().expect("dir").join(DATA);
        assert_eq!(l.portable_root(), Some(root.as_path()));
        assert_eq!(l.read_only(), None);
        let cfg = l.config_dir().expect("config");
        std::fs::create_dir_all(cfg).expect("mkdir config");
        std::fs::write(cfg.join("settings.toml"), "x = 1").expect("write");
        assert!(root.join("config").join("settings.toml").is_file());
    }

    /// `data` exists as a file: the folder can't be made on any OS. Portable stays on, read-only, no fallback.
    #[test]
    fn unwritable_data_is_read_only_and_never_falls_back_to_the_profile() {
        let (_t, exe) = folder("blocked", true);
        let dir = exe.parent().expect("dir");
        std::fs::write(dir.join(DATA), b"not a folder").expect("block");
        let vars = env(&[("HOME", "/home/u"), ("APPDATA", "/home/u/roaming")]);
        let l = resolve(Os::current(), Some(&exe), &vars);
        assert!(l.is_portable());
        let why = l.read_only().expect("read-only");
        assert!(why.contains("can't be written"), "{why}");
        assert!(l.ensure_writable().is_err());
        assert_eq!(
            l.config_dir(),
            Some(dir.join(DATA).join("config").as_path())
        );
        assert!(!l.config_dir().expect("cfg").starts_with("/home/u"));
        assert!(l.summary().starts_with("Portable, read-only: "));
    }

    /// A read-only folder (Unix permissions; root ignores them, so the check is skipped when it can still write).
    #[cfg(unix)]
    #[test]
    fn read_only_medium_is_detected() {
        use std::os::unix::fs::PermissionsExt;
        let (_t, exe) = folder("ro", true);
        let dir = exe.parent().expect("dir").to_path_buf();
        std::fs::create_dir_all(dir.join(DATA)).expect("data");
        std::fs::set_permissions(dir.join(DATA), std::fs::Permissions::from_mode(0o555))
            .expect("chmod");
        let can_write = std::fs::write(dir.join(DATA).join("probe"), b"").is_ok();
        let l = resolve(Os::current(), Some(&exe), &env(&[]));
        std::fs::set_permissions(dir.join(DATA), std::fs::Permissions::from_mode(0o755))
            .expect("chmod back");
        if can_write {
            eprintln!("running with permissions that ignore mode bits (root?): skipped");
            return;
        }
        assert!(l.is_portable());
        assert!(l.read_only().is_some());
    }

    /// ADR-0012: inside an MSIX package the marker next to the exe is ignored (no `data/` is created either), the
    /// profile folders are used, and the layout says it is the Store install.
    #[test]
    fn a_package_ignores_the_portable_marker() {
        let (_t, exe) = folder("WindowsApps/Example.MyXterm_1.0.0.0_x64__abc", true);
        let dir = exe.parent().expect("dir");
        let vars = env(&[
            ("HOME", "/home/u"),
            ("USERPROFILE", "/home/u"),
            ("XDG_CONFIG_HOME", "/home/u/cfg"),
        ]);
        let full = "Example.MyXterm_1.0.0.0_x64__abc";
        for os in [Os::Mac, Os::Windows, Os::Linux] {
            let l = resolve_in(os, Some(&exe), &vars, Some(full));
            assert_eq!(l.mode(), &Mode::Installed, "{os:?}");
            assert!(!l.is_portable());
            assert_eq!(l.read_only(), None);
            assert_eq!(l.known_hosts(), None, "OpenSSH's own file, as installed");
            assert_eq!(l.package(), Some(full));
            assert!(l.is_store_build());
            assert_eq!(l.summary(), "Installed (Microsoft Store)");
            assert!(
                !l.config_dir().is_some_and(|c| c.starts_with(dir)),
                "{os:?}: {:?}",
                l.config_dir()
            );
        }
        assert!(!dir.join(DATA).exists(), "no data/ beside a packaged exe");
        // The same folder without a package identity is portable (the marker is real).
        let unpackaged = resolve(Os::current(), Some(&exe), &vars);
        assert!(unpackaged.is_portable());
        assert_eq!(unpackaged.package(), None);
        assert!(!unpackaged.is_store_build());
    }

    /// Review MSIX_STORE R1 M2: the path fallback is anchored to `%ProgramFiles%\WindowsApps\<package>\`.
    #[test]
    fn only_the_program_files_windowsapps_folder_is_the_store() {
        let pf = Path::new(r"C:\Program Files");
        let yes = |s: &str| in_store_folder(Path::new(s), pf);
        assert!(yes(
            r"C:\Program Files\WindowsApps\X.MyXterm_1.0.0.0_x64__ab\myxterm.exe"
        ));
        assert!(yes(
            r"c:/program files/windowsapps/x.myxterm_1.0.0.0_x64__ab/MYXTERM.EXE"
        ));
        assert!(in_store_folder(
            Path::new(r"C:\Program Files\WindowsApps\P\myxterm.exe"),
            Path::new(r"C:\Program Files\")
        ));
        for no in [
            r"C:\Users\me\AppData\Local\Microsoft\WindowsApps\myxterm.exe",
            r"C:\Users\me\AppData\Local\Microsoft\WindowsApps\MyXterm\myxterm.exe",
            r"D:\Tools\WindowsApps\myxterm\myxterm.exe",
            r"C:\Program Files\WindowsApps\myxterm.exe",
            r"C:\Program Files\WindowsApps\P\sub\myxterm.exe",
            r"C:\Program Files\WindowsApps\..\myxterm.exe",
            r"C:\Program Files\MyXterm\myxterm.exe",
            r"C:\Program Files (x86)\WindowsApps\P\myxterm.exe",
            r"E:\C:\Program Files\WindowsApps\P\myxterm.exe",
        ] {
            assert!(!yes(no), "{no}");
        }
        assert!(!in_store_folder(
            Path::new(r"C:\Program Files\WindowsApps\P\myxterm.exe"),
            Path::new("")
        ));
    }

    /// The fallback in the resolver: Windows only, from `ProgramFiles`; a portable zip under some other `WindowsApps`
    /// folder stays portable and is not the Store.
    #[test]
    fn a_zip_in_a_folder_named_windowsapps_is_not_the_store() {
        // `<tmp>/Tools/WindowsApps/myxterm/<exe>` with `ProgramFiles` = `<tmp>`: a WindowsApps folder, but not the one
        // under Program Files.
        let (t, exe) = folder("Tools/WindowsApps/myxterm", true);
        let root = t.path().to_string_lossy().into_owned();
        let vars = env(&[("ProgramFiles", root.as_str()), ("USERPROFILE", "/u")]);
        let l = resolve(Os::Windows, Some(&exe), &vars);
        assert!(!l.is_store_build());
        assert!(l.is_portable(), "the marker still counts");
        // With `ProgramFiles` pointing at the folder that holds `WindowsApps`, the same shape is the Store.
        let (_t2, exe2) = folder("PF/WindowsApps/Pkg_1.0.0.0_x64__ab", true);
        let pf2 = exe2
            .parent()
            .and_then(Path::parent)
            .and_then(Path::parent)
            .expect("pf")
            .to_string_lossy()
            .into_owned();
        let vars2 = env(&[("ProgramFiles", pf2.as_str()), ("USERPROFILE", "/u")]);
        let s = resolve(Os::Windows, Some(&exe2), &vars2);
        assert!(s.is_store_build());
        assert!(
            !s.is_portable(),
            "the marker is ignored in the Store folder"
        );
        assert_eq!(s.package(), None, "no identity: the path alone decided");
        // Not on other OSes.
        assert!(!resolve(Os::Linux, Some(&exe2), &vars2).is_store_build());
    }

    #[test]
    fn unknown_executable_is_installed() {
        let l = resolve(Os::current(), None, &env(&[("HOME", "/h")]));
        assert_eq!(l.mode(), &Mode::Installed);
    }
}
