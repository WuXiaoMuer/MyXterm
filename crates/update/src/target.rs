//! What kind of install this copy is, which artifact replaces it, and how (owner decision 2):
//!
//! | kind | how it updates |
//! |---|---|
//! | macOS `.app` (DMG/ZIP) | self-replace the bundle at quit; translocated or read-only → "Move to Applications" |
//! | Windows portable zip (`MyXterm.portable` next to the exe) / per-user zip | self-replace the folder's files after exit via an unelevated helper |
//! | Windows per-machine MSI | download + verify the new MSI, run `msiexec /i` after quit (Windows shows UAC; MyXterm never elevates) |
//! | AppImage | self-replace the file if it is writable |
//! | DEB / RPM | notify only, with the exact command |
//! | Flatpak | the checker is compiled out; "Updates are delivered by Flatpak" |
//! | Microsoft Store (MSIX package) | no checks, no downloads; "Updates come from Microsoft Store" (ADR-0012) |
//!
//! The kind comes from the compile-time marker `MYXTERM_PACKAGE` (`deb`, `rpm`, `msi`, `flatpak`, `appimage`, `dmg`,
//! `zip`, `portable`, `tar`) when the build sets it, otherwise from where the executable is ([`detect`]): today's
//! release workflow builds one binary per OS and packs it several ways, so the location is what tells them apart.

use crate::metadata::{Release, Target};
use std::path::{Path, PathBuf};

/// The compile-time package marker, when set.
pub const PACKAGE_MARKER: Option<&str> = option_env!("MYXTERM_PACKAGE");

/// Name of the Windows portable-mode marker file next to the executable.
pub const PORTABLE_MARKER: &str = "MyXterm.portable";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Os {
    Macos,
    Windows,
    Linux,
}

impl Os {
    pub const fn current() -> Os {
        if cfg!(target_os = "macos") {
            Os::Macos
        } else if cfg!(windows) {
            Os::Windows
        } else {
            Os::Linux
        }
    }

    fn id(self) -> &'static str {
        match self {
            Os::Macos => "macos",
            Os::Windows => "windows",
            Os::Linux => "linux",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Arch {
    X86_64,
    Arm64,
}

impl Arch {
    pub const fn current() -> Arch {
        if cfg!(target_arch = "aarch64") {
            Arch::Arm64
        } else {
            Arch::X86_64
        }
    }

    fn id(self) -> &'static str {
        match self {
            Arch::X86_64 => "x86_64",
            Arch::Arm64 => "arm64",
        }
    }
}

/// How this copy was installed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InstallKind {
    /// A `.app` bundle in a writable folder.
    MacApp {
        bundle: PathBuf,
    },
    /// Run from a translocated, mounted (DMG) or read-only location.
    MacNotMovable,
    WindowsMsi,
    /// The portable zip with its marker; the whole folder is the install.
    WindowsPortable {
        dir: PathBuf,
    },
    /// The zip unpacked somewhere writable without the portable marker.
    WindowsZip {
        dir: PathBuf,
    },
    /// Outside Program Files in a folder this user can't write (not an MSI install: never sent to msiexec).
    WindowsReadOnly,
    AppImage {
        file: PathBuf,
    },
    /// An AppImage whose file or folder isn't writable.
    AppImageReadOnly,
    Deb,
    Rpm,
    Flatpak,
    /// The MSIX package from Microsoft Store (ADR-0012): the Store updates it; its folder is read-only anyway.
    MicrosoftStore,
    /// The Linux tar.gz, unpacked by hand.
    LinuxTarball,
    /// Running from a build tree (`target/…`): never replaced.
    Development,
}

/// What the probe found about this process (filled by the app; pure so every OS is tested everywhere).
#[derive(Debug, Clone, Default)]
pub struct Probe {
    pub exe: PathBuf,
    /// `$APPIMAGE`, only when [`trusted_appimage`] accepted it (this process runs from that image's mount).
    pub appimage: Option<PathBuf>,
    /// `/.flatpak-info` exists.
    pub flatpak: bool,
    /// This is the Microsoft Store copy: `myxterm_paths::is_store_build()`, the one predicate every caller uses
    /// (package identity, or the exe exactly under `%ProgramFiles%\WindowsApps\<package>\`; ADR-0012).
    pub store_build: bool,
    /// The `myxterm` package's file list in dpkg's database (`/var/lib/dpkg/info/myxterm.list`) names this
    /// executable ([`dpkg_lists`]). The package merely being installed is not enough (BUG-052).
    pub dpkg_owns: bool,
    /// `%ProgramFiles%` and friends.
    pub program_files: Vec<PathBuf>,
    /// The portable marker is next to the exe.
    pub portable_marker: bool,
    /// The folder that would be replaced (bundle parent, AppImage folder, Windows install folder) is writable.
    pub writable: bool,
}

/// Where dpkg keeps the file list of the `myxterm` package.
pub const DPKG_LIST: &str = "/var/lib/dpkg/info/myxterm.list";
/// Largest dpkg file list read.
pub const DPKG_LIST_MAX: u64 = 1024 * 1024;

/// Whether a dpkg file list (one absolute path per line) names `exe` (already canonical): exactly, or through a
/// symlink (`canon` resolves a listed path; only lines with the same file name are resolved). A tarball copy on a
/// computer that also has the .deb installed is not listed, so it is not treated as the .deb (BUG-052).
pub fn dpkg_lists(list: &str, exe: &Path, canon: impl Fn(&Path) -> Option<PathBuf>) -> bool {
    let Some(name) = exe.file_name() else {
        return false;
    };
    // dpkg paths start with '/' (checked as text: `Path::is_absolute` wants a drive letter on Windows, where the tests
    // also run).
    list.lines()
        .map(|l| l.trim_end_matches('\r'))
        .filter(|l| l.starts_with('/'))
        .map(Path::new)
        .filter(|p| p.file_name() == Some(name))
        .any(|p| p == exe || canon(p).as_deref() == Some(exe))
}

/// The install kind from the marker (when set) or the probe.
pub fn detect(os: Os, marker: Option<&str>, p: &Probe) -> InstallKind {
    let exe = p.exe.to_string_lossy().replace('\\', "/");
    // First, whatever else is true: the Store copy must never download an MSI or replace files (ADR-0012). Whether
    // this is the Store copy is decided in one place (`myxterm_paths::is_store_build`), never here from the path.
    if os == Os::Windows && p.store_build {
        return InstallKind::MicrosoftStore;
    }
    let dev = ["/target/debug/", "/target/fast/", "/target/release/"]
        .iter()
        .any(|d| exe.contains(d));
    match marker {
        Some("flatpak") => return InstallKind::Flatpak,
        Some("deb") => return InstallKind::Deb,
        Some("rpm") => return InstallKind::Rpm,
        Some("msi") => return InstallKind::WindowsMsi,
        _ => {}
    }
    if dev && marker.is_none() {
        return InstallKind::Development;
    }
    match os {
        Os::Macos => match mac_bundle(&p.exe) {
            Some(bundle) => {
                let s = bundle.to_string_lossy();
                let moved = s.contains("/AppTranslocation/") || s.starts_with("/Volumes/");
                if moved || !p.writable {
                    InstallKind::MacNotMovable
                } else {
                    InstallKind::MacApp { bundle }
                }
            }
            None => InstallKind::Development,
        },
        Os::Windows => {
            let dir = p.exe.parent().map(Path::to_path_buf).unwrap_or_default();
            if p.portable_marker || marker == Some("portable") {
                InstallKind::WindowsPortable { dir }
            } else if p.program_files.iter().any(|pf| dir.starts_with(pf)) {
                InstallKind::WindowsMsi
            } else if !p.writable {
                InstallKind::WindowsReadOnly
            } else {
                InstallKind::WindowsZip { dir }
            }
        }
        Os::Linux => {
            if p.flatpak {
                InstallKind::Flatpak
            } else if let Some(file) = &p.appimage {
                if p.writable {
                    InstallKind::AppImage { file: file.clone() }
                } else {
                    InstallKind::AppImageReadOnly
                }
            } else if p.dpkg_owns {
                InstallKind::Deb
            } else if exe.starts_with("/usr/") {
                InstallKind::Rpm
            } else {
                InstallKind::LinuxTarball
            }
        }
    }
}

/// `$APPIMAGE` is inherited by every child process, so a MyXterm started from another AppImage application sees
/// that application's file. It names *this* copy only when this executable runs from inside `$APPDIR` (the image's
/// mount, set by the same runtime) and points at a regular file. `exe` and `appdir` must be canonical paths.
pub fn trusted_appimage(
    appimage: Option<&Path>,
    appdir: Option<&Path>,
    exe: &Path,
    is_file: bool,
) -> Option<PathBuf> {
    let (image, dir) = (appimage?, appdir?);
    let inside = exe.starts_with(dir) && dir.components().count() > 1;
    (inside && is_file && !image.starts_with(dir)).then(|| image.to_path_buf())
}

/// `/Applications/MyXterm.app` for `/Applications/MyXterm.app/Contents/MacOS/MyXterm`.
pub fn mac_bundle(exe: &Path) -> Option<PathBuf> {
    let macos = exe.parent()?;
    let contents = macos.parent()?;
    let bundle = contents.parent()?;
    (macos.file_name()? == "MacOS"
        && contents.file_name()? == "Contents"
        && bundle.extension()? == "app")
        .then(|| bundle.to_path_buf())
}

/// The `targets` key in `latest.json` for this OS, architecture and install kind.
pub fn target_id(os: Os, arch: Arch, kind: &InstallKind) -> Option<String> {
    let pkg = match kind {
        InstallKind::MacApp { .. } | InstallKind::MacNotMovable => "app",
        InstallKind::WindowsMsi => "msi",
        InstallKind::WindowsPortable { .. }
        | InstallKind::WindowsZip { .. }
        | InstallKind::WindowsReadOnly => "zip",
        InstallKind::AppImage { .. } | InstallKind::AppImageReadOnly => "appimage",
        InstallKind::Deb => "deb",
        InstallKind::Rpm => "rpm",
        InstallKind::LinuxTarball => "tar",
        InstallKind::Flatpak | InstallKind::MicrosoftStore | InstallKind::Development => {
            return None;
        }
    };
    Some(format!("{}-{}-{pkg}", os.id(), arch.id()))
}

/// What the Updates page and About say in the Microsoft Store build.
pub const STORE_UPDATES: &str = "Updates come from Microsoft Store.";

/// How an available update is applied to this copy.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Method {
    /// Download, verify, stage; swap at quit (this copy updates itself).
    SelfReplace,
    /// Download, verify; run `msiexec /i` after quit.
    MsiAfterQuit,
    /// Show the exact command or download page; never install.
    NotifyOnly { how: String },
    /// Another updater owns this copy.
    Managed(&'static str),
    /// Can't update in place until the user does something.
    Blocked(&'static str),
}

impl Method {
    /// Whether "Update now" downloads anything.
    pub fn downloads(&self) -> bool {
        matches!(self, Method::SelfReplace | Method::MsiAfterQuit)
    }

    /// The line on the Updates page: "this copy updates itself" or the reason it does not.
    pub fn describe(&self) -> String {
        match self {
            Method::SelfReplace => "This copy updates itself when you quit.".into(),
            Method::MsiAfterQuit => "The new installer runs after you quit. Windows then asks for permission to run msiexec with the MyXterm installer, which is not code-signed yet, so the prompt shows an unknown publisher. MyXterm never elevates itself.".into(),
            Method::NotifyOnly { how } => how.clone(),
            Method::Managed(why) | Method::Blocked(why) => (*why).to_string(),
        }
    }
}

/// The install method for `kind`, given the release's target (for the notify-only command's file name).
pub fn method(kind: &InstallKind, target: Option<&Target>) -> Method {
    let file = target
        .and_then(|t| t.url.file_name())
        .unwrap_or("the new package");
    match kind {
        InstallKind::MacApp { .. }
        | InstallKind::WindowsPortable { .. }
        | InstallKind::WindowsZip { .. }
        | InstallKind::AppImage { .. } => Method::SelfReplace,
        InstallKind::WindowsMsi => Method::MsiAfterQuit,
        InstallKind::Deb => Method::NotifyOnly {
            how: format!(
                "Installed with a .deb package. Download {file}, then run: sudo apt install ./{file}"
            ),
        },
        InstallKind::Rpm => Method::NotifyOnly {
            how: format!(
                "Installed with an .rpm package. Download {file}, then run: sudo dnf install ./{file}"
            ),
        },
        InstallKind::LinuxTarball => Method::NotifyOnly {
            how: "Unpacked from an archive: download the new archive from the releases page."
                .into(),
        },
        InstallKind::Flatpak => Method::Managed("Updates are delivered by Flatpak."),
        InstallKind::MicrosoftStore => Method::Managed(STORE_UPDATES),
        InstallKind::Development => {
            Method::Managed("A development build: rebuild from source to update.")
        }
        InstallKind::MacNotMovable => Method::Blocked(
            "Move MyXterm to Applications to enable updates (it is running from a disk image or a temporary location).",
        ),
        InstallKind::WindowsReadOnly => Method::Blocked(
            "This folder isn't writable: move MyXterm to a folder you own, or install it with the MSI, to enable updates.",
        ),
        InstallKind::AppImageReadOnly => Method::Blocked(
            "The AppImage file or its folder isn't writable: move it to a folder you own to enable updates.",
        ),
    }
}

/// Why the Updates page has no "Revert to <previous>" for this kind of install, when an update can be installed but
/// never reverted (BUG-062). An MSI update is installed by Windows Installer (`msiexec /i`, a major upgrade that
/// replaces the files in place), not by MyXterm's journaled swap: no previous copy, no session-store snapshot and no
/// probation record are kept, so neither the 14-day revert nor the automatic rollback exists for it. Windows
/// Installer undoes a failed install by itself.
pub fn revert_unavailable(kind: &InstallKind) -> Option<&'static str> {
    match kind {
        InstallKind::WindowsMsi => Some(MSI_NO_REVERT),
        _ => None,
    }
}

/// The line the Updates page shows for an MSI install instead of "Revert to <previous>".
pub const MSI_NO_REVERT: &str = "Revert isn't available for an MSI install: Windows Installer replaces the files and keeps no copy of the old version. To go back, install the older .msi from the GitHub releases page (if Windows refuses, uninstall MyXterm in Settings > Apps first; your sessions and settings are kept).";

/// The exact shell command shown (and copyable) for notify-only installs, if there is one.
pub fn notify_command(kind: &InstallKind, target: Option<&Target>) -> Option<String> {
    let file = target.and_then(|t| t.url.file_name())?;
    match kind {
        InstallKind::Deb => Some(format!("sudo apt install ./{file}")),
        InstallKind::Rpm => Some(format!("sudo dnf install ./{file}")),
        _ => None,
    }
}

/// This copy's target in `release`.
pub fn select<'r>(release: &'r Release, id: Option<&str>) -> Option<&'r Target> {
    release.targets.get(id?)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn probe(exe: &str) -> Probe {
        Probe {
            exe: PathBuf::from(exe),
            writable: true,
            ..Probe::default()
        }
    }

    #[test]
    fn macos_bundles_self_replace_unless_translocated_or_read_only() {
        let p = probe("/Applications/MyXterm.app/Contents/MacOS/MyXterm");
        assert_eq!(
            detect(Os::Macos, None, &p),
            InstallKind::MacApp {
                bundle: "/Applications/MyXterm.app".into()
            }
        );
        let t = probe(
            "/private/var/folders/x/T/AppTranslocation/1234/d/MyXterm.app/Contents/MacOS/MyXterm",
        );
        assert_eq!(detect(Os::Macos, None, &t), InstallKind::MacNotMovable);
        let dmg = probe("/Volumes/MyXterm/MyXterm.app/Contents/MacOS/MyXterm");
        assert_eq!(detect(Os::Macos, None, &dmg), InstallKind::MacNotMovable);
        let ro = Probe {
            writable: false,
            ..probe("/Applications/MyXterm.app/Contents/MacOS/MyXterm")
        };
        assert_eq!(detect(Os::Macos, None, &ro), InstallKind::MacNotMovable);
        assert!(matches!(
            method(&InstallKind::MacNotMovable, None),
            Method::Blocked(m) if m.contains("Move MyXterm to Applications")
        ));
        let dev = probe("/Users/me/MyXterm/target/fast/MyXterm.app/Contents/MacOS/MyXterm");
        assert_eq!(detect(Os::Macos, None, &dev), InstallKind::Development);
    }

    #[test]
    fn windows_portable_msi_and_zip_are_told_apart() {
        let pf = vec![PathBuf::from("C:/Program Files")];
        let msi = Probe {
            program_files: pf.clone(),
            ..probe("C:/Program Files/MyXterm/myxterm.exe")
        };
        assert_eq!(detect(Os::Windows, None, &msi), InstallKind::WindowsMsi);
        assert_eq!(method(&InstallKind::WindowsMsi, None), Method::MsiAfterQuit);
        // BUG-062: msiexec installs the update, so there is nothing to revert to; the page says so.
        assert_eq!(
            revert_unavailable(&InstallKind::WindowsMsi),
            Some(MSI_NO_REVERT)
        );
        for kept in [
            InstallKind::WindowsZip { dir: "D:/x".into() },
            InstallKind::WindowsPortable { dir: "D:/x".into() },
            InstallKind::MacApp {
                bundle: "/Applications/MyXterm.app".into(),
            },
        ] {
            assert_eq!(
                revert_unavailable(&kept),
                None,
                "{kept:?} keeps the previous copy"
            );
        }
        let portable = Probe {
            portable_marker: true,
            program_files: pf.clone(),
            ..probe("D:/Tools/MyXterm/myxterm.exe")
        };
        assert_eq!(
            detect(Os::Windows, None, &portable),
            InstallKind::WindowsPortable {
                dir: "D:/Tools/MyXterm".into()
            }
        );
        let zip = Probe {
            program_files: pf,
            ..probe("C:/Users/me/Apps/MyXterm/myxterm.exe")
        };
        assert!(matches!(
            detect(Os::Windows, None, &zip),
            InstallKind::WindowsZip { .. }
        ));
        assert_eq!(
            detect(Os::Windows, Some("msi"), &zip),
            InstallKind::WindowsMsi,
            "the compile-time marker wins"
        );
        // M1: a non-writable folder outside Program Files is not an MSI install.
        let ro = Probe {
            writable: false,
            program_files: vec![PathBuf::from("C:/Program Files")],
            ..probe("D:/Shared/MyXterm/myxterm.exe")
        };
        assert_eq!(detect(Os::Windows, None, &ro), InstallKind::WindowsReadOnly);
        assert!(!method(&InstallKind::WindowsReadOnly, None).downloads());
    }

    /// ADR-0012: a packaged copy is the Store's to update, whatever its folder, marker or compile-time package says.
    #[test]
    fn the_store_package_is_never_updated_by_the_app() {
        let pf = vec![PathBuf::from("C:/Program Files")];
        let store = "C:/Program Files/WindowsApps/Example.MyXterm_1.2.0.0_x64__abc/myxterm.exe";
        let flagged = Probe {
            store_build: true,
            program_files: pf.clone(),
            writable: false,
            ..probe(store)
        };
        assert_eq!(
            detect(Os::Windows, None, &flagged),
            InstallKind::MicrosoftStore
        );
        let by_identity = Probe {
            store_build: true,
            portable_marker: true,
            program_files: pf.clone(),
            ..probe("C:/Program Files/MyXterm/myxterm.exe")
        };
        assert_eq!(
            detect(Os::Windows, None, &by_identity),
            InstallKind::MicrosoftStore
        );
        assert_eq!(
            detect(Os::Windows, Some("msi"), &by_identity),
            InstallKind::MicrosoftStore,
            "the package identity beats the compile-time marker"
        );
        // Review R1 M2: a path alone decides nothing here. A zip in the per-user alias folder or in any folder named
        // WindowsApps is a zip (it gets updates); the paths crate's predicate is tested for the real Store folder.
        for zip in [
            "C:/Users/me/AppData/Local/Microsoft/WindowsApps/myxterm.exe",
            "D:/Tools/WindowsApps/myxterm/myxterm.exe",
        ] {
            let p = Probe {
                program_files: pf.clone(),
                ..probe(zip)
            };
            assert!(
                matches!(
                    detect(Os::Windows, None, &p),
                    InstallKind::WindowsZip { .. }
                ),
                "{zip}"
            );
        }
        let m = method(&InstallKind::MicrosoftStore, None);
        assert_eq!(m, Method::Managed(STORE_UPDATES));
        assert!(!m.downloads());
        assert_eq!(m.describe(), "Updates come from Microsoft Store.");
        assert_eq!(
            target_id(Os::Windows, Arch::X86_64, &InstallKind::MicrosoftStore),
            None
        );
        // Only Windows has packages: the same names elsewhere mean nothing.
        assert_ne!(
            detect(Os::Linux, None, &probe("/home/me/WindowsApps/myxterm")),
            InstallKind::MicrosoftStore
        );
    }

    /// M6: `$APPIMAGE` inherited from another AppImage application is not this copy.
    #[test]
    fn only_our_own_appimage_is_trusted() {
        let image = Path::new("/home/me/Apps/MyXterm.AppImage");
        let mount = Path::new("/tmp/.mount_MyXterAbC");
        let ours = Path::new("/tmp/.mount_MyXterAbC/usr/bin/myxterm");
        assert_eq!(
            trusted_appimage(Some(image), Some(mount), ours, true).as_deref(),
            Some(image)
        );
        // A tarball MyXterm started from another AppImage (launcher, IDE): inherits both variables.
        let other = Path::new("/tmp/.mount_IdeXyz");
        let tarball = Path::new("/home/me/myxterm/myxterm");
        assert_eq!(
            trusted_appimage(Some(image), Some(other), tarball, true),
            None
        );
        assert_eq!(trusted_appimage(Some(image), None, ours, true), None);
        assert_eq!(
            trusted_appimage(Some(image), Some(mount), ours, false),
            None
        );
        assert_eq!(
            trusted_appimage(Some(image), Some(Path::new("/")), ours, true),
            None
        );
        assert_eq!(trusted_appimage(None, Some(mount), ours, true), None);
    }

    #[test]
    fn only_the_executable_the_deb_installed_counts_as_the_deb() {
        let list = "/.\n/usr\n/usr/bin\n/usr/lib/myxterm/myxterm\n/usr/lib/myxterm/myxterm-rdp-engine\n/usr/bin/myxterm\n/usr/share/doc/myxterm/copyright\n";
        let none = |_: &Path| None;
        assert!(dpkg_lists(
            list,
            Path::new("/usr/lib/myxterm/myxterm"),
            none
        ));
        // The tarball unpacked anywhere else, with the .deb installed on the same computer (RC QA B4).
        for other in [
            "/tmp/qa/myxterm-linux-x86_64-v0.1.0-rc.3/myxterm",
            "/home/me/apps/myxterm",
            "/usr/local/bin/myxterm",
        ] {
            assert!(!dpkg_lists(list, Path::new(other), none), "{other}");
        }
        // A listed symlink that resolves to this executable.
        let link = |p: &Path| {
            (p == Path::new("/usr/bin/myxterm")).then(|| PathBuf::from("/opt/myxterm/myxterm"))
        };
        assert!(dpkg_lists(list, Path::new("/opt/myxterm/myxterm"), link));
        assert!(!dpkg_lists("", Path::new("/usr/bin/myxterm"), none));
        assert!(
            !dpkg_lists("myxterm\n", Path::new("myxterm"), none),
            "relative lines never match"
        );
    }

    #[test]
    fn linux_packages_are_notify_only_with_the_exact_command() {
        let deb = Probe {
            dpkg_owns: true,
            ..probe("/usr/bin/myxterm")
        };
        assert_eq!(detect(Os::Linux, None, &deb), InstallKind::Deb);
        assert_eq!(
            detect(Os::Linux, None, &probe("/usr/bin/myxterm")),
            InstallKind::Rpm
        );
        assert_eq!(
            detect(Os::Linux, Some("deb"), &probe("/x/myxterm")),
            InstallKind::Deb
        );
        let ai = Probe {
            appimage: Some("/home/me/Apps/MyXterm.AppImage".into()),
            ..probe("/tmp/.mount_MyXterm/usr/bin/myxterm")
        };
        assert!(matches!(
            detect(Os::Linux, None, &ai),
            InstallKind::AppImage { .. }
        ));
        let ai_ro = Probe {
            writable: false,
            ..ai
        };
        assert_eq!(
            detect(Os::Linux, None, &ai_ro),
            InstallKind::AppImageReadOnly
        );
        let fp = Probe {
            flatpak: true,
            ..probe("/app/bin/myxterm")
        };
        assert_eq!(detect(Os::Linux, None, &fp), InstallKind::Flatpak);
        assert_eq!(
            detect(Os::Linux, Some("flatpak"), &probe("/x")),
            InstallKind::Flatpak
        );
        assert_eq!(
            detect(Os::Linux, None, &probe("/home/me/myxterm-linux/myxterm")),
            InstallKind::LinuxTarball
        );

        let release =
            crate::metadata::parse(crate::metadata::tests::sample("1.3.0", "stable").as_bytes())
                .expect("r");
        let t = select(&release, Some("linux-x86_64-deb"));
        assert_eq!(
            notify_command(&InstallKind::Deb, t).as_deref(),
            Some("sudo apt install ./myxterm_1.3.0_amd64.deb")
        );
        assert!(!method(&InstallKind::Deb, t).downloads());
        assert!(
            method(&InstallKind::Deb, t)
                .describe()
                .contains("sudo apt install")
        );
        assert!(matches!(
            method(&InstallKind::Flatpak, None),
            Method::Managed(_)
        ));
    }

    #[test]
    fn target_ids_follow_the_release_artifacts() {
        let app = InstallKind::MacApp {
            bundle: "/Applications/MyXterm.app".into(),
        };
        assert_eq!(
            target_id(Os::Macos, Arch::Arm64, &app).as_deref(),
            Some("macos-arm64-app")
        );
        assert_eq!(
            target_id(Os::Windows, Arch::X86_64, &InstallKind::WindowsMsi).as_deref(),
            Some("windows-x86_64-msi")
        );
        assert_eq!(
            target_id(
                Os::Windows,
                Arch::X86_64,
                &InstallKind::WindowsPortable { dir: "x".into() }
            )
            .as_deref(),
            Some("windows-x86_64-zip")
        );
        assert_eq!(
            target_id(Os::Linux, Arch::X86_64, &InstallKind::Flatpak),
            None
        );
        for k in [&app, &InstallKind::WindowsMsi, &InstallKind::Deb] {
            let id = target_id(Os::Linux, Arch::X86_64, k).expect("id");
            assert!(crate::metadata::target_id_ok(&id), "{id}");
        }
    }
}
