//! OSC 7 working-directory reports (TERM-011): `ESC ] 7 ; file://host/path` ended by BEL or ST.
//!
//! The remote side is untrusted (REG-014, REG-016): the payload is length-capped, percent-decoded strictly, must be
//! UTF-8, absolute, free of control characters and of `..` segments; the host is a plain host name. Anything else is
//! ignored. Shells don't send OSC 7 by themselves; the snippet users can add is in `docs/user/OSC7.md`.
//!
//! The scanner sits on the PTY read path, so it never allocates per byte: in the ground state it only looks for ESC,
//! and a capture buffer of at most [`MAX_OSC7_LEN`] bytes is reused.

/// Longest OSC 7 payload accepted (bytes after `7;`). Longer reports are dropped whole.
pub const MAX_OSC7_LEN: usize = 4096;

/// A directory reported by the shell running in the terminal.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkingDir {
    /// The host the shell says it runs on, lower-cased; empty when the URL had none (`file:///path`).
    pub host: String,
    /// Absolute POSIX path, decoded and normalised (no `.`, no empty segments, no trailing `/` except the root).
    pub path: String,
}

/// Parses an OSC 7 payload (the bytes after `7;`). `None` for anything malformed.
pub fn parse_osc7(payload: &[u8]) -> Option<WorkingDir> {
    if payload.len() > MAX_OSC7_LEN {
        return None;
    }
    let text = std::str::from_utf8(payload).ok()?;
    let scheme = text.get(..7)?;
    if !scheme.eq_ignore_ascii_case("file://") {
        return None;
    }
    let rest = &text[7..];
    let slash = rest.find('/')?;
    let (host, encoded) = rest.split_at(slash);
    if !host
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_'))
        || host.len() > 253
    {
        return None;
    }
    let decoded = String::from_utf8(percent_decode(encoded.as_bytes())?).ok()?;
    if decoded.chars().any(|c| c.is_control()) {
        return None;
    }
    let mut path = String::with_capacity(decoded.len());
    for segment in decoded.split('/') {
        match segment {
            "" | "." => {}
            ".." => return None,
            s => {
                path.push('/');
                path.push_str(s);
            }
        }
    }
    if path.is_empty() {
        path.push('/');
    }
    Some(WorkingDir {
        host: host.to_ascii_lowercase(),
        path,
    })
}

/// Strict `%XX` decoding; a bad escape rejects the whole path.
fn percent_decode(s: &[u8]) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(s.len());
    let mut i = 0;
    while i < s.len() {
        if s[i] == b'%' {
            let hi = (*s.get(i + 1)? as char).to_digit(16)?;
            let lo = (*s.get(i + 2)? as char).to_digit(16)?;
            out.push((hi * 16 + lo) as u8);
            i += 3;
        } else {
            out.push(s[i]);
            i += 1;
        }
    }
    Some(out)
}

/// Whether an OSC 7 host names the machine a session is bound to: equal ignoring case, or the same first label when
/// one side is a short name (`web01` vs `web01.example.com`). An empty host never matches: it can't be told apart
/// from a nested shell on another machine.
pub fn same_host(reported: &str, bound: &[&str]) -> bool {
    if reported.is_empty() {
        return false;
    }
    let reported = reported.to_ascii_lowercase();
    let short = |h: &str| h.split('.').next().unwrap_or(h).to_string();
    bound.iter().filter(|b| !b.is_empty()).any(|b| {
        let b = b.to_ascii_lowercase();
        b == reported
            || ((!b.contains('.') || !reported.contains('.')) && short(&b) == short(&reported))
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum State {
    Ground,
    Esc,
    /// `ESC ]`
    Osc,
    /// `ESC ] 7`
    Seven,
    /// Collecting the payload.
    Payload,
    /// ESC inside the payload (maybe the start of ST).
    PayloadEsc,
    /// Inside some other OSC or an over-long payload: skip to its end.
    Skip,
    SkipEsc,
}

/// Finds OSC 7 reports in a byte stream split at arbitrary points. Other sequences pass by untouched (the VT parser
/// still sees every byte; this only watches).
pub struct Osc7Scanner {
    state: State,
    buf: Vec<u8>,
}

impl Default for Osc7Scanner {
    fn default() -> Osc7Scanner {
        Osc7Scanner::new()
    }
}

impl Osc7Scanner {
    pub fn new() -> Osc7Scanner {
        Osc7Scanner {
            state: State::Ground,
            buf: Vec::new(),
        }
    }

    /// Feeds bytes; calls `found` for each complete, valid report.
    pub fn feed(&mut self, bytes: &[u8], mut found: impl FnMut(WorkingDir)) {
        let mut i = 0;
        while i < bytes.len() {
            if self.state == State::Ground {
                // Fast path: nothing to do until the next ESC.
                // Escapes come every few bytes in colour output: try a short linear scan first, then SIMD
                // `memchr` for long plain runs (measured: osc7_scanner_throughput).
                let rest = &bytes[i..];
                let near = rest.iter().take(16).position(|&b| b == 0x1b);
                let found = near.or_else(|| {
                    rest.get(16..)
                        .and_then(|r| memchr::memchr(0x1b, r))
                        .map(|p| p + 16)
                });
                match found {
                    Some(p) => {
                        i += p + 1;
                        self.state = State::Esc;
                        continue;
                    }
                    None => return,
                }
            }
            let b = bytes[i];
            i += 1;
            self.state = match (self.state, b) {
                // CAN and SUB abort any sequence (as in the VT parser).
                (_, 0x18 | 0x1a) => State::Ground,
                (State::Esc, b']') => State::Osc,
                (State::Esc, 0x1b) => State::Esc,
                (State::Esc, _) => State::Ground,
                (State::Osc, b'7') => State::Seven,
                (State::Osc | State::Seven, 0x07) => State::Ground,
                (State::Osc | State::Seven, 0x1b) => State::SkipEsc,
                (State::Osc, _) => State::Skip,
                (State::Seven, b';') => {
                    self.buf.clear();
                    State::Payload
                }
                (State::Seven, _) => State::Skip,
                (State::Payload, 0x07) => {
                    self.emit(&mut found);
                    State::Ground
                }
                (State::Payload, 0x1b) => State::PayloadEsc,
                (State::Payload, b) => {
                    if self.buf.len() >= MAX_OSC7_LEN {
                        self.buf.clear();
                        State::Skip
                    } else {
                        if self.buf.capacity() == 0 {
                            self.buf.reserve_exact(256);
                        }
                        self.buf.push(b);
                        State::Payload
                    }
                }
                (State::PayloadEsc, b'\\') => {
                    self.emit(&mut found);
                    State::Ground
                }
                // ESC + anything else ends the OSC (unterminated): dropped, and the ESC starts a new sequence.
                (State::PayloadEsc, b']') => State::Osc,
                (State::PayloadEsc, _) => State::Ground,
                (State::Skip, 0x07) => State::Ground,
                (State::Skip, 0x1b) => State::SkipEsc,
                (State::Skip, _) => State::Skip,
                (State::SkipEsc, b']') => State::Osc,
                (State::SkipEsc, _) => State::Ground,
                (State::Ground, _) => State::Ground,
            };
        }
    }

    fn emit(&mut self, found: &mut impl FnMut(WorkingDir)) {
        if let Some(wd) = parse_osc7(&self.buf) {
            found(wd);
        }
        self.buf.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wd(host: &str, path: &str) -> Option<WorkingDir> {
        Some(WorkingDir {
            host: host.into(),
            path: path.into(),
        })
    }

    #[test]
    fn valid_reports_parse_and_normalise() {
        assert_eq!(
            parse_osc7(b"file://web01/home/ops"),
            wd("web01", "/home/ops")
        );
        assert_eq!(
            parse_osc7(b"FILE://Web01.Example.com/"),
            wd("web01.example.com", "/")
        );
        assert_eq!(parse_osc7(b"file:///srv//a/./b/"), wd("", "/srv/a/b"));
    }

    #[test]
    fn percent_encoding_spaces_and_unicode_decode() {
        assert_eq!(
            parse_osc7(b"file://h/var/My%20Files/%D0%BF%D1%80%D0%BE%D0%B5%D0%BA%D1%82"),
            wd("h", "/var/My Files/проект")
        );
        assert_eq!(
            parse_osc7("file://h/tmp/ü x".as_bytes()),
            wd("h", "/tmp/ü x")
        );
        assert_eq!(parse_osc7(b"file://h/a%2"), None, "truncated escape");
        assert_eq!(parse_osc7(b"file://h/a%zz"), None, "bad escape");
        assert_eq!(parse_osc7(b"file://h/%FF%FE"), None, "not UTF-8");
    }

    #[test]
    fn hostile_reports_are_ignored() {
        assert_eq!(parse_osc7(b"file://h/a/../../etc"), None, "traversal");
        assert_eq!(
            parse_osc7(b"file://h/a/%2e%2e/etc"),
            None,
            "encoded traversal"
        );
        assert_eq!(parse_osc7(b"file://h"), None, "no path");
        assert_eq!(parse_osc7(b"relative/path"), None);
        assert_eq!(parse_osc7(b"file://h/a%0Ab"), None, "encoded newline");
        assert_eq!(parse_osc7(b"file://h/a%1B[31m"), None, "encoded escape");
        assert_eq!(
            parse_osc7("file://h/a\u{85}b".as_bytes()),
            None,
            "C1 control"
        );
        assert_eq!(parse_osc7(b"file://us er@h/x"), None, "odd host");
        assert_eq!(parse_osc7(b"file://h%2fevil/x"), None, "encoded host");
        assert_eq!(parse_osc7(b"http://h/x"), None, "not file://");
        let long = format!("file://h/{}", "a".repeat(MAX_OSC7_LEN));
        assert_eq!(parse_osc7(long.as_bytes()), None, "oversized");
    }

    fn scan(chunks: &[&[u8]]) -> Vec<WorkingDir> {
        let mut s = Osc7Scanner::new();
        let mut out = Vec::new();
        for c in chunks {
            s.feed(c, |w| out.push(w));
        }
        out
    }

    #[test]
    fn scanner_finds_reports_split_anywhere_with_either_terminator() {
        let seq = b"prompt$ \x1b]7;file://h/a%20b\x07\x1b[0m more \x1b]7;file://h/c\x1b\\done";
        let whole = scan(&[seq]);
        assert_eq!(
            whole,
            vec![wd("h", "/a b").unwrap(), wd("h", "/c").unwrap()]
        );
        for cut in 1..seq.len() {
            assert_eq!(scan(&[&seq[..cut], &seq[cut..]]), whole, "split at {cut}");
        }
    }

    #[test]
    fn scanner_ignores_other_and_broken_sequences() {
        assert!(
            scan(&[b"\x1b]0;title\x07\x1b]77;file://h/x\x07\x1b]8;;file://h/y\x07"]).is_empty()
        );
        // CAN aborts; an unterminated report never fires; a new OSC 7 after it still works.
        assert!(scan(&[b"\x1b]7;file://h/x\x18\x07"]).is_empty());
        assert_eq!(
            scan(&[b"\x1b]7;file://h/x\x1b]7;file://h/y\x07"]),
            vec![wd("h", "/y").unwrap()]
        );
        // Over-long payloads are skipped whole, and the scanner recovers.
        let mut long = b"\x1b]7;file://h/".to_vec();
        long.extend(std::iter::repeat_n(b'a', MAX_OSC7_LEN * 2));
        long.extend_from_slice(b"\x07\x1b]7;file://h/ok\x07");
        assert_eq!(scan(&[&long]), vec![wd("h", "/ok").unwrap()]);
    }

    #[test]
    fn scanner_reuses_one_bounded_buffer() {
        let mut s = Osc7Scanner::new();
        for _ in 0..100 {
            s.feed(b"\x1b]7;file://h/some/dir\x07", |_| {});
        }
        assert!(s.buf.capacity() <= MAX_OSC7_LEN);
        let mut quiet = Osc7Scanner::new();
        quiet.feed(&[b'x'; 10_000], |_| {});
        assert_eq!(quiet.buf.capacity(), 0, "plain output never allocates");
    }

    #[test]
    fn host_matching_is_strict_but_accepts_short_names() {
        assert!(same_host("web01", &["web01"]));
        assert!(same_host("WEB01", &["web01.example.com"]));
        assert!(same_host("web01.example.com", &["web01"]));
        assert!(same_host(
            "web01.example.com",
            &["10.0.0.5", "web01.example.com"]
        ));
        assert!(!same_host("web02", &["web01"]));
        assert!(!same_host("web01.other.net", &["web01.example.com"]));
        assert!(!same_host("", &["web01"]), "no host can't be trusted");
        assert!(!same_host("web01", &[""]));
    }

    /// Throughput probe for the PTY hot path (CLAUDE.md §4: measure first). Run with
    /// `cargo test --profile fast -p myxterm-terminal osc7_scanner_throughput -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn osc7_scanner_throughput() {
        use std::time::Instant;
        let plain: Vec<u8> =
            b"drwxr-xr-x  5 user staff  160 Nov 27 10:00 projects\r\n".repeat(1 << 20);
        // Colour-heavy output (ls --color / htop style): an escape every ~12 bytes.
        let ansi: Vec<u8> =
            b"\x1b[01;34mprojects\x1b[0m  \x1b[32mrun.sh\x1b[0m\r\n".repeat(1 << 20);
        for (name, data) in [("plain", &plain), ("ansi", &ansi)] {
            let mut sc = Osc7Scanner::new();
            let mut hits = 0usize;
            let t = Instant::now();
            for chunk in data.chunks(64 * 1024) {
                sc.feed(chunk, |_| hits += 1);
            }
            let s = t.elapsed().as_secs_f64();
            eprintln!(
                "osc7 scan {name}: {:.0} MiB in {:.1} ms = {:.0} MiB/s (reports {hits})",
                data.len() as f64 / 1048576.0,
                s * 1e3,
                data.len() as f64 / 1048576.0 / s
            );
        }
    }
}
