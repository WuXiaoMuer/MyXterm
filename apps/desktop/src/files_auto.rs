//! When the Files dock opens by itself (owner request: "sftp have to open automatically when its a linux").
//!
//! With "Open Files automatically" on, every SSH pane quietly tries SFTP on its own connection once its shell is up
//! (built-in engine: after the shell opens; system ssh: after the terminal's first frame, then the engine waits for
//! the signed-in control master). SFTP availability is the only signal: nothing is inferred from prompt or banner
//! text (ENGINEERING_RULES §5). The dock then follows the active tab: open where SFTP is up, closed on local, telnet, serial
//! and tool tabs and on SSH tabs whose server has no SFTP (network devices), unless the user toggled it on that tab.

/// A pane's SFTP, as far as the dock is concerned.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sftp {
    /// No Files panel for this pane (not SSH, or not started).
    None,
    /// Waiting for the terminal's sign-in or the SFTP handshake.
    Pending,
    Up,
    /// Was up, then the connection or channel went: the dock stays so the user sees why and can reconnect.
    Lost,
    /// Never came up (not signed in in time, channel failure): quiet, like `Missing`.
    Failed,
    /// The server has no SFTP subsystem or refused it (switch, router, firewall).
    Missing,
}

/// What the dock rule knows about the active tab.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActiveTab {
    /// Home, credentials, tunnels, network tools, about.
    Other,
    Terminal {
        /// The user toggled the dock on this pane (wins over the automatic rule).
        choice: Option<bool>,
        sftp: Sftp,
    },
}

/// Whether the dock is shown. `auto` = the "Open Files automatically" setting; `manual` = the user's global toggle,
/// used for every tab when `auto` is off and for non-terminal tabs when it is on.
pub fn dock_open(auto: bool, manual: bool, tab: ActiveTab) -> bool {
    if !auto {
        return manual;
    }
    match tab {
        ActiveTab::Other => manual,
        ActiveTab::Terminal {
            choice: Some(open), ..
        } => open,
        ActiveTab::Terminal { choice: None, sftp } => matches!(sftp, Sftp::Up | Sftp::Lost),
    }
}

/// Which panes try SFTP by themselves: SSH only (either engine). Local shells, Mosh, telnet and serial never do.
pub fn tries_sftp(identity: &crate::terminal_view::Identity) -> bool {
    matches!(identity, crate::terminal_view::Identity::Ssh(_))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn term(sftp: Sftp) -> ActiveTab {
        ActiveTab::Terminal { choice: None, sftp }
    }

    #[test]
    fn the_dock_opens_only_where_sftp_is_up() {
        assert!(
            dock_open(true, false, term(Sftp::Up)),
            "Linux/Unix server: opens"
        );
        assert!(
            dock_open(true, false, term(Sftp::Lost)),
            "stays to show the disconnect"
        );
        for quiet in [Sftp::None, Sftp::Pending, Sftp::Failed, Sftp::Missing] {
            assert!(
                !dock_open(true, false, term(quiet)),
                "{quiet:?} keeps it closed"
            );
        }
        assert!(
            !dock_open(true, false, ActiveTab::Other),
            "tool tabs: closed"
        );
    }

    #[test]
    fn a_refused_subsystem_keeps_the_dock_closed_without_an_error() {
        // A switch: SFTP refused. No dock, so no error state is ever shown by itself...
        assert!(!dock_open(true, false, term(Sftp::Missing)));
        // ...even if the global toggle was left on in another mode: the automatic rule decides per tab.
        assert!(!dock_open(true, true, term(Sftp::Missing)));
        // Only an explicit toggle on that tab opens it (and then the panel shows its calm "no SFTP" state).
        let chosen = ActiveTab::Terminal {
            choice: Some(true),
            sftp: Sftp::Missing,
        };
        assert!(dock_open(true, false, chosen));
    }

    #[test]
    fn an_explicit_choice_on_a_tab_wins() {
        let closed = ActiveTab::Terminal {
            choice: Some(false),
            sftp: Sftp::Up,
        };
        assert!(
            !dock_open(true, false, closed),
            "closed by hand on a Linux tab"
        );
        let open_local = ActiveTab::Terminal {
            choice: Some(true),
            sftp: Sftp::None,
        };
        assert!(
            dock_open(true, false, open_local),
            "opened by hand on a local tab"
        );
        assert!(
            dock_open(true, true, ActiveTab::Other),
            "opened by hand on a tool tab"
        );
    }

    #[test]
    fn with_auto_off_the_global_toggle_rules() {
        for tab in [term(Sftp::Up), term(Sftp::Missing), ActiveTab::Other] {
            assert!(!dock_open(false, false, tab));
            assert!(dock_open(false, true, tab));
        }
        let chosen = ActiveTab::Terminal {
            choice: Some(true),
            sftp: Sftp::Up,
        };
        assert!(
            !dock_open(false, false, chosen),
            "per-tab choices only apply in auto mode"
        );
    }

    #[test]
    fn only_ssh_tabs_try_sftp() {
        use crate::terminal_view::Identity;
        let ssh = crate::connect::parse("alice@db01").expect("target");
        assert!(tries_sftp(&Identity::Ssh(ssh)));
        let others = [
            Identity::Local {
                shell: "zsh".into(),
            },
            Identity::Telnet {
                host: "sw01".into(),
                port: 23,
            },
            Identity::Serial {
                port: "/dev/cu.usbserial".into(),
                settings: "9600 8N1".into(),
                break_len: std::time::Duration::from_millis(250),
            },
        ];
        for id in &others {
            assert!(!tries_sftp(id), "{id:?}");
        }
    }
}
