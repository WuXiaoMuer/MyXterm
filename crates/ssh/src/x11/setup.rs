//! The X11 connection setup packet a forwarded client sends first, checked before anything reaches the local X server.
//!
//! Layout: byte order (`B` big / `l` little), unused, major (2), minor (2), auth name length (2), auth data length (2),
//! unused (2); then the name and the data, each padded to 4 bytes. Lengths are in the client's byte order.
//!
//! The only credential a remote client can legitimately hold is the fake `MIT-MAGIC-COOKIE-1` our `x11-req` gave the
//! server, so the header must announce exactly an 18-byte name and 16 bytes of data: at most 48 bytes are ever read
//! (X11_R1 Q3). The outgoing packet is built fresh with the real cookie (or none).

use zeroize::Zeroizing;

pub const HEADER: usize = 12;
pub const NAME: &[u8] = super::xauth::MIT_MAGIC_COOKIE;
/// The rest after the header for the only accepted form: 18-byte name padded to 20, then 16 bytes of data.
pub const BODY: usize = 20 + 16;

fn pad4(n: usize) -> usize {
    (n + 3) & !3
}

/// Byte order and protocol version from a checked header.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Header {
    pub order: u8,
    pub major: [u8; 2],
    pub minor: [u8; 2],
}

/// Checks the 12-byte header: a known byte order and exactly the fake cookie's name and data lengths.
pub fn check_header(h: &[u8; HEADER]) -> Result<Header, &'static str> {
    let order = h[0];
    let u16_at = |i: usize| match order {
        b'B' => Ok(u16::from_be_bytes([h[i], h[i + 1]])),
        b'l' => Ok(u16::from_le_bytes([h[i], h[i + 1]])),
        _ => Err("unknown byte order"),
    };
    let n = u16_at(6)?;
    let d = u16_at(8)?;
    if usize::from(n) != NAME.len() || d != 16 {
        return Err("not the forwarded MIT-MAGIC-COOKIE-1");
    }
    Ok(Header {
        order,
        major: [h[2], h[3]],
        minor: [h[4], h[5]],
    })
}

/// Checks the 36 bytes after the header: the name, then the fake cookie (compared in constant time).
pub fn check_body(body: &[u8; BODY], fake: &[u8; 16]) -> Result<(), &'static str> {
    if &body[..NAME.len()] != NAME {
        return Err("not the forwarded MIT-MAGIC-COOKIE-1");
    }
    if !ct_eq(&body[20..36], fake) {
        return Err("wrong authentication cookie");
    }
    Ok(())
}

pub fn ct_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (x, y) in a.iter().zip(b) {
        diff |= x ^ y;
    }
    std::hint::black_box(diff) == 0
}

/// The packet sent to the local X server: same byte order and version, the real cookie (`None`: no authentication,
/// a 12-byte packet), zero padding.
pub fn rewrite(h: Header, real: Option<&[u8]>) -> Zeroizing<Vec<u8>> {
    let (name, data): (&[u8], &[u8]) = match real {
        Some(d) => (NAME, d),
        None => (b"", b""),
    };
    let mut v = Zeroizing::new(Vec::with_capacity(
        HEADER + pad4(name.len()) + pad4(data.len()),
    ));
    let enc = |x: u16| {
        if h.order == b'B' {
            x.to_be_bytes()
        } else {
            x.to_le_bytes()
        }
    };
    v.push(h.order);
    v.push(0);
    v.extend_from_slice(&h.major);
    v.extend_from_slice(&h.minor);
    v.extend_from_slice(&enc(name.len() as u16));
    v.extend_from_slice(&enc(data.len() as u16));
    v.extend_from_slice(&[0, 0]);
    v.extend_from_slice(name);
    v.resize(HEADER + pad4(name.len()), 0);
    v.extend_from_slice(data);
    v.resize(HEADER + pad4(name.len()) + pad4(data.len()), 0);
    v
}

/// A client's setup packet (tests and the in-process fixture).
pub fn client_packet(order: u8, name: &[u8], data: &[u8]) -> Vec<u8> {
    let enc = |x: u16| {
        if order == b'B' {
            x.to_be_bytes()
        } else {
            x.to_le_bytes()
        }
    };
    let mut v = vec![order, 0];
    v.extend_from_slice(&enc(11));
    v.extend_from_slice(&enc(0));
    v.extend_from_slice(&enc(name.len() as u16));
    v.extend_from_slice(&enc(data.len() as u16));
    v.extend_from_slice(&[0, 0]);
    v.extend_from_slice(name);
    v.resize(HEADER + pad4(name.len()), 0);
    v.extend_from_slice(data);
    v.resize(HEADER + pad4(name.len()) + pad4(data.len()), 0);
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    const FAKE: [u8; 16] = [7; 16];

    fn split(p: &[u8]) -> ([u8; HEADER], [u8; BODY]) {
        (
            p[..HEADER].try_into().unwrap(),
            p[HEADER..HEADER + BODY].try_into().unwrap(),
        )
    }

    #[test]
    fn accepts_the_fake_cookie_in_both_byte_orders() {
        for order in *b"Bl" {
            let p = client_packet(order, NAME, &FAKE);
            assert_eq!(p.len(), 48);
            let (h, b) = split(&p);
            let hdr = check_header(&h).unwrap();
            check_body(&b, &FAKE).unwrap();
            let real = [0xAB; 16];
            let out = rewrite(hdr, Some(&real));
            assert_eq!(&out[..], &client_packet(order, NAME, &real)[..]);
            let none = rewrite(hdr, None);
            assert_eq!(none.len(), 12);
            assert_eq!(&none[..], &client_packet(order, b"", b"")[..]);
            assert_eq!(&none[2..4], &h[2..4], "version kept");
        }
    }

    #[test]
    fn refuses_anything_else() {
        let mut wrong = FAKE;
        wrong[15] ^= 1;
        let (h, b) = split(&client_packet(b'l', NAME, &wrong));
        check_header(&h).unwrap();
        assert!(check_body(&b, &FAKE).is_err());
        let mut p = client_packet(b'l', NAME, &FAKE);
        p[0] = b'X';
        assert!(check_header(&split(&p).0).is_err());
        // Other names or lengths are refused from the header alone, before more is read.
        for (name, data) in [
            (&b"XDM-AUTHORIZATION-1"[..], &[0u8; 16][..]),
            (NAME, &[0u8; 15][..]),
            (b"", b""),
        ] {
            let p = client_packet(b'B', name, data);
            let h: [u8; HEADER] = p[..HEADER].try_into().unwrap();
            assert!(check_header(&h).is_err());
        }
        // Same length, different name.
        let mut p = client_packet(b'B', NAME, &FAKE);
        p[HEADER] = b'X';
        let (h, b) = split(&p);
        check_header(&h).unwrap();
        assert!(check_body(&b, &FAKE).is_err());
        // Huge lengths in the header.
        let mut h = [0u8; HEADER];
        h[0] = b'B';
        h[6..10].copy_from_slice(&[0xff, 0xff, 0xff, 0xff]);
        assert!(check_header(&h).is_err());
    }

    #[test]
    fn constant_time_compare() {
        assert!(ct_eq(b"abc", b"abc"));
        assert!(!ct_eq(b"abc", b"abd"));
        assert!(!ct_eq(b"abc", b"ab"));
    }
}
