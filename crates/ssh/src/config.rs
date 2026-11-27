//! Connection configuration. Everything is explicit: no `~/.ssh/config` is read here (the system-ssh path keeps that,
//! ADR-0003), and the known_hosts files to consult are passed in by the caller.

use std::path::PathBuf;
use std::time::Duration;

/// Which authentication methods may be tried on a hop. Order is fixed: agent, key files, password, keyboard-interactive.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AuthMethods {
    pub agent: bool,
    pub key_files: bool,
    pub password: bool,
    pub keyboard_interactive: bool,
}

impl Default for AuthMethods {
    fn default() -> Self {
        AuthMethods {
            agent: true,
            key_files: true,
            password: true,
            keyboard_interactive: true,
        }
    }
}

/// One SSH server in the chain (a jump host or the target).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HopConfig {
    /// Host name or address as the user wrote it. It is also the known_hosts lookup name.
    pub host: String,
    pub port: u16,
    pub user: String,
    /// Private key files, tried in order after the agent. OpenSSH, PEM and PuTTY formats; `<path>-cert.pub` next to a key
    /// is used as its certificate.
    pub identity_files: Vec<PathBuf>,
    pub methods: AuthMethods,
}

impl HopConfig {
    pub fn new(host: impl Into<String>, port: u16, user: impl Into<String>) -> HopConfig {
        HopConfig {
            host: host.into(),
            port,
            user: user.into(),
            identity_files: Vec::new(),
            methods: AuthMethods::default(),
        }
    }

    pub fn with_identity_file(mut self, path: impl Into<PathBuf>) -> HopConfig {
        self.identity_files.push(path.into());
        self
    }

    pub fn with_methods(mut self, methods: AuthMethods) -> HopConfig {
        self.methods = methods;
        self
    }

    pub(crate) fn validate(&self) -> Result<(), String> {
        let bad_host = self.host.is_empty()
            || self.host.len() > 255
            || self.host.starts_with('-')
            || self.host.chars().any(|c| {
                c.is_whitespace() || c.is_control() || matches!(c, '/' | '\\' | ',' | '@')
            });
        if bad_host {
            return Err(format!("invalid host name {:?}", self.host));
        }
        if self.port == 0 {
            return Err("port 0".into());
        }
        if self.user.is_empty()
            || self.user.len() > 255
            || self.user.chars().any(|c| c.is_control())
        {
            return Err("invalid user name".into());
        }
        Ok(())
    }
}

/// Where the SSH agent is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AgentSource {
    /// `SSH_AUTH_SOCK` on Unix; the OpenSSH agent pipe, then Pageant, on Windows.
    Env,
    /// An explicit Unix socket path (or Windows named pipe).
    Path(PathBuf),
    /// Never contact an agent (REG-030: a disabled agent receives zero connections).
    Disabled,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Keepalive {
    /// Send a keepalive after this long without traffic from the server.
    pub interval: Duration,
    /// Close the connection after this many unanswered keepalives.
    pub max_missed: usize,
}

impl Default for Keepalive {
    fn default() -> Self {
        Keepalive {
            interval: Duration::from_secs(30),
            max_missed: 3,
        }
    }
}

/// Everything [`crate::connect`] needs.
#[derive(Debug, Clone)]
pub struct ConnectConfig {
    pub target: HopConfig,
    /// ProxyJump chain, nearest first (`-J a,b` is `[a, b]`). Each hop is reached through the previous one with
    /// `direct-tcpip`, verified against known_hosts and authenticated on its own.
    pub jumps: Vec<HopConfig>,
    /// known_hosts files consulted for every hop, in order. Nothing is written to them by connecting.
    pub known_hosts: Vec<PathBuf>,
    pub agent: AgentSource,
    /// Applies to TCP connect, to each jump channel open, and to key exchange + authentication of each hop. Time spent
    /// waiting for the broker (the user typing) does not count.
    pub timeout: Duration,
    pub keepalive: Option<Keepalive>,
    /// Messages buffered per channel before backpressure reaches the transport.
    pub channel_buffer: usize,
    /// At most this many agent identities are offered per hop (servers count each as a failed attempt).
    pub max_agent_identities: usize,
}

impl ConnectConfig {
    pub fn new(target: HopConfig, known_hosts: Vec<PathBuf>) -> ConnectConfig {
        ConnectConfig {
            target,
            jumps: Vec::new(),
            known_hosts,
            agent: AgentSource::Env,
            timeout: Duration::from_secs(15),
            keepalive: Some(Keepalive::default()),
            channel_buffer: 64,
            max_agent_identities: 5,
        }
    }

    pub fn with_jump(mut self, hop: HopConfig) -> ConnectConfig {
        self.jumps.push(hop);
        self
    }

    /// Hops in connection order: jumps first, target last.
    pub(crate) fn hops(&self) -> impl Iterator<Item = &HopConfig> {
        self.jumps.iter().chain(std::iter::once(&self.target))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn host_validation() {
        assert!(HopConfig::new("example.org", 22, "u").validate().is_ok());
        assert!(HopConfig::new("2001:db8::1", 22, "u").validate().is_ok());
        for bad in ["", "-oProxyCommand=x", "a b", "a\nb", "u@h", "a,b"] {
            assert!(HopConfig::new(bad, 22, "u").validate().is_err(), "{bad:?}");
        }
        assert!(HopConfig::new("h", 0, "u").validate().is_err());
        assert!(HopConfig::new("h", 22, "").validate().is_err());
        assert!(HopConfig::new("h", 22, "a\u{7}").validate().is_err());
    }
}
