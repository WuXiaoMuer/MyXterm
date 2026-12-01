//! Extra escaping of the bytes we send, so that a terminal client between us and the remote `rz` (OpenSSH's `~`
//! escapes after a newline, nested `telnet`'s `^]`, `cu`/`tip`) can't act on file data (design review ZMODEM_R1 M4).
//!
//! zmodem2 escapes CR but not LF, so file data can contain LF `~` `.`: typed into an `ssh` client that is a hop in the
//! chain, that disconnects it, and `~~` silently eats a byte (the same subpacket then fails its CRC on every retry).
//! ZMODEM receivers decode ZDLE followed by any byte with bits 0x60 = 0x40 as that byte XOR 0x40 (lrzsz `zdlread`,
//! zmodem2's table), so outside hex headers we may escape more than the sender would. Always escaped: LF, CR|0x80
//! is already escaped by zmodem2, LF|0x80, `^]` and `^]`|0x80. With `all_controls` (the retry mode after a failed
//! upload): every byte < 0x20 or in 0x80..0xA0.

use crate::detect::ZDLE;

#[derive(Debug, Default, Clone)]
pub struct EscapeGuard {
    /// The previous byte was an unescaped ZDLE from the sender: this one is its pair and passes as it is.
    after_zdle: bool,
    /// Inside a hex header (from ZDLE `B` to its LF): framing, passes as it is.
    hex: bool,
    /// Just after a hex header's LF: an XON may follow and passes as it is.
    hex_tail: bool,
    all_controls: bool,
}

impl EscapeGuard {
    pub fn new(all_controls: bool) -> EscapeGuard {
        EscapeGuard {
            all_controls,
            ..EscapeGuard::default()
        }
    }

    fn needs(&self, b: u8) -> bool {
        matches!(b, 0x0a | 0x8a | 0x1d | 0x9d) || (self.all_controls && b & 0x60 == 0)
    }

    /// Appends `input`, escaped, to `out`. Keeps its state across calls (a pair or header split between writes).
    pub fn encode(&mut self, input: &[u8], out: &mut Vec<u8>) {
        out.reserve(input.len() + input.len() / 32 + 8);
        for &b in input {
            if self.after_zdle {
                self.after_zdle = false;
                out.push(b);
                if b == b'B' {
                    self.hex = true;
                }
                continue;
            }
            if self.hex {
                out.push(b);
                if b == b'\n' || b == 0x8a {
                    self.hex = false;
                    self.hex_tail = true;
                }
                continue;
            }
            if std::mem::take(&mut self.hex_tail) && b == 0x11 {
                out.push(b);
                continue;
            }
            if b == ZDLE {
                self.after_zdle = true;
                out.push(b);
            } else if self.needs(b) {
                out.push(ZDLE);
                out.push(b ^ 0x40);
            } else {
                out.push(b);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hex_headers_pass_unchanged_and_data_lf_is_escaped() {
        let mut g = EscapeGuard::new(false);
        let mut out = Vec::new();
        g.encode(b"**\x18B0100000023be50\r\n\x11", &mut out);
        assert_eq!(out, b"**\x18B0100000023be50\r\n\x11");
        out.clear();
        // A binary data run: LF ~ . must not survive raw; an escape pair from the sender passes as is.
        g.encode(b"a\n~.\x18M\x1d\x8a", &mut out);
        assert_eq!(out, b"a\x18J~.\x18M\x18\x5d\x18\xca");
    }

    #[test]
    fn a_pair_split_between_writes_is_kept() {
        let mut g = EscapeGuard::new(true);
        let mut out = Vec::new();
        g.encode(b"\x18", &mut out);
        g.encode(b"\x6b", &mut out); // ZDLE ZCRCW: frame end, never re-escaped
        assert_eq!(out, b"\x18\x6b");
    }

    #[test]
    fn all_controls_mode_escapes_every_control_byte_and_decodes_back() {
        let mut g = EscapeGuard::new(true);
        let data: Vec<u8> = (0u8..=255).filter(|&b| b != ZDLE).collect();
        let mut out = Vec::new();
        g.encode(&data, &mut out);
        // Decode like a ZMODEM receiver.
        let mut dec = Vec::new();
        let mut it = out.iter();
        while let Some(&b) = it.next() {
            if b == ZDLE {
                let n = *it.next().unwrap();
                assert_eq!(n & 0x60, 0x40, "every escape we add is decodable");
                dec.push(n ^ 0x40);
            } else {
                assert!(b & 0x60 != 0, "no raw control byte left: {b:#x}");
                dec.push(b);
            }
        }
        assert_eq!(dec, data);
    }
}
