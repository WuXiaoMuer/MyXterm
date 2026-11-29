//! Quick connect / paste-to-connect parsing (UI_SPEC §15). Turns user text into a validated SSH target and a
//! structured argument vector for the system `ssh` (v0.1 transport; russh replaces it in M06). Nothing here runs a shell.

use myxterm_sessions::{Entry, ProxyKind, SshOptions};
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
        // SSH-010: terminal and Files go through the same proxy (Files never bypasses it). `from_entry` refuses a
        // proxy that can't be expressed, so the fail-closed branch is only a backstop: never a silent direct connection.
        match self.proxy_option() {
            Ok(Some(v)) => args.extend(["-o".to_string(), format!("ProxyCommand={v}")]),
            Ok(None) => {}
            Err(_) => args.extend(["-o".to_string(), format!("ProxyCommand={FAIL_CLOSED}")]),
        }
        args
    }

    /// The system-OpenSSH `ProxyCommand` value for this session's proxy, if any.
    ///
    /// OpenSSH expands `%` tokens in it and runs it with the user's shell (`$SHELL -c "exec ..."`), so every word is
    /// either from a strict character set or single-quoted:
    /// - SOCKS5/HTTP: `<this executable, quoted> --proxy-connect <socks5|http> <host> <port> %h %p`. Host is letters,
    ///   digits and `. - _ :` only, port digits, so nothing a shell would interpret is reachable. %h/%p are filled in by
    ///   OpenSSH from the destination it was given (already validated by MyXterm; OpenSSH also refuses shell
    ///   metacharacters in names it expands). No proxy sign-in here: proxy passwords need the built-in engine.
    /// - A ProxyCommand argv: each element single-quoted for a POSIX shell (`'` → `'\''`), `%h %p %r %%` kept as
    ///   OpenSSH tokens. Elements with a backslash are refused, because non-POSIX login shells (fish) treat it as an
    ///   escape even inside single quotes. Not offered on Windows, whose OpenSSH runs the string without a POSIX shell.
    pub fn proxy_option(&self) -> Result<Option<String>, String> {
        let o = &self.options;
        if let Some(p) = &o.proxy {
            if !myxterm_sessions::valid_proxy_host(&p.host) || p.port == 0 {
                return Err("invalid proxy host or port".into());
            }
            let exe = std::env::current_exe().map_err(|e| {
                format!("can't find MyXterm's own program for the proxy helper: {e}")
            })?;
            let kind = match p.kind {
                ProxyKind::Socks5 => "socks5",
                ProxyKind::Http => "http",
            };
            return Ok(Some(format!(
                "{} --proxy-connect {kind} {} {} %h %p",
                quote_program(&exe)?,
                p.host,
                p.port
            )));
        }
        if o.proxy_command.is_empty() {
            return Ok(None);
        }
        myxterm_sessions::validate_proxy_command(&o.proxy_command)?;
        if cfg!(windows) {
            return Err("a proxy command needs the built-in SSH engine on Windows".into());
        }
        let words = o
            .proxy_command
            .iter()
            .map(|a| sh_quote_token(a))
            .collect::<Result<Vec<_>, _>>()?;
        Ok(Some(words.join(" ")))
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
    /// control master: no second sign-in), a TTY, and a constant remote command that `cd`s into `dir` (sent as base64
    /// data, never quoted into the command line: design review R1 B2) and starts the login shell. A saved session's own remote
    /// command is left out for this pane, and `RemoteCommand=none` overrides one from the user's ssh config (minor 14).
    pub fn command_in_dir(&self, dir: &str) -> Option<Command> {
        let remote = myxterm_files::terminal_here_command(dir)?;
        let mut cmd = self.command();
        let mut args = Vec::with_capacity(cmd.args.len() + 4);
        let mut it = cmd.args.drain(..).peekable();
        let ours = |v: &str| {
            let v = v.to_ascii_lowercase();
            v.starts_with("remotecommand=") || v.starts_with("requesttty=")
        };
        while let Some(a) = it.next() {
            if a == "-o" && it.peek().is_some_and(|v| ours(v)) {
                it.next();
                continue;
            }
            if a.strip_prefix("-o").is_some_and(ours) {
                continue;
            }
            if a == "--" {
                args.extend(["-o".to_string(), "RemoteCommand=none".to_string()]);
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

/// The session editor's one-line form of a ProxyCommand argv (SSH-010): words split at unquoted whitespace;
/// `'...'` and `"..."` group (no escapes inside, so Windows paths keep their backslashes); quoted parts next to each
/// other join into one word. This only builds the list: nothing is ever run through a shell.
pub fn split_args(line: &str) -> Result<Vec<String>, String> {
    let mut out = Vec::new();
    let mut word = String::new();
    let mut in_word = false;
    let mut chars = line.chars();
    while let Some(ch) = chars.next() {
        match ch {
            '\'' | '"' => {
                in_word = true;
                loop {
                    match chars.next() {
                        Some(q) if q == ch => break,
                        Some(o) => word.push(o),
                        None => return Err(format!("unclosed {ch} in the proxy command")),
                    }
                }
            }
            c if c.is_whitespace() => {
                if in_word {
                    out.push(std::mem::take(&mut word));
                    in_word = false;
                }
            }
            c => {
                in_word = true;
                word.push(c);
            }
        }
    }
    if in_word {
        out.push(word);
    }
    Ok(out)
}

/// The inverse of [`split_args`], for showing a saved argv in the editor.
pub fn join_args(argv: &[String]) -> String {
    argv.iter()
        .map(|a| {
            if !a.is_empty()
                && !a
                    .chars()
                    .any(|c| c.is_whitespace() || c == '\'' || c == '"')
            {
                a.clone()
            } else {
                format!("'{}'", a.replace('\'', "'\"'\"'"))
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// A ProxyCommand that fails without connecting (backstop for a proxy that can't be expressed; see `proxy_option`).
const FAIL_CLOSED: &str = if cfg!(windows) {
    "cmd.exe /c exit 1"
} else {
    "false"
};

/// One ProxyCommand word for OpenSSH + a POSIX shell: plain if it only has `[A-Za-z0-9_@%+:,./-]`, else
/// single-quoted. `%` tokens stay for OpenSSH (validated to `%h %p %r %%`). Backslashes are refused (fish).
pub(crate) fn sh_quote_token(a: &str) -> Result<String, String> {
    if a.chars().any(char::is_control) {
        return Err("the proxy command can't contain control characters".into());
    }
    if a.contains('\\') {
        return Err(format!(
            "`{a}`: backslashes in a proxy command need the built-in SSH engine"
        ));
    }
    let plain = !a.is_empty()
        && a.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_@%+:,./-".contains(&b));
    Ok(if plain {
        a.to_string()
    } else {
        format!("'{}'", a.replace('\'', r"'\''"))
    })
}

/// MyXterm's own executable as the first ProxyCommand word: `%` doubled (OpenSSH tokens), then quoted for the
/// shell (POSIX single quotes; double quotes on Windows, whose OpenSSH starts the command line directly).
fn quote_program(exe: &std::path::Path) -> Result<String, String> {
    let s = exe
        .to_str()
        .ok_or("MyXterm's program path isn't valid text; use the built-in SSH engine for proxies")?
        .replace('%', "%%");
    if cfg!(windows) {
        if s.contains('"') || s.chars().any(char::is_control) {
            return Err(
                "MyXterm's program path can't be quoted; use the built-in SSH engine".into(),
            );
        }
        return Ok(format!("\"{s}\""));
    }
    sh_quote_token(&s).map_err(|_| {
        "MyXterm's program path has a backslash; use the built-in SSH engine for proxies"
            .to_string()
    })
}

/// Private directory for OpenSSH control sockets: owned by the user, mode 0700, short enough for the 104-byte
/// Unix-socket limit. `None` (multiplexing off) if any check fails; never an unsafe shared location.
#[cfg(unix)]
pub fn control_dir() -> Option<std::path::PathBuf> {
    use std::os::unix::fs::{MetadataExt, PermissionsExt};
    use std::sync::OnceLock;
    static DIR: OnceLock<Option<std::path::PathBuf>> = OnceLock::new();
    DIR.get_or_init(|| {
        let home = myxterm_paths::home_dir()?;
        let uid = std::fs::metadata(&home).ok()?.uid();
        // A long home or temp path (macOS $TMPDIR is ~50 bytes) would overflow the socket path: the first candidate
        // short enough wins. /tmp is shared, but the ownership and mode checks below refuse a directory someone else made.
        // Sockets are runtime files: a portable copy keeps them out of its data folder (a FAT/exFAT stick can't hold a
        // socket) and out of the profile, in the temp directory only (APP-101).
        let layout = myxterm_paths::layout();
        let cache = layout
            .cache_dir()
            .filter(|_| !layout.is_portable())
            .map(|c| c.join("cm"));
        let dir = pick_control_dir(cache.into_iter().chain([
            std::env::temp_dir().join(format!("myxterm-cm-{uid}")),
            std::path::PathBuf::from(format!("/tmp/myxterm-cm-{uid}")),
        ]))?;
        std::fs::create_dir_all(&dir).ok()?;
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700)).ok()?;
        let m = std::fs::symlink_metadata(&dir).ok()?;
        (m.is_dir() && m.uid() == uid && m.mode() & 0o077 == 0).then_some(dir)
    })
    .clone()
}

/// The first directory whose control sockets fit the 104-byte `sun_path` limit: 41 = "/" + the 40-character `%C`
/// hash, and the bound leaves room for the random suffix ssh adds to the socket while it creates it.
#[cfg(unix)]
fn pick_control_dir(
    candidates: impl IntoIterator<Item = std::path::PathBuf>,
) -> Option<std::path::PathBuf> {
    candidates
        .into_iter()
        .find(|d| d.as_os_str().len() + 41 < 100)
}

#[cfg(not(unix))]
pub fn control_dir() -> Option<std::path::PathBuf> {
    None // Windows OpenSSH has no ControlMaster; the russh transport (M06) provides sharing there.
}

pub(crate) fn valid_host(h: &str) -> bool {
    !h.is_empty()
        && h.len() <= 253
        && !h.starts_with('-')
        && h.chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_' | ':' | '%'))
}

pub(crate) fn valid_user(u: &str) -> bool {
    !u.is_empty()
        && u.len() <= 64
        && !u.starts_with('-')
        && u.chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_' | '\\'))
}

/// `[user@]host[:port]` or `[user@][ipv6]:port`.
pub(crate) fn parse_destination(d: &str) -> Result<(Option<String>, String, Option<u16>), String> {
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
    e.ssh.validate_proxy()?;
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
    let t = SshTarget {
        user: e.user.clone(),
        host: host.to_string(),
        port: e.port,
        jump: e
            .jump
            .as_deref()
            .map(|j| j.split(',').map(str::trim).collect::<Vec<_>>().join(",")),
        identity_file: e.identity_file.clone(),
        options: e.ssh.clone(),
    };
    if !t.is_builtin() {
        if t.options
            .proxy
            .as_ref()
            .is_some_and(|p| p.username.is_some() || p.credential.is_some())
        {
            return Err(
                "proxy sign-in needs the built-in SSH engine: turn it on in Advanced SSH, or clear the proxy user and password"
                    .into(),
            );
        }
        t.proxy_option()?;
    } else if t
        .options
        .proxy
        .as_ref()
        .is_some_and(|p| p.username.is_some() && p.credential.is_none())
    {
        return Err(
            "the proxy user name needs a password: choose a credential for the proxy, or clear the user name".into(),
        );
    }
    Ok(t)
}

/// Characters mosh's `--ssh` value may hold. Mosh splits that value into words itself, so anything that could
/// change the split (spaces, quotes, backslashes) or mean something to a shell is refused rather than escaped.
fn mosh_word(w: &str) -> bool {
    !w.is_empty()
        && w.chars().all(|c| {
            c.is_ascii_alphanumeric() || matches!(c, '/' | '.' | '-' | '_' | '~' | ':' | '+' | '@')
        })
}

/// Install hint when `mosh` isn't found.
pub fn mosh_install_hint() -> &'static str {
    if cfg!(target_os = "macos") {
        "mosh isn't installed. Install it with Homebrew (brew install mosh) or MacPorts (sudo port install mosh)."
    } else if cfg!(windows) {
        "mosh isn't available for Windows. Run it in a WSL distribution (sudo apt install mosh) from a WSL local shell session."
    } else {
        "mosh isn't installed. Install it with your package manager (sudo apt install mosh, sudo dnf install mosh)."
    }
}

/// Mosh (PROTO-002): `mosh --ssh=<ssh -p N [-i key]> -- user@host`, one argv element per word. The `--ssh` value is
/// built only from validated fields (port number, key path in a strict character set), never from free text.
/// `mosh_dir` goes first on `PATH` so mosh finds its `mosh-client` even when the app was started with a minimal
/// `PATH` (Finder, desktop launchers); a UTF-8 locale is set when none is (mosh refuses to start without one).
pub fn mosh_command(
    e: &Entry,
    mosh: &std::path::Path,
    ssh_program: &str,
    path_var: Option<&str>,
    locale: &[(&str, Option<&str>)],
) -> Result<Command, String> {
    let t = from_entry(e)?;
    if t.jump.is_some() {
        return Err("mosh can't use jump hosts: its UDP traffic goes straight to the host".into());
    }
    if t.options.proxy.is_some() || !t.options.proxy_command.is_empty() {
        return Err("mosh can't use a proxy: its UDP traffic goes straight to the host".into());
    }
    let ssh = if mosh_word(ssh_program) {
        ssh_program
    } else {
        "ssh"
    };
    let mut words = vec![ssh.to_string()];
    if let Some(p) = t.port {
        words.extend(["-p".to_string(), p.to_string()]);
    }
    if let Some(i) = &t.identity_file {
        if !mosh_word(i) || i.starts_with('-') {
            return Err(
                "mosh: the key file path can only use letters, digits and / . - _ ~ (no spaces or quotes)".into(),
            );
        }
        words.extend(["-i".to_string(), i.clone()]);
    }
    let mut env = Vec::new();
    if let Some(dir) = mosh.parent().filter(|d| !d.as_os_str().is_empty()) {
        let sep = if cfg!(windows) { ";" } else { ":" };
        let path = match path_var.filter(|p| !p.is_empty()) {
            Some(p) => format!("{}{sep}{p}", dir.display()),
            None => dir.display().to_string(),
        };
        env.push(("PATH".to_string(), path));
    }
    let utf8 = |v: &Option<&str>| {
        v.is_some_and(|v| {
            let v = v.to_ascii_lowercase();
            v.contains("utf-8") || v.contains("utf8")
        })
    };
    // POSIX precedence: LC_ALL, then LC_CTYPE, then LANG.
    let effective = locale
        .iter()
        .find(|(_, v)| v.is_some_and(|v| !v.is_empty()))
        .map(|(_, v)| *v);
    if !effective.is_some_and(|v| utf8(&v)) {
        let lang = if cfg!(target_os = "macos") {
            "en_US.UTF-8"
        } else {
            "C.UTF-8"
        };
        env.push(("LC_ALL".to_string(), lang.to_string()));
    }
    Ok(Command {
        program: Some(mosh.to_string_lossy().into_owned()),
        args: vec![
            format!("--ssh={}", words.join(" ")),
            "--".into(),
            t.destination(),
        ],
        env,
        ..Default::default()
    })
}

/// The mosh tab of a saved session on this machine: the command and the identity label, or why it can't run.
pub fn mosh_session(e: &Entry) -> Result<(Command, String), String> {
    let mosh =
        crate::platform::find_program("mosh").ok_or_else(|| mosh_install_hint().to_string())?;
    let path = std::env::var("PATH").ok();
    let vars = ["LC_ALL", "LC_CTYPE", "LANG"].map(|k| (k, std::env::var(k).ok()));
    let locale: Vec<(&str, Option<&str>)> = vars.iter().map(|(k, v)| (*k, v.as_deref())).collect();
    let cmd = mosh_command(
        e,
        &mosh,
        &crate::platform::ssh_program(),
        path.as_deref(),
        &locale,
    )?;
    let label = from_entry(e)?.label();
    Ok((cmd, label))
}

/// The mosh command line for the editor preview (display only).
pub fn display_mosh(cmd: &Command) -> String {
    let mut out = String::from("mosh");
    for a in &cmd.args {
        out.push(' ');
        if a.contains(' ') {
            out.push('\'');
            out.push_str(a);
            out.push('\'');
        } else {
            out.push_str(a);
        }
    }
    out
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

/// The local login name, OpenSSH's default user (`USER`, `USERNAME` on Windows, then `LOGNAME`).
pub fn local_user() -> Option<String> {
    ["USER", "USERNAME", "LOGNAME"]
        .iter()
        .filter_map(|k| std::env::var(k).ok())
        .map(|u| u.trim().to_string())
        .find(|u| valid_user(u))
}

/// Options of a saved session the built-in engine can't honour yet (refused, never silently dropped).
pub fn builtin_unsupported(o: &SshOptions) -> Option<String> {
    let mut v = Vec::new();
    if o.x11 {
        v.push("X11 forwarding");
    }
    if o.agent_forwarding {
        v.push("agent forwarding");
    }
    if o.remote_command.is_some() {
        v.push("a remote command");
    }
    (!v.is_empty()).then(|| {
        format!(
            "the built-in SSH engine doesn't support {} yet: turn {} off or untick \"Built-in SSH engine\"",
            v.join(", "),
            if v.len() == 1 { "it" } else { "them" }
        )
    })
}

/// `~/` → the home directory, for key paths typed in the editor.
fn expand_home(p: &str) -> std::path::PathBuf {
    match p.strip_prefix("~/").or_else(|| p.strip_prefix("~\\")) {
        Some(rest) => crate::platform::home_dir()
            .map(|h| h.join(rest))
            .unwrap_or_else(|| p.into()),
        None => p.into(),
    }
}

impl SshTarget {
    /// The built-in engine's proxy (SSH-010). The password is fetched from the vault only while connecting, on a
    /// blocking thread, under the credential's host scope for the proxy host.
    fn builtin_proxy(&self) -> Result<Option<myxterm_ssh::Proxy>, String> {
        let o = &self.options;
        o.validate_proxy()?;
        if !o.proxy_command.is_empty() {
            return Ok(Some(myxterm_ssh::Proxy::Command(o.proxy_command.clone())));
        }
        let Some(p) = &o.proxy else { return Ok(None) };
        let auth = match (&p.credential, &p.username) {
            (None, None) => None,
            (None, Some(_)) => {
                return Err(
                    "the proxy user name needs a password: choose a credential for the proxy, or clear the user name".into(),
                );
            }
            (Some(_), None) => {
                return Err(
                    "the proxy credential has no login name: set the proxy user name".into(),
                );
            }
            (Some(id), Some(user)) => {
                let (id, host) = (id.clone(), p.host.clone());
                Some(myxterm_ssh::ProxyAuth::new(user.clone(), move || {
                    let rel = crate::ssh_tab::release_for_host(&id, &host)?;
                    String::from_utf8(rel.secret.expose().to_vec())
                        .map(zeroize::Zeroizing::new)
                        .map_err(|_| "the saved proxy password isn't valid text".to_string())
                }))
            }
        };
        Ok(Some(myxterm_ssh::Proxy::Server(myxterm_ssh::ProxyServer {
            kind: match p.kind {
                ProxyKind::Socks5 => myxterm_ssh::ProxyKind::Socks5,
                ProxyKind::Http => myxterm_ssh::ProxyKind::Http,
            },
            host: p.host.clone(),
            port: p.port,
            auth,
        })))
    }

    pub fn is_builtin(&self) -> bool {
        self.options.engine == myxterm_sessions::Engine::Builtin
    }

    /// The built-in engine's view of this target: explicit hops, keys and known_hosts; no `~/.ssh/config`.
    /// `default_user` stands in for a missing user name (the local login name, like OpenSSH).
    pub fn builtin(&self, default_user: Option<&str>) -> Result<myxterm_sshterm::Target, String> {
        if let Some(m) = builtin_unsupported(&self.options) {
            return Err(m);
        }
        let need_user = || {
            default_user
                .map(str::to_string)
                .ok_or("no user name: set Username in the session")
        };
        let user = match &self.user {
            Some(u) => u.clone(),
            None => need_user()?,
        };
        let defaults = myxterm_ssh::default_identity_files();
        let mut hop = myxterm_sshterm::Hop::new(self.host.clone(), self.port.unwrap_or(22), user);
        if let Some(i) = &self.identity_file {
            hop.identity_files.push(expand_home(i));
        }
        hop.identity_files.extend(defaults.iter().cloned());
        // Portable mode: MyXterm's own data/ssh/known_hosts only, never the host computer's (APP-101, ADR-0010).
        let known = match myxterm_paths::known_hosts_override() {
            Some(own) => {
                if let Some(dir) = own.parent()
                    && myxterm_paths::ensure_writable().is_ok()
                {
                    // "Trust and save" appends to the file, whose folder must exist.
                    let _ = std::fs::create_dir_all(dir);
                }
                own
            }
            None => myxterm_ssh::default_known_hosts()
                .ok_or("no home directory, so there is no known_hosts file to verify host keys")?,
        };
        let mut t = myxterm_sshterm::Target::new(hop, vec![known]);
        if let Some(j) = &self.jump {
            for spec in j.split(',').map(str::trim).filter(|s| !s.is_empty()) {
                let (u, h, p) = parse_destination(spec).map_err(|m| format!("jump host: {m}"))?;
                let u = match u {
                    Some(u) => u,
                    None => need_user()?,
                };
                let mut jh = myxterm_sshterm::Hop::new(h, p.unwrap_or(22), u);
                jh.identity_files = defaults.clone();
                t.jumps.push(jh);
            }
        }
        t.proxy = self.builtin_proxy()?;
        let secs = |v: Option<u32>| v.map(|s| std::time::Duration::from_secs(u64::from(s)));
        t.keepalive = secs(self.options.keepalive_secs);
        t.timeout = secs(self.options.connect_timeout_secs);
        Ok(t)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(unix)]
    #[test]
    fn control_dir_falls_back_until_the_socket_path_fits() {
        use std::path::PathBuf;
        let long_home = PathBuf::from(format!(
            "/Users/{}/Library/Caches/MyXterm/cm",
            "x".repeat(40)
        ));
        let mac_tmp =
            PathBuf::from("/var/folders/dj/ybsxrlz11897s1pd_61xtfpc0000gn/T/myxterm-cm-501");
        let tmp = PathBuf::from("/tmp/myxterm-cm-501");
        assert_eq!(
            pick_control_dir([long_home.clone(), mac_tmp.clone(), tmp.clone()]),
            Some(tmp),
            "a long home and the macOS $TMPDIR both overflow; /tmp is used"
        );
        let short = PathBuf::from("/Users/ana/Library/Caches/MyXterm/cm");
        assert_eq!(
            pick_control_dir([short.clone(), mac_tmp.clone()]),
            Some(short)
        );
        assert_eq!(
            pick_control_dir([long_home, mac_tmp]),
            None,
            "no candidate fits: multiplexing off"
        );
    }

    #[test]
    fn builtin_target_maps_hops_keys_and_options() {
        let mut t =
            parse("ssh -p 2222 -J ops@bastion:2200,gw -i ~/keys/id_lab root@db.lab").expect("ok");
        t.options.keepalive_secs = Some(20);
        t.options.connect_timeout_secs = Some(5);
        let b = t.builtin(Some("me")).expect("builtin");
        assert_eq!(b.hop.label(), "root@db.lab:2222");
        assert_eq!(b.jumps.len(), 2);
        assert_eq!(b.jumps[0].label(), "ops@bastion:2200");
        assert_eq!(
            b.jumps[1].label(),
            "me@gw",
            "a jump without a user gets the local user"
        );
        let first = &b.hop.identity_files[0];
        assert!(
            first.ends_with("keys/id_lab") && !first.starts_with("~"),
            "{first:?}"
        );
        assert_eq!(b.keepalive, Some(std::time::Duration::from_secs(20)));
        assert_eq!(b.timeout, Some(std::time::Duration::from_secs(5)));
        assert!(b.known_hosts[0].ends_with("known_hosts"));

        let mut no_user = parse("db.lab").expect("ok");
        assert_eq!(no_user.builtin(Some("me")).unwrap().hop.user, "me");
        assert!(no_user.builtin(None).is_err());
        no_user.options.x11 = true;
        no_user.options.remote_command = Some("sudo -i".into());
        let e = no_user.builtin(Some("me")).unwrap_err();
        assert!(e.contains("X11 forwarding, a remote command"), "{e}");
    }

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

    fn proxy(kind: myxterm_sessions::ProxyKind) -> myxterm_sessions::Proxy {
        myxterm_sessions::Proxy {
            kind,
            host: "proxy.corp".into(),
            port: 1080,
            username: None,
            credential: None,
        }
    }

    #[test]
    fn system_engine_proxy_is_one_proxycommand_of_safe_words() {
        use myxterm_sessions::{Engine, ProxyKind};
        let mut e = myxterm_sessions::entry("db", "db.example", Some("ops"), None);
        e.ssh.engine = Engine::System;
        e.ssh.proxy = Some(proxy(ProxyKind::Socks5));
        let t = from_entry(&e).expect("valid");
        let v = t.proxy_option().unwrap().unwrap();
        let exe = quote_program(&std::env::current_exe().unwrap()).unwrap();
        assert_eq!(
            v,
            format!("{exe} --proxy-connect socks5 proxy.corp 1080 %h %p")
        );
        let c = t.command();
        assert!(
            c.args
                .windows(2)
                .any(|w| w[0] == "-o" && w[1] == format!("ProxyCommand={v}")),
            "{:?}",
            c.args
        );
        // The Files panel takes the same route (never a direct connection behind the proxy's back).
        if let Some(r) = t.files_remote() {
            assert!(
                r.options.iter().any(|o| o.starts_with("ProxyCommand=")),
                "{:?}",
                r.options
            );
        }
        let mut h = e.clone();
        h.ssh.proxy = Some(proxy(ProxyKind::Http));
        assert!(
            from_entry(&h)
                .unwrap()
                .proxy_option()
                .unwrap()
                .unwrap()
                .contains(" --proxy-connect http ")
        );

        // Proxy sign-in is the built-in engine's: refused here with a reason, never silently dropped.
        e.ssh.proxy.as_mut().unwrap().username = Some("ana".into());
        let err = from_entry(&e).unwrap_err();
        assert!(err.contains("built-in SSH engine"), "{err}");
        // Hostile proxy hosts never reach the command line.
        for bad in ["$(touch x)", "a;b", "a b", "-oX", "h%h", "`id`"] {
            e.ssh.proxy = Some(myxterm_sessions::Proxy {
                host: bad.into(),
                ..proxy(ProxyKind::Socks5)
            });
            assert!(from_entry(&e).is_err(), "{bad}");
        }
        // Mosh's UDP would bypass the proxy.
        e.ssh.proxy = Some(proxy(ProxyKind::Socks5));
        assert!(mosh_command(&e, std::path::Path::new("/usr/bin/mosh"), "ssh", None, &[]).is_err());
    }

    #[test]
    fn editor_argv_line_round_trips() {
        let argv: Vec<String> = [
            "aws",
            "ssm",
            "start-session",
            "--target",
            "%h",
            "two words",
            "it's",
            "say \"hi\"",
            "",
            r"C:\Program Files\x.exe",
            "$(id);`x`",
        ]
        .map(String::from)
        .to_vec();
        let line = join_args(&argv);
        assert_eq!(split_args(&line).unwrap(), argv, "{line}");
        assert_eq!(
            split_args(r#"  nc  "a b"'c'  %h "#).unwrap(),
            ["nc", "a bc", "%h"].map(String::from).to_vec()
        );
        assert!(split_args("nc 'open").is_err());
        assert!(split_args("   ").unwrap().is_empty());
    }

    #[test]
    fn proxy_command_words_are_quoted_for_the_shell() {
        assert_eq!(sh_quote_token("%h").unwrap(), "%h");
        assert_eq!(sh_quote_token("/usr/bin/nc").unwrap(), "/usr/bin/nc");
        assert_eq!(sh_quote_token("a b").unwrap(), "'a b'");
        assert_eq!(sh_quote_token("it's").unwrap(), r"'it'\''s'");
        assert_eq!(sh_quote_token("A=1").unwrap(), "'A=1'");
        assert_eq!(sh_quote_token("").unwrap(), "''");
        assert!(sh_quote_token(r"a\b").is_err());
        assert!(sh_quote_token("a\nb").is_err());
    }

    /// REG-033 on the system engine: the ProxyCommand string, expanded the way OpenSSH does and run the way it does
    /// (`$SHELL -c "exec <command>"`), hands every hostile argument to the program literally and runs nothing else.
    #[cfg(unix)]
    #[test]
    fn hostile_proxy_command_arguments_reach_the_program_literally() {
        use myxterm_sessions::Engine;
        let dir = std::env::temp_dir().join(format!("myxterm-reg033-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let canary = dir.join("pwned");
        let c = canary.display().to_string();
        let hostile = [
            "two words".to_string(),
            format!("; touch {c}"),
            format!("$(touch {c})"),
            format!("`touch {c}`"),
            format!("' ; touch {c}; '"),
            "\"double\" & | > < * ? ! # ~".to_string(),
            "%h:%p".to_string(),
        ];
        let mut e = myxterm_sessions::entry("db", "db.example", Some("ops"), None);
        e.ssh.engine = Engine::System;
        // The program prints each argument in brackets; `%%s` is OpenSSH's literal `%s`.
        e.ssh.proxy_command = [
            "/bin/sh".to_string(),
            "-c".into(),
            "for a in \"$@\"; do printf '[%%s]' \"$a\"; done".into(),
            "argv0".into(),
        ]
        .into_iter()
        .chain(hostile.iter().cloned())
        .collect();
        let t = from_entry(&e).expect("valid");
        let v = t.proxy_option().unwrap().unwrap();
        // OpenSSH's percent expansion, left to right.
        let mut cmd = String::new();
        let mut it = v.chars();
        while let Some(ch) = it.next() {
            if ch != '%' {
                cmd.push(ch);
                continue;
            }
            match it.next() {
                Some('h') => cmd.push_str("db.example"),
                Some('p') => cmd.push_str("22"),
                Some('r') => cmd.push_str("ops"),
                Some('%') => cmd.push('%'),
                o => panic!("unexpected token {o:?}"),
            }
        }
        let want: String = hostile
            .iter()
            .map(|a| format!("[{}]", a.replace("%h:%p", "db.example:22")))
            .collect();
        for shell in ["/bin/sh", "/bin/bash", "/bin/zsh"] {
            if !std::path::Path::new(shell).exists() {
                continue;
            }
            let out = std::process::Command::new(shell)
                .arg("-c")
                .arg(format!("exec {cmd}"))
                .output()
                .unwrap();
            assert_eq!(String::from_utf8_lossy(&out.stdout), want, "{shell}");
            assert!(!canary.exists(), "{shell} ran an injected command");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn builtin_engine_maps_the_proxy() {
        use myxterm_sessions::{Engine, ProxyKind};
        let mut e = myxterm_sessions::entry("db", "db.example", Some("ops"), None);
        e.ssh.engine = Engine::Builtin;
        e.ssh.proxy = Some(proxy(ProxyKind::Http));
        let b = from_entry(&e).unwrap().builtin(Some("me")).unwrap();
        match &b.proxy {
            Some(myxterm_ssh::Proxy::Server(p)) => {
                assert_eq!(
                    (p.kind, p.host.as_str(), p.port),
                    (myxterm_ssh::ProxyKind::Http, "proxy.corp", 1080)
                );
                assert!(p.auth.is_none());
            }
            o => panic!("{o:?}"),
        }
        // With a credential the password is fetched while connecting; here only the user name is set.
        e.ssh.proxy.as_mut().unwrap().credential = Some("c-1".into());
        e.ssh.proxy.as_mut().unwrap().username = Some("ana".into());
        let b = from_entry(&e).unwrap().builtin(Some("me")).unwrap();
        match &b.proxy {
            Some(myxterm_ssh::Proxy::Server(p)) => {
                assert_eq!(p.auth.as_ref().unwrap().username, "ana")
            }
            o => panic!("{o:?}"),
        }
        e.ssh.proxy.as_mut().unwrap().credential = None;
        assert!(from_entry(&e).is_err(), "a user name without a password");
        e.ssh.proxy = None;
        e.ssh.proxy_command = ["aws", "ssm", "start-session", "--target", "%h"]
            .map(String::from)
            .to_vec();
        let b = from_entry(&e).unwrap().builtin(Some("me")).unwrap();
        assert_eq!(
            b.proxy,
            Some(myxterm_ssh::Proxy::Command(e.ssh.proxy_command.clone()))
        );
        // Backslashes are fine for the built-in engine (no shell at all).
        e.ssh.proxy_command = [r"C:\Tools\plink.exe", "-nc", "%h:%p"]
            .map(String::from)
            .to_vec();
        assert!(from_entry(&e).unwrap().builtin(Some("me")).is_ok());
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
    fn mosh_builds_one_ssh_argument_from_validated_fields() {
        let mut e = myxterm_sessions::entry("roam", "dev.example", Some("me"), Some(2222));
        e.kind = myxterm_sessions::Kind::Mosh;
        let mosh = std::path::Path::new("/opt/homebrew/bin/mosh");
        let utf8 = [
            ("LC_ALL", None),
            ("LC_CTYPE", None),
            ("LANG", Some("en_GB.UTF-8")),
        ];
        let c = mosh_command(&e, mosh, "/usr/bin/ssh", Some("/usr/bin:/bin"), &utf8).expect("ok");
        assert_eq!(c.program.as_deref(), Some("/opt/homebrew/bin/mosh"));
        assert_eq!(
            c.args,
            ["--ssh=/usr/bin/ssh -p 2222", "--", "me@dev.example"]
        );
        let path = c
            .env
            .iter()
            .find(|(k, _)| k == "PATH")
            .map(|(_, v)| v.as_str());
        let sep = if cfg!(windows) { ";" } else { ":" };
        assert_eq!(
            path,
            Some(format!("/opt/homebrew/bin{sep}/usr/bin:/bin").as_str())
        );
        assert!(
            !c.env.iter().any(|(k, _)| k == "LC_ALL"),
            "a UTF-8 locale is kept"
        );
        assert_eq!(
            display_mosh(&c),
            "mosh '--ssh=/usr/bin/ssh -p 2222' -- me@dev.example"
        );

        // No UTF-8 locale: one is set, since mosh refuses to start without it.
        let c = mosh_command(&e, mosh, "/usr/bin/ssh", None, &[("LANG", Some("C"))]).expect("ok");
        assert!(
            c.env
                .iter()
                .any(|(k, v)| k == "LC_ALL" && v.ends_with("UTF-8"))
        );

        // A key file joins the --ssh value only in a strict character set.
        e.identity_file = Some("~/.ssh/id_ed25519".into());
        let c = mosh_command(&e, mosh, "/usr/bin/ssh", None, &utf8).expect("ok");
        assert_eq!(c.args[0], "--ssh=/usr/bin/ssh -p 2222 -i ~/.ssh/id_ed25519");
        for bad in ["~/my keys/id", "~/k\"; touch x", "-oProxyCommand=x", "a'b"] {
            e.identity_file = Some(bad.into());
            assert!(
                mosh_command(&e, mosh, "/usr/bin/ssh", None, &utf8).is_err(),
                "{bad}"
            );
        }
        e.identity_file = None;
        // An ssh path mosh would split is replaced by plain `ssh`.
        let c = mosh_command(&e, mosh, "C:\\Program Files\\ssh.exe", None, &utf8).expect("ok");
        assert_eq!(c.args[0], "--ssh=ssh -p 2222");
        // Validation is the SSH one; jump hosts are refused.
        e.host = "-oProxyCommand=x".into();
        assert!(mosh_command(&e, mosh, "ssh", None, &utf8).is_err());
        e.host = "dev.example".into();
        e.jump = Some("bastion".into());
        assert!(mosh_command(&e, mosh, "ssh", None, &utf8).is_err());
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
            &c.args[n - 6..],
            [
                "-o",
                "RemoteCommand=none",
                "-t",
                "--",
                "tester@127.0.0.1",
                &myxterm_files::terminal_here_command("/srv/it's here").expect("cmd"),
            ]
        );
        assert!(
            !c.args[n - 1].contains("it's"),
            "the folder never appears in the command line"
        );
        assert!(c.args.windows(2).any(|w| w == ["-p", "2201"]));
        assert!(!c.args.iter().any(|a| a.starts_with("RemoteCommand=tmux")));
        assert!(t.command_in_dir("relative/dir").is_none());
        // Same ControlPath as the terminal: the new pane rides the existing master.
        assert_eq!(
            c.args.iter().find(|a| a.starts_with("ControlPath=")),
            base.args.iter().find(|a| a.starts_with("ControlPath="))
        );
        assert!(t.command_in_dir("/a\0b").is_none());
    }
}
