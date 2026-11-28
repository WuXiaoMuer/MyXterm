//! The "plain" log format: a received VT byte stream reduced to the text a reader sees, one line per line.
//!
//! What it does (line-oriented output: shells, `show` commands, `ls --color`, `git log`, progress bars):
//! - drops every escape sequence: CSI (colours, cursor keys, modes), OSC (titles, hyperlinks, cwd reports, ended by
//!   BEL or ST), DCS / SOS / PM / APC strings (ended by ST), two- and three-byte ESC sequences; CAN and SUB abort a
//!   sequence the way the VT parser does;
//! - keeps a one-line model with a cursor, so CR overwrites (`10%\r20%\r100%` logs `100%`), BS moves left, TAB goes
//!   to the next multiple of 8 (kept as a tab character, like the screen copy), and the line-editing CSIs shells
//!   use are applied: EL (`K`), ECH (`X`), DCH (`P`), ICH (`@`), CUF (`C`), CUB (`D`), CHA (`G`, `` ` ``);
//! - LF, VT, FF and NEL end the line; trailing blanks are trimmed, as in a screen copy; UTF-8 is decoded across
//!   chunk boundaries, invalid bytes become U+FFFD; other C0 controls (BEL …) and DEL are dropped.
//!
//! Limits (documented, by design): it is not a terminal emulator. Full-screen programs (vim, top, menus that move
//! the cursor with CUP or scroll regions) produce their text fragments in the order they were sent, not a picture of
//! the screen; use the "raw" format and replay it for those. Cursor columns count characters, not cells, so a CR
//! overwrite across double-width characters may differ from the screen. A line longer than [`MAX_LINE`] characters
//! is split into several lines (the line model stays bounded).

use std::time::SystemTime;

/// Longest line kept in the line model (characters); a longer line is written in pieces of this size.
pub const MAX_LINE: usize = 16 * 1024;

/// Cells a tab spans up to (default tab stops every 8 columns).
const TAB: usize = 8;

/// Filler after a tab in the line model (the tab's cells); never written out.
const TAB_FILL: char = '\0';

/// CSI parameters kept (more are ignored, as a VT parser does).
const MAX_PARAMS: usize = 8;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum State {
    Ground,
    Esc,
    /// ESC followed by intermediates (`ESC ( B`): waiting for the final byte.
    EscIntermediate,
    Csi,
    Osc,
    /// ESC seen inside an OSC: `\` ends it, anything else starts a new escape.
    OscEsc,
    /// DCS / SOS / PM / APC body, ended by ST.
    Str,
    StrEsc,
}

/// Streaming VT → text converter. Feed it chunks in order; it calls `emit` once per finished line.
pub struct PlainText {
    state: State,
    line: Vec<char>,
    col: usize,
    /// When the current line got its first byte.
    line_at: Option<SystemTime>,
    utf8: [u8; 4],
    utf8_len: usize,
    utf8_need: usize,
    params: [u16; MAX_PARAMS],
    nparams: usize,
    /// A digit was seen for the current parameter (or a separator closed it).
    param_open: bool,
    private: bool,
    intermediate: bool,
    out: String,
}

impl Default for PlainText {
    fn default() -> Self {
        Self::new()
    }
}

impl PlainText {
    pub fn new() -> PlainText {
        PlainText {
            state: State::Ground,
            line: Vec::with_capacity(256),
            col: 0,
            line_at: None,
            utf8: [0; 4],
            utf8_len: 0,
            utf8_need: 0,
            params: [0; MAX_PARAMS],
            nparams: 0,
            param_open: false,
            private: false,
            intermediate: false,
            out: String::with_capacity(256),
        }
    }

    /// Converts `bytes` (received at `at`). `emit(line, started_at)` gets each finished line without its newline.
    pub fn feed(&mut self, bytes: &[u8], at: SystemTime, emit: &mut impl FnMut(&str, SystemTime)) {
        for &b in bytes {
            self.byte(b, at, emit);
        }
    }

    /// Emits the unfinished line, if it has any text (end of the log).
    pub fn finish(&mut self, at: SystemTime, emit: &mut impl FnMut(&str, SystemTime)) {
        if self.utf8_need > 0 {
            self.utf8_need = 0;
            self.utf8_len = 0;
            self.put('\u{FFFD}', at, emit);
        }
        if self.line.iter().any(|c| *c != ' ' && *c != TAB_FILL) {
            self.newline(at, emit);
        }
        self.reset_line();
    }

    /// Drops the unfinished line and any half-read sequence (after a gap in the stream).
    pub fn reset(&mut self) {
        self.state = State::Ground;
        self.utf8_need = 0;
        self.utf8_len = 0;
        self.reset_line();
    }

    fn reset_line(&mut self) {
        self.line.clear();
        self.col = 0;
        self.line_at = None;
    }

    fn byte(&mut self, b: u8, at: SystemTime, emit: &mut impl FnMut(&str, SystemTime)) {
        // CAN / SUB abort any sequence; ESC starts a new one from (almost) anywhere.
        if matches!(b, 0x18 | 0x1A) {
            self.state = State::Ground;
            return;
        }
        match self.state {
            State::Ground => self.ground(b, at, emit),
            State::Esc => self.esc(b, at, emit),
            State::EscIntermediate => {
                if b == 0x1B {
                    self.state = State::Esc;
                } else if (0x30..=0x7E).contains(&b) {
                    self.state = State::Ground;
                } else if b < 0x20 {
                    self.control(b, at, emit);
                }
            }
            State::Csi => self.csi(b, at, emit),
            State::Osc => match b {
                0x07 => self.state = State::Ground,
                0x1B => self.state = State::OscEsc,
                _ => {}
            },
            State::OscEsc => {
                if b == b'\\' {
                    self.state = State::Ground;
                } else {
                    self.state = State::Esc;
                    self.esc(b, at, emit);
                }
            }
            State::Str => {
                if b == 0x1B {
                    self.state = State::StrEsc;
                }
            }
            State::StrEsc => {
                if b == b'\\' {
                    self.state = State::Ground;
                } else {
                    self.state = State::Esc;
                    self.esc(b, at, emit);
                }
            }
        }
    }

    fn ground(&mut self, b: u8, at: SystemTime, emit: &mut impl FnMut(&str, SystemTime)) {
        if self.utf8_need > 0 {
            if (0x80..0xC0).contains(&b) {
                self.utf8[self.utf8_len] = b;
                self.utf8_len += 1;
                if self.utf8_len == self.utf8_need {
                    let ch = std::str::from_utf8(&self.utf8[..self.utf8_len])
                        .ok()
                        .and_then(|s| s.chars().next())
                        .unwrap_or('\u{FFFD}');
                    self.utf8_need = 0;
                    self.utf8_len = 0;
                    self.put(ch, at, emit);
                }
                return;
            }
            // Truncated sequence: one replacement character, then the byte as itself.
            self.utf8_need = 0;
            self.utf8_len = 0;
            self.put('\u{FFFD}', at, emit);
        }
        match b {
            0x1B => self.state = State::Esc,
            0x00..=0x1F => self.control(b, at, emit),
            0x7F => {}
            0x20..=0x7E => self.put(char::from(b), at, emit),
            0xC2..=0xDF => self.utf8_start(b, 2),
            0xE0..=0xEF => self.utf8_start(b, 3),
            0xF0..=0xF4 => self.utf8_start(b, 4),
            _ => self.put('\u{FFFD}', at, emit),
        }
    }

    fn utf8_start(&mut self, b: u8, need: usize) {
        self.utf8[0] = b;
        self.utf8_len = 1;
        self.utf8_need = need;
    }

    fn control(&mut self, b: u8, at: SystemTime, emit: &mut impl FnMut(&str, SystemTime)) {
        match b {
            b'\r' => self.col = 0,
            b'\n' | 0x0B | 0x0C => self.newline(at, emit),
            0x08 => {
                self.col = self.col.saturating_sub(1);
                // Backing over a tab's cells lands on its cells, not inside the filler.
                while self.col > 0 && self.line.get(self.col) == Some(&TAB_FILL) {
                    self.col -= 1;
                }
            }
            b'\t' => self.tab(at),
            _ => {} // BEL, SO/SI, NUL …: nothing to show
        }
    }

    fn esc(&mut self, b: u8, at: SystemTime, emit: &mut impl FnMut(&str, SystemTime)) {
        self.state = State::Ground;
        match b {
            b'[' => {
                self.state = State::Csi;
                self.params = [0; MAX_PARAMS];
                self.nparams = 0;
                self.param_open = false;
                self.private = false;
                self.intermediate = false;
            }
            b']' => self.state = State::Osc,
            b'P' | b'X' | b'^' | b'_' => self.state = State::Str,
            0x1B => self.state = State::Esc,
            0x20..=0x2F => self.state = State::EscIntermediate,
            b'E' => self.newline(at, emit), // NEL
            0x00..=0x1F => {
                // A control inside an escape is executed; the escape continues.
                self.state = State::Esc;
                self.control(b, at, emit);
            }
            _ => {} // RIS, DECSC/DECRC, IND, RI, keypad modes …: nothing to log
        }
    }

    fn param(&self, i: usize, default: u16) -> usize {
        let n = if i < self.nparams { self.params[i] } else { 0 };
        usize::from(if n == 0 { default } else { n })
    }

    fn csi(&mut self, b: u8, at: SystemTime, emit: &mut impl FnMut(&str, SystemTime)) {
        match b {
            b'0'..=b'9' => {
                if self.nparams == 0 {
                    self.nparams = 1;
                }
                if self.nparams <= MAX_PARAMS {
                    let p = &mut self.params[self.nparams - 1];
                    *p = p.saturating_mul(10).saturating_add(u16::from(b - b'0'));
                }
                self.param_open = true;
            }
            b';' | b':' => {
                if self.nparams == 0 {
                    self.nparams = 1;
                }
                self.nparams = (self.nparams + 1).min(MAX_PARAMS + 1);
                self.param_open = false;
            }
            b'<'..=b'?' => self.private = true,
            0x20..=0x2F => self.intermediate = true,
            0x40..=0x7E => {
                self.state = State::Ground;
                self.nparams = self.nparams.min(MAX_PARAMS);
                if !self.private && !self.intermediate {
                    self.csi_final(b, at);
                }
            }
            0x1B => self.state = State::Esc,
            0x00..=0x1F => self.control(b, at, emit),
            _ => self.state = State::Ground, // not a valid CSI byte: the sequence is dropped
        }
    }

    fn csi_final(&mut self, f: u8, at: SystemTime) {
        let len = self.line.len();
        match f {
            b'K' => match self.param(0, 0) {
                0 => self.line.truncate(self.col),
                1 => {
                    for c in self.line.iter_mut().take(self.col.saturating_add(1)) {
                        *c = ' ';
                    }
                }
                2 => self.line.clear(),
                _ => {}
            },
            b'X' => {
                let end = self.col.saturating_add(self.param(0, 1)).min(len);
                for c in self.line.iter_mut().take(end).skip(self.col) {
                    *c = ' ';
                }
            }
            b'P' => {
                if self.col < len {
                    let end = self.col.saturating_add(self.param(0, 1)).min(len);
                    self.line.drain(self.col..end);
                }
            }
            b'@' => {
                if self.col < len {
                    let n = self.param(0, 1).min(MAX_LINE - len.min(MAX_LINE));
                    self.line
                        .splice(self.col..self.col, std::iter::repeat_n(' ', n));
                }
            }
            b'C' => self.col = self.col.saturating_add(self.param(0, 1)).min(MAX_LINE - 1),
            b'D' => self.col = self.col.saturating_sub(self.param(0, 1)),
            b'G' | b'`' => self.col = (self.param(0, 1) - 1).min(MAX_LINE - 1),
            _ => {} // SGR, cursor position, scroll regions, modes …
        }
        if self.line_at.is_none() && !self.line.is_empty() {
            self.line_at = Some(at);
        }
    }

    fn tab(&mut self, at: SystemTime) {
        let stop = ((self.col / TAB) + 1) * TAB;
        let stop = stop.min(MAX_LINE - 1);
        if self.col >= self.line.len() {
            // Like the screen: a tab over empty cells is kept as one tab character (copy shows a tab).
            self.pad_to(self.col);
            self.line.push('\t');
            while self.line.len() < stop {
                self.line.push(TAB_FILL);
            }
            self.line_at.get_or_insert(at);
        }
        self.col = stop;
    }

    fn pad_to(&mut self, col: usize) {
        while self.line.len() < col {
            self.line.push(' ');
        }
    }

    fn put(&mut self, ch: char, at: SystemTime, emit: &mut impl FnMut(&str, SystemTime)) {
        if self.col >= MAX_LINE {
            self.newline(at, emit);
        }
        self.line_at.get_or_insert(at);
        if self.col < self.line.len() {
            self.line[self.col] = ch;
        } else {
            self.pad_to(self.col);
            self.line.push(ch);
        }
        self.col += 1;
    }

    fn newline(&mut self, at: SystemTime, emit: &mut impl FnMut(&str, SystemTime)) {
        self.out.clear();
        for &c in &self.line {
            if c != TAB_FILL {
                self.out.push(c);
            }
        }
        let trimmed = self.out.trim_end_matches(' ');
        emit(trimmed, self.line_at.unwrap_or(at));
        self.reset_line();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plain(input: &[u8]) -> Vec<String> {
        let mut p = PlainText::new();
        let mut lines = Vec::new();
        let t = SystemTime::UNIX_EPOCH;
        p.feed(input, t, &mut |l, _| lines.push(l.to_string()));
        p.finish(t, &mut |l, _| lines.push(l.to_string()));
        lines
    }

    #[test]
    fn colours_titles_and_hyperlinks_leave_only_text() {
        let out = plain(
            b"\x1b]0;user@host: ~\x07\x1b[1;32muser@host\x1b[0m:\x1b[34m~\x1b[0m$ ls\r\n\
              \x1b[38;2;10;20;30mtruecolor\x1b[0m \x1b]8;;https://example.invalid/\x1b\\link\x1b]8;;\x1b\\\r\n",
        );
        assert_eq!(out, ["user@host:~$ ls", "truecolor link"]);
        for l in &out {
            assert!(!l.contains('\x1b'));
        }
    }

    #[test]
    fn carriage_return_overwrites_and_erase_in_line_truncates() {
        assert_eq!(plain(b"10%\r20%\r100%\r\n"), ["100%"]);
        assert_eq!(plain(b"downloading 99%\r\x1b[Kdone\r\n"), ["done"]);
        assert_eq!(plain(b"abcdef\r\x1b[2Kxy\n"), ["xy"]);
        assert_eq!(plain(b"abcdef\x1b[3D\x1b[1K!\n"), ["   !ef"]);
    }

    #[test]
    fn backspace_tab_and_line_editing() {
        assert_eq!(plain(b"pass\x08\x08ssword\r\n"), ["password"]);
        assert_eq!(plain(b"a\tb\r\n"), ["a\tb"]);
        assert_eq!(plain(b"abcdef\r\x1b[2C\x1b[2P\n"), ["abef"]);
        assert_eq!(plain(b"abef\r\x1b[2C\x1b[2@cd\n"), ["abcdef"]);
        assert_eq!(plain(b"abcdef\x1b[3G\x1b[2X\n"), ["ab  ef"]);
    }

    #[test]
    fn utf8_survives_chunk_boundaries_and_bad_bytes_are_replaced() {
        let text = "Привет, мир · 日本語 · ü\r\n".as_bytes();
        for split in 1..text.len() {
            let mut p = PlainText::new();
            let mut lines = Vec::new();
            let t = SystemTime::UNIX_EPOCH;
            p.feed(&text[..split], t, &mut |l, _| lines.push(l.to_string()));
            p.feed(&text[split..], t, &mut |l, _| lines.push(l.to_string()));
            assert_eq!(lines, ["Привет, мир · 日本語 · ü"], "split at {split}");
        }
        assert_eq!(plain(b"a\xffb\xe2\x82\n"), ["a\u{FFFD}b\u{FFFD}"]);
    }

    #[test]
    fn dcs_and_private_modes_and_cancelled_sequences_are_dropped() {
        assert_eq!(
            plain(b"\x1bP1$r0m\x1b\\\x1b[?2004hok\x1b[?2004l\x1b(B\x1b=\r\n"),
            ["ok"]
        );
        // CAN aborts the CSI; the rest is text again.
        assert_eq!(plain(b"\x1b[31\x18x\r\n"), ["x"]);
        // An unterminated OSC swallows text, exactly as on screen.
        assert_eq!(plain(b"a\x1b]0;title"), ["a"]);
    }

    #[test]
    fn line_model_is_bounded() {
        let long = vec![b'x'; MAX_LINE * 2 + 5];
        let out = plain(&long);
        assert_eq!(out.len(), 3);
        assert!(out.iter().all(|l| l.chars().count() <= MAX_LINE));
        let big_move = plain(b"\x1b[65535Cx\n");
        assert_eq!(big_move.len(), 1);
        assert!(big_move[0].len() <= MAX_LINE);
    }

    #[test]
    fn blank_lines_are_kept_and_counted() {
        assert_eq!(plain(b"a\r\n\r\n\nb\n"), ["a", "", "", "b"]);
    }
}
