//! Wake-on-LAN: the magic packet is 6 × `0xFF` followed by the target MAC 16 times (102 bytes), sent as a UDP
//! broadcast to port 9 (discard). Sent only on an explicit click.

use crate::validate::Mac;
use std::net::{Ipv4Addr, SocketAddrV4};

/// The UDP port magic packets go to.
pub const PORT: u16 = 9;
/// Copies sent per click (UDP broadcast is lossy; NICs ignore repeats).
pub const COPIES: u32 = 3;
pub const PACKET_LEN: usize = 6 + 16 * 6;

pub fn magic_packet(mac: &Mac) -> [u8; PACKET_LEN] {
    let mut p = [0xFFu8; PACKET_LEN];
    for chunk in p[6..].as_chunks_mut::<6>().0 {
        chunk.copy_from_slice(mac);
    }
    p
}

pub fn format_mac(mac: &Mac) -> String {
    mac.iter()
        .map(|b| format!("{b:02x}"))
        .collect::<Vec<_>>()
        .join(":")
}

/// Sends `copies` magic packets to `to` (broadcast enabled on the socket).
pub(crate) async fn send(mac: &Mac, to: SocketAddrV4, copies: u32) -> Result<(), String> {
    let sock = tokio::net::UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0))
        .await
        .map_err(|e| format!("couldn't open a UDP socket: {e}"))?;
    sock.set_broadcast(true)
        .map_err(|e| format!("broadcast isn't allowed: {e}"))?;
    let packet = magic_packet(mac);
    for i in 0..copies {
        if i > 0 {
            tokio::time::sleep(std::time::Duration::from_millis(100)).await;
        }
        let n = sock
            .send_to(&packet, to)
            .await
            .map_err(|e| format!("couldn't send to {to}: {e}"))?;
        if n != PACKET_LEN {
            return Err(format!("only {n} of {PACKET_LEN} bytes were sent"));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn packet_bytes() {
        let mac = [0x00, 0x11, 0x22, 0xaa, 0xbb, 0xcc];
        let p = magic_packet(&mac);
        assert_eq!(p.len(), 102);
        assert_eq!(&p[..6], &[0xFF; 6]);
        for i in 0..16 {
            assert_eq!(&p[6 + i * 6..12 + i * 6], &mac, "repeat {i}");
        }
        assert_eq!(format_mac(&mac), "00:11:22:aa:bb:cc");
    }

    #[test]
    fn sends_to_a_local_listener() {
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        rt.block_on(async {
            let rx = tokio::net::UdpSocket::bind("127.0.0.1:0").await.unwrap();
            let std::net::SocketAddr::V4(to) = rx.local_addr().unwrap() else {
                unreachable!()
            };
            let mac = [0x02, 0x00, 0x5e, 0x10, 0x20, 0x30];
            send(&mac, to, 2).await.unwrap();
            let mut buf = [0u8; 200];
            for _ in 0..2 {
                let (n, _) = rx.recv_from(&mut buf).await.unwrap();
                assert_eq!(&buf[..n], &magic_packet(&mac)[..]);
            }
        });
    }
}
