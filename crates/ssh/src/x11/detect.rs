//! Local X server detection (PROTO-005): which X server a forwarded X11 connection would reach, with a one-line status
//! for the UI. [`classify`] is pure (tests feed it every platform's inputs); [`gather`] collects the inputs.
//!
//! - macOS: XQuartz. Its launchd agent puts `DISPLAY=/private/tmp/com.apple.launchd.…/org.xquartz:0` in the GUI
//!   session; the socket exists before XQuartz runs (it starts on first use).
//! - Linux/BSD: `$DISPLAY` of the desktop session (Xorg, or XWayland under Wayland); WSLg inside WSL.
//! - Windows: no X server of its own; VcXsrv, X410, Xming… listen on TCP `localhost:6000+n`. WSLg's X server lives
//!   inside the WSL VM and is not reachable from a native Windows program (X11_R1 S12).
//!
//! Network probes (the Windows TCP check) run only where the caller allows them: never on the UI thread.

use super::display::{Os, XDisplay, XTarget};
use std::path::Path;
use std::time::Duration;

/// What kind of X server answers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ServerKind {
    XQuartz,
    Xorg,
    XWayland,
    WslG,
    /// Windows: VcXsrv, X410, Xming or another server on localhost.
    WindowsServer,
    /// `DISPLAY` names a TCP server on another machine.
    Remote,
    Unknown,
}

impl ServerKind {
    pub fn name(self) -> &'static str {
        match self {
            ServerKind::XQuartz => "XQuartz",
            ServerKind::Xorg => "the X server",
            ServerKind::XWayland => "XWayland",
            ServerKind::WslG => "WSLg",
            ServerKind::WindowsServer => "the X server (VcXsrv, X410 or similar)",
            ServerKind::Remote => "a remote X server (unencrypted)",
            ServerKind::Unknown => "the X server",
        }
    }
}

/// Detection result.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum X11Status {
    Available {
        kind: ServerKind,
        display: XDisplay,
        /// Socket-activated (XQuartz): it starts on first use.
        on_demand: bool,
        /// Not probed (no network check was allowed); the server is assumed to be there.
        assumed: bool,
    },
    Unavailable {
        reason: String,
    },
}

impl X11Status {
    pub fn display(&self) -> Option<&XDisplay> {
        match self {
            X11Status::Available { display, .. } => Some(display),
            X11Status::Unavailable { .. } => None,
        }
    }

    /// One line for the pane or the editor.
    pub fn line(&self) -> String {
        match self {
            X11Status::Available {
                kind,
                display,
                on_demand,
                assumed,
            } => {
                let mut s = format!("{} at {display}", kind.name());
                if *on_demand {
                    s.push_str(" (starts on first use)");
                }
                if *assumed {
                    s.push_str(" (not checked)");
                }
                s
            }
            X11Status::Unavailable { reason } => reason.clone(),
        }
    }
}

/// Everything [`classify`] looks at.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Inputs {
    pub os: Option<Os>,
    pub display: Option<String>,
    pub wayland_display: Option<String>,
    /// `WSL_DISTRO_NAME` (we run inside WSL).
    pub wsl: bool,
    /// `/mnt/wslg` exists.
    pub wslg_dir: bool,
    /// `/opt/X11` (XQuartz) exists.
    pub xquartz_installed: bool,
    /// The Unix socket of the display exists; `None` = not checked.
    pub socket_exists: Option<bool>,
    /// A TCP connection to the display's port succeeded; `None` = not probed.
    pub tcp_open: Option<bool>,
}

/// The default display a Windows X server uses when `DISPLAY` isn't set.
pub const WINDOWS_DEFAULT: &str = "localhost:0.0";

/// Classifies the inputs. Pure.
pub fn classify(i: &Inputs) -> X11Status {
    let os = i.os.unwrap_or(Os::current());
    let raw = i
        .display
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let raw = match (raw, os) {
        (Some(r), _) => r,
        (None, Os::Windows) => WINDOWS_DEFAULT,
        (None, Os::MacOs) => {
            let reason = if i.xquartz_installed {
                "XQuartz is installed but DISPLAY isn't set: log out and back in (or restart) after installing it"
            } else {
                "no X server: install XQuartz (xquartz.org) to show remote X11 windows"
            };
            return X11Status::Unavailable {
                reason: reason.into(),
            };
        }
        (None, _) => {
            return X11Status::Unavailable {
                reason: "no X server: DISPLAY isn't set (no graphical session)".into(),
            };
        }
    };
    let display = match XDisplay::parse(raw, os) {
        Ok(d) => d,
        Err(e) => return X11Status::Unavailable { reason: e },
    };
    let launchd = matches!(&display.target, XTarget::Unix { path, .. } if path.to_string_lossy().contains("launchd") || path.to_string_lossy().contains("xquartz"));
    let kind = match os {
        _ if !display.target.is_local() => ServerKind::Remote,
        Os::MacOs if launchd || i.xquartz_installed => ServerKind::XQuartz,
        Os::Windows => ServerKind::WindowsServer,
        Os::Linux if i.wsl && i.wslg_dir => ServerKind::WslG,
        Os::Linux | Os::OtherUnix
            if i.wayland_display.as_deref().is_some_and(|w| !w.is_empty()) =>
        {
            ServerKind::XWayland
        }
        Os::Linux | Os::OtherUnix => ServerKind::Xorg,
        _ => ServerKind::Unknown,
    };
    let not_running = |what: &str| X11Status::Unavailable {
        reason: format!("no X server is listening at {raw}{what}"),
    };
    let (on_demand, assumed) = match &display.target {
        XTarget::Unix { abstract_too, .. } => match i.socket_exists {
            Some(false) if !abstract_too => return not_running(""),
            // Linux: the abstract socket may exist without the file; the connect tells.
            Some(false) => (false, true),
            Some(true) => (kind == ServerKind::XQuartz, false),
            None => (false, true),
        },
        XTarget::Tcp { .. } => match i.tcp_open {
            Some(false) if os == Os::Windows => {
                return not_running(": start VcXsrv, X410 or another X server");
            }
            Some(false) => return not_running(""),
            Some(true) => (false, false),
            None => (false, true),
        },
    };
    X11Status::Available {
        kind,
        display,
        on_demand,
        assumed,
    }
}

/// Paths whose `stat` can't block on a network file system: the X socket directories (X11_R1 S11).
fn safe_to_stat(p: &Path) -> bool {
    let s = p.to_string_lossy();
    (s.starts_with("/tmp/.X11-unix/")
        || s.starts_with("/private/tmp/com.apple.launchd.")
        || s.starts_with("/tmp/com.apple.launchd."))
        && !s.contains("/../")
}

/// Collects the inputs from the environment. `probe` allows the (bounded, 300 ms) TCP check: pass `false` on the UI
/// thread.
pub fn gather(probe: bool) -> Inputs {
    let var = |k: &str| std::env::var(k).ok().filter(|v| !v.is_empty());
    let os = Os::current();
    let mut i = Inputs {
        os: Some(os),
        display: var("DISPLAY"),
        wayland_display: var("WAYLAND_DISPLAY"),
        wsl: os == Os::Linux && var("WSL_DISTRO_NAME").is_some(),
        wslg_dir: os == Os::Linux && Path::new("/mnt/wslg").is_dir(),
        xquartz_installed: os == Os::MacOs && Path::new("/opt/X11").is_dir(),
        socket_exists: None,
        tcp_open: None,
    };
    let raw = i
        .display
        .clone()
        .or_else(|| (os == Os::Windows).then(|| WINDOWS_DEFAULT.to_string()));
    if let Some(d) = raw.and_then(|r| XDisplay::parse(&r, os).ok()) {
        match &d.target {
            XTarget::Unix { path, .. } if safe_to_stat(path) => {
                i.socket_exists = Some(path.exists())
            }
            XTarget::Unix { .. } => {}
            XTarget::Tcp { host, port } if probe => i.tcp_open = Some(tcp_probe(host, *port)),
            XTarget::Tcp { .. } => {}
        }
    }
    i
}

fn tcp_probe(host: &str, port: u16) -> bool {
    use std::net::ToSocketAddrs;
    let Ok(addrs) = (host, port).to_socket_addrs() else {
        return false;
    };
    addrs
        .take(2)
        .any(|a| std::net::TcpStream::connect_timeout(&a, Duration::from_millis(300)).is_ok())
}

/// The local X server for this process, probing TCP if `probe`.
pub fn detect(probe: bool) -> X11Status {
    classify(&gather(probe))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn base(os: Os) -> Inputs {
        Inputs {
            os: Some(os),
            ..Inputs::default()
        }
    }

    fn kind(s: &X11Status) -> Option<ServerKind> {
        match s {
            X11Status::Available { kind, .. } => Some(*kind),
            X11Status::Unavailable { .. } => None,
        }
    }

    #[test]
    fn macos() {
        let mut i = base(Os::MacOs);
        assert!(classify(&i).line().contains("install XQuartz"));
        i.xquartz_installed = true;
        assert!(classify(&i).line().contains("log out and back in"));
        i.display = Some("/private/tmp/com.apple.launchd.abc/org.xquartz:0".into());
        i.socket_exists = Some(true);
        let s = classify(&i);
        assert_eq!(kind(&s), Some(ServerKind::XQuartz));
        assert!(s.line().contains("starts on first use"), "{}", s.line());
        i.socket_exists = Some(false);
        assert!(matches!(classify(&i), X11Status::Unavailable { .. }));
    }

    #[test]
    fn linux() {
        let mut i = base(Os::Linux);
        assert!(classify(&i).line().contains("DISPLAY isn't set"));
        i.display = Some(":0".into());
        i.socket_exists = Some(true);
        assert_eq!(kind(&classify(&i)), Some(ServerKind::Xorg));
        i.wayland_display = Some("wayland-0".into());
        assert_eq!(kind(&classify(&i)), Some(ServerKind::XWayland));
        i.wsl = true;
        i.wslg_dir = true;
        assert_eq!(kind(&classify(&i)), Some(ServerKind::WslG));
        // Abstract sockets: a missing file isn't proof; the connect decides.
        i.socket_exists = Some(false);
        assert!(matches!(
            classify(&i),
            X11Status::Available { assumed: true, .. }
        ));
        i.display = Some("far.example:0".into());
        let s = classify(&i);
        assert_eq!(kind(&s), Some(ServerKind::Remote));
        assert!(s.line().contains("unencrypted"));
        i.display = Some("bad::0".into());
        assert!(matches!(classify(&i), X11Status::Unavailable { .. }));
    }

    #[test]
    fn windows() {
        let mut i = base(Os::Windows);
        let s = classify(&i);
        assert_eq!(kind(&s), Some(ServerKind::WindowsServer));
        assert!(s.line().contains("not checked"));
        assert_eq!(s.display().unwrap().raw, WINDOWS_DEFAULT);
        i.tcp_open = Some(false);
        assert!(classify(&i).line().contains("start VcXsrv"));
        i.tcp_open = Some(true);
        i.display = Some(":1".into());
        let s = classify(&i);
        assert_eq!(kind(&s), Some(ServerKind::WindowsServer));
        assert!(!s.line().contains("not checked"));
        // WSLg is never suggested for a native Windows program.
        assert!(!classify(&base(Os::Windows)).line().contains("WSLg"));
    }

    #[test]
    fn only_socket_directories_are_statted() {
        assert!(safe_to_stat(Path::new("/tmp/.X11-unix/X0")));
        assert!(safe_to_stat(Path::new(
            "/private/tmp/com.apple.launchd.x/org.xquartz:0"
        )));
        assert!(!safe_to_stat(Path::new("/net/server/x:0")));
        assert!(!safe_to_stat(Path::new("/tmp/.X11-unix/../../net/x")));
    }
}
