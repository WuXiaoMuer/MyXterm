//! Explicit FTPS (RFC 4217) TLS set-up (FTP_COMMANDER_R1 B4, Q2).
//!
//! - rustls on the aws-lc-rs provider (already in the build through russh), TLS 1.2 minimum.
//! - Default trust is the **platform verifier** (OS trust store, so enterprise CAs work); the name checked is the
//!   host the session names (an IP needs an IP SAN).
//! - Self-signed / private CA: the host-key model. An untrusted certificate fails with
//!   [`crate::Error::UntrustedCertificate`] carrying subject, SANs, validity and the SHA-256 of the certificate, so
//!   the UI can offer "Trust this certificate for host:port". A caller-supplied [`CertPin`] for that host:port then
//!   accepts exactly that certificate; a different certificate is a hard stop
//!   ([`crate::Error::CertificateChanged`]) even if it would otherwise validate. A pin is only ever applied to the
//!   one session it was given for, so it cannot widen to other hosts.
//! - The data connections use the **same** `ClientConfig` (so the same session store, for the TLS session reuse
//!   vsftpd/ProFTPD/FileZilla Server require) and the same server name, and their certificate must equal the
//!   control connection's.
//!
//! Certificate parsing here (x509-parser) only describes a certificate for the card; it never decides trust.

use crate::error::Error;
use rustls::client::WebPkiServerVerifier;
use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::crypto::CryptoProvider;
use rustls::pki_types::{CertificateDer, ServerName, UnixTime};
use rustls::{ClientConfig, DigitallySignedStruct, RootCertStore, SignatureScheme};
use sha2::{Digest, Sha256};
use std::fmt;
use std::sync::{Arc, Mutex};
use tokio_rustls::TlsConnector;

/// Which roots decide whether a certificate is trusted.
#[derive(Clone, Default)]
pub enum Trust {
    /// The operating system's verifier and trust store (default).
    #[default]
    Platform,
    /// Only these root certificates, no OS store (a private CA; tests).
    Roots(Vec<CertificateDer<'static>>),
}

impl fmt::Debug for Trust {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Trust::Platform => f.write_str("Platform"),
            Trust::Roots(r) => write!(f, "Roots({} certificates)", r.len()),
        }
    }
}

/// SHA-256 of a certificate (DER) the user chose to trust for one host:port.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct CertPin(pub [u8; 32]);

impl fmt::Debug for CertPin {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "CertPin({})", fingerprint_hex(&self.0))
    }
}

/// What the "untrusted certificate" card shows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CertInfo {
    pub subject: String,
    pub issuer: String,
    /// DNS names and IP addresses the certificate is valid for.
    pub sans: Vec<String>,
    /// Validity, seconds since the Unix epoch (UTC); `None` if the certificate could not be parsed.
    pub not_before: Option<i64>,
    pub not_after: Option<i64>,
    /// SHA-256 of the DER certificate: the value to pin.
    pub sha256: [u8; 32],
    /// Why validation failed (the verifier's message).
    pub error: String,
}

pub fn sha256_fingerprint(der: &[u8]) -> [u8; 32] {
    Sha256::digest(der).into()
}

/// `AB:CD:…` (the form browsers and `openssl x509 -fingerprint` print).
pub fn fingerprint_hex(fp: &[u8; 32]) -> String {
    let mut s = String::with_capacity(95);
    for (i, b) in fp.iter().enumerate() {
        if i > 0 {
            s.push(':');
        }
        s.push_str(&format!("{b:02X}"));
    }
    s
}

/// Describes `der` for the card. Never fails: unparseable parts are left empty.
pub fn describe(der: &[u8], error: String) -> CertInfo {
    let mut info = CertInfo {
        subject: String::new(),
        issuer: String::new(),
        sans: Vec::new(),
        not_before: None,
        not_after: None,
        sha256: sha256_fingerprint(der),
        error,
    };
    if let Ok((_, cert)) = x509_parser::parse_x509_certificate(der) {
        info.subject = crate::reply::escape(cert.subject().to_string().as_bytes());
        info.issuer = crate::reply::escape(cert.issuer().to_string().as_bytes());
        info.not_before = Some(cert.validity().not_before.timestamp());
        info.not_after = Some(cert.validity().not_after.timestamp());
        if let Ok(Some(san)) = cert.subject_alternative_name() {
            use x509_parser::extensions::GeneralName;
            for name in san.value.general_names.iter().take(64) {
                match name {
                    GeneralName::DNSName(d) => info.sans.push(crate::reply::escape(d.as_bytes())),
                    GeneralName::IPAddress(ip) => {
                        if let Ok(v4) = <[u8; 4]>::try_from(*ip) {
                            info.sans.push(std::net::Ipv4Addr::from(v4).to_string());
                        } else if let Ok(v6) = <[u8; 16]>::try_from(*ip) {
                            info.sans.push(std::net::Ipv6Addr::from(v6).to_string());
                        }
                    }
                    _ => {}
                }
            }
        }
    }
    info
}

pub(crate) enum CertFailure {
    Untrusted(CertInfo),
    Changed {
        pinned: [u8; 32],
        presented: CertInfo,
    },
}

/// Wraps the real verifier: applies the pin, and remembers why a certificate was refused so the handshake error
/// can become a typed [`Error`].
struct Verifier {
    inner: Arc<dyn ServerCertVerifier>,
    provider: Arc<CryptoProvider>,
    pin: Option<CertPin>,
    failure: Mutex<Option<CertFailure>>,
}

impl fmt::Debug for Verifier {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Verifier")
            .field("pin", &self.pin)
            .finish_non_exhaustive()
    }
}

impl Verifier {
    fn record(&self, failure: CertFailure) {
        if let Ok(mut slot) = self.failure.lock() {
            *slot = Some(failure);
        }
    }
}

impl ServerCertVerifier for Verifier {
    fn verify_server_cert(
        &self,
        end_entity: &CertificateDer<'_>,
        intermediates: &[CertificateDer<'_>],
        server_name: &ServerName<'_>,
        ocsp_response: &[u8],
        now: UnixTime,
    ) -> Result<ServerCertVerified, rustls::Error> {
        if let Some(CertPin(pinned)) = self.pin {
            // The host-key model: the pinned certificate is accepted for this host:port as it is; anything else is a
            // hard stop, even a certificate the OS would accept.
            if sha256_fingerprint(end_entity) == pinned {
                return Ok(ServerCertVerified::assertion());
            }
            let presented = describe(end_entity, "does not match the pinned certificate".into());
            self.record(CertFailure::Changed { pinned, presented });
            return Err(rustls::Error::General(
                "certificate does not match the pinned certificate".into(),
            ));
        }
        match self.inner.verify_server_cert(
            end_entity,
            intermediates,
            server_name,
            ocsp_response,
            now,
        ) {
            Ok(v) => Ok(v),
            Err(e) => {
                self.record(CertFailure::Untrusted(describe(end_entity, e.to_string())));
                Err(e)
            }
        }
    }

    fn verify_tls12_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        rustls::crypto::verify_tls12_signature(
            message,
            cert,
            dss,
            &self.provider.signature_verification_algorithms,
        )
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        rustls::crypto::verify_tls13_signature(
            message,
            cert,
            dss,
            &self.provider.signature_verification_algorithms,
        )
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.provider
            .signature_verification_algorithms
            .supported_schemes()
    }
}

/// One per session: the control connection and every data connection use this connector and name.
pub(crate) struct TlsContext {
    pub(crate) connector: TlsConnector,
    pub(crate) name: ServerName<'static>,
    verifier: Arc<Verifier>,
}

impl TlsContext {
    pub(crate) fn new(
        host: &str,
        trust: &Trust,
        pin: Option<CertPin>,
    ) -> Result<TlsContext, Error> {
        let provider = Arc::new(rustls::crypto::aws_lc_rs::default_provider());
        let inner: Arc<dyn ServerCertVerifier> = match trust {
            Trust::Platform => Arc::new(
                rustls_platform_verifier::Verifier::new(provider.clone())
                    .map_err(|e| Error::Tls(e.to_string()))?,
            ),
            Trust::Roots(roots) => {
                let mut store = RootCertStore::empty();
                for r in roots {
                    store
                        .add(r.clone())
                        .map_err(|e| Error::Tls(e.to_string()))?;
                }
                WebPkiServerVerifier::builder_with_provider(Arc::new(store), provider.clone())
                    .build()
                    .map_err(|e| Error::Tls(e.to_string()))?
            }
        };
        let verifier = Arc::new(Verifier {
            inner,
            provider: provider.clone(),
            pin,
            failure: Mutex::new(None),
        });
        let config = ClientConfig::builder_with_provider(provider)
            .with_protocol_versions(&[&rustls::version::TLS13, &rustls::version::TLS12])
            .map_err(|e| Error::Tls(e.to_string()))?
            .dangerous()
            .with_custom_certificate_verifier(verifier.clone())
            .with_no_client_auth();
        let name = ServerName::try_from(host.to_string())
            .map_err(|_| Error::Tls("invalid server name".into()))?;
        Ok(TlsContext {
            connector: TlsConnector::from(Arc::new(config)),
            name,
            verifier,
        })
    }

    /// Turns a failed handshake into the typed certificate error when the verifier refused the certificate.
    pub(crate) fn handshake_error(&self, e: std::io::Error) -> Error {
        let failure = self.verifier.failure.lock().ok().and_then(|mut f| f.take());
        match failure {
            Some(CertFailure::Untrusted(info)) => Error::UntrustedCertificate(Box::new(info)),
            Some(CertFailure::Changed { pinned, presented }) => Error::CertificateChanged {
                pinned,
                presented: Box::new(presented),
            },
            None => Error::Tls(describe_handshake_io_error(&e)),
        }
    }
}

/// Plain words for a handshake the server ended. A bare "received fatal alert: HandshakeFailure" reads like a
/// client bug; in practice (seen on a public server) it means the server offers nothing MyXterm accepts: TLS 1.2+
/// with a modern cipher, or no certificate is set up at all.
pub(crate) fn describe_handshake_io_error(e: &std::io::Error) -> String {
    use rustls::AlertDescription as A;
    match e
        .get_ref()
        .and_then(|inner| inner.downcast_ref::<rustls::Error>())
    {
        Some(rustls::Error::AlertReceived(
            alert @ (A::HandshakeFailure | A::ProtocolVersion | A::InsufficientSecurity),
        )) => format!(
            "the server ended the TLS handshake ({alert:?}). It offers no TLS version or cipher MyXterm accepts \
             (TLS 1.2 or newer with a current cipher), or it has no certificate set up. No password was sent"
        ),
        _ => e.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_server_that_ends_the_handshake_is_named_as_the_cause() {
        let alert = std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            rustls::Error::AlertReceived(rustls::AlertDescription::HandshakeFailure),
        );
        let text = describe_handshake_io_error(&alert);
        assert!(
            text.starts_with("the server ended the TLS handshake (HandshakeFailure)"),
            "{text}"
        );
        assert!(text.contains("TLS 1.2 or newer"), "{text}");
        // Anything else keeps its own wording.
        let other = std::io::Error::new(std::io::ErrorKind::ConnectionReset, "reset by peer");
        assert_eq!(describe_handshake_io_error(&other), "reset by peer");
    }

    #[test]
    fn fingerprint_format() {
        let fp = [0xABu8; 32];
        let s = fingerprint_hex(&fp);
        assert_eq!(s.len(), 95);
        assert!(s.starts_with("AB:AB:"));
    }

    #[test]
    fn describe_garbage_is_safe() {
        let info = describe(b"not a certificate", "x".into());
        assert!(info.subject.is_empty());
        assert_eq!(info.sha256, sha256_fingerprint(b"not a certificate"));
    }

    #[test]
    fn contexts_build_for_names_and_ips() {
        assert!(TlsContext::new("ftp.example.test", &Trust::Platform, None).is_ok());
        assert!(TlsContext::new("192.0.2.10", &Trust::Platform, None).is_ok());
        assert!(TlsContext::new("2001:db8::1", &Trust::Platform, None).is_ok());
        assert!(TlsContext::new("bad name!", &Trust::Platform, None).is_err());
    }
}
