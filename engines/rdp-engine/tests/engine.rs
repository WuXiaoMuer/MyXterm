//! The real helper binary, driven through `myxterm_rdp::Client`, against small fake servers on loopback.
//! No RDP server and no password needed: these run everywhere.
//!
//! - P-4: a server that doesn't select NLA, or only offers Standard RDP Security, ends in a typed error.
//! - P-2: with the certificate refused (unknown, or pinned and changed), the server receives **zero bytes** after
//!   the TLS handshake attempt: no CredSSP message leaves the client.
//! - A pinned certificate is accepted and the client proceeds to CredSSP.

use myxterm_rdp::proto::{Command, ConnectRequest, Event, FailKind, SecretText, Security};
use myxterm_rdp::{Client, Update};
use rustls::pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer};
use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::Path;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, channel};
use std::time::Duration;
use zeroize::Zeroizing;

const ENGINE: &str = env!("CARGO_BIN_EXE_myxterm-rdp-engine");

fn request(port: u16, security: Security, pin: Option<[u8; 32]>) -> ConnectRequest {
    ConnectRequest {
        address_host: "127.0.0.1".into(),
        address_port: port,
        server_name: "rdp.example.test".into(),
        width: 1024,
        height: 768,
        scale: 100,
        security,
        pin,
        username: "tester".into(),
        domain: String::new(),
        send_password_without_nla: false,
    }
}

fn start(req: ConnectRequest) -> (Client, Receiver<()>) {
    let (tx, rx) = channel();
    let client = Client::spawn(
        Path::new(ENGINE),
        req,
        Box::new(move || {
            let _ = tx.send(());
        }),
    )
    .expect("spawn engine");
    (client, rx)
}

/// Polls until `done` says stop; returns everything seen.
fn collect(client: &Client, rx: &Receiver<()>, done: impl Fn(&Update) -> bool) -> Vec<Update> {
    let mut all = Vec::new();
    let deadline = std::time::Instant::now() + Duration::from_secs(30);
    loop {
        let left = deadline.saturating_duration_since(std::time::Instant::now());
        assert!(!left.is_zero(), "timed out; saw {all:?}");
        let _ = rx.recv_timeout(left.min(Duration::from_millis(500)));
        let mut batch = Vec::new();
        client.poll(&mut batch);
        let stop = batch.iter().any(&done);
        all.extend(batch);
        if stop {
            return all;
        }
    }
}

fn is_final(u: &Update) -> bool {
    matches!(
        u,
        Update::Exited(_)
            | Update::Event(Event::Failed { .. })
            | Update::Event(Event::CertUntrusted(_))
            | Update::Event(Event::CertChanged { .. })
            | Update::Event(Event::Connected { .. })
    )
}

/// Reads the client's X.224 Connection Request (one TPKT).
fn read_tpkt(s: &mut impl Read) -> Vec<u8> {
    let mut head = [0u8; 4];
    s.read_exact(&mut head).expect("tpkt header");
    assert_eq!(head[0], 3, "TPKT version");
    let len = usize::from(u16::from_be_bytes([head[2], head[3]]));
    let mut rest = vec![0u8; len - 4];
    s.read_exact(&mut rest).expect("tpkt body");
    rest
}

/// X.224 Connection Confirm with an RDP_NEG_RSP (type 2) or RDP_NEG_FAILURE (type 3).
fn confirm(neg_type: u8, value: u32) -> Vec<u8> {
    let mut v = vec![0x03, 0x00, 0x00, 0x13, 0x0E, 0xD0, 0, 0, 0x12, 0x34, 0x00];
    v.extend_from_slice(&[neg_type, 0x00, 0x08, 0x00]);
    v.extend_from_slice(&value.to_le_bytes());
    v
}

/// The protocols the client asked for in its Connection Request (RDP_NEG_REQ.requestedProtocols).
fn requested_protocols(cr: &[u8]) -> u32 {
    let n = cr.len();
    u32::from_le_bytes([cr[n - 4], cr[n - 3], cr[n - 2], cr[n - 1]])
}

const PROTOCOL_SSL: u32 = 1;
const PROTOCOL_HYBRID: u32 = 2;
const PROTOCOL_HYBRID_EX: u32 = 8;

fn fake_x224(answer: Vec<u8>) -> (u16, std::thread::JoinHandle<u32>) {
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = l.local_addr().unwrap().port();
    let h = std::thread::spawn(move || {
        let (mut s, _) = l.accept().unwrap();
        let cr = read_tpkt(&mut s);
        s.write_all(&answer).unwrap();
        let _ = s.flush();
        std::thread::sleep(Duration::from_millis(300));
        requested_protocols(&cr)
    });
    (port, h)
}

/// The helper asked for the password (it does only after a verified certificate).
fn asked_password(updates: &[Update]) -> bool {
    updates
        .iter()
        .any(|u| matches!(u, Update::Event(Event::NeedPassword)))
}

fn failure(updates: &[Update]) -> Option<FailKind> {
    updates.iter().find_map(|u| match u {
        Update::Event(Event::Failed { kind, .. }) => Some(*kind),
        _ => None,
    })
}

#[test]
fn nla_session_offers_only_nla_and_refuses_a_tls_only_server() {
    let (port, server) = fake_x224(confirm(2, PROTOCOL_SSL));
    let (client, rx) = start(request(port, Security::Nla, None));
    let seen = collect(&client, &rx, is_final);
    let asked = server.join().unwrap();
    assert_eq!(
        asked & PROTOCOL_SSL,
        0,
        "an NLA session must not offer TLS-only ({asked:#x})"
    );
    assert_ne!(asked & (PROTOCOL_HYBRID | PROTOCOL_HYBRID_EX), 0);
    assert_eq!(failure(&seen), Some(FailKind::NlaNotOffered), "{seen:?}");
    assert!(!asked_password(&seen), "{seen:?}");
}

#[test]
fn standard_rdp_security_only_server_is_refused() {
    // RDP_NEG_FAILURE SSL_NOT_ALLOWED_BY_SERVER: "the server only uses Standard RDP Security".
    let (port, server) = fake_x224(confirm(3, 2));
    let (client, rx) = start(request(port, Security::TlsOnly, None));
    let seen = collect(&client, &rx, is_final);
    let asked = server.join().unwrap();
    assert_eq!(
        asked, PROTOCOL_SSL,
        "TLS-only asks for SSL only, never standard security"
    );
    assert_eq!(
        failure(&seen),
        Some(FailKind::StandardSecurityOnly),
        "{seen:?}"
    );
}

#[test]
fn server_requiring_nla_on_a_tls_only_session_is_a_clear_error() {
    // RDP_NEG_FAILURE HYBRID_REQUIRED_BY_SERVER.
    let (port, server) = fake_x224(confirm(3, 5));
    let (client, rx) = start(request(port, Security::TlsOnly, None));
    let seen = collect(&client, &rx, is_final);
    server.join().unwrap();
    match seen.iter().find_map(|u| match u {
        Update::Event(Event::Failed { message, .. }) => Some(message.clone()),
        _ => None,
    }) {
        Some(m) => assert!(m.contains("requires Network Level Authentication"), "{m}"),
        None => panic!("no failure: {seen:?}"),
    }
}

struct Cert {
    der: CertificateDer<'static>,
    key: PrivateKeyDer<'static>,
}

fn self_signed() -> Cert {
    let key = rcgen::KeyPair::generate().unwrap();
    let cert = rcgen::CertificateParams::new(vec!["rdp.example.test".to_string()])
        .unwrap()
        .self_signed(&key)
        .unwrap();
    Cert {
        der: cert.der().clone(),
        key: PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(key.serialize_der())),
    }
}

/// Selects HYBRID, then runs a TLS server with `cert`. Returns how many application bytes it read after the
/// handshake (`None` if the handshake failed) and how many raw bytes arrived after the client's Finished.
fn fake_tls(cert: Cert) -> (u16, std::thread::JoinHandle<Option<usize>>) {
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = l.local_addr().unwrap().port();
    let h = std::thread::spawn(move || {
        let (mut s, _) = l.accept().unwrap();
        s.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        let _ = read_tpkt(&mut s);
        s.write_all(&confirm(2, PROTOCOL_HYBRID)).unwrap();
        let provider = Arc::new(rustls::crypto::aws_lc_rs::default_provider());
        let cfg = rustls::ServerConfig::builder_with_provider(provider)
            .with_safe_default_protocol_versions()
            .unwrap()
            .with_no_client_auth()
            .with_single_cert(vec![cert.der.clone()], cert.key.clone_key())
            .unwrap();
        let mut conn = rustls::ServerConnection::new(Arc::new(cfg)).unwrap();
        let mut tls = rustls::Stream::new(&mut conn, &mut s);
        let mut buf = [0u8; 4096];
        // `read` drives the handshake; it fails when the client aborts it with an alert.
        tls.read(&mut buf).ok()
    });
    (port, h)
}

#[test]
fn unknown_certificate_stops_before_credssp_and_shows_its_fingerprint() {
    let cert = self_signed();
    let fp = myxterm_tlstrust::sha256_fingerprint(&cert.der);
    let (port, server) = fake_tls(cert);
    let (client, rx) = start(request(port, Security::Nla, None));
    let seen = collect(&client, &rx, is_final);
    let app_bytes = server.join().unwrap();
    assert_eq!(app_bytes, None, "the handshake must fail: no CredSSP bytes");
    assert!(
        !asked_password(&seen),
        "no password is asked for (no keychain read) before the certificate decision: {seen:?}"
    );
    match seen.iter().find_map(|u| match u {
        Update::Event(Event::CertUntrusted(info)) => Some(info.clone()),
        _ => None,
    }) {
        Some(info) => {
            assert_eq!(info.sha256, fp);
            assert!(info.sans.iter().any(|s| s == "rdp.example.test"));
        }
        None => panic!("no certificate card: {seen:?}"),
    }
}

#[test]
fn changed_certificate_on_a_pinned_host_is_a_hard_stop() {
    let cert = self_signed();
    let presented = myxterm_tlstrust::sha256_fingerprint(&cert.der);
    let (port, server) = fake_tls(cert);
    let (client, rx) = start(request(port, Security::Nla, Some([0x11; 32])));
    let seen = collect(&client, &rx, is_final);
    assert_eq!(
        server.join().unwrap(),
        None,
        "no CredSSP bytes after a refused certificate"
    );
    assert!(
        !asked_password(&seen),
        "no password for a changed certificate: {seen:?}"
    );
    assert!(
        seen.iter().any(|u| matches!(u,
            Update::Event(Event::CertChanged { pinned, presented: p })
                if *pinned == [0x11; 32] && p.sha256 == presented)),
        "{seen:?}"
    );
}

#[test]
fn pinned_certificate_is_accepted_and_credssp_starts() {
    let cert = self_signed();
    let pin = myxterm_tlstrust::sha256_fingerprint(&cert.der);
    let (port, server) = fake_tls(cert);
    let (client, rx) = start(request(port, Security::Nla, Some(pin)));
    // The certificate is verified, so the helper asks; the answer goes out only now.
    let mut seen = collect(&client, &rx, |u| {
        is_final(u) || matches!(u, Update::Event(Event::NeedPassword))
    });
    assert!(asked_password(&seen), "{seen:?}");
    client.send(&Command::Password(SecretText(Zeroizing::new(
        "not-a-real-password".into(),
    ))));
    seen.extend(collect(&client, &rx, is_final));
    let app = server.join().unwrap();
    assert!(
        app.is_some_and(|n| n > 0),
        "the client sends its first CredSSP TSRequest after a pinned handshake ({app:?})"
    );
    // The fake server then hangs up: an authentication or network failure, never a certificate card.
    assert!(
        !seen.iter().any(|u| matches!(
            u,
            Update::Event(Event::CertUntrusted(_)) | Update::Event(Event::CertChanged { .. })
        )),
        "{seen:?}"
    );
}

#[test]
fn engine_exits_when_the_app_goes_away() {
    // A listener that never answers: the engine sits in X.224 negotiation until its stdin closes.
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = l.local_addr().unwrap().port();
    let (client, rx) = start(request(port, Security::Nla, None));
    let _ = l.accept().unwrap();
    std::thread::sleep(Duration::from_millis(200));
    client.disconnect();
    drop(client);
    drop(rx);
    // Nothing to assert on the process from here without platform APIs: Client's reaper kills it after the grace
    // period. The test checks that dropping never blocks.
}
