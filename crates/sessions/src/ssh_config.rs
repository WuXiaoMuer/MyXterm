//! Read-only OpenSSH client config import (SSH-011, v1.0 scope: one-way import; MyXterm never writes `~/.ssh/config`).
//!
//! Supported: `Host` blocks (concrete names only; wildcard and negated patterns are skipped because they're defaults,
//! not destinations), `HostName`, `User`, `Port`, `ProxyJump`, `IdentityFile`, and `Include` (relative to `~/.ssh`,
//! `~` expansion, `*` in the last path component), with a depth limit. Unsupported directives are reported, not dropped silently.

use crate::{Entry, Origin};
use std::path::{Path, PathBuf};

#[derive(Debug, Default)]
pub struct Import {
    pub entries: Vec<Entry>,
    /// Directives we saw but don't apply (shown in the import summary instead of being silently dropped).
    pub unsupported: Vec<String>,
    pub files_read: Vec<PathBuf>,
}

#[derive(Default, Clone)]
struct Block {
    patterns: Vec<String>,
    host_name: Option<String>,
    user: Option<String>,
    port: Option<u16>,
    jump: Option<String>,
    identity_file: Option<String>,
}

fn expand_tilde(p: &str, home: &Path) -> PathBuf {
    if let Some(rest) = p.strip_prefix("~/") {
        home.join(rest)
    } else {
        PathBuf::from(p)
    }
}

fn glob_last(path: &Path) -> Vec<PathBuf> {
    let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
        return vec![];
    };
    if !name.contains('*') {
        return vec![path.to_path_buf()];
    }
    let (pre, post) = name.split_once('*').unwrap_or((name, ""));
    let Some(dir) = path.parent() else {
        return vec![];
    };
    let mut out: Vec<PathBuf> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.starts_with(pre) && n.ends_with(post))
        })
        .collect();
    out.sort();
    out
}

/// Parses `text` (the content of `file`), following `Include`s.
pub fn parse(text: &str, home: &Path, depth: u8, import: &mut Import) {
    let mut blocks: Vec<Block> = Vec::new();
    let mut current: Option<Block> = None;
    for raw in text.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let (key, value) = match line.split_once(|c: char| c.is_whitespace() || c == '=') {
            Some((k, v)) => (
                k.to_ascii_lowercase(),
                v.trim()
                    .trim_start_matches('=')
                    .trim()
                    .trim_matches('"')
                    .to_string(),
            ),
            None => continue,
        };
        match key.as_str() {
            "host" => {
                if let Some(b) = current.take() {
                    blocks.push(b);
                }
                current = Some(Block {
                    patterns: value.split_whitespace().map(str::to_string).collect(),
                    ..Default::default()
                });
            }
            "match" => {
                if let Some(b) = current.take() {
                    blocks.push(b);
                }
                import.unsupported.push("Match blocks (skipped)".into());
            }
            "include" if depth < 8 => {
                for pattern in value.split_whitespace() {
                    let p = expand_tilde(pattern, home);
                    let p = if p.is_absolute() {
                        p
                    } else {
                        home.join(".ssh").join(p)
                    };
                    for file in glob_last(&p) {
                        if let Ok(t) = std::fs::read_to_string(&file) {
                            import.files_read.push(file);
                            parse(&t, home, depth + 1, import);
                        }
                    }
                }
            }
            _ => {
                let Some(b) = current.as_mut() else { continue };
                match key.as_str() {
                    "hostname" => b.host_name.get_or_insert(value),
                    "user" => b.user.get_or_insert(value),
                    "port" => {
                        if b.port.is_none() {
                            b.port = value.parse().ok();
                        }
                        continue;
                    }
                    "proxyjump" if !value.eq_ignore_ascii_case("none") => {
                        b.jump.get_or_insert(value)
                    }
                    "identityfile" => b.identity_file.get_or_insert(value),
                    other => {
                        let d = format!("{other} (not applied)");
                        if !import.unsupported.contains(&d) {
                            import.unsupported.push(d);
                        }
                        continue;
                    }
                };
            }
        }
    }
    if let Some(b) = current.take() {
        blocks.push(b);
    }
    for b in blocks {
        for pat in &b.patterns {
            if pat.contains(['*', '?', '!']) {
                continue; // a default for many hosts, not a destination
            }
            let id = format!("sshcfg:{pat}");
            if import.entries.iter().any(|e| e.id == id) {
                continue; // first match wins, as in OpenSSH
            }
            import.entries.push(Entry {
                id,
                name: pat.clone(),
                folder: vec![],
                host: b.host_name.clone().unwrap_or_else(|| pat.clone()),
                user: b.user.clone(),
                port: b.port,
                jump: b.jump.clone(),
                identity_file: b.identity_file.clone(),
                environment: None,
                notes: None,
                origin: Origin::SshConfig,
                ..Entry::default()
            });
        }
    }
}

/// Imports `~/.ssh/config` if it exists.
pub fn import_user_config() -> Import {
    let mut import = Import::default();
    let Some(home) = std::env::var_os("HOME").map(PathBuf::from) else {
        return import;
    };
    let path = home.join(".ssh/config");
    if let Ok(text) = std::fs::read_to_string(&path) {
        import.files_read.push(path);
        parse(&text, &home, 0, &mut import);
    }
    import
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_concrete_hosts_and_skips_patterns() {
        let cfg = "
# comment
Host *
    ServerAliveInterval 30
Host fw-edge-01 fw-edge-02
    HostName 10.20.0.1
    User admin
    Port 2222
    ProxyJump jump@bastion
    IdentityFile ~/.ssh/id_fw
Host lab-*
    User lab
Host db03
    HostName=db03.example.internal
";
        let mut imp = Import::default();
        parse(cfg, Path::new("/home/test"), 0, &mut imp);
        let names: Vec<&str> = imp.entries.iter().map(|e| e.name.as_str()).collect();
        assert_eq!(names, vec!["fw-edge-01", "fw-edge-02", "db03"]);
        let fw = &imp.entries[0];
        assert_eq!(
            (fw.host.as_str(), fw.user.as_deref(), fw.port),
            ("10.20.0.1", Some("admin"), Some(2222))
        );
        assert_eq!(fw.jump.as_deref(), Some("jump@bastion"));
        assert_eq!(imp.entries[2].host, "db03.example.internal");
        assert!(
            imp.unsupported
                .iter()
                .any(|u| u.starts_with("serveraliveinterval"))
        );
        assert!(imp.entries.iter().all(|e| e.origin == Origin::SshConfig));
    }

    #[test]
    fn first_value_wins_and_includes_are_followed() {
        let dir = std::env::temp_dir().join(format!("myxterm-sshcfg-{}", std::process::id()));
        let ssh = dir.join(".ssh/conf.d");
        std::fs::create_dir_all(&ssh).expect("mkdir");
        std::fs::write(ssh.join("lab.conf"), "Host lab-r1\n  HostName 192.0.2.10\n")
            .expect("write");
        let cfg = "Include conf.d/*.conf\nHost x\n  User first\n  User second\n";
        let mut imp = Import::default();
        parse(cfg, &dir, 0, &mut imp);
        assert!(
            imp.entries
                .iter()
                .any(|e| e.name == "lab-r1" && e.host == "192.0.2.10")
        );
        assert_eq!(
            imp.entries
                .iter()
                .find(|e| e.name == "x")
                .and_then(|e| e.user.as_deref()),
            Some("first")
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
