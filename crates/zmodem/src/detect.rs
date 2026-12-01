//! Finds the hex header a ZMODEM program announces itself with: `sz` sends ZRQINIT (`**\x18B00…`), `rz` sends
//! ZRINIT (`**\x18B01…`).
//!
//! Cost per chunk without a ZDLE byte (0x18, rare in terminal output): one SIMD `memchr`. A candidate counts only with
//! the full header: `*`, ZDLE, `B`, 14 hex digits whose last four are the CRC-16 of the first ten, so random output
//! does not trigger it. A header split across two chunks is found through a carry of at most 17 bytes. Replayed
//! headers (`cat` of a capture) do match; the caller withdraws such an offer when other output follows.

use memchr::memchr_iter;

pub(crate) const ZDLE: u8 = 0x18;
const ZPAD: u8 = b'*';
/// `*` ZDLE `B` + 14 hex digits.
const HEADER_LEN: usize = 17;

/// What the remote program wants.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Offer {
    /// The remote end runs `sz`: it wants to send files to us (ZRQINIT).
    Download,
    /// The remote end runs `rz`: it waits for files from us (ZRINIT).
    Upload,
}

/// One header found in a chunk.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Hit {
    pub offer: Offer,
    /// Where the header starts in the chunk: 0 when it began in the previous chunk. Includes a preceding `*` and
    /// `sz`'s `rz\r` lead-in when they are in this chunk.
    pub start: usize,
    /// Just past the header and the parts of its CR LF XON trailer that are in this chunk.
    pub end: usize,
}

#[derive(Default)]
pub struct Detector {
    carry: [u8; HEADER_LEN],
    carry_len: usize,
}

fn hex(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

/// CRC-16/XMODEM (poly 0x1021, init 0), as ZMODEM uses for hex headers.
pub(crate) fn crc16(data: &[u8]) -> u16 {
    let mut crc: u16 = 0;
    for &b in data {
        crc ^= u16::from(b) << 8;
        for _ in 0..8 {
            crc = if crc & 0x8000 != 0 {
                (crc << 1) ^ 0x1021
            } else {
                crc << 1
            };
        }
    }
    crc
}

/// Checks `h` (`*` ZDLE `B` + 14 hex digits) and returns what it announces.
fn parse(h: &[u8]) -> Option<Offer> {
    if h.len() < HEADER_LEN || h[0] != ZPAD || h[1] != ZDLE || h[2] != b'B' {
        return None;
    }
    let mut bytes = [0u8; 7];
    for (i, b) in bytes.iter_mut().enumerate() {
        *b = (hex(h[3 + 2 * i])? << 4) | hex(h[4 + 2 * i])?;
    }
    let crc = u16::from_be_bytes([bytes[5], bytes[6]]);
    if crc16(&bytes[..5]) != crc {
        return None;
    }
    match bytes[0] {
        0 => Some(Offer::Download),
        1 => Some(Offer::Upload),
        _ => None,
    }
}

/// Whether `part` can be the beginning of a hex header.
fn prefix_ok(part: &[u8]) -> bool {
    part.len() < HEADER_LEN
        && part.iter().enumerate().all(|(i, &b)| match i {
            0 => b == ZPAD,
            1 => b == ZDLE,
            2 => b == b'B',
            _ => hex(b).is_some(),
        })
}

/// Skips the CR, LF (or LF|0x80) and XON that follow a hex header, as far as they are present.
fn trailer(chunk: &[u8], mut i: usize) -> usize {
    if chunk.get(i).is_some_and(|&b| b == b'\r' || b == 0x8d) {
        i += 1;
    }
    if chunk.get(i).is_some_and(|&b| b == b'\n' || b == 0x8a) {
        i += 1;
    }
    if chunk.get(i) == Some(&0x11) {
        i += 1;
    }
    i
}

impl Detector {
    /// The first header in `chunk[from..]`. Call with `from = 0` once per chunk, in stream order (that call also uses
    /// and refreshes the carry); call again with `from = hit.end` for further headers in the same chunk.
    pub fn find(&mut self, chunk: &[u8], from: usize) -> Option<Hit> {
        if from == 0 && self.carry_len > 0 {
            let carried = self.carry_len;
            self.carry_len = 0;
            let need = HEADER_LEN - carried;
            if chunk.len() >= need {
                let mut h = [0u8; HEADER_LEN];
                h[..carried].copy_from_slice(&self.carry[..carried]);
                h[carried..].copy_from_slice(&chunk[..need]);
                if let Some(offer) = parse(&h) {
                    return Some(Hit {
                        offer,
                        start: 0,
                        end: trailer(chunk, need),
                    });
                }
            } else {
                // Still incomplete (tiny chunks): keep the longest tail that can still become a header.
                let mut h = [0u8; HEADER_LEN];
                h[..carried].copy_from_slice(&self.carry[..carried]);
                let n = carried + chunk.len();
                h[carried..n].copy_from_slice(chunk);
                if let Some(i) = (0..n).find(|&i| prefix_ok(&h[i..n])) {
                    self.carry[..n - i].copy_from_slice(&h[i..n]);
                    self.carry_len = n - i;
                }
                return None;
            }
        }
        let tail = chunk.get(from..)?;
        for z in memchr_iter(ZDLE, tail) {
            let z = from + z;
            if z == 0 {
                continue; // a header at the chunk start began in the previous chunk (handled above)
            }
            let star = z - 1;
            if chunk[star] != ZPAD {
                continue;
            }
            let avail = chunk.len() - star;
            if avail < HEADER_LEN {
                // Possibly a header cut by the chunk end: carry it if what we have so far fits.
                let part = &chunk[star..];
                if prefix_ok(part) {
                    self.carry[..part.len()].copy_from_slice(part);
                    self.carry_len = part.len();
                }
                return None;
            }
            if let Some(offer) = parse(&chunk[star..star + HEADER_LEN]) {
                let mut start = star;
                while start > from && chunk[start - 1] == ZPAD {
                    start -= 1;
                }
                if start >= from + 3 && &chunk[start - 3..start] == b"rz\r" {
                    start -= 3;
                }
                return Some(Hit {
                    offer,
                    start,
                    end: trailer(chunk, star + HEADER_LEN),
                });
            }
        }
        // A lone `*` at the very end may be the start of a header.
        if from == 0 && chunk.last() == Some(&ZPAD) && self.carry_len == 0 {
            self.carry[0] = ZPAD;
            self.carry_len = 1;
        }
        None
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) const ZRQINIT: &[u8] = b"**\x18B00000000000000\r\x8a\x11";
    pub(crate) const ZRINIT: &[u8] = b"**\x18B0100000023be50\r\x8a\x11";

    #[test]
    fn crc_matches_the_lrzsz_zrinit() {
        assert_eq!(crc16(&[1, 0, 0, 0, 0x23]), 0xbe50);
    }

    #[test]
    fn finds_both_headers_with_lead_in_and_trailer() {
        let mut d = Detector::default();
        let mut c = b"rz\r".to_vec();
        c.extend_from_slice(ZRQINIT);
        c.extend_from_slice(b"tail");
        let h = d.find(&c, 0).expect("ZRQINIT");
        assert_eq!(h.offer, Offer::Download);
        assert_eq!((h.start, h.end), (0, c.len() - 4));
        let mut c = b"$ rz\r\n".to_vec();
        c.extend_from_slice(ZRINIT);
        let h = d.find(&c, 0).expect("ZRINIT");
        assert_eq!(h.offer, Offer::Upload);
        assert_eq!((h.start, h.end), (6, c.len()));
    }

    #[test]
    fn rejects_a_bad_crc_other_frame_types_and_near_misses() {
        let mut d = Detector::default();
        assert!(d.find(b"**\x18B0100000023be51\r\n", 0).is_none(), "bad CRC");
        // ZFILE (type 4) with a valid CRC is not an offer.
        let crc = crc16(&[4, 0, 0, 0, 0]);
        let h = format!("**\x18B0400000000{crc:04x}");
        assert!(d.find(h.as_bytes(), 0).is_none());
        assert!(
            d.find(b"*\x18A0000000000000000", 0).is_none(),
            "binary header"
        );
        assert!(d.find(b"**\x18B000000000000zz", 0).is_none());
        assert!(d.find(b"plain \x18 output with CAN", 0).is_none());
    }

    #[test]
    fn finds_a_header_split_at_every_position() {
        let mut whole = b"hello ".to_vec();
        whole.extend_from_slice(ZRINIT);
        for cut in 1..whole.len() {
            let mut d = Detector::default();
            let first = d.find(&whole[..cut], 0);
            let second = d.find(&whole[cut..], 0);
            let found = first.or(second).map(|h| h.offer);
            assert_eq!(found, Some(Offer::Upload), "cut at {cut}");
        }
    }

    #[test]
    fn finds_a_header_fed_byte_by_byte() {
        let mut d = Detector::default();
        let mut hits = 0;
        for b in ZRQINIT {
            hits += usize::from(d.find(std::slice::from_ref(b), 0).is_some());
        }
        assert_eq!(hits, 1);
    }

    #[test]
    fn finds_repeated_headers_in_one_chunk() {
        let mut d = Detector::default();
        let mut c = ZRINIT.to_vec();
        c.extend_from_slice(ZRINIT);
        let a = d.find(&c, 0).unwrap();
        let b = d.find(&c, a.end).unwrap();
        assert_eq!(
            (a.start, a.end, b.start, b.end),
            (0, ZRINIT.len(), ZRINIT.len(), c.len())
        );
        assert!(d.find(&c, b.end).is_none());
    }
}
