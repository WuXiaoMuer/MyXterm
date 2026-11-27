//! Quick connect / paste-to-connect parsing (UI_SPEC §15). Turns user text into a validated SSH target and a
//! structured argument vector for the system `ssh` (v0.1 transport; russh replaces it in M06). Nothing here runs a shell.

use myxterm_terminal::Command;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SshTarget {
    pub user: Option<String>,
    pub host: String,
    pub port: Option<u16>,
    pub jump: Option<String>,
    pub identity_file: Option<String>,
}

impl SshTarget {
    /// `user@host:port` for display (identity strip, tab title).
    pub fn label(&self) -> String {
        let mut s = String::new();
        if let Some(u) = &self.user {
            s.push_str(u);
            s.push('@');
        }
        s.push_str(&self.host);
        if let Some(p) = self.port.filter(|p| *p != 22) {
            s.push_str(&format!(":{p}"));
        }
        s
    }

    /// Structured `ssh` invocation. `--` ends options, so a destination can never be read as an option.
    /// Options shared by the terminal and the Files panel, so OpenSSH's `%C` resolves to the same control socket.
    fn shared_options(&self) -> Vec<String> {
        let mut args = Vec::new();
        if let Some(dir) = control_dir() {
            args.extend([
                "-o".to_string(),
                format!("ControlPath={}/%C", dir.display()),
            ]);
        }
        if let Some(p) = self.port {
            args.extend(["-p".to_string(), p.to_string()]);
        }
        if let Some(j) = &self.jump {
            args.extend(["-J".to_string(), j.clone()]);
        }
        if let Some(i) = &self.identity_file {
            args.extend(["-i".to_string(), i.clone()]);
        }
        args
    }

    fn destination(&self) -> String {
        match &self.user {
            Some(u) => format!("{u}@{}", self.host),
            None => self.host.clone(),
        }
    }

    /// Structured `ssh` invocation. `--` ends options, so a destination can never be read as an option.
    /// The terminal's connection is an OpenSSH master (private control socket), so the Files panel reuses its
    /// authentication instead of asking for passwords or MFA codes again.
    pub fn command(&self) -> Command {
        let mut args = self.shared_options();
        if control_dir().is_some() {
            args.extend([
                "-o".into(),
                "ControlMaster=auto".into(),
                "-o".into(),
                "ControlPersist=15".into(),
            ]);
        }
        args.push("--".into());
        args.push(self.destination());
        Command {
            program: Some("/usr/bin/ssh".into()),
            args,
            ..Default::default()
        }
    }

    /// How the Files panel reaches this host through the terminal's connection; `None` without a safe control dir.
    pub fn files_remote(&self) -> Option<myxterm_files::Remote> {
        control_dir()?;
        Some(myxterm_files::Remote {
            options: self.shared_options(),
            destination: self.destination(),
            label: self.label(),
        })
    }
}

/// Private directory for OpenSSH control sockets: owned by the user, mode 0700, short enough for the 104-byte
/// Unix-socket limit. `None` (multiplexing off) if any check fails; never an unsafe shared location.
#[cfg(unix)]
pub fn control_dir() -> Option<std::path::PathBuf> {
    use std::os::unix::fs::{MetadataExt, PermissionsExt};
    use std::sync::OnceLock;
    static DIR: OnceLock<Option<std::path::PathBuf>> = OnceLock::new();
    DIR.get_or_init(|| {
        let home = std::path::PathBuf::from(std::env::var_os("HOME")?);
        let uid = std::fs::metadata(&home).ok()?.uid();
        let preferred = home.join("Library/Caches/MyXterm/cm");
        // 41 = "/" + 40-char %C hash; keep well under the 104-byte sun_path limit.
        let dir = if preferred.as_os_str().len() + 41 < 100 {
            preferred
        } else {
            std::env::temp_dir().join(format!("myxterm-cm-{uid}"))
        };
        std::fs::create_dir_all(&dir).ok()?;
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700)).ok()?;
        let m = std::fs::symlink_metadata(&dir).ok()?;
        (m.is_dir() && m.uid() == uid && m.mode() & 0o077 == 0).then_some(dir)
    })
    .clone()
}

#[cfg(not(unix))]
pub fn control_dir() -> Option<std::path::PathBuf> {
    None // Windows OpenSSH has no ControlMaster; the russh transport (M06) provides sharing there.
}

fn valid_host(h: &str) -> bool {
    !h.is_empty()
        && h.len() <= 253
        && !h.starts_with('-')
        && h.chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_' | ':' | '%'))
}

fn valid_user(u: &str) -> bool {
    !u.is_empty()
        && u.len() <= 64
        && !u.starts_with('-')
        && u.chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_' | '\\'))
}

/// `[user@]host[:port]` or `[user@][ipv6]:port`.
fn parse_destination(d: &str) -> Result<(Option<String>, String, Option<u16>), String> {
    let (user, rest) = match d.rsplit_once('@') {
        Some((u, r)) => (Some(u.to_string()), r),
        None => (None, d),
    };
    if let Some(u) = &user
        && !valid_user(u)
    {
        return Err(format!("invalid user name `{u}`"));
    }
    let (host, port) = if let Some(inner) = rest.strip_prefix('[') {
        let (h, after) = inner
            .split_once(']')
            .ok_or("unclosed `[` in IPv6 address")?;
        let port = match after.strip_prefix(':') {
            Some(p) => Some(
                p.parse::<u16>()
                    .map_err(|_| format!("invalid port `{p}`"))?,
            ),
            None if after.is_empty() => None,
            None => return Err("unexpected text after `]`".into()),
        };
        (h.to_string(), port)
    } else if rest.matches(':').count() == 1 {
        let (h, p) = rest.split_once(':').unwrap_or((rest, ""));
        (
            h.to_string(),
            Some(
                p.parse::<u16>()
                    .map_err(|_| format!("invalid port `{p}`"))?,
            ),
        )
    } else {
        (rest.to_string(), None)
    };
    if !valid_host(&host) {
        return Err(format!("invalid host `{host}`"));
    }
    Ok((user, host, port))
}

/// Accepts `user@host`, `user@host:2222`, `ssh://user@host:2222`, and `ssh [-p N] [-l user] [-J jump] [-i key] user@host`.
/// Rejects everything else with a reason (never silently ignores an option that changes security, UI_SPEC §15).
pub fn parse(input: &str) -> Result<SshTarget, String> {
    // Only the first line counts: a paste can never press Enter for the user.
    let line = input.lines().next().unwrap_or("").trim();
    if line.is_empty() {
        return Err("type a host, e.g. admin@10.0.0.1".into());
    }
    if let Some(rest) = line.strip_prefix("ssh://") {
        let dest = rest.trim_end_matches('/');
        let (user, host, port) = parse_destination(dest)?;
        return Ok(SshTarget {
            user,
            host,
            port,
            jump: None,
            identity_file: None,
        });
    }
    let words: Vec<&str> = line.split_whitespace().collect();
    let words: &[&str] = if words.first() == Some(&"ssh") {
        &words[1..]
    } else {
        &words
    };
    let mut t = SshTarget {
        user: None,
        host: String::new(),
        port: None,
        jump: None,
        identity_file: None,
    };
    let mut login: Option<String> = None;
    let mut it = words.iter();
    let mut dest: Option<&str> = None;
    while let Some(w) = it.next() {
        match *w {
            "-p" => {
                let v = it.next().ok_or("-p needs a port")?;
                t.port = Some(v.parse().map_err(|_| format!("invalid port `{v}`"))?);
            }
            "-l" => login = Some(it.next().ok_or("-l needs a user")?.to_string()),
            "-J" => {
                let v = it.next().ok_or("-J needs a jump host")?;
                for hop in v.split(',') {
                    parse_destination(hop)?;
                }
                t.jump = Some((*v).to_string());
            }
            "-i" => t.identity_file = Some(it.next().ok_or("-i needs a key file")?.to_string()),
            "--" => {
                dest = it.next().copied();
                break;
            }
            w if w.starts_with('-') => {
                return Err(format!(
                    "option `{w}` isn't supported in quick connect (use a saved session)"
                ));
            }
            w => {
                if dest.is_some() {
                    return Err("a remote command isn't allowed in quick connect".into());
                }
                dest = Some(w);
            }
        }
    }
    if it.next().is_some() {
        return Err("a remote command isn't allowed in quick connect".into());
    }
    let (user, host, port) = parse_destination(dest.ok_or("no destination host")?)?;
    t.host = host;
    t.user = user.or(login);
    if t.port.is_none() {
        t.port = port;
    }
    if let Some(u) = &t.user
        && !valid_user(u)
    {
        return Err(format!("invalid user name `{u}`"));
    }
    Ok(t)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn simple_forms() {
        let t = parse("admin@10.0.0.1").expect("ok");
        assert_eq!(
            (t.user.as_deref(), t.host.as_str(), t.port),
            (Some("admin"), "10.0.0.1", None)
        );
        assert_eq!(parse("fw-edge-01").expect("ok").host, "fw-edge-01");
        assert_eq!(
            parse("root@server.example:2222").expect("ok").port,
            Some(2222)
        );
        assert_eq!(
            parse("ssh://admin@server.example:2222/")
                .expect("ok")
                .label(),
            "admin@server.example:2222"
        );
        assert_eq!(
            parse("admin@[2001:db8::1]:22").expect("ok").host,
            "2001:db8::1"
        );
        assert_eq!(parse("2001:db8::1").expect("ok").host, "2001:db8::1");
    }

    #[test]
    fn ssh_command_lines() {
        let t = parse("ssh -p 2222 root@server.example").expect("ok");
        assert_eq!((t.user.as_deref(), t.port), (Some("root"), Some(2222)));
        let t = parse("ssh -l admin -J jump@bastion:2206 target").expect("ok");
        assert_eq!(
            (t.user.as_deref(), t.jump.as_deref(), t.host.as_str()),
            (Some("admin"), Some("jump@bastion:2206"), "target")
        );
    }

    #[test]
    fn dangerous_or_unsupported_input_is_refused() {
        assert!(parse("ssh -o ProxyCommand=evil host").is_err());
        assert!(parse("ssh host rm -rf /").is_err());
        assert!(parse("-oProxyCommand=x").is_err());
        assert!(parse("user@-host").is_err());
        assert!(parse("us er@host").is_err());
        assert!(parse("host;reboot").is_err());
        assert!(parse("").is_err());
    }

    #[test]
    fn only_the_first_line_is_used() {
        let t = parse("admin@host\nreboot\n").expect("ok");
        assert_eq!(t.host, "host");
    }

    #[test]
    fn command_uses_structured_args_and_double_dash() {
        let c = parse("ssh -p 2201 tester@127.0.0.1").expect("ok").command();
        assert_eq!(c.program.as_deref(), Some("/usr/bin/ssh"));
        let n = c.args.len();
        assert_eq!(&c.args[n - 2..], ["--", "tester@127.0.0.1"]);
        assert!(c.args.windows(2).any(|w| w == ["-p", "2201"]));
        assert!(!c.args.iter().any(|a| a.contains("ProxyCommand")));
        #[cfg(unix)]
        if let Some(dir) = control_dir() {
            assert!(
                c.args
                    .contains(&format!("ControlPath={}/%C", dir.display()))
            );
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(
                std::fs::metadata(&dir).expect("dir").permissions().mode() & 0o777,
                0o700
            );
        }
    }
}
