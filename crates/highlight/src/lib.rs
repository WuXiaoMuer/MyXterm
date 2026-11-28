//! Keyword highlighting (TERM-015, UI_SPEC §2c): MobaXterm-style colouring of terminal output.
//!
//! Highlighting is a **decoration only**: it never changes grid content, copied text or log files. The renderer asks
//! [`Highlighter::spans`] for the spans of one visible line and draws them as foreground colours over the cells. A
//! span is a byte range of that line's text and a [`Role`]; the app maps roles to theme colours, so no rule ever
//! picks a raw colour (and none can use an environment colour).
//!
//! Rules come from built-in sets ([`RuleSet::generic`], [`RuleSet::network`], [`RuleSet::syslog`]) and from a rules
//! text file ([`RuleSet::parse`]): one rule per line, `role  regex`, `#` comments. A bad line is reported with its
//! line number and skipped; it never fails the whole file (REG-025).
//!
//! Matching is bounded: at most [`MAX_RULES`] rules, patterns up to [`MAX_PATTERN`] bytes, a compiled-size limit per
//! regex, and lines longer than [`MAX_LINE`] are matched on their first `MAX_LINE` bytes only. The caller passes a
//! reused `Vec`, so a steady-state frame allocates nothing here.

use regex::{Regex, RegexBuilder};
use std::fmt;

/// What a match means. Earlier variants win when two matches overlap.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Role {
    /// Failures, denials, "down": red.
    Error,
    /// Warnings, degraded, retries: amber.
    Warning,
    /// Success, "up", established: green.
    Success,
    /// IPv4/IPv6 addresses, prefixes, MAC addresses.
    Address,
    /// Interface names (Gi0/1, eth0, ae1.100 …).
    Interface,
    /// URLs.
    Url,
    /// Quiet context: timestamps, numbers with units.
    Muted,
}

impl Role {
    pub fn parse(s: &str) -> Option<Role> {
        Some(match s.to_ascii_lowercase().as_str() {
            "error" | "err" | "red" => Role::Error,
            "warning" | "warn" | "amber" | "yellow" => Role::Warning,
            "success" | "ok" | "green" => Role::Success,
            "address" | "ip" => Role::Address,
            "interface" | "if" => Role::Interface,
            "url" | "link" => Role::Url,
            "muted" | "dim" => Role::Muted,
            _ => return None,
        })
    }
}

/// A highlighted byte range of one line.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Span {
    pub start: usize,
    pub end: usize,
    pub role: Role,
}

pub const MAX_RULES: usize = 256;
pub const MAX_PATTERN: usize = 512;
pub const MAX_LINE: usize = 4096;
/// Compiled-size cap per rule (a pathological pattern is an error, not a memory spike).
const SIZE_LIMIT: usize = 1 << 20;

pub struct Rule {
    role: Role,
    re: Regex,
}

impl Rule {
    pub fn new(role: Role, pattern: &str) -> Result<Rule, String> {
        if pattern.is_empty() {
            return Err("empty pattern".into());
        }
        if pattern.len() > MAX_PATTERN {
            return Err(format!("pattern longer than {MAX_PATTERN} bytes"));
        }
        let re = RegexBuilder::new(pattern)
            .size_limit(SIZE_LIMIT)
            .dfa_size_limit(SIZE_LIMIT)
            .build()
            .map_err(|e| e.to_string())?;
        if re.is_match("") {
            return Err("pattern matches empty text".into());
        }
        Ok(Rule { role, re })
    }

    pub fn role(&self) -> Role {
        self.role
    }
}

/// A rules-file line that was skipped.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BadLine {
    pub line: usize,
    pub reason: String,
}

impl fmt::Display for BadLine {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "line {}: {}", self.line, self.reason)
    }
}

pub struct RuleSet {
    pub name: String,
    rules: Vec<Rule>,
}

const ERROR_WORDS: &str = r"(?i)\b(?:errors?|err|fail(?:ed|ure|ures|s)?|fatal|critical|crit|emerg(?:ency)?|alert|denied|refused|rejected|unreachable|timed?[ -]?out|panic(?:ked)?|exception|abort(?:ed)?|invalid|corrupt(?:ed)?|unauthori[sz]ed|forbidden|segfault|oom|killed|down|err-disabled|blocked|drop(?:ped)?)\b";
const WARNING_WORDS: &str = r"(?i)\b(?:warn(?:ing|ings|s)?|deprecated|degraded|retry(?:ing)?|retries|retransmit(?:ted|s)?|flapp?(?:ing|ed)?|unstable|notice|expir(?:ed|es|ing)|mismatch(?:ed)?|duplicate|congest(?:ed|ion)?|discard(?:ed|s)?)\b";
const SUCCESS_WORDS: &str = r"(?i)\b(?:ok|okay|success(?:ful|fully)?|succeeded|up|active|established|connected|enabled|passed|completed?|running|healthy|online|ready|accepted|full)\b";
const IPV4: &str = r"\b(?:(?:25[0-5]|2[0-4][0-9]|1[0-9]{2}|[1-9]?[0-9])\.){3}(?:25[0-5]|2[0-4][0-9]|1[0-9]{2}|[1-9]?[0-9])(?:/(?:3[0-2]|[12]?[0-9]))?\b";
const IPV6: &str = r"(?i)(?:\b(?:[0-9a-f]{1,4}:){7}[0-9a-f]{1,4}\b|\b(?:[0-9a-f]{1,4}:){1,6}:(?:[0-9a-f]{1,4}(?::[0-9a-f]{1,4}){0,5})?\b|::(?:[0-9a-f]{1,4}(?::[0-9a-f]{1,4}){0,6})\b)(?:/(?:12[0-8]|1[01][0-9]|[1-9]?[0-9]))?";
const MAC: &str =
    r"(?i)\b(?:[0-9a-f]{2}(?:[:-][0-9a-f]{2}){5}|[0-9a-f]{4}\.[0-9a-f]{4}\.[0-9a-f]{4})\b";
const URL: &str = r#"\bhttps?://[^\s<>"'`]+"#;
const INTERFACE: &str = r"(?i)\b(?:(?:gigabit|tengigabit|fortygigabit|hundredgig|twentyfivegig)?ethernet|gi|te|fa|fo|hu|twe|et|eth|xe|ge|ae|po|port-channel|vl|vlan|lo|loopback|tu|tunnel|se|serial|mgmt|bond|ens|enp|eno|wlan|irb|reth)[0-9]+(?:[/:][0-9]+)*(?:\.[0-9]+)?\b";
const ISO_TIME: &str = r"\b[0-9]{4}-[0-9]{2}-[0-9]{2}[T ][0-9]{2}:[0-9]{2}:[0-9]{2}(?:\.[0-9]+)?(?:Z|[+-][0-9]{2}:?[0-9]{2})?\b";
const SYSLOG_TIME: &str = r"\b(?:Jan|Feb|Mar|Apr|May|Jun|Jul|Aug|Sep|Oct|Nov|Dec) +[0-9]{1,2} [0-9]{2}:[0-9]{2}:[0-9]{2}\b";

impl RuleSet {
    fn built_in(name: &str, rules: &[(Role, &str)]) -> RuleSet {
        RuleSet {
            name: name.into(),
            rules: rules
                .iter()
                .map(|(role, p)| Rule::new(*role, p).expect("built-in rule compiles"))
                .collect(),
        }
    }

    /// Errors, warnings, success words, addresses and URLs: useful on every host.
    pub fn generic() -> RuleSet {
        RuleSet::built_in(
            "Generic",
            &[
                (Role::Error, ERROR_WORDS),
                (Role::Warning, WARNING_WORDS),
                (Role::Success, SUCCESS_WORDS),
                (Role::Url, URL),
                (Role::Address, MAC),
                (Role::Address, IPV4),
                (Role::Address, IPV6),
            ],
        )
    }

    /// Network devices: the generic set plus interface names and link/protocol states.
    pub fn network() -> RuleSet {
        RuleSet::built_in(
            "Network devices",
            &[
                // Cisco IOS/IOS-XE/NX-OS and Arista EOS syslog mnemonics `%FACILITY-SEVERITY-MNEMONIC`: severities
                // 0-3 (emergency..error) are errors, 4 a warning; 5-7 (notice..debug) stay plain.
                (
                    Role::Error,
                    r"%[A-Z][A-Z0-9_]*(?:-[A-Z0-9_]+)?-[0-3]-[A-Z0-9_]+\b",
                ),
                (
                    Role::Warning,
                    r"%[A-Z][A-Z0-9_]*(?:-[A-Z0-9_]+)?-4-[A-Z0-9_]+\b",
                ),
                (
                    Role::Error,
                    r"(?i)\b(?:administratively down|line protocol is down|notconnect|err-disabled|idle|active\(?[0-9]*\)?\s+0)\b",
                ),
                (Role::Error, ERROR_WORDS),
                (
                    Role::Warning,
                    r"(?i)\b(?:init|exstart|exchange|loading|2-way|connect|opensent|openconfirm|half-duplex|crc|input errors|output errors)\b",
                ),
                (Role::Warning, WARNING_WORDS),
                (
                    Role::Success,
                    r"(?i)\b(?:connected|full(?:/(?:dr|bdr|drother))?|established|forwarding)\b",
                ),
                (Role::Success, SUCCESS_WORDS),
                (Role::Interface, INTERFACE),
                (Role::Url, URL),
                (Role::Address, MAC),
                (Role::Address, IPV4),
                (Role::Address, IPV6),
            ],
        )
    }

    /// Linux syslog / journal: the generic set plus quiet timestamps.
    pub fn syslog() -> RuleSet {
        RuleSet::built_in(
            "Linux syslog",
            &[
                (Role::Error, ERROR_WORDS),
                (Role::Warning, WARNING_WORDS),
                (Role::Success, SUCCESS_WORDS),
                (Role::Muted, ISO_TIME),
                (Role::Muted, SYSLOG_TIME),
                (Role::Url, URL),
                (Role::Address, MAC),
                (Role::Address, IPV4),
                (Role::Address, IPV6),
            ],
        )
    }

    /// A rules file: `role  regex` per line (`error  (?i)\bpanic\b`), `#` comments, blank lines ignored. Bad lines
    /// are skipped and returned with their 1-based line number.
    pub fn parse(name: &str, text: &str) -> (RuleSet, Vec<BadLine>) {
        let mut rules = Vec::new();
        let mut bad = Vec::new();
        for (i, raw) in text.lines().enumerate() {
            let line = raw.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let fail = |reason: String| BadLine {
                line: i + 1,
                reason,
            };
            let Some((role, pattern)) = line.split_once(char::is_whitespace) else {
                bad.push(fail("expected `role  pattern`".into()));
                continue;
            };
            let Some(role) = Role::parse(role) else {
                bad.push(fail(format!(
                    "unknown role `{role}` (error, warning, success, address, interface, url, muted)"
                )));
                continue;
            };
            if rules.len() >= MAX_RULES {
                bad.push(fail(format!("more than {MAX_RULES} rules")));
                continue;
            }
            match Rule::new(role, pattern.trim()) {
                Ok(r) => rules.push(r),
                Err(e) => bad.push(fail(e)),
            }
        }
        (
            RuleSet {
                name: name.into(),
                rules,
            },
            bad,
        )
    }

    pub fn len(&self) -> usize {
        self.rules.len()
    }

    pub fn is_empty(&self) -> bool {
        self.rules.is_empty()
    }
}

/// Matches lines against one or more rule sets. User rules are added first, so they win over built-ins.
pub struct Highlighter {
    rules: Vec<Rule>,
}

impl Highlighter {
    pub fn new(sets: impl IntoIterator<Item = RuleSet>) -> Highlighter {
        let mut rules: Vec<Rule> = sets.into_iter().flat_map(|s| s.rules).collect();
        rules.truncate(MAX_RULES);
        Highlighter { rules }
    }

    /// The spans of `line`, written into `out` (cleared first; reuse it across lines and frames). Spans are sorted,
    /// never overlap, and always fall on UTF-8 boundaries. On overlap the rule listed first wins; then the earlier
    /// start.
    pub fn spans(&self, line: &str, out: &mut Vec<Span>) {
        out.clear();
        let line = truncate_on_boundary(line, MAX_LINE);
        if line.is_empty() {
            return;
        }
        for rule in &self.rules {
            for m in rule.re.find_iter(line) {
                if m.is_empty() {
                    continue;
                }
                let (start, end) = (m.start(), m.end());
                // Earlier rules own their bytes: skip anything that overlaps an existing span.
                if out.iter().any(|s| start < s.end && s.start < end) {
                    continue;
                }
                let at = out.partition_point(|s| s.start < start);
                out.insert(
                    at,
                    Span {
                        start,
                        end,
                        role: rule.role,
                    },
                );
            }
        }
    }
}

fn truncate_on_boundary(s: &str, max: usize) -> &str {
    if s.len() <= max {
        return s;
    }
    let mut end = max;
    while !s.is_char_boundary(end) {
        end -= 1;
    }
    &s[..end]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn roles(h: &Highlighter, line: &str) -> Vec<(String, Role)> {
        let mut out = Vec::new();
        h.spans(line, &mut out);
        out.iter()
            .map(|s| (line[s.start..s.end].to_string(), s.role))
            .collect()
    }

    #[test]
    fn errors_warnings_and_success_words_are_coloured() {
        let h = Highlighter::new([RuleSet::generic()]);
        assert_eq!(
            roles(&h, "backup failed: permission denied"),
            [
                ("failed".into(), Role::Error),
                ("denied".into(), Role::Error)
            ]
        );
        assert_eq!(
            roles(&h, "WARNING: disk degraded, retrying"),
            [
                ("WARNING".into(), Role::Warning),
                ("degraded".into(), Role::Warning),
                ("retrying".into(), Role::Warning)
            ]
        );
        assert_eq!(
            roles(&h, "service nginx is up and running: OK"),
            [
                ("up".into(), Role::Success),
                ("running".into(), Role::Success),
                ("OK".into(), Role::Success)
            ]
        );
        // Whole words only: no colour inside other words.
        assert!(roles(&h, "terror upload okapi setup").is_empty());
    }

    #[test]
    fn addresses_macs_and_urls() {
        let h = Highlighter::new([RuleSet::generic()]);
        assert_eq!(
            roles(
                &h,
                "from 192.0.2.30/24 via 2001:db8::1 mac 00:1a:2b:3c:4d:5e see https://example.com/x"
            ),
            [
                ("192.0.2.30/24".into(), Role::Address),
                ("2001:db8::1".into(), Role::Address),
                ("00:1a:2b:3c:4d:5e".into(), Role::Address),
                ("https://example.com/x".into(), Role::Url),
            ]
        );
        // 999 is not an octet.
        assert!(
            !roles(&h, "build 999.1.1.1")
                .iter()
                .any(|(t, _)| t.contains("999"))
        );
    }

    #[test]
    fn network_set_marks_interfaces_and_link_states() {
        let h = Highlighter::new([RuleSet::network()]);
        let r = roles(&h, "GigabitEthernet0/1 is up, line protocol is up");
        assert_eq!(r[0], ("GigabitEthernet0/1".into(), Role::Interface));
        assert!(
            r.iter()
                .filter(|(t, _)| t == "up")
                .all(|(_, role)| *role == Role::Success)
        );
        let down = roles(&h, "Gi0/2 is administratively down, line protocol is down");
        assert!(down.contains(&("administratively down".into(), Role::Error)));
        assert!(down.contains(&("line protocol is down".into(), Role::Error)));
        assert!(
            roles(&h, "Neighbor 192.0.2.1 FULL/DR").contains(&("FULL/DR".into(), Role::Success))
        );
    }

    #[test]
    fn cisco_and_arista_severities_colour_by_level() {
        let h = Highlighter::new([RuleSet::network()]);
        let first = |line: &str| roles(&h, line).first().cloned();
        assert_eq!(
            first("%LINK-3-UPDOWN: Interface Gi0/1, changed state to down"),
            Some(("%LINK-3-UPDOWN".into(), Role::Error))
        );
        assert_eq!(
            first("%SYS-2-MALLOCFAIL: Memory allocation of 65536 bytes failed"),
            Some(("%SYS-2-MALLOCFAIL".into(), Role::Error))
        );
        assert_eq!(
            first("%OSPF-4-ERRRCV: Received invalid packet"),
            Some(("%OSPF-4-ERRRCV".into(), Role::Warning))
        );
        // A sub-facility (`%FAC-SUB-SEV-MNEMONIC`) is read the same way.
        assert_eq!(
            first("%STP-SW-3-LOOP: loop detected"),
            Some(("%STP-SW-3-LOOP".into(), Role::Error))
        );
        // Notice (5) and below are not coloured as a whole tag.
        assert!(
            !roles(
                &h,
                "%LINEPROTO-5-UPDOWN: Line protocol on Interface Vlan10, changed state to up"
            )
            .iter()
            .any(|(t, _)| t.starts_with('%'))
        );
        // A percent sign in prose is not a tag.
        assert!(
            roles(&h, "CPU at 95% -3- idle")
                .iter()
                .all(|(t, _)| !t.starts_with('%'))
        );
    }

    #[test]
    fn earlier_rules_win_and_spans_never_overlap() {
        let (user, bad) = RuleSet::parse("mine", "success  (?i)\\bfailed over\\b\n");
        assert!(bad.is_empty());
        let h = Highlighter::new([user, RuleSet::generic()]);
        assert_eq!(
            roles(&h, "link failed over to standby"),
            [("failed over".into(), Role::Success)]
        );
        let mut out = Vec::new();
        h.spans("error error 192.0.2.1 failed ok warning", &mut out);
        for w in out.windows(2) {
            assert!(w[0].end <= w[1].start, "{out:?}");
        }
    }

    #[test]
    fn rules_file_reports_bad_lines_and_keeps_the_rest() {
        let text = "# my rules\n\nerror  \\bOOPS\\b\npurple  x\nwarning  (unclosed\nwarning\nsuccess  a*\nwarning  \\bslow\\b\n";
        let (set, bad) = RuleSet::parse("mine", text);
        assert_eq!(set.len(), 2);
        let lines: Vec<usize> = bad.iter().map(|b| b.line).collect();
        assert_eq!(lines, [4, 5, 6, 7]);
        assert!(
            bad[0]
                .to_string()
                .starts_with("line 4: unknown role `purple`")
        );
        assert!(bad[3].reason.contains("empty"), "{:?}", bad[3]);
        let h = Highlighter::new([set]);
        assert_eq!(
            roles(&h, "OOPS so slow"),
            [("OOPS".into(), Role::Error), ("slow".into(), Role::Warning)]
        );
    }

    #[test]
    fn long_and_unicode_lines_are_bounded_and_split_on_char_boundaries() {
        let h = Highlighter::new([RuleSet::generic()]);
        let line = format!("{} error", "é".repeat(MAX_LINE));
        let mut out = Vec::new();
        h.spans(&line, &mut out);
        assert!(out.is_empty(), "the match is past the cap");
        let line = "Ошибка: error — ok ✓";
        h.spans(line, &mut out);
        for s in &out {
            assert!(line.is_char_boundary(s.start) && line.is_char_boundary(s.end));
        }
        assert_eq!(roles(&h, line).len(), 2);
    }

    #[test]
    fn caps_are_enforced() {
        assert!(Rule::new(Role::Error, &"a".repeat(MAX_PATTERN + 1)).is_err());
        let many: String = (0..MAX_RULES + 5)
            .map(|i| format!("error  \\bw{i}\\b\n"))
            .collect();
        let (set, bad) = RuleSet::parse("many", &many);
        assert_eq!(set.len(), MAX_RULES);
        assert_eq!(bad.len(), 5);
    }

    #[test]
    fn syslog_set_mutes_timestamps() {
        let h = Highlighter::new([RuleSet::syslog()]);
        let r = roles(
            &h,
            "Nov 28 09:14:02 db03 kernel: Out of memory: Killed process 4242",
        );
        assert_eq!(r[0], ("Nov 28 09:14:02".into(), Role::Muted));
        assert!(r.contains(&("Killed".into(), Role::Error)));
        assert_eq!(
            roles(&h, "2026-11-28T09:14:02Z ready")[0],
            ("2026-11-28T09:14:02Z".into(), Role::Muted)
        );
    }
}
