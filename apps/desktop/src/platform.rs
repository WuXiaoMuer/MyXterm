//! Platform conventions for macOS, Windows and Linux, in one place, so no other module hard-codes a Mac-ism.
//!
//! Shortcuts: macOS uses ⌘. On Windows and Linux plain Ctrl+letter belongs to the shell inside a terminal (Ctrl+C,
//! Ctrl+W, Ctrl+K …), so app shortcuts use Ctrl+Shift like Windows Terminal and GNOME Terminal. Text fields and
//! dialogs (no shell behind them) use GPUI's `secondary` modifier: ⌘ on macOS, Ctrl elsewhere.

pub const IS_MAC: bool = cfg!(target_os = "macos");
pub const IS_WINDOWS: bool = cfg!(target_os = "windows");

/// Picks the macOS or the Windows/Linux variant of a key binding.
pub const fn key(mac: &'static str, other: &'static str) -> &'static str {
    if IS_MAC { mac } else { other }
}

/// Keycap labels for a shortcut hint: `mac` on macOS, `other` on Windows/Linux.
pub const fn keys(
    mac: &'static [&'static str],
    other: &'static [&'static str],
) -> &'static [&'static str] {
    if IS_MAC { mac } else { other }
}

/// Keycap label of the `secondary` modifier (dialogs and text fields).
pub const SECONDARY: &str = if IS_MAC { "⌘" } else { "Ctrl" };

/// How the local machine is named in labels ("zsh · this Mac").
pub const fn local_label() -> &'static str {
    if IS_MAC {
        "this Mac"
    } else if IS_WINDOWS {
        "this PC"
    } else {
        "this computer"
    }
}

/// The platform file manager, for "use Finder for local files"-style hints.
pub const fn file_manager() -> &'static str {
    if IS_MAC {
        "Finder"
    } else if IS_WINDOWS {
        "File Explorer"
    } else {
        "your file manager"
    }
}

/// The user's local shell: program, arguments, short display name.
/// Unix: `$SHELL` as a login shell (`-l`, like Terminal.app), so profile and PATH load.
/// Windows: PowerShell 7 (`pwsh.exe`) when installed, else Windows PowerShell, else `%COMSPEC%`.
pub fn local_shell() -> (String, Vec<String>, String) {
    #[cfg(windows)]
    {
        let on_path = |exe: &str| {
            std::env::var_os("PATH")
                .is_some_and(|p| std::env::split_paths(&p).any(|d| d.join(exe).is_file()))
        };
        if on_path("pwsh.exe") {
            return ("pwsh.exe".into(), vec!["-NoLogo".into()], "pwsh".into());
        }
        if on_path("powershell.exe") {
            return (
                "powershell.exe".into(),
                vec!["-NoLogo".into()],
                "powershell".into(),
            );
        }
        let cmd = std::env::var("COMSPEC").unwrap_or_else(|_| "cmd.exe".into());
        (cmd, Vec::new(), "cmd".into())
    }
    #[cfg(not(windows))]
    {
        let default = if IS_MAC { "/bin/zsh" } else { "/bin/bash" };
        let shell = std::env::var("SHELL")
            .ok()
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| default.into());
        let name = std::path::Path::new(&shell)
            .file_name()
            .map_or_else(|| shell.clone(), |s| s.to_string_lossy().into_owned());
        (shell, vec!["-l".into()], name)
    }
}

/// The user's home directory (`HOME`, or `USERPROFILE` on Windows).
pub fn home_dir() -> Option<std::path::PathBuf> {
    let var = if IS_WINDOWS { "USERPROFILE" } else { "HOME" };
    std::env::var_os(var)
        .or_else(|| std::env::var_os("HOME"))
        .filter(|h| !h.is_empty())
        .map(std::path::PathBuf::from)
}

/// The system OpenSSH client. Windows ships it in System32\OpenSSH (Windows 10 1809+).
pub fn ssh_program() -> String {
    #[cfg(windows)]
    {
        if let Some(root) = std::env::var_os("SystemRoot") {
            let p = std::path::PathBuf::from(root).join("System32\\OpenSSH\\ssh.exe");
            if p.is_file() {
                return p.to_string_lossy().into_owned();
            }
        }
        "ssh.exe".into()
    }
    #[cfg(not(windows))]
    {
        "/usr/bin/ssh".into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn this_platform_has_a_shell_and_an_ssh_client_path() {
        let (program, _, name) = local_shell();
        assert!(!program.is_empty() && !name.is_empty());
        assert!(!ssh_program().is_empty());
        assert!(home_dir().is_some());
        // Shortcut hints never show ⌘ off macOS.
        let hint = keys(&["⌘", "K"], &["Ctrl", "⇧", "K"]);
        assert_eq!(hint.contains(&"⌘"), IS_MAC);
    }
}
