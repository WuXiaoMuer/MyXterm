//! Where a built-in-engine tab connects: an explicit, validated description built by the app from a saved session.
//! Nothing here reads `~/.ssh/config` (ADR-0004: the system-ssh path keeps that).

use myxterm_ssh::{AgentSource, ConnectConfig, HopConfig, Keepalive};
use std::path::PathBuf;
use std::time::Duration;

/// One SSH server (a jump host or the target).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hop {
    pub host: String,
    pub port: u16,
    pub user: String,
    /// Private key files tried after the agent; missing files are skipped.
    pub identity_files: Vec<PathBuf>,
}

impl Hop {
    pub fn new(host: impl Into<String>, port: u16, user: impl Into<String>) -> Hop {
        Hop {
            host: host.into(),
            port,
            user: user.into(),
            identity_files: Vec::new(),
        }
    }

    fn config(&self) -> HopConfig {
        let mut h = HopConfig::new(self.host.clone(), self.port, self.user.clone());
        h.identity_files = self.identity_files.clone();
        h
    }

    /// `user@host[:port]`.
    pub fn label(&self) -> String {
        if self.port == 22 {
            format!("{}@{}", self.user, self.host)
        } else {
            format!("{}@{}:{}", self.user, self.host, self.port)
        }
    }
}

/// A built-in-engine connection: target, jump chain (nearest first) and the engine options a session can set.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Target {
    pub hop: Hop,
    pub jumps: Vec<Hop>,
    /// known_hosts files consulted for every hop; the first one is where "Trust and save" appends.
    pub known_hosts: Vec<PathBuf>,
    pub agent: AgentSource,
    /// Keepalive interval; `None` = the engine default (30 s, 3 missed).
    pub keepalive: Option<Duration>,
    /// TCP connect / key exchange / authentication timeout; `None` = the engine default (15 s).
    pub timeout: Option<Duration>,
    /// `TERM` sent with the PTY request.
    pub term: String,
}

impl Target {
    pub fn new(hop: Hop, known_hosts: Vec<PathBuf>) -> Target {
        Target {
            hop,
            jumps: Vec::new(),
            known_hosts,
            agent: AgentSource::Env,
            keepalive: None,
            timeout: None,
            term: "xterm-256color".into(),
        }
    }

    /// `user@host[:port]` plus ` via a,b` for a jump chain.
    pub fn label(&self) -> String {
        let mut s = self.hop.label();
        if !self.jumps.is_empty() {
            let via: Vec<String> = self.jumps.iter().map(Hop::label).collect();
            s.push_str(" via ");
            s.push_str(&via.join(", "));
        }
        s
    }

    /// The engine configuration. Validation of hosts and users happens in `myxterm_ssh::connect`.
    pub fn connect_config(&self) -> ConnectConfig {
        let mut c = ConnectConfig::new(self.hop.config(), self.known_hosts.clone());
        c.jumps = self.jumps.iter().map(Hop::config).collect();
        c.agent = self.agent.clone();
        if let Some(t) = self.timeout {
            c.timeout = t;
        }
        if let Some(i) = self.keepalive {
            c.keepalive = Some(Keepalive {
                interval: i,
                ..Keepalive::default()
            });
        }
        c
    }

    /// Where "Trust and save" writes: the first known_hosts file.
    pub fn save_file(&self) -> Option<&PathBuf> {
        self.known_hosts.first()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn config_carries_chain_and_options() {
        let mut t = Target::new(Hop::new("db.example", 2222, "root"), vec!["/tmp/kh".into()]);
        t.hop.identity_files.push("/k/id".into());
        t.jumps.push(Hop::new("bastion", 22, "ops"));
        t.keepalive = Some(Duration::from_secs(10));
        t.timeout = Some(Duration::from_secs(7));
        assert_eq!(t.label(), "root@db.example:2222 via ops@bastion");
        let c = t.connect_config();
        assert_eq!(c.target.host, "db.example");
        assert_eq!(c.target.port, 2222);
        assert_eq!(c.target.identity_files, vec![PathBuf::from("/k/id")]);
        assert_eq!(c.jumps.len(), 1);
        assert_eq!(c.jumps[0].user, "ops");
        assert!(c.jumps[0].identity_files.is_empty());
        assert_eq!(c.timeout, Duration::from_secs(7));
        assert_eq!(c.keepalive.unwrap().interval, Duration::from_secs(10));
        assert_eq!(c.known_hosts, vec![PathBuf::from("/tmp/kh")]);
        assert_eq!(t.save_file(), Some(&PathBuf::from("/tmp/kh")));
    }
}
