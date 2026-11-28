//! Input validation. Everything a user types is checked here before it reaches a socket or a child process's argv;
//! nothing is ever passed to a shell. Same rules as the quick-connect box (`apps/desktop/src/connect.rs`), stricter
//! where a tool needs it (no option-looking values, no `:` outside an IPv6 literal).

use std::net::{IpAddr, Ipv4Addr};

/// A validated target: a hostname or an IP literal (IPv6 brackets removed, an optional `%zone` kept).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Target {
    text: String,
    ip: Option<IpAddr>,
}

impl Target {
    /// The form handed to the system tools and the resolver.
    pub fn as_str(&self) -> &str {
        &self.text
    }

    /// The literal address, when the user typed one.
    pub fn ip(&self) -> Option<IpAddr> {
        self.ip
    }

    /// True for an IPv6 literal (with or without a zone).
    pub fn is_ipv6(&self) -> bool {
        matches!(self.ip, Some(IpAddr::V6(_))) || (self.ip.is_none() && self.text.contains(':'))
    }
}

impl std::fmt::Display for Target {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.text)
    }
}

/// Parses a host name or IP address typed by the user.
pub fn target(input: &str) -> Result<Target, String> {
    let t = input.trim();
    if t.is_empty() {
        return Err("Enter a host name or an IP address.".into());
    }
    if t.len() > 253 {
        return Err("That name is too long (253 characters at most).".into());
    }
    if t.starts_with('-') {
        return Err("A host can't start with \u{2018}-\u{2019}.".into());
    }
    let bare = t
        .strip_prefix('[')
        .and_then(|r| r.strip_suffix(']'))
        .unwrap_or(t);
    if let Ok(ip) = bare.parse::<IpAddr>() {
        return Ok(Target {
            text: bare.to_string(),
            ip: Some(ip),
        });
    }
    // IPv6 with a zone (fe80::1%en0): the address part must parse, the zone is a short interface name.
    if let Some((addr, zone)) = bare.split_once('%') {
        if let Ok(ip @ IpAddr::V6(_)) = addr.parse::<IpAddr>()
            && !zone.is_empty()
            && zone.len() <= 32
            && zone
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
        {
            return Ok(Target {
                text: bare.to_string(),
                ip: Some(ip),
            });
        }
        return Err("That isn't a valid IPv6 address with a zone (e.g. fe80::1%en0).".into());
    }
    if bare.contains(':') {
        return Err(
            "That isn't a valid IP address. For a port, use the Port check tool's Ports field."
                .into(),
        );
    }
    let ok_label = |l: &str| {
        !l.is_empty()
            && l.len() <= 63
            && !l.starts_with('-')
            && l.chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'))
    };
    let name = bare.strip_suffix('.').unwrap_or(bare);
    if name.split('.').all(ok_label) {
        Ok(Target {
            text: bare.to_string(),
            ip: None,
        })
    } else {
        Err("Use letters, digits, \u{2018}-\u{2019}, \u{2018}_\u{2019} and dots (e.g. switch01.lab.example or 192.0.2.10).".into())
    }
}

/// Most ports one port check may test.
pub const MAX_PORTS: usize = 64;

/// Parses a port list such as `22,80,443,3389,8000-8010` (spaces allowed, duplicates dropped, order kept).
pub fn ports(input: &str) -> Result<Vec<u16>, String> {
    let mut out: Vec<u16> = Vec::new();
    let one = |s: &str| -> Result<u16, String> {
        match s.trim().parse::<u32>() {
            Ok(n @ 1..=65535) => Ok(n as u16),
            Ok(_) => Err(format!(
                "Port {} is out of range (1\u{2013}65535).",
                s.trim()
            )),
            Err(_) => Err(format!("\u{201c}{}\u{201d} isn't a port number.", s.trim())),
        }
    };
    for part in input
        .split([',', ' ', ';'])
        .filter(|p| !p.trim().is_empty())
    {
        let (lo, hi) = match part.split_once('-') {
            Some((a, b)) => (one(a)?, one(b)?),
            None => {
                let p = one(part)?;
                (p, p)
            }
        };
        if lo > hi {
            return Err(format!("The range {lo}-{hi} runs backwards."));
        }
        if usize::from(hi - lo) >= MAX_PORTS {
            return Err(format!(
                "At most {MAX_PORTS} ports per check: this is a reachability test, not a port scanner."
            ));
        }
        for p in lo..=hi {
            if !out.contains(&p) {
                out.push(p);
                if out.len() > MAX_PORTS {
                    return Err(format!(
                        "At most {MAX_PORTS} ports per check: this is a reachability test, not a port scanner."
                    ));
                }
            }
        }
    }
    if out.is_empty() {
        return Err("Enter one or more ports, e.g. 22,443 or 8000-8010.".into());
    }
    Ok(out)
}

/// A MAC address for Wake-on-LAN.
pub type Mac = [u8; 6];

/// Parses `aa:bb:cc:dd:ee:ff`, `aa-bb-cc-dd-ee-ff`, Cisco `aabb.ccdd.eeff`, or 12 bare hex digits.
pub fn mac(input: &str) -> Result<Mac, String> {
    let t = input.trim();
    let bad = || {
        Err(
            "Enter a MAC address such as 00:11:22:33:44:55, 00-11-22-33-44-55 or 0011.2233.4455."
                .to_string(),
        )
    };
    let hex: String = if t.contains(':') || t.contains('-') {
        let groups: Vec<&str> = t.split([':', '-']).collect();
        if groups.len() != 6 || groups.iter().any(|g| g.len() != 2) {
            return bad();
        }
        groups.concat()
    } else if t.contains('.') {
        let groups: Vec<&str> = t.split('.').collect();
        if groups.len() != 3 || groups.iter().any(|g| g.len() != 4) {
            return bad();
        }
        groups.concat()
    } else {
        t.to_string()
    };
    if hex.len() != 12 || !hex.chars().all(|c| c.is_ascii_hexdigit()) {
        return bad();
    }
    let mut m = [0u8; 6];
    for (i, b) in m.iter_mut().enumerate() {
        *b = u8::from_str_radix(&hex[i * 2..i * 2 + 2], 16).map_err(|e| e.to_string())?;
    }
    Ok(m)
}

/// Parses the Wake-on-LAN destination: empty = 255.255.255.255, else an IPv4 broadcast address.
pub fn broadcast(input: &str) -> Result<Ipv4Addr, String> {
    let t = input.trim();
    if t.is_empty() {
        return Ok(Ipv4Addr::BROADCAST);
    }
    t.parse::<Ipv4Addr>().map_err(|_| {
        "Enter an IPv4 broadcast address such as 192.0.2.255 (empty = 255.255.255.255).".into()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn targets() {
        for ok in [
            "192.0.2.10",
            "2001:db8::1",
            "[2001:db8::1]",
            "fe80::1%en0",
            "switch01.lab.example",
            "core_sw-1",
            "host.example.",
        ] {
            assert!(target(ok).is_ok(), "{ok}");
        }
        assert_eq!(target("[2001:db8::1]").unwrap().as_str(), "2001:db8::1");
        assert!(target("2001:db8::1").unwrap().is_ipv6());
        assert!(!target("192.0.2.1").unwrap().is_ipv6());
        for bad in [
            "",
            "   ",
            "-c1",
            "--help",
            "host;rm -rf /",
            "a b",
            "$(id)",
            "`id`",
            "host:22",
            "user@host",
            "a..b",
            "-x.example",
            "fe80::1%",
            "fe80::1%en0;x",
            "\u{0}",
            "h\u{fffd}st",
        ] {
            assert!(target(bad).is_err(), "{bad:?}");
        }
        assert!(target(&"a".repeat(254)).is_err());
    }

    #[test]
    fn port_lists() {
        assert_eq!(
            ports("22,80,443,3389,8000-8010").unwrap(),
            [
                22, 80, 443, 3389, 8000, 8001, 8002, 8003, 8004, 8005, 8006, 8007, 8008, 8009, 8010
            ]
        );
        assert_eq!(ports(" 22 , 22 ,80 ").unwrap(), [22, 80]);
        assert_eq!(ports("1-64").unwrap().len(), 64);
        assert!(ports("1-65").is_err());
        assert!(ports("1-40,100-130").is_err());
        assert!(ports("0").is_err());
        assert!(ports("65536").is_err());
        assert!(ports("90-80").is_err());
        assert!(ports("http").is_err());
        assert!(ports("").is_err());
        assert!(ports("1-65535").is_err());
        assert_eq!(ports("65535").unwrap(), [65535]);
    }

    #[test]
    fn macs() {
        let want = [0x00, 0x11, 0x22, 0xaa, 0xbb, 0xcc];
        for ok in [
            "00:11:22:aa:bb:cc",
            "00-11-22-AA-BB-CC",
            "0011.22aa.bbcc",
            "001122AABBCC",
            " 00:11:22:aa:bb:cc ",
        ] {
            assert_eq!(mac(ok).unwrap(), want, "{ok}");
        }
        for bad in [
            "",
            "00:11:22:aa:bb",
            "00:11:22:aa:bb:cc:dd",
            "0:11:22:aa:bb:cc",
            "00:11:22:aa:bb:gg",
            "0011.22aa.bbc",
            "00112233445",
            "00:11-22:aa:bb:cc:dd",
        ] {
            assert!(mac(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn broadcasts() {
        assert_eq!(broadcast("").unwrap(), Ipv4Addr::BROADCAST);
        assert_eq!(
            broadcast("192.0.2.255").unwrap(),
            Ipv4Addr::new(192, 0, 2, 255)
        );
        assert!(broadcast("2001:db8::ff").is_err());
        assert!(broadcast("host.example").is_err());
    }
}
