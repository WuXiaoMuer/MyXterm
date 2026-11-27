//! Deterministic benchmark corpora. The same seed and size always produce the same bytes,
//! on every platform, so results from different machines are comparable.

use std::io::{self, Write};

/// Kinds of terminal workload. Names are stable: they appear in result files.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// Plain printable ASCII lines of varying length (log-like): the parser fast path.
    Ascii,
    /// Dense SGR: 256-colour and true-colour attribute changes every few characters.
    Sgr,
    /// CJK, emoji (incl. ZWJ sequences) and combining marks: width tables and grapheme handling.
    Unicode,
    /// Full-screen redraws in the alternate screen with cursor addressing (TUI-like).
    Scroll,
    /// Very long lines (64 KiB) without newlines: wrapping and line-storage stress.
    LongLines,
}

impl Kind {
    pub const ALL: [Kind; 5] = [
        Kind::Ascii,
        Kind::Sgr,
        Kind::Unicode,
        Kind::Scroll,
        Kind::LongLines,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Kind::Ascii => "ascii",
            Kind::Sgr => "sgr",
            Kind::Unicode => "unicode",
            Kind::Scroll => "scroll",
            Kind::LongLines => "longlines",
        }
    }

    pub fn parse(s: &str) -> Option<Kind> {
        Kind::ALL.into_iter().find(|k| k.name() == s)
    }
}

/// xorshift64*: tiny, fast, deterministic; good enough for workload shaping (not for crypto).
struct Rng(u64);

impl Rng {
    fn new(seed: u64) -> Self {
        Rng(seed.max(1))
    }
    fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        x.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }
    fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }
}

const WORDS: &[&str] = &[
    "kernel",
    "eth0",
    "10.20.4.17",
    "GigabitEthernet0/1",
    "up",
    "down",
    "BGP",
    "neighbor",
    "Established",
    "accept",
    "drop",
    "policy",
    "sshd[2211]:",
    "Accepted",
    "publickey",
    "for",
    "admin",
    "from",
    "port",
    "INFO",
    "WARN",
    "ERROR",
    "fw-edge-01",
    "cluster",
    "state",
    "ACTIVE",
    "STANDBY",
    "route",
    "via",
    "0.0.0.0/0",
    "metric",
    "100",
    "vlan",
    "120",
    "trunk",
    "interface",
    "mtu",
    "1500",
    "ok",
];

const UNICODE: &[&str] = &[
    "日本語",
    "中文字符",
    "한국어",
    "é",
    "ü",
    "n\u{0303}",
    "a\u{0301}\u{0323}",
    "👍",
    "🚀",
    "👨‍👩‍👧‍👦",
    "🇫🇷",
    "─",
    "│",
    "┼",
    "█",
    "▓",
    "→",
    "≥",
    "∑",
    "Ω",
    "ß",
    "ﬁ",
    "Ⅻ",
    "✓",
    "✗",
];

/// Writes exactly `size` bytes of the given workload (the final chunk is truncated at a UTF-8 boundary
/// and padded with ASCII, so the stream stays valid UTF-8 and has the exact length).
pub fn generate(kind: Kind, size: u64, seed: u64, out: &mut impl Write) -> io::Result<u64> {
    let mut rng = Rng::new(seed ^ kind as u64);
    let mut written: u64 = 0;
    let mut chunk = String::with_capacity(16 * 1024);
    let mut frame: u64 = 0;
    while written < size {
        chunk.clear();
        match kind {
            Kind::Ascii => ascii_line(&mut rng, &mut chunk),
            Kind::Sgr => sgr_line(&mut rng, &mut chunk),
            Kind::Unicode => unicode_line(&mut rng, &mut chunk),
            Kind::Scroll => {
                scroll_frame(&mut rng, frame, &mut chunk);
                frame += 1;
            }
            Kind::LongLines => long_line(&mut rng, &mut chunk),
        }
        let remaining = size - written;
        let bytes = chunk.as_bytes();
        if (bytes.len() as u64) <= remaining {
            out.write_all(bytes)?;
            written += bytes.len() as u64;
        } else {
            // Truncate on a char boundary, then pad with spaces to hit the exact size.
            let mut cut = usize::try_from(remaining)
                .unwrap_or(usize::MAX)
                .min(bytes.len());
            while !chunk.is_char_boundary(cut) {
                cut -= 1;
            }
            out.write_all(&bytes[..cut])?;
            let pad = remaining - cut as u64;
            for _ in 0..pad {
                out.write_all(b" ")?;
            }
            written += remaining;
        }
    }
    Ok(written)
}

fn ascii_line(rng: &mut Rng, s: &mut String) {
    let words = 4 + rng.below(16);
    for i in 0..words {
        if i > 0 {
            s.push(' ');
        }
        s.push_str(WORDS[rng.below(WORDS.len() as u64) as usize]);
    }
    s.push_str("\r\n");
}

fn sgr_line(rng: &mut Rng, s: &mut String) {
    use std::fmt::Write as _;
    let runs = 6 + rng.below(10);
    for _ in 0..runs {
        match rng.below(3) {
            0 => {
                let _ = write!(s, "\x1b[38;5;{}m", rng.below(256));
            }
            1 => {
                let _ = write!(
                    s,
                    "\x1b[38;2;{};{};{}m",
                    rng.below(256),
                    rng.below(256),
                    rng.below(256)
                );
            }
            _ => {
                let _ = write!(s, "\x1b[1;48;5;{}m", rng.below(256));
            }
        }
        s.push_str(WORDS[rng.below(WORDS.len() as u64) as usize]);
        s.push(' ');
    }
    s.push_str("\x1b[0m\r\n");
}

fn unicode_line(rng: &mut Rng, s: &mut String) {
    let n = 8 + rng.below(24);
    for _ in 0..n {
        s.push_str(UNICODE[rng.below(UNICODE.len() as u64) as usize]);
        if rng.below(4) == 0 {
            s.push(' ');
        }
    }
    s.push_str("\r\n");
}

/// One 80×24 alternate-screen frame: enter alt screen on frame 0, then home + absolute rows.
fn scroll_frame(rng: &mut Rng, frame: u64, s: &mut String) {
    use std::fmt::Write as _;
    if frame == 0 {
        s.push_str("\x1b[?1049h");
    }
    s.push_str("\x1b[H");
    for row in 1..=24u32 {
        let _ = write!(s, "\x1b[{row};1H\x1b[2K");
        let mut line = String::with_capacity(80);
        while line.len() < 78 {
            line.push_str(WORDS[rng.below(WORDS.len() as u64) as usize]);
            line.push(' ');
        }
        line.truncate(78);
        s.push_str(&line);
    }
}

fn long_line(rng: &mut Rng, s: &mut String) {
    while s.len() < 64 * 1024 {
        s.push_str(WORDS[rng.below(WORDS.len() as u64) as usize]);
        s.push(' ');
    }
    s.push_str("\r\n");
}

/// Escape sequences that put the terminal back into a sane state after a corpus.
pub const RESET: &str = "\x1b[0m\x1b[?1049l\x1b[2J\x1b[H";

#[cfg(test)]
mod tests {
    use super::*;

    fn make(kind: Kind, size: u64, seed: u64) -> Vec<u8> {
        let mut v = Vec::new();
        let n = generate(kind, size, seed, &mut v).expect("in-memory write");
        assert_eq!(n, size);
        v
    }

    #[test]
    fn exact_size_and_valid_utf8_for_every_kind() {
        for kind in Kind::ALL {
            for size in [0, 1, 7, 4096, 100_003] {
                let v = make(kind, size, 42);
                assert_eq!(v.len() as u64, size, "{kind:?} {size}");
                assert!(std::str::from_utf8(&v).is_ok(), "{kind:?} {size} not UTF-8");
            }
        }
    }

    #[test]
    fn deterministic_for_same_seed_and_different_across_seeds() {
        assert_eq!(make(Kind::Sgr, 50_000, 7), make(Kind::Sgr, 50_000, 7));
        assert_ne!(make(Kind::Sgr, 50_000, 7), make(Kind::Sgr, 50_000, 8));
    }

    #[test]
    fn kinds_round_trip_by_name() {
        for kind in Kind::ALL {
            assert_eq!(Kind::parse(kind.name()), Some(kind));
        }
        assert_eq!(Kind::parse("nope"), None);
    }

    #[test]
    fn workloads_have_expected_character() {
        let sgr = String::from_utf8(make(Kind::Sgr, 20_000, 1)).expect("utf8");
        assert!(sgr.matches("\x1b[").count() > 1000);
        let uni = String::from_utf8(make(Kind::Unicode, 20_000, 1)).expect("utf8");
        assert!(uni.chars().any(|c| c as u32 > 0x1F000));
        let scroll = String::from_utf8(make(Kind::Scroll, 20_000, 1)).expect("utf8");
        assert!(scroll.starts_with("\x1b[?1049h"));
    }
}
