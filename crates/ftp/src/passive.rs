//! Passive data-connection address (FTP_COMMANDER_R1 B3).
//!
//! A PASV reply carries an IP and a port. Connecting to the IP as given lets a hostile or compromised server make
//! the client open connections to hosts inside the user's network (the passive form of the bounce attack), and it
//! is also what breaks behind NAT. So: `EPSV` first (port only); with `PASV` the reported IP is **ignored** and the
//! control connection's peer address is used. Using the reported address is a per-session opt-in
//! ([`crate::Config::use_pasv_address`], off by default). An IPv6 control connection uses `EPSV` only. There is no
//! active mode.

use crate::error::Error;
use crate::reply::Reply;
use std::net::{Ipv4Addr, SocketAddr, SocketAddrV4};

/// `229 Entering Extended Passive Mode (|||6446|)` (RFC 2428 §3): the port.
pub fn parse_epsv(reply: &Reply) -> Result<u16, Error> {
    let bad = Error::Protocol("malformed EPSV reply");
    let text = reply.first_line();
    let open = text
        .iter()
        .position(|&b| b == b'(')
        .ok_or(Error::Protocol("malformed EPSV reply"))?;
    let rest = &text[open + 1..];
    let d = *rest
        .first()
        .ok_or(Error::Protocol("malformed EPSV reply"))?;
    if !(33..=126).contains(&d) || d.is_ascii_digit() {
        return Err(bad);
    }
    // <d><d><d><port><d>)
    if rest.len() < 6 || rest[1] != d || rest[2] != d {
        return Err(bad);
    }
    let after = &rest[3..];
    let end = after
        .iter()
        .position(|&b| b == d)
        .ok_or(Error::Protocol("malformed EPSV reply"))?;
    if after.get(end + 1) != Some(&b')') {
        return Err(bad);
    }
    parse_port(&after[..end]).ok_or(bad)
}

fn parse_port(digits: &[u8]) -> Option<u16> {
    if digits.is_empty() || digits.len() > 5 || !digits.iter().all(u8::is_ascii_digit) {
        return None;
    }
    let p: u32 = std::str::from_utf8(digits).ok()?.parse().ok()?;
    (1..=65535).contains(&p).then_some(p as u16)
}

/// `227 Entering Passive Mode (h1,h2,h3,h4,p1,p2)`: the reported address. Parentheses are optional (some servers
/// omit them), so the first run of six comma-separated numbers counts.
pub fn parse_pasv(reply: &Reply) -> Result<SocketAddrV4, Error> {
    let text = reply.first_line();
    let mut i = 0;
    while i < text.len() {
        if text[i].is_ascii_digit()
            && (i == 0 || !text[i - 1].is_ascii_digit())
            && let Some(addr) = six_numbers(&text[i..])
        {
            return Ok(addr);
        }
        i += 1;
    }
    Err(Error::Protocol("malformed PASV reply"))
}

fn six_numbers(s: &[u8]) -> Option<SocketAddrV4> {
    let mut nums = [0u16; 6];
    let mut pos = 0;
    for (k, n) in nums.iter_mut().enumerate() {
        let start = pos;
        while pos < s.len() && s[pos].is_ascii_digit() && pos - start < 3 {
            pos += 1;
        }
        if pos == start || (pos < s.len() && s[pos].is_ascii_digit()) {
            return None;
        }
        *n = std::str::from_utf8(&s[start..pos]).ok()?.parse().ok()?;
        if *n > 255 {
            return None;
        }
        if k < 5 {
            if s.get(pos) != Some(&b',') {
                return None;
            }
            pos += 1;
        }
    }
    let port = nums[4] * 256 + nums[5];
    if port == 0 {
        return None;
    }
    let ip = Ipv4Addr::new(nums[0] as u8, nums[1] as u8, nums[2] as u8, nums[3] as u8);
    Some(SocketAddrV4::new(ip, port))
}

/// Where to open the data connection for a PASV reply: the control peer's IP with the reported port, unless the
/// session opted in to the reported address.
pub fn pasv_target(
    control_peer: SocketAddr,
    reported: SocketAddrV4,
    use_reported: bool,
) -> SocketAddr {
    if use_reported {
        SocketAddr::V4(reported)
    } else {
        SocketAddr::new(control_peer.ip(), reported.port())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::reply::ReplyParser;

    fn reply(s: &str) -> Reply {
        ReplyParser::default().push(s.as_bytes()).unwrap().unwrap()
    }

    #[test]
    fn epsv() {
        assert_eq!(
            parse_epsv(&reply("229 Entering Extended Passive Mode (|||6446|)")).unwrap(),
            6446
        );
        assert_eq!(parse_epsv(&reply("229 ok (!!!21!)")).unwrap(), 21);
        for bad in [
            "229 Entering Extended Passive Mode |||6446|",
            "229 (|||0|)",
            "229 (|||65536|)",
            "229 (||1|6446|)",
            "229 (|||6446)",
            "229 (|||64a6|)",
            "229 (111161)",
            "229 (|||6446|",
        ] {
            assert!(parse_epsv(&reply(bad)).is_err(), "{bad}");
        }
    }

    #[test]
    fn pasv() {
        let a = parse_pasv(&reply("227 Entering Passive Mode (192,0,2,7,195,80).")).unwrap();
        assert_eq!(
            a,
            SocketAddrV4::new(Ipv4Addr::new(192, 0, 2, 7), 195 * 256 + 80)
        );
        let a = parse_pasv(&reply("227 =10,0,0,1,4,1")).unwrap();
        assert_eq!(a.port(), 1025);
        // Leading text with digits that don't form six numbers.
        let a = parse_pasv(&reply("227 Mode 2 on (198,51,100,1,0,21)")).unwrap();
        assert_eq!(a.port(), 21);
        for bad in [
            "227 (256,0,0,1,0,21)",
            "227 (1,2,3,4,5)",
            "227 nothing",
            "227 (1,2,3,4,0,0)",
            "227 (1,2,3,4,1000,1)",
        ] {
            assert!(parse_pasv(&reply(bad)).is_err(), "{bad}");
        }
    }

    #[test]
    fn reported_ip_is_ignored_unless_opted_in() {
        let peer: SocketAddr = "198.51.100.20:21".parse().unwrap();
        let reported = SocketAddrV4::new(Ipv4Addr::new(10, 0, 0, 5), 50_000);
        assert_eq!(
            pasv_target(peer, reported, false),
            "198.51.100.20:50000".parse::<SocketAddr>().unwrap()
        );
        assert_eq!(
            pasv_target(peer, reported, true),
            "10.0.0.5:50000".parse::<SocketAddr>().unwrap()
        );
    }
}
