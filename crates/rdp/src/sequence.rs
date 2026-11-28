//! The order the app accepts helper events in. The helper relays a server's bytes and is untrusted, so the app
//! checks every event against what this connection asked for and what came before; anything out of order ends the
//! connection (the caller kills the helper and shows an error card).
//!
//! Rules (one connection, one [`Sequence`]):
//! - `Stage` only while connecting.
//! - `CertUntrusted` only during the TLS stage and only when the request carried no pin; `CertChanged` only during
//!   the TLS stage, only with a pin, and only naming exactly that pin. Either ends the connection.
//! - `NeedPassword` only during the TLS stage, only for NLA, once.
//! - `Connected` only after the TLS stage (NLA: after `NeedPassword`), and its `nla` flag must equal the requested
//!   security. Once.
//! - `DesktopSize`, `FrameEnd`, `ResizeUnavailable` only while connected.
//! - `Failed` / `Closed` at any time before the end; nothing after the end.

use crate::proto::{Event, Security, Stage};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Step {
    /// Hello done, TCP / X.224 under way.
    Start,
    /// `Stage(Tls)` seen: the certificate decision is next.
    Tls,
    /// NLA: the helper asked for the password (certificate verified).
    Verified,
    Connected,
    Ended,
}

#[derive(Debug)]
pub struct Sequence {
    security: Security,
    pin: Option<[u8; 32]>,
    step: Step,
}

/// Why an event was refused (shown in the error card).
#[derive(Debug, PartialEq, Eq)]
pub struct OutOfOrder(pub &'static str);

impl std::fmt::Display for OutOfOrder {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "the RDP engine sent an unexpected message ({})", self.0)
    }
}

impl Sequence {
    /// For a connection that requested `security` with `pin`.
    pub fn new(security: Security, pin: Option<[u8; 32]>) -> Sequence {
        Sequence {
            security,
            pin,
            step: Step::Start,
        }
    }

    pub fn is_ended(&self) -> bool {
        self.step == Step::Ended
    }

    /// Checks `ev` and advances. An `Err` means the connection must end now.
    pub fn check(&mut self, ev: &Event) -> Result<(), OutOfOrder> {
        use Step::*;
        let next = match (self.step, ev) {
            (Ended, _) => return Err(OutOfOrder("message after the end")),
            (_, Event::Failed { .. } | Event::Closed { .. }) => Ended,
            (_, Event::HelloAck { .. }) => return Err(OutOfOrder("second hello")),
            (Start, Event::Stage(Stage::Tls)) => Tls,
            (Start, Event::Stage(Stage::Connecting)) => Start,
            (Tls | Verified, Event::Stage(Stage::Authenticating | Stage::Negotiating)) => self.step,
            (_, Event::Stage(_)) => return Err(OutOfOrder("connection stage out of order")),
            (Tls, Event::CertUntrusted(_)) if self.pin.is_none() => Ended,
            (_, Event::CertUntrusted(_)) => {
                return Err(OutOfOrder("certificate card outside the TLS check"));
            }
            (Tls, Event::CertChanged { pinned, .. }) if self.pin == Some(*pinned) => Ended,
            (_, Event::CertChanged { .. }) => {
                return Err(OutOfOrder(
                    "changed-certificate report that doesn't match the pin",
                ));
            }
            (Tls, Event::NeedPassword { .. }) if self.security == Security::Nla => Verified,
            (_, Event::NeedPassword { .. }) => {
                return Err(OutOfOrder("password request out of order"));
            }
            (Verified, Event::Connected { nla: true, .. }) if self.security == Security::Nla => {
                Connected
            }
            (Tls, Event::Connected { nla: false, .. }) if self.security == Security::TlsOnly => {
                Connected
            }
            (_, Event::Connected { .. }) => {
                return Err(OutOfOrder(
                    "connected out of order or with the wrong security",
                ));
            }
            (Connected, Event::DesktopSize { .. } | Event::FrameEnd | Event::ResizeUnavailable) => {
                Connected
            }
            (_, Event::DesktopSize { .. } | Event::FrameEnd | Event::ResizeUnavailable) => {
                return Err(OutOfOrder("desktop update before connecting"));
            }
            (_, Event::Rect { .. }) => return Err(OutOfOrder("rect as an event")),
        };
        self.step = next;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use myxterm_tlstrust::CertInfo;

    fn cert() -> Box<CertInfo> {
        Box::new(CertInfo {
            subject: String::new(),
            issuer: String::new(),
            sans: vec![],
            not_before: None,
            not_after: None,
            sha256: [7; 32],
            error: String::new(),
        })
    }

    fn run(seq: &mut Sequence, evs: &[Event]) -> Result<(), OutOfOrder> {
        for e in evs {
            seq.check(e)?;
        }
        Ok(())
    }

    #[test]
    fn the_normal_sequences_pass() {
        let mut s = Sequence::new(Security::Nla, Some([1; 32]));
        run(
            &mut s,
            &[
                Event::Stage(Stage::Connecting),
                Event::Stage(Stage::Tls),
                Event::NeedPassword { nonce: 1 },
                Event::Stage(Stage::Authenticating),
                Event::Connected {
                    width: 800,
                    height: 600,
                    nla: true,
                },
                Event::FrameEnd,
                Event::DesktopSize {
                    width: 1024,
                    height: 768,
                },
                Event::Closed {
                    reason: String::new(),
                },
            ],
        )
        .unwrap();
        assert!(s.is_ended());
        let mut s = Sequence::new(Security::TlsOnly, None);
        run(
            &mut s,
            &[
                Event::Stage(Stage::Connecting),
                Event::Stage(Stage::Tls),
                Event::Stage(Stage::Negotiating),
                Event::Connected {
                    width: 800,
                    height: 600,
                    nla: false,
                },
            ],
        )
        .unwrap();
        // First use: the card ends the connection.
        let mut s = Sequence::new(Security::Nla, None);
        run(
            &mut s,
            &[Event::Stage(Stage::Tls), Event::CertUntrusted(cert())],
        )
        .unwrap();
        assert!(s.is_ended());
    }

    #[test]
    fn a_certificate_card_mid_session_is_refused() {
        let mut s = Sequence::new(Security::Nla, Some([1; 32]));
        run(
            &mut s,
            &[
                Event::Stage(Stage::Tls),
                Event::NeedPassword { nonce: 1 },
                Event::Connected {
                    width: 800,
                    height: 600,
                    nla: true,
                },
            ],
        )
        .unwrap();
        assert!(s.check(&Event::CertUntrusted(cert())).is_err());
        // A pinned connection never gets a first-use card, even during TLS.
        let mut s = Sequence::new(Security::Nla, Some([1; 32]));
        s.check(&Event::Stage(Stage::Tls)).unwrap();
        assert!(s.check(&Event::CertUntrusted(cert())).is_err());
    }

    #[test]
    fn a_changed_report_must_name_the_pin_we_sent() {
        let mut s = Sequence::new(Security::Nla, Some([1; 32]));
        s.check(&Event::Stage(Stage::Tls)).unwrap();
        assert!(
            s.check(&Event::CertChanged {
                pinned: [2; 32],
                presented: cert()
            })
            .is_err()
        );
        let mut s = Sequence::new(Security::Nla, None);
        s.check(&Event::Stage(Stage::Tls)).unwrap();
        assert!(
            s.check(&Event::CertChanged {
                pinned: [1; 32],
                presented: cert()
            })
            .is_err()
        );
    }

    #[test]
    fn password_requests_and_security_are_checked() {
        // Before the TLS stage.
        let mut s = Sequence::new(Security::Nla, None);
        assert!(s.check(&Event::NeedPassword { nonce: 1 }).is_err());
        // On a TLS-only session (the app never opts in to sending one).
        let mut s = Sequence::new(Security::TlsOnly, None);
        s.check(&Event::Stage(Stage::Tls)).unwrap();
        assert!(s.check(&Event::NeedPassword { nonce: 1 }).is_err());
        // Twice.
        let mut s = Sequence::new(Security::Nla, None);
        s.check(&Event::Stage(Stage::Tls)).unwrap();
        s.check(&Event::NeedPassword { nonce: 1 }).unwrap();
        assert!(s.check(&Event::NeedPassword { nonce: 2 }).is_err());
        // Connected claiming NLA on a TLS-only session (the strip would say "NLA").
        let mut s = Sequence::new(Security::TlsOnly, None);
        s.check(&Event::Stage(Stage::Tls)).unwrap();
        assert!(
            s.check(&Event::Connected {
                width: 1,
                height: 1,
                nla: true
            })
            .is_err()
        );
        // NLA connected without ever asking for a password.
        let mut s = Sequence::new(Security::Nla, None);
        s.check(&Event::Stage(Stage::Tls)).unwrap();
        assert!(
            s.check(&Event::Connected {
                width: 1,
                height: 1,
                nla: true
            })
            .is_err()
        );
    }

    #[test]
    fn nothing_after_the_end_and_no_frames_before_connecting() {
        let mut s = Sequence::new(Security::Nla, None);
        assert!(s.check(&Event::FrameEnd).is_err());
        let mut s = Sequence::new(Security::Nla, None);
        s.check(&Event::Failed {
            kind: crate::FailKind::Network,
            message: String::new(),
        })
        .unwrap();
        assert!(s.check(&Event::Stage(Stage::Tls)).is_err());
        assert!(
            s.check(&Event::Closed {
                reason: String::new()
            })
            .is_err()
        );
    }
}
