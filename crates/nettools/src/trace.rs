//! Traceroute through the system tool: `traceroute`/`traceroute6` (macOS), `traceroute` or `tracepath` (Linux),
//! `tracert` (Windows). Structured arguments only; hop lines are parsed as they stream.

use crate::Os;
use crate::ping::Invocation;
use crate::validate::Target;
use std::net::IpAddr;

/// Most hops (TTL) probed.
pub const MAX_HOPS: u8 = 30;
/// Probes per hop (`tracert` always sends 3).
pub const PROBES: u8 = 3;
/// Seconds to wait for each probe.
pub const WAIT_S: u8 = 2;
/// Most round-trip times kept for one hop line.
const MAX_RTTS: usize = 8;

/// Hard limit for one run: every probe of every hop timing out, plus slack.
pub fn time_limit() -> std::time::Duration {
    std::time::Duration::from_secs(u64::from(MAX_HOPS) * u64::from(PROBES) * u64::from(WAIT_S) + 20)
}

/// Which output format a command produces.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    /// BSD/Linux `traceroute`, `traceroute6`.
    Traceroute,
    /// Linux iputils `tracepath` (the fallback when `traceroute` isn't installed).
    Tracepath,
    /// Windows `tracert`.
    Tracert,
}

/// The command for `os`, its output format, or `None` when no traceroute tool is installed (Linux).
pub fn command(os: Os, target: &Target, resolve_names: bool) -> Option<(Invocation, Format)> {
    let t = target.as_str().to_string();
    let hops = MAX_HOPS.to_string();
    let unix_args = |numeric: bool| {
        let mut a = Vec::new();
        if numeric {
            a.push("-n".to_string());
        }
        a.extend([
            "-m".into(),
            hops.clone(),
            "-q".into(),
            PROBES.to_string(),
            "-w".into(),
            WAIT_S.to_string(),
            "--".into(),
            t.clone(),
        ]);
        a
    };
    match os {
        Os::Mac => {
            let (prog, fallback) = if target.is_ipv6() {
                ("/usr/sbin/traceroute6", "traceroute6")
            } else {
                ("/usr/sbin/traceroute", "traceroute")
            };
            Some((
                Invocation {
                    program: crate::find_program(&[prog], fallback),
                    args: unix_args(!resolve_names),
                    c_locale: true,
                },
                Format::Traceroute,
            ))
        }
        Os::Linux => {
            let tr = [
                "/usr/bin/traceroute",
                "/usr/sbin/traceroute",
                "/bin/traceroute",
            ];
            if let Some(p) = tr.iter().find(|p| std::path::Path::new(p).is_file()) {
                return Some((
                    Invocation {
                        program: (*p).to_string(),
                        args: unix_args(!resolve_names),
                        c_locale: true,
                    },
                    Format::Traceroute,
                ));
            }
            let tp = [
                "/usr/bin/tracepath",
                "/usr/sbin/tracepath",
                "/bin/tracepath",
                "/sbin/tracepath",
            ];
            let p = tp.iter().find(|p| std::path::Path::new(p).is_file())?;
            let mut args = Vec::new();
            if !resolve_names {
                args.push("-n".to_string());
            }
            args.extend(["-m".into(), hops, "--".into(), t]);
            Some((
                Invocation {
                    program: (*p).to_string(),
                    args,
                    c_locale: true,
                },
                Format::Tracepath,
            ))
        }
        Os::Windows => {
            let mut args = Vec::new();
            if !resolve_names {
                args.push("-d".to_string());
            }
            args.extend([
                "-h".into(),
                hops,
                "-w".into(),
                (u32::from(WAIT_S) * 1000).to_string(),
                t,
            ]);
            Some((
                Invocation {
                    program: crate::system32("TRACERT.EXE"),
                    args,
                    c_locale: false,
                },
                Format::Tracert,
            ))
        }
    }
}

/// One hop line.
#[derive(Debug, Clone, PartialEq)]
pub struct Hop {
    /// `None` for a continuation line (another router answered for the previous hop number).
    pub hop: Option<u8>,
    pub host: Option<String>,
    pub ip: Option<IpAddr>,
    /// One entry per probe: `None` = no answer (`*`).
    pub rtts: Vec<Option<f64>>,
    /// ICMP annotations such as `!H` (host unreachable) or `!N`.
    pub note: Option<String>,
}

impl Hop {
    /// True when nothing answered on this line.
    pub fn silent(&self) -> bool {
        self.ip.is_none() && self.host.is_none()
    }
}

fn ms_value(tok: &str) -> Option<f64> {
    tok.strip_suffix("ms")
        .unwrap_or(tok)
        .parse::<f64>()
        .ok()
        .filter(|v| v.is_finite() && *v >= 0.0)
}

fn paren_ip(tok: &str) -> Option<IpAddr> {
    tok.strip_prefix('(')?.strip_suffix(')')?.parse().ok()
}

/// Parses one output line; `None` for headers, footers and anything unrecognised.
pub fn parse(format: Format, line: &str) -> Option<Hop> {
    match format {
        Format::Traceroute => traceroute(line),
        Format::Tracepath => tracepath(line),
        Format::Tracert => tracert(line),
    }
}

fn traceroute(line: &str) -> Option<Hop> {
    let mut toks = line.split_whitespace().peekable();
    let first = *toks.peek()?;
    let hop = match first.parse::<u8>() {
        Ok(n) => {
            toks.next();
            Some(n)
        }
        // A continuation line is indented and starts with an address or a name.
        Err(_) if line.starts_with(char::is_whitespace) => None,
        Err(_) => return None,
    };
    let mut h = Hop {
        hop,
        host: None,
        ip: None,
        rtts: Vec::new(),
        note: None,
    };
    while let Some(tok) = toks.next() {
        if tok == "*" {
            h.rtts.push(None);
        } else if tok.starts_with('!') {
            h.note.get_or_insert_with(|| tok.to_string());
        } else if let Some(ip) = paren_ip(tok) {
            h.ip.get_or_insert(ip);
        } else if let Some(v) = ms_value(tok) {
            if toks.peek() == Some(&"ms") {
                toks.next();
                h.rtts.push(Some(v));
            } else if tok.ends_with("ms") {
                h.rtts.push(Some(v));
            }
        } else if h.host.is_none() && h.ip.is_none() {
            match tok.parse::<IpAddr>() {
                Ok(ip) => h.ip = Some(ip),
                Err(_) => h.host = Some(tok.to_string()),
            }
        }
        // Later names/addresses on the same line (Linux prints every responder) are not kept.
        if h.rtts.len() > MAX_RTTS {
            h.rtts.truncate(MAX_RTTS);
            break;
        }
    }
    // A silent continuation line, or a hop line with nothing on it, carries no information.
    if h.silent() && (h.hop.is_none() || h.rtts.is_empty()) {
        return None;
    }
    Some(h)
}

fn tracepath(line: &str) -> Option<Hop> {
    let mut toks = line.split_whitespace();
    let first = toks.next()?;
    // "1:" or "1?:" (the "?" marks a hop whose TTL was guessed).
    let n = first.strip_suffix(':')?.trim_end_matches('?');
    let hop = n.parse::<u8>().ok()?;
    let rest: Vec<&str> = toks.collect();
    if rest.first() == Some(&"[LOCALHOST]") {
        return None;
    }
    let mut h = Hop {
        hop: Some(hop),
        host: None,
        ip: None,
        rtts: Vec::new(),
        note: None,
    };
    if rest.starts_with(&["no", "reply"]) {
        h.rtts.push(None);
        return Some(h);
    }
    let mut it = rest.iter().peekable();
    while let Some(tok) = it.next() {
        match *tok {
            "pmtu" | "asymm" | "reached" | "back" => {
                if matches!(*tok, "pmtu" | "asymm" | "back") {
                    it.next();
                }
            }
            t if t.ends_with("ms") && ms_value(t).is_some() => h.rtts.push(ms_value(t)),
            t if paren_ip(t).is_some() => h.ip = paren_ip(t),
            t if h.host.is_none() && h.ip.is_none() => match t.parse::<IpAddr>() {
                Ok(ip) => h.ip = Some(ip),
                Err(_) => h.host = Some(t.to_string()),
            },
            _ => {}
        }
    }
    (!h.silent() || !h.rtts.is_empty()).then_some(h)
}

fn tracert(line: &str) -> Option<Hop> {
    let mut toks = line.split_whitespace().peekable();
    let hop = toks.next()?.parse::<u8>().ok()?;
    let mut h = Hop {
        hop: Some(hop),
        host: None,
        ip: None,
        rtts: Vec::new(),
        note: None,
    };
    // Exactly three probe columns: "*", "<1 ms" or "12 ms" (the unit is localized: ms, мс …).
    while h.rtts.len() < usize::from(PROBES) {
        let tok = *toks.peek()?;
        if tok == "*" {
            toks.next();
            h.rtts.push(None);
            continue;
        }
        let (num, below) = match tok.strip_prefix('<') {
            Some(n) => (n, true),
            None => (tok, false),
        };
        let digits = num.trim_end_matches(|c: char| !c.is_ascii_digit());
        let Ok(v) = digits.parse::<f64>() else {
            break;
        };
        toks.next();
        // The unit is a separate short token unless glued on ("<1ms").
        if digits.len() == num.len()
            && toks.peek().is_some_and(|u| {
                !u.starts_with(|c: char| c.is_ascii_digit() || c == '*' || c == '<')
                    && u.chars().count() <= 4
            })
        {
            toks.next();
        }
        h.rtts.push(Some(if below { v.min(1.0) } else { v }));
    }
    let rest: Vec<&str> = toks.collect();
    let rest = rest.join(" ");
    let rest = rest.trim();
    if let (Some(open), Some(close)) = (rest.rfind('['), rest.rfind(']'))
        && open < close
    {
        h.ip = rest[open + 1..close].parse().ok();
        let name = rest[..open].trim();
        if !name.is_empty() {
            h.host = Some(name.to_string());
        }
    } else if let Ok(ip) = rest.trim_end_matches('.').parse::<IpAddr>() {
        h.ip = Some(ip);
    } else if h.rtts.iter().any(Option::is_some) && !rest.is_empty() && !rest.contains('\u{fffd}') {
        h.host = Some(rest.to_string());
    } else if !rest.is_empty() && !rest.contains('\u{fffd}') && h.rtts.iter().all(Option::is_none) {
        // "Request timed out." / "Destination host unreachable." in the display language.
        h.note = Some(rest.to_string());
    }
    Some(h)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hops(format: Format, text: &str) -> Vec<Hop> {
        text.lines().filter_map(|l| parse(format, l)).collect()
    }

    fn ip(s: &str) -> Option<IpAddr> {
        Some(s.parse().unwrap())
    }

    #[test]
    fn macos_numeric() {
        let text = "traceroute to 203.0.113.5 (203.0.113.5), 30 hops max, 40 byte packets
 1  192.0.2.1  2.123 ms  1.456 ms  1.234 ms
 2  * * *
 3  198.51.100.1  10.100 ms *  9.800 ms
 4  198.51.100.9  11.000 ms !H
    198.51.100.10  12.000 ms  11.500 ms
 5  203.0.113.5  20.1 ms  19.9 ms  20.0 ms
";
        let h = hops(Format::Traceroute, text);
        assert_eq!(h.len(), 6);
        assert_eq!(h[0].hop, Some(1));
        assert_eq!(h[0].ip, ip("192.0.2.1"));
        assert_eq!(h[0].rtts, [Some(2.123), Some(1.456), Some(1.234)]);
        assert_eq!(
            (h[1].hop, h[1].rtts.clone()),
            (Some(2), vec![None, None, None])
        );
        assert!(h[1].silent());
        assert_eq!(h[2].rtts, [Some(10.1), None, Some(9.8)]);
        assert_eq!(h[3].note.as_deref(), Some("!H"));
        assert_eq!(h[4].hop, None);
        assert_eq!(h[4].ip, ip("198.51.100.10"));
        assert_eq!(h[4].rtts.len(), 2);
        assert_eq!(h[5].ip, ip("203.0.113.5"));
    }

    #[test]
    fn linux_with_names_and_several_responders() {
        let text = "traceroute to host.example (203.0.113.5), 30 hops max, 60 byte packets
 1  _gateway (192.0.2.1)  0.412 ms  0.391 ms  0.375 ms
 2  edge.example (198.51.100.1)  5.1 ms core.example (198.51.100.2)  5.3 ms  5.2 ms
 3  * * *
 4  2001:db8::1  9.0 ms  9.1 ms  9.2 ms
";
        let h = hops(Format::Traceroute, text);
        assert_eq!(h.len(), 4);
        assert_eq!(h[0].host.as_deref(), Some("_gateway"));
        assert_eq!(h[0].ip, ip("192.0.2.1"));
        assert_eq!(h[1].host.as_deref(), Some("edge.example"));
        assert_eq!(h[1].ip, ip("198.51.100.1"));
        assert_eq!(h[1].rtts, [Some(5.1), Some(5.3), Some(5.2)]);
        assert!(h[2].silent());
        assert_eq!(h[3].ip, ip("2001:db8::1"));
    }

    #[test]
    fn tracepath_output() {
        let text = " 1?: [LOCALHOST]                      pmtu 1500
 1:  192.0.2.1                                             0.484ms
 1:  192.0.2.1                                             0.401ms
 2:  no reply
 3:  203.0.113.5                                          10.120ms reached
     Resume: pmtu 1500 hops 3 back 3
";
        let h = hops(Format::Tracepath, text);
        assert_eq!(h.len(), 4);
        assert_eq!(
            (h[0].hop, h[0].ip, h[0].rtts.clone()),
            (Some(1), ip("192.0.2.1"), vec![Some(0.484)])
        );
        assert_eq!((h[2].hop, h[2].rtts.clone()), (Some(2), vec![None]));
        assert_eq!(
            (h[3].ip, h[3].rtts.clone()),
            (ip("203.0.113.5"), vec![Some(10.12)])
        );
    }

    #[test]
    fn windows_english() {
        let text = "
Tracing route to host.example [203.0.113.5]
over a maximum of 30 hops:

  1    <1 ms    <1 ms    <1 ms  192.0.2.1
  2     5 ms     4 ms     4 ms  198.51.100.1
  3     *        *        *     Request timed out.
  4    10 ms     *       11 ms  host.example [203.0.113.5]

Trace complete.
";
        let h = hops(Format::Tracert, text);
        assert_eq!(h.len(), 4);
        assert_eq!(h[0].rtts, [Some(1.0), Some(1.0), Some(1.0)]);
        assert_eq!(h[0].ip, ip("192.0.2.1"));
        assert_eq!(h[1].rtts, [Some(5.0), Some(4.0), Some(4.0)]);
        assert_eq!(h[2].rtts, [None, None, None]);
        assert!(h[2].silent());
        assert_eq!(h[2].note.as_deref(), Some("Request timed out."));
        assert_eq!(h[3].rtts, [Some(10.0), None, Some(11.0)]);
        assert_eq!(h[3].host.as_deref(), Some("host.example"));
        assert_eq!(h[3].ip, ip("203.0.113.5"));
    }

    #[test]
    fn windows_german_and_russian() {
        let de = "
Routenverfolgung zu 203.0.113.5 \u{fffd}ber maximal 30 Hops

  1    <1 ms    <1 ms    <1 ms  192.0.2.1
  2     *        *        *     Zeit\u{fffd}berschreitung der Anforderung.
  3    12 ms    13 ms    12 ms  203.0.113.5

Ablaufverfolgung beendet.
";
        let h = hops(Format::Tracert, de);
        assert_eq!(h.len(), 3);
        assert!(h[1].silent() && h[1].note.is_none());
        assert_eq!(h[2].ip, ip("203.0.113.5"));
        // cp866 Russian decoded as UTF-8: the unit "мс" is garbage, the numbers and the address survive.
        let ru =
            "  1     2 \u{fffd}\u{fffd}     1 \u{fffd}\u{fffd}    <1 \u{fffd}\u{fffd}  192.0.2.1\n";
        let h = hops(Format::Tracert, ru);
        assert_eq!(h[0].rtts, [Some(2.0), Some(1.0), Some(1.0)]);
        assert_eq!(h[0].ip, ip("192.0.2.1"));
    }

    #[test]
    fn command_lines_per_os() {
        let t = crate::validate::target("203.0.113.5").unwrap();
        let (mac, f) = command(Os::Mac, &t, false).unwrap();
        assert_eq!(f, Format::Traceroute);
        assert!(mac.program.ends_with("traceroute"));
        assert_eq!(
            mac.args,
            ["-n", "-m", "30", "-q", "3", "-w", "2", "--", "203.0.113.5"]
        );
        let t6 = crate::validate::target("2001:db8::1").unwrap();
        assert!(
            command(Os::Mac, &t6, true)
                .unwrap()
                .0
                .program
                .ends_with("traceroute6")
        );
        let (win, f) = command(Os::Windows, &t, false).unwrap();
        assert_eq!(f, Format::Tracert);
        assert!(win.program.to_ascii_uppercase().ends_with("TRACERT.EXE"));
        assert_eq!(win.args, ["-d", "-h", "30", "-w", "2000", "203.0.113.5"]);
        let (win, _) = command(Os::Windows, &t, true).unwrap();
        assert_eq!(win.args[0], "-h");
    }
}
