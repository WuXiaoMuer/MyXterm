//! Quick connect / paste-to-connect parsing (UI_SPEC §15). Turns user text into a validated SSH target and a
//! structured argument vector for the system `ssh` (v0.1 transport; russh replaces it in M06). Nothing here runs a shell.

use myxterm_sessions::{Entry, SshOptions};
use myxterm_terminal::Command;

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SshTarget {
    pub user: Option<String>,
    pub host: String,
    pub port: Option<u16>,
    pub jump: Option<String>,
    pub identity_file: Option<String>,
    /// Advanced settings of a saved session (terminal connection only; the Files panel never runs a remote command).
    pub options: SshOptions,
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
        let o = &self.options;
        let mut opt = |k: &str, v: String| args.extend(["-o".to_string(), format!("{k}={v}")]);
        if o.compression {
            opt("Compression", "yes".into());
        }
        if o.x11 {
            opt("ForwardX11", "yes".into());
        }
        if o.agent_forwarding {
            opt("ForwardAgent", "yes".into());
        }
        if let Some(s) = o.keepalive_secs {
            opt("ServerAliveInterval", s.to_string());
        }
        if let Some(s) = o.connect_timeout_secs {
            opt("ConnectTimeout", s.to_string());
        }
        if let Some(cmd) = &o.remote_command {
            // One argv element; OpenSSH hands it to the remote login shell. Nothing is interpreted locally.
            opt("RemoteCommand", cmd.clone());
            opt("RequestTTY", "yes".into());
        }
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
            program: Some(crate::platform::ssh_program()),
            args,
            ..Default::default()
        }
    }

    /// The terminal command for "Open terminal here" (SFTP-105): the same connection options (so it reuses the
    /// control master: no second sign-in), a TTY, and a remote command that `cd`s into `dir` (quoted as data, never
    /// interpolated) and starts the login shell. A saved session's own remote command is left out for this pane.
    pub fn command_in_dir(&self, dir: &str) -> Option<Command> {
        let remote = myxterm_files::cd_and_shell(dir)?;
        let mut cmd = self.command();
        let mut args = Vec::with_capacity(cmd.args.len() + 2);
        let mut it = cmd.args.drain(..).peekable();
        while let Some(a) = it.next() {
            if a == "-o"
                && it.peek().is_some_and(|v| {
                    v.starts_with("RemoteCommand=") || v.starts_with("RequestTTY=")
                })
            {
                it.next();
                continue;
            }
            if a == "--" {
                args.push("-t".to_string());
                args.push(a);
                args.extend(it.by_ref());
                break;
            }
            args.push(a);
        }
        drop(it);
        args.push(remote);
        cmd.args = args;
        Some(cmd)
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
            ..SshTarget::default()
        });
    }
    let words: Vec<&str> = line.split_whitespace().collect();
    let words: &[&str] = if words.first() == Some(&"ssh") {
        &words[1..]
    } else {
        &words
    };
    let mut t = SshTarget::default();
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

fn clean_text(what: &str, v: &str, max: usize) -> Result<(), String> {
    if v.len() > max {
        return Err(format!("{what} is too long (max {max} characters)"));
    }
    if v.chars().any(char::is_control) {
        return Err(format!("{what} can't contain control characters"));
    }
    Ok(())
}

/// Validated SSH target of a saved session (the session editor shows the error next to the field).
pub fn from_entry(e: &Entry) -> Result<SshTarget, String> {
    let host = e.host.trim();
    if host.is_empty() {
        return Err("host is required".into());
    }
    if !valid_host(host) {
        return Err(format!("invalid host `{host}`"));
    }
    if let Some(u) = e.user.as_deref()
        && !valid_user(u)
    {
        return Err(format!("invalid user name `{u}`"));
    }
    if e.port == Some(0) {
        return Err("port must be 1–65535".into());
    }
    if let Some(j) = e.jump.as_deref() {
        for hop in j.split(',') {
            parse_destination(hop.trim()).map_err(|m| format!("jump host: {m}"))?;
        }
    }
    if let Some(i) = e.identity_file.as_deref() {
        clean_text("key file", i, 1024)?;
    }
    if let Some(cmd) = e.ssh.remote_command.as_deref() {
        clean_text("remote command", cmd, 1024)?;
    }
    for (what, v) in [
        ("keepalive", e.ssh.keepalive_secs),
        ("connect timeout", e.ssh.connect_timeout_secs),
    ] {
        if let Some(v) = v
            && !(1..=3600).contains(&v)
        {
            return Err(format!("{what} must be 1–3600 seconds"));
        }
    }
    Ok(SshTarget {
        user: e.user.clone(),
        host: host.to_string(),
        port: e.port,
        jump: e
            .jump
            .as_deref()
            .map(|j| j.split(',').map(str::trim).collect::<Vec<_>>().join(",")),
        identity_file: e.identity_file.clone(),
        options: e.ssh.clone(),
    })
}

/// The equivalent OpenSSH command line, for the editor preview and "Copy as ssh command" (display only: we never
/// run it through a shell). Arguments with spaces or quotes are single-quoted.
pub fn display_command(t: &SshTarget) -> String {
    let cmd = t.command();
    let mut words: Vec<&str> = Vec::new();
    let mut args = cmd.args.iter().peekable();
    while let Some(a) = args.next() {
        // The private ControlMaster plumbing is MyXterm's business, not part of the user's command line.
        if a == "-o" && args.peek().is_some_and(|v| v.starts_with("Control")) {
            args.next();
            continue;
        }
        words.push(a);
    }
    let mut out = String::from("ssh");
    for a in words {
        out.push(' ');
        if a.is_empty()
            || a.chars()
                .any(|c| c.is_whitespace() || "'\"$`\\;&|<>()*?!#~".contains(c))
        {
            out.push('\'');
            out.push_str(&a.replace('\'', r"'\''"));
            out.push('\'');
        } else {
            out.push_str(a);
        }
    }
    out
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
    fn saved_session_options_become_structured_args() {
        let mut e = myxterm_sessions::entry("db", "db.example", Some("ops"), Some(2222));
        e.jump = Some("j1@bastion.example, j2@inner.example:2206".into());
        e.ssh.compression = true;
        e.ssh.keepalive_secs = Some(30);
        e.ssh.remote_command = Some("sudo -i".into());
        let t = from_entry(&e).expect("valid");
        assert_eq!(
            t.jump.as_deref(),
            Some("j1@bastion.example,j2@inner.example:2206")
        );
        let c = t.command();
        let n = c.args.len();
        assert_eq!(&c.args[n - 2..], ["--", "ops@db.example"]);
        for kv in [
            "Compression=yes",
            "ServerAliveInterval=30",
            "RemoteCommand=sudo -i",
            "RequestTTY=yes",
        ] {
            assert!(
                c.args.windows(2).any(|w| w[0] == "-o" && w[1] == kv),
                "{kv}"
            );
        }
        let shown = display_command(&t);
        assert!(shown.starts_with("ssh "), "{shown}");
        assert!(shown.contains("'RemoteCommand=sudo -i'"), "{shown}");
        assert!(!shown.contains("Control"), "{shown}");
        // The Files panel never inherits a remote command.
        assert!(
            !t.files_remote()
                .map(|r| r.options.join(" "))
                .unwrap_or_default()
                .contains("RemoteCommand")
        );
    }

    #[test]
    fn invalid_saved_sessions_are_refused_with_a_reason() {
        let base = myxterm_sessions::entry("x", "host.example", None, None);
        let bad = |f: &dyn Fn(&mut Entry)| {
            let mut e = base.clone();
            f(&mut e);
            from_entry(&e).is_err()
        };
        assert!(bad(&|e| e.host = String::new()));
        assert!(bad(&|e| e.host = "-oProxyCommand=x".into()));
        assert!(bad(&|e| e.jump = Some("ok@host,-bad".into())));
        assert!(bad(&|e| e.ssh.remote_command = Some("a\nreboot".into())));
        assert!(bad(&|e| e.ssh.keepalive_secs = Some(0)));
        assert!(bad(&|e| e.port = Some(0)));
        assert!(from_entry(&base).is_ok());
    }

    #[test]
    fn only_the_first_line_is_used() {
        let t = parse("admin@host\nreboot\n").expect("ok");
        assert_eq!(t.host, "host");
    }

    #[test]
    fn command_uses_structured_args_and_double_dash() {
        let c = parse("ssh -p 2201 tester@127.0.0.1").expect("ok").command();
        assert_eq!(c.program, Some(crate::platform::ssh_program()));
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

    #[test]
    fn terminal_here_reuses_the_connection_and_quotes_the_folder() {
        let mut t = parse("ssh -p 2201 tester@127.0.0.1").expect("ok");
        t.options.remote_command = Some("tmux attach".into());
        let base = t.command();
        let c = t.command_in_dir("/srv/it's here").expect("cmd");
        let n = c.args.len();
        assert_eq!(
            &c.args[n - 4..],
            [
                "-t",
                "--",
                "tester@127.0.0.1",
                r#"cd '/srv/it'\''s here' && exec "$SHELL" -l"#
            ]
        );
        assert!(c.args.windows(2).any(|w| w == ["-p", "2201"]));
        assert!(!c.args.iter().any(|a| a.starts_with("RemoteCommand=")));
        // Same ControlPath as the terminal: the new pane rides the existing master.
        assert_eq!(
            c.args.iter().find(|a| a.starts_with("ControlPath=")),
            base.args.iter().find(|a| a.starts_with("ControlPath="))
        );
        assert!(t.command_in_dir("/a\0b").is_none());
    }
}
