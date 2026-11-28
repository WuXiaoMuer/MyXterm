//! Against a real RDP server: xrdp on the Linux CI runner (`.github/workflows/rdp-interop.yml`). Ignored by default;
//! runs only with `MYXTERM_RDP_TEST=1`. The job creates a throwaway user with a random password and passes it in
//! `MYXTERM_RDP_TEST_USER` / `MYXTERM_RDP_TEST_PASSWORD`; nothing here has a default password.
//!
//! What it proves on that server: first use shows the certificate card with xrdp's certificate; the pinned
//! connection gets frames, takes input and disconnects cleanly; a wrong pin is a hard stop; an NLA-only session is
//! refused by a server without NLA (xrdp) instead of falling back.

use myxterm_rdp::proto::{Command, ConnectRequest, Event, FailKind, SecretText, Security};
use myxterm_rdp::{Client, Update};
use std::path::Path;
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant};
use zeroize::Zeroizing;

const ENGINE: &str = env!("CARGO_BIN_EXE_myxterm-rdp-engine");

struct Env {
    host: String,
    port: u16,
    user: String,
    password: Zeroizing<String>,
}

fn env() -> Option<Env> {
    if std::env::var("MYXTERM_RDP_TEST").ok().as_deref() != Some("1") {
        eprintln!("skipped: set MYXTERM_RDP_TEST=1 (CI job rdp-interop)");
        return None;
    }
    Some(Env {
        host: std::env::var("MYXTERM_RDP_TEST_HOST").unwrap_or_else(|_| "127.0.0.1".into()),
        port: std::env::var("MYXTERM_RDP_TEST_PORT")
            .ok()
            .and_then(|p| p.parse().ok())
            .unwrap_or(3389),
        user: std::env::var("MYXTERM_RDP_TEST_USER").expect("MYXTERM_RDP_TEST_USER"),
        password: Zeroizing::new(
            std::env::var("MYXTERM_RDP_TEST_PASSWORD").expect("MYXTERM_RDP_TEST_PASSWORD"),
        ),
    })
}

fn request(e: &Env, security: Security, pin: Option<[u8; 32]>, send_pw: bool) -> ConnectRequest {
    ConnectRequest {
        address_host: e.host.clone(),
        address_port: e.port,
        server_name: e.host.clone(),
        width: 1024,
        height: 768,
        scale: 100,
        security,
        pin,
        username: e.user.clone(),
        domain: String::new(),
        send_password_without_nla: send_pw,
    }
}

fn start(req: ConnectRequest) -> (Client, Receiver<()>) {
    let (tx, rx) = channel();
    let c = Client::spawn(
        Path::new(ENGINE),
        req,
        Box::new(move || {
            let _ = tx.send(());
        }),
    )
    .expect("spawn engine");
    (c, rx)
}

fn wait(
    client: &Client,
    rx: &Receiver<()>,
    secs: u64,
    done: impl Fn(&Update) -> bool,
) -> Vec<Update> {
    let mut all = Vec::new();
    let deadline = Instant::now() + Duration::from_secs(secs);
    while Instant::now() < deadline {
        let _ = rx.recv_timeout(Duration::from_millis(200));
        let mut batch = Vec::new();
        client.poll(&mut batch);
        let stop = batch.iter().any(&done);
        all.extend(batch);
        if stop {
            break;
        }
    }
    all
}

fn first_use_pin(e: &Env) -> [u8; 32] {
    let (c, rx) = start(request(e, Security::TlsOnly, None, false));
    let seen = wait(&c, &rx, 30, |u| {
        matches!(
            u,
            Update::Exited(_)
                | Update::Event(Event::CertUntrusted(_))
                | Update::Event(Event::Failed { .. })
        )
    });
    let info = seen
        .iter()
        .find_map(|u| match u {
            Update::Event(Event::CertUntrusted(i)) => Some(i.clone()),
            _ => None,
        })
        .unwrap_or_else(|| {
            panic!("xrdp's self-signed certificate must be untrusted at first use: {seen:?}")
        });
    eprintln!(
        "xrdp certificate: subject {:?}, sha256 {}",
        info.subject,
        myxterm_tlstrust::fingerprint_hex(&info.sha256)
    );
    info.sha256
}

/// Waits for pixels: some damage and at least one non-black pixel.
fn wait_for_frame(c: &Client, rx: &Receiver<()>) -> (u16, u16) {
    let deadline = Instant::now() + Duration::from_secs(30);
    let mut size = (0, 0);
    while Instant::now() < deadline {
        let _ = rx.recv_timeout(Duration::from_millis(200));
        let mut batch = Vec::new();
        c.poll(&mut batch);
        for u in &batch {
            match u {
                Update::Event(Event::Connected { width, height, .. }) => size = (*width, *height),
                Update::Event(Event::Failed { kind, message }) => {
                    panic!("failed: {kind:?} {message}")
                }
                Update::Exited(why) => panic!("engine exited: {why:?}"),
                _ => {}
            }
        }
        let drawn = c.with_framebuffer(|fb| {
            let damaged = !fb.take_damage().is_empty();
            damaged
                && fb
                    .data()
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .any(|p| p[0] | p[1] | p[2] != 0)
        });
        if drawn && size != (0, 0) {
            return size;
        }
    }
    panic!("no frame from xrdp within 30 s");
}

fn send_input_and_disconnect(c: &Client, rx: &Receiver<()>, size: (u16, u16)) {
    let (w, h) = size;
    c.send_all(&[
        Command::MouseMove { x: w / 2, y: h / 2 },
        Command::MouseButton {
            button: 0,
            down: true,
        },
        Command::MouseButton {
            button: 0,
            down: false,
        },
        Command::Key {
            scancode: 0x1E,
            down: true,
        },
        Command::Key {
            scancode: 0x1E,
            down: false,
        },
        Command::Unicode {
            ch: 'x',
            down: true,
        },
        Command::Unicode {
            ch: 'x',
            down: false,
        },
        Command::Wheel {
            vertical: true,
            units: -120,
        },
        Command::ReleaseAll,
    ]);
    // The session must still be alive after input (a server that disliked it would drop us).
    let after = wait(c, rx, 3, |u| matches!(u, Update::Exited(_)));
    assert!(
        !after.iter().any(|u| matches!(
            u,
            Update::Exited(Some(_)) | Update::Event(Event::Failed { .. })
        )),
        "input broke the session: {after:?}"
    );
    c.disconnect();
    let end = wait(c, rx, 15, |u| matches!(u, Update::Exited(_)));
    assert!(
        end.iter().any(|u| matches!(u, Update::Exited(None))),
        "clean exit after disconnect: {end:?}"
    );
}

#[test]
#[ignore = "needs an RDP server: MYXTERM_RDP_TEST=1 (CI job rdp-interop)"]
fn xrdp_end_to_end() {
    let Some(e) = env() else { return };
    let pin = first_use_pin(&e);

    // 1. TLS-only (xrdp has no NLA), pinned, no password sent: xrdp's own logon screen is drawn.
    let (c, rx) = start(request(&e, Security::TlsOnly, Some(pin), false));
    let size = wait_for_frame(&c, &rx);
    eprintln!("logon screen: {}x{}", size.0, size.1);
    send_input_and_disconnect(&c, &rx, size);
    drop(c);

    // 2. TLS-only with the explicit per-session opt-in to send the throwaway user's password. xrdp then skips its
    //    logon screen and starts an X session; the runner has no X server, so no pixels may follow. What this
    //    checks: the connection sequence with credentials completes and the session ends cleanly. That xrdp
    //    accepted the password is checked by the CI job in xrdp's log ("login successful for user ...").
    let (c, rx) = start(request(&e, Security::TlsOnly, Some(pin), true));
    // The helper asks only after the pinned certificate is verified; the password goes out only then.
    let asked = wait(&c, &rx, 30, |u| {
        matches!(
            u,
            Update::Exited(_)
                | Update::Event(Event::NeedPassword { .. })
                | Update::Event(Event::Failed { .. })
        )
    });
    let nonce = asked
        .iter()
        .find_map(|u| match u {
            Update::Event(Event::NeedPassword { nonce }) => Some(*nonce),
            _ => None,
        })
        .unwrap_or_else(|| panic!("the helper asks for the password after TLS: {asked:?}"));
    c.send(&Command::Password {
        nonce,
        secret: SecretText(e.password.clone()),
    });
    let seen = wait(&c, &rx, 30, |u| {
        matches!(
            u,
            Update::Exited(_)
                | Update::Event(Event::Connected { .. })
                | Update::Event(Event::Failed { .. })
        )
    });
    let size = seen
        .iter()
        .find_map(|u| match u {
            Update::Event(Event::Connected { width, height, .. }) => Some((*width, *height)),
            _ => None,
        })
        .unwrap_or_else(|| panic!("the signed-in connection must complete: {seen:?}"));
    eprintln!("signed-in connection: {}x{}", size.0, size.1);
    send_input_and_disconnect(&c, &rx, size);
    drop(c);

    // 3. A wrong pin is a hard stop.
    let (c, rx) = start(request(&e, Security::TlsOnly, Some([0x5A; 32]), false));
    let seen = wait(&c, &rx, 30, |u| matches!(u, Update::Exited(_)));
    assert!(
        seen.iter()
            .any(|u| matches!(u, Update::Event(Event::CertChanged { .. }))),
        "{seen:?}"
    );
    drop(c);

    // 4. NLA required: xrdp doesn't offer it, so the session is refused (no fallback to TLS-only).
    let (c, rx) = start(request(&e, Security::Nla, Some(pin), false));
    let seen = wait(&c, &rx, 30, |u| {
        matches!(
            u,
            Update::Exited(_) | Update::Event(Event::Connected { .. })
        )
    });
    let failed = seen.iter().find_map(|u| match u {
        Update::Event(Event::Failed { kind, message }) => Some((*kind, message.clone())),
        _ => None,
    });
    match failed {
        Some((FailKind::NlaNotOffered, _)) | Some((FailKind::StandardSecurityOnly, _)) => {}
        other => panic!("an NLA session against xrdp must be refused, got {other:?} / {seen:?}"),
    }
}
