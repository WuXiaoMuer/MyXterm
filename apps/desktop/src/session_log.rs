//! Session logging in the app (TERM-014): what a pane's log is doing, the names its file template sees, and what
//! the user is told. The writing itself is `myxterm-sessionlog`; the pane wiring is in `terminal_view.rs`.

use crate::terminal_view::Identity;
use myxterm_sessionlog::{Event, Names};
use myxterm_sessions::Entry;
use std::path::PathBuf;

/// A pane's log, as the identity strip shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LogState {
    /// Started; the file isn't open yet (it is created off the UI thread).
    Starting,
    On(PathBuf),
    /// Nothing is written until Retry or Stop; the message says why.
    Failed(String),
}

/// What the workspace should tell the user about a log event, if anything.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Tell {
    /// A warning banner that stays until dismissed (never auto-withdrawn, UI_SPEC toasts rule).
    Warn(String),
    /// A short confirmation toast.
    Info(String),
}

/// The strip state after `e`, and what to tell the user (in the same event: UI_SPEC §8 "loud failure").
pub fn on_event(e: &Event) -> (Option<LogState>, Option<Tell>) {
    match e {
        Event::Opened { path } | Event::Rotated { path } => {
            (Some(LogState::On(path.clone())), None)
        }
        Event::Failed(f) => {
            let m = f.message();
            (Some(LogState::Failed(m.clone())), Some(Tell::Warn(m)))
        }
        Event::Resumed {
            path,
            unlogged_bytes,
        } => {
            let tell = if *unlogged_bytes > 0 {
                Tell::Warn(format!(
                    "Logging resumed in {}. {} received while logging had failed are missing from the log.",
                    path.display(),
                    bytes_text(*unlogged_bytes)
                ))
            } else {
                Tell::Info(format!("Logging resumed in {}.", path.display()))
            };
            (Some(LogState::On(path.clone())), Some(tell))
        }
        Event::Stopped { .. } => (None, None),
    }
}

fn bytes_text(n: u64) -> String {
    match n {
        1 => "1 byte".into(),
        n if n < 10_000 => format!("{n} bytes"),
        n if n < 10_000_000 => format!("{} KB", n / 1000),
        n => format!("{} MB", n / 1_000_000),
    }
}

/// The values a pane's file name template sees: the saved session's folder and name when there is one, otherwise
/// what the pane itself knows.
pub fn names_for(identity: &Identity, entry: Option<&Entry>, title: &str) -> Names {
    let (host, user) = match identity {
        Identity::Local { .. } => ("local".to_string(), String::new()),
        Identity::Ssh(t) => (t.host.clone(), t.user.clone().unwrap_or_default()),
        Identity::Serial { port, .. } => (
            port.rsplit(['/', '\\']).next().unwrap_or(port).to_string(),
            String::new(),
        ),
        Identity::Telnet { host, .. } => (host.clone(), String::new()),
        Identity::Mosh { label, .. } => match label.split_once('@') {
            Some((u, h)) => (h.to_string(), u.to_string()),
            None => (label.clone(), String::new()),
        },
    };
    match entry {
        Some(e) => Names {
            folder: e.folder.join("/"),
            host: if e.host.trim().is_empty() {
                host
            } else {
                e.host.trim().to_string()
            },
            user: e.user.clone().filter(|u| !u.is_empty()).unwrap_or(user),
            session: e.name.clone(),
        },
        None => Names {
            folder: String::new(),
            host,
            user,
            session: title.to_string(),
        },
    }
}

/// The logging part of an administrator policy (UI_SPEC §8: "policy can force logging for PROD"). There is no
/// policy file yet (P1), so [`LogPolicy::current`] forces nothing; the path is exercised by a fixture.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct LogPolicy {
    pub force_prod: bool,
}

impl LogPolicy {
    pub fn current() -> LogPolicy {
        LogPolicy::default()
    }

    /// Whether logging must run on a pane (it starts by itself and Stop is refused).
    pub fn forces(&self, prod: bool) -> bool {
        self.force_prod && prod
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::connect::SshTarget;
    use myxterm_sessionlog::{Failure, FailureKind};

    fn ssh() -> Identity {
        Identity::Ssh(SshTarget {
            user: Some("ops".into()),
            host: "core1.example.test".into(),
            port: None,
            jump: None,
            identity_file: None,
            options: Default::default(),
        })
    }

    #[test]
    fn a_failure_is_a_strip_state_and_a_lasting_warning_in_the_same_event() {
        let f = Failure {
            kind: FailureKind::DiskFull,
            path: Some("/logs/x.log".into()),
            detail: "No space left on device".into(),
        };
        let (state, tell) = on_event(&Event::Failed(f));
        let Some(LogState::Failed(m)) = state else {
            panic!("no failure state: {state:?}")
        };
        assert_eq!(tell, Some(Tell::Warn(m.clone())));
        assert!(m.contains("disk is full"), "{m}");
        assert!(
            crate::workspace::toasts::is_warning(&m),
            "styled as a warning banner: {m}"
        );
    }

    #[test]
    fn resuming_after_a_gap_says_what_is_missing() {
        let (s, t) = on_event(&Event::Resumed {
            path: "/l/a.log".into(),
            unlogged_bytes: 12_345,
        });
        assert_eq!(s, Some(LogState::On("/l/a.log".into())));
        let Some(Tell::Warn(m)) = t else {
            panic!("{t:?}")
        };
        assert!(m.contains("12 KB") && m.contains("missing"), "{m}");
        assert!(crate::workspace::toasts::is_warning(&m), "{m}");
        let (_, t) = on_event(&Event::Resumed {
            path: "/l/b.log".into(),
            unlogged_bytes: 0,
        });
        assert!(matches!(t, Some(Tell::Info(_))));
        assert_eq!(
            on_event(&Event::Opened {
                path: "/l/c.log".into()
            }),
            (Some(LogState::On("/l/c.log".into())), None)
        );
    }

    #[test]
    fn names_come_from_the_saved_session_or_the_pane() {
        let e = Entry {
            name: "Core 1".into(),
            folder: vec!["DC-East".into(), "Core".into()],
            host: "core1.example.test".into(),
            user: Some("netops".into()),
            ..Entry::default()
        };
        let n = names_for(&ssh(), Some(&e), "ignored");
        assert_eq!(n.folder, "DC-East/Core");
        assert_eq!(n.session, "Core 1");
        assert_eq!(n.user, "netops", "the saved user wins");
        assert_eq!(n.host, "core1.example.test");
        let n = names_for(&ssh(), None, "ops@core1");
        assert_eq!(
            (n.folder.as_str(), n.host.as_str(), n.user.as_str()),
            ("", "core1.example.test", "ops")
        );
        assert_eq!(n.session, "ops@core1");
        let local = names_for(
            &Identity::Local {
                shell: "zsh".into(),
            },
            None,
            "zsh",
        );
        assert_eq!(local.host, "local");
        let serial = names_for(
            &Identity::Serial {
                port: "/dev/cu.usbserial-1".into(),
                settings: "9600 8N1".into(),
                break_len: std::time::Duration::from_millis(250),
            },
            None,
            "x",
        );
        assert_eq!(serial.host, "cu.usbserial-1");
    }

    #[test]
    fn a_policy_fixture_forces_logging_on_prod_panes_only() {
        let p = LogPolicy { force_prod: true };
        assert!(p.forces(true));
        assert!(!p.forces(false));
        assert!(
            !LogPolicy::current().forces(true),
            "no policy file: nothing forced"
        );
    }
}
