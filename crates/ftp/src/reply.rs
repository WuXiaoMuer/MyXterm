//! RFC 959 §4.2 server replies (FTP_COMMANDER_R1 m4).
//!
//! A reply is one line `ddd text` or several: `ddd-first`, any lines, `ddd last` with the same code. Reply text is
//! untrusted (it comes from the server, the greeting included): it is kept as raw bytes and only ever shown through
//! [`escape`]. Bounds: [`MAX_LINE`] bytes per line, [`MAX_REPLY_LINES`] lines per reply; the read timeout lives in
//! [`crate::control`].

use crate::error::Error;
use std::fmt;

/// Longest reply (or listing) line accepted, CRLF excluded.
pub const MAX_LINE: usize = 4096;
/// Most lines one multi-line reply may have (FEAT on large servers is ~40).
pub const MAX_REPLY_LINES: usize = 512;
/// Longest reply text kept in an error message (characters, after escaping).
const MAX_ERROR_TEXT: usize = 300;

#[derive(Clone, PartialEq, Eq)]
pub struct Reply {
    code: u16,
    /// Text of each line: for the first and last line without the code and separator; middle lines as sent.
    lines: Vec<Vec<u8>>,
}

impl Reply {
    pub fn code(&self) -> u16 {
        self.code
    }

    pub fn lines(&self) -> &[Vec<u8>] {
        &self.lines
    }

    /// Text of the first line (after the code).
    pub fn first_line(&self) -> &[u8] {
        self.lines.first().map_or(&[][..], Vec::as_slice)
    }

    /// 1xx: positive preliminary (a data transfer is starting).
    pub fn is_preliminary(&self) -> bool {
        self.code / 100 == 1
    }

    /// 2xx: positive completion.
    pub fn is_ok(&self) -> bool {
        self.code / 100 == 2
    }

    /// 3xx: positive intermediate (send the next command of a sequence).
    pub fn is_intermediate(&self) -> bool {
        self.code / 100 == 3
    }

    /// 5xx: permanent negative.
    pub fn is_permanent_error(&self) -> bool {
        self.code / 100 == 5
    }

    /// Escaped, length-capped text for errors and the UI.
    pub fn text(&self) -> ReplyText {
        self.text_scrubbed(None)
    }

    /// As [`Reply::text`], with every occurrence of `secret` replaced first (a server that echoes the password).
    pub(crate) fn text_scrubbed(&self, secret: Option<&[u8]>) -> ReplyText {
        let mut joined = Vec::new();
        for (i, l) in self.lines.iter().enumerate() {
            if i > 0 {
                joined.push(b' ');
            }
            joined.extend_from_slice(l.trim_ascii());
        }
        if let Some(s) = secret.filter(|s| !s.is_empty()) {
            joined = replace_all(&joined, s, b"***");
        }
        let mut text = escape(&joined);
        if text.chars().count() > MAX_ERROR_TEXT {
            text = text.chars().take(MAX_ERROR_TEXT).collect::<String>() + "…";
        }
        ReplyText {
            code: self.code,
            text,
        }
    }
}

impl fmt::Debug for Reply {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Reply({})", self.text())
    }
}

/// A reply reduced to its code and escaped text, safe to show and to put into errors.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReplyText {
    pub code: u16,
    pub text: String,
}

impl fmt::Display for ReplyText {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} {}", self.code, self.text)
    }
}

fn replace_all(hay: &[u8], needle: &[u8], with: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(hay.len());
    let mut i = 0;
    while i < hay.len() {
        if hay[i..].starts_with(needle) {
            out.extend_from_slice(with);
            i += needle.len();
        } else {
            out.push(hay[i]);
            i += 1;
        }
    }
    out
}

/// Untrusted bytes as display text: valid UTF-8 is kept except control characters, bidi overrides and other
/// format characters, which become `\u{..}`; invalid bytes become `\xNN`.
pub fn escape(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len());
    for chunk in bytes.utf8_chunks() {
        for c in chunk.valid().chars() {
            if c.is_control() || is_format_char(c) {
                out.push_str(&format!("\\u{{{:x}}}", c as u32));
            } else {
                out.push(c);
            }
        }
        for b in chunk.invalid() {
            out.push_str(&format!("\\x{b:02X}"));
        }
    }
    out
}

/// Bidi controls and zero-width characters that can make a name or message read differently than it is.
fn is_format_char(c: char) -> bool {
    matches!(c as u32, 0x200B..=0x200F | 0x202A..=0x202E | 0x2060..=0x2069 | 0xFEFF)
}

/// Assembles replies from lines (CRLF already removed).
#[derive(Default)]
pub(crate) struct ReplyParser {
    pending: Option<Reply>,
}

fn code_of(line: &[u8]) -> Option<(u16, Option<u8>)> {
    if line.len() < 3
        || !line[..3].iter().all(u8::is_ascii_digit)
        || !(b'1'..=b'5').contains(&line[0])
    {
        return None;
    }
    let code =
        (line[0] - b'0') as u16 * 100 + (line[1] - b'0') as u16 * 10 + (line[2] - b'0') as u16;
    Some((code, line.get(3).copied()))
}

impl ReplyParser {
    /// Feeds one line; returns the reply when it is complete.
    pub(crate) fn push(&mut self, line: &[u8]) -> Result<Option<Reply>, Error> {
        if line.len() > MAX_LINE {
            return Err(Error::LineTooLong);
        }
        match self.pending.as_mut() {
            None => {
                let (code, sep) = code_of(line)
                    .ok_or(Error::Protocol("reply does not start with a 3-digit code"))?;
                let text = line.get(4..).unwrap_or_default().to_vec();
                match sep {
                    None | Some(b' ') => Ok(Some(Reply {
                        code,
                        lines: vec![text],
                    })),
                    Some(b'-') => {
                        self.pending = Some(Reply {
                            code,
                            lines: vec![text],
                        });
                        Ok(None)
                    }
                    Some(_) => Err(Error::Protocol(
                        "reply code is not followed by a space or '-'",
                    )),
                }
            }
            Some(p) => {
                if p.lines.len() >= MAX_REPLY_LINES {
                    return Err(Error::ReplyTooLong);
                }
                let last = matches!(code_of(line), Some((c, None | Some(b' '))) if c == p.code);
                if last {
                    p.lines.push(line.get(4..).unwrap_or_default().to_vec());
                    Ok(self.pending.take())
                } else {
                    p.lines.push(line.to_vec());
                    Ok(None)
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(lines: &[&[u8]]) -> Result<Vec<Reply>, Error> {
        let mut p = ReplyParser::default();
        let mut out = Vec::new();
        for l in lines {
            if let Some(r) = p.push(l)? {
                out.push(r);
            }
        }
        Ok(out)
    }

    #[test]
    fn single_and_multi_line() {
        let r = parse(&[b"220 Welcome"]).unwrap();
        assert_eq!(r[0].code(), 220);
        assert_eq!(r[0].first_line(), b"Welcome");
        assert!(r[0].is_ok());

        let r = parse(&[
            b"211-Features:",
            b" MLST type*;size*;",
            b"211-not the end",
            b" UTF8",
            b"211 End",
        ])
        .unwrap();
        assert_eq!(r.len(), 1);
        assert_eq!(r[0].code(), 211);
        assert_eq!(r[0].lines().len(), 5);
        assert_eq!(r[0].lines()[2], b"211-not the end");
        assert_eq!(r[0].lines()[4], b"End");

        // A bare code is a complete reply too.
        assert_eq!(parse(&[b"200"]).unwrap()[0].code(), 200);
    }

    #[test]
    fn a_different_code_does_not_end_a_multi_line_reply() {
        let r = parse(&[b"230-hello", b"220 not me", b"230 done", b"200 next"]).unwrap();
        assert_eq!(r.len(), 2);
        assert_eq!(r[0].code(), 230);
        assert_eq!(r[1].code(), 200);
    }

    #[test]
    fn garbage_and_overlong_are_errors() {
        assert!(parse(&[b"hello"]).is_err());
        assert!(parse(&[b"099 x"]).is_err());
        assert!(parse(&[b"600 x"]).is_err());
        assert!(parse(&[b"2a0 x"]).is_err());
        assert!(parse(&[b"200x"]).is_err());
        let long = vec![b'a'; MAX_LINE + 1];
        assert!(matches!(parse(&[&long]), Err(Error::LineTooLong)));
        let mut lines: Vec<&[u8]> = vec![b"211-x"];
        lines.extend(std::iter::repeat_n(&b" y"[..], MAX_REPLY_LINES + 1));
        assert!(matches!(parse(&lines), Err(Error::ReplyTooLong)));
    }

    #[test]
    fn text_is_escaped_capped_and_scrubbed() {
        let r = parse(&[b"530 bad \x1b[31m\xff pass CANARY-pw \xe2\x80\xaex"])
            .unwrap()
            .remove(0);
        let t = r.text_scrubbed(Some(b"CANARY-pw".as_slice()));
        assert!(!t.text.contains("CANARY"));
        assert!(!t.text.contains('\x1b'));
        assert!(t.text.contains("\\x1B") || t.text.contains("\\u{1b}"));
        assert!(t.text.contains("\\xFF"));
        assert!(t.text.contains("\\u{202e}"));
        let long = [b"500 ".to_vec(), vec![b'z'; 4000]].concat();
        let t = parse(&[&long]).unwrap().remove(0).text();
        assert!(t.text.chars().count() <= MAX_ERROR_TEXT + 1);
    }
}
