//! `DISPLAY` parsing: which local X server a forwarded X11 connection goes to.
//!
//! Forms (Xlib's rules, the subset that makes sense for a local client):
//! - `:n[.s]`, `unix:n[.s]`, `unix/:n[.s]` → the Unix socket `/tmp/.X11-unix/X<n>` (Linux also tries the abstract name
//!   `@/tmp/.X11-unix/X<n>`); on Windows, which has no X Unix sockets, TCP `127.0.0.1:6000+n`.
//! - `host:n[.s]`, `tcp/host:n[.s]`, `[v6]:n` and `v6addr:n` → TCP `host:6000+n`.
//! - `/path/to/socket:n[.s]` (macOS launchd, XQuartz: `/private/tmp/com.apple.launchd.X/org.xquartz:0`) → the socket
//!   is the part before the last `:` (X11_R1 S4); `n` is the display number for the Xauthority lookup.
//! - `host::n` (DECnet) and anything else are refused.

use std::fmt;
use std::path::PathBuf;

/// The highest display number: 6000 + n must be a TCP port.
pub const MAX_DISPLAY: u16 = 65535 - 6000;

/// Where the local X server listens.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum XTarget {
    /// A Unix socket path. `abstract_too`: on Linux, also try the abstract socket of the same name.
    Unix { path: PathBuf, abstract_too: bool },
    /// TCP `host:port`. The host is as written in `DISPLAY` (`localhost`, an address, or a name).
    Tcp { host: String, port: u16 },
}

impl XTarget {
    /// Loopback or a local socket: the X traffic never leaves this machine.
    pub fn is_local(&self) -> bool {
        match self {
            XTarget::Unix { .. } => true,
            XTarget::Tcp { host, .. } => is_loopback_host(host),
        }
    }
}

pub(crate) fn is_loopback_host(h: &str) -> bool {
    h.eq_ignore_ascii_case("localhost")
        || h.parse::<std::net::IpAddr>()
            .is_ok_and(|ip| ip.is_loopback())
}

/// A parsed `DISPLAY`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct XDisplay {
    /// The value as given (shown in notes; never a secret).
    pub raw: String,
    pub target: XTarget,
    /// Display number (the Xauthority entry's "number").
    pub number: u16,
    /// Screen number, sent in `x11-req`.
    pub screen: u32,
}

impl fmt::Display for XDisplay {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.raw)
    }
}

/// Which socket conventions apply.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Os {
    MacOs,
    Linux,
    /// Other Unix (BSDs): Unix sockets, no abstract names.
    OtherUnix,
    Windows,
}

impl Os {
    pub const fn current() -> Os {
        if cfg!(target_os = "macos") {
            Os::MacOs
        } else if cfg!(target_os = "linux") {
            Os::Linux
        } else if cfg!(windows) {
            Os::Windows
        } else {
            Os::OtherUnix
        }
    }
}

impl XDisplay {
    /// Parses `DISPLAY` for `os`.
    pub fn parse(raw: &str, os: Os) -> Result<XDisplay, String> {
        let bad = |why: &str| Err(format!("DISPLAY {raw:?} {why}"));
        if raw.is_empty() || raw.len() > 512 || raw.chars().any(char::is_control) {
            return bad("isn't a usable value");
        }
        let Some(colon) = raw.rfind(':') else {
            return bad("has no display number");
        };
        let (head, tail) = (&raw[..colon], &raw[colon + 1..]);
        let (num, screen) = match tail.split_once('.') {
            Some((n, s)) => (n, Some(s)),
            None => (tail, None),
        };
        let digits =
            |s: &str| !s.is_empty() && s.len() <= 5 && s.bytes().all(|b| b.is_ascii_digit());
        if !digits(num) || screen.is_some_and(|s| !digits(s)) {
            return bad("has no valid display number");
        }
        let number: u32 = num
            .parse()
            .map_err(|_| format!("DISPLAY {raw:?}: bad number"))?;
        if number > u32::from(MAX_DISPLAY) {
            return bad("has a display number that is too large");
        }
        let number = number as u16;
        let screen: u32 = screen
            .map_or(Ok(0), str::parse)
            .map_err(|_| format!("DISPLAY {raw:?}: bad screen"))?;
        let tcp = |host: &str| XTarget::Tcp {
            host: host.to_string(),
            port: 6000 + number,
        };
        let local = || match os {
            Os::Windows => tcp("127.0.0.1"),
            _ => XTarget::Unix {
                path: PathBuf::from(format!("/tmp/.X11-unix/X{number}")),
                abstract_too: os == Os::Linux,
            },
        };
        let target = if head.starts_with('/') {
            if os == Os::Windows {
                return bad("names a Unix socket, which Windows doesn't have");
            }
            // XQuartz's socket file is literally `…/org.xquartz:0`: the path up to and including the number.
            XTarget::Unix {
                path: PathBuf::from(format!("{head}:{num}")),
                abstract_too: false,
            }
        } else if head.ends_with(':') && !head.starts_with('[') && head.matches(':').count() == 1 {
            return bad("is a DECnet display, which isn't supported");
        } else {
            let (proto, host) = match head.split_once('/') {
                Some((p, h)) => (Some(p), h),
                None => (None, head),
            };
            let host = host
                .strip_prefix('[')
                .and_then(|h| h.strip_suffix(']'))
                .unwrap_or(host);
            match proto {
                Some("unix") | None if host.is_empty() || host == "unix" => local(),
                Some("unix") => return bad("has a host with the unix protocol"),
                Some("tcp" | "inet" | "inet6") | None => {
                    if host.is_empty() {
                        tcp("127.0.0.1")
                    } else if host.starts_with('-')
                        || host.len() > 255
                        || !host.chars().all(|c| {
                            c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_' | ':')
                        })
                    {
                        return bad("has an invalid host name");
                    } else {
                        tcp(host)
                    }
                }
                Some(_) => return bad("uses an unknown protocol"),
            }
        };
        Ok(XDisplay {
            raw: raw.to_string(),
            target,
            number,
            screen,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn unix(p: &str, abs: bool) -> XTarget {
        XTarget::Unix {
            path: p.into(),
            abstract_too: abs,
        }
    }
    fn tcp(h: &str, port: u16) -> XTarget {
        XTarget::Tcp {
            host: h.into(),
            port,
        }
    }

    #[test]
    fn local_forms() {
        for raw in [":0", "unix:0", "unix/:0", ":0.0"] {
            let d = XDisplay::parse(raw, Os::Linux).unwrap();
            assert_eq!(d.target, unix("/tmp/.X11-unix/X0", true), "{raw}");
            assert_eq!(d.number, 0);
        }
        let d = XDisplay::parse(":12.3", Os::MacOs).unwrap();
        assert_eq!(d.target, unix("/tmp/.X11-unix/X12", false));
        assert_eq!((d.number, d.screen), (12, 3));
        let d = XDisplay::parse(":1", Os::Windows).unwrap();
        assert_eq!(d.target, tcp("127.0.0.1", 6001));
    }

    #[test]
    fn tcp_forms() {
        let d = XDisplay::parse("localhost:10.0", Os::Linux).unwrap();
        assert_eq!(d.target, tcp("localhost", 6010));
        assert!(d.target.is_local());
        assert_eq!(
            XDisplay::parse("tcp/host.example:2", Os::Linux)
                .unwrap()
                .target,
            tcp("host.example", 6002)
        );
        assert!(
            !XDisplay::parse("host.example:2", Os::Linux)
                .unwrap()
                .target
                .is_local()
        );
        assert_eq!(
            XDisplay::parse("::1:0", Os::Linux).unwrap().target,
            tcp("::1", 6000)
        );
        assert_eq!(
            XDisplay::parse("[::1]:0", Os::Linux).unwrap().target,
            tcp("::1", 6000)
        );
        assert!(
            XDisplay::parse("::1:0", Os::Linux)
                .unwrap()
                .target
                .is_local()
        );
        assert_eq!(
            XDisplay::parse("localhost:0.0", Os::Windows)
                .unwrap()
                .target,
            tcp("localhost", 6000)
        );
        assert_eq!(
            XDisplay::parse("tcp/:0", Os::Linux).unwrap().target,
            tcp("127.0.0.1", 6000)
        );
    }

    #[test]
    fn launchd_socket_path() {
        let raw = "/private/tmp/com.apple.launchd.AbC123/org.xquartz:0";
        let d = XDisplay::parse(raw, Os::MacOs).unwrap();
        assert_eq!(d.target, unix(raw, false));
        assert_eq!((d.number, d.screen), (0, 0));
        let d = XDisplay::parse("/tmp/launch-x/org.macosforge.xquartz:0.1", Os::MacOs).unwrap();
        assert_eq!(
            d.target,
            unix("/tmp/launch-x/org.macosforge.xquartz:0", false)
        );
        assert_eq!(d.screen, 1);
        assert!(XDisplay::parse(raw, Os::Windows).is_err());
    }

    #[test]
    fn refused() {
        for raw in [
            "",
            "0",
            ":",
            ":x",
            ":0.",
            ":0.x",
            "host::0",
            ":59536",
            ":999999",
            "-oops:0",
            "a b:0",
            "unix/h:0",
            "decnet/x:0",
            ":0\n",
            "h;rm:0",
        ] {
            assert!(XDisplay::parse(raw, Os::Linux).is_err(), "{raw:?}");
        }
        assert!(XDisplay::parse(":59535", Os::Linux).is_ok());
    }
}
