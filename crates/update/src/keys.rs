//! The two compiled-in public keys (UPDATE_SYSTEM.md "Keys"): the **release key** signs `latest.json`; the **root
//! key** (kept offline) signs only "the release key is now X" statements. Both come from `crates/update/keys/*.pub`
//! (minisign format). Until the owner puts real keys there, [`compiled`] returns [`NotConfigured`] and the app says
//! "updates are not configured for this build" instead of trusting anything. Test keys exist only in tests.

use base64::Engine as _;
use std::fmt;

/// The files as committed. A file whose non-comment lines don't hold a minisign key means "not configured".
const ROOT_PUB: &str = include_str!("../keys/root.pub");
const RELEASE_PUB: &str = include_str!("../keys/release.pub");
/// Rotation sequence number of the compiled-in release key: 0 for the first key; after a root-signed rotation to
/// key N the app is rebuilt with that key and `N` here (docs/release/UPDATE_KEYS.md "Rotation").
pub const RELEASE_KEY_SEQ: u32 = 0;

/// A minisign Ed25519 public key.
#[derive(Clone, PartialEq, Eq)]
pub struct Key {
    pk: minisign_verify::PublicKey,
    b64: String,
    id: [u8; 8],
}

impl fmt::Debug for Key {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Key({})", self.fingerprint())
    }
}

impl Key {
    /// From the base64 line of a `.pub` file (`RW…`).
    pub fn from_base64(b64: &str) -> Result<Key, String> {
        let b64 = b64.trim();
        let pk = minisign_verify::PublicKey::from_base64(b64)
            .map_err(|e| format!("not a minisign public key ({e})"))?;
        let raw = base64::engine::general_purpose::STANDARD
            .decode(b64)
            .map_err(|_| "not base64".to_string())?;
        let mut id = [0u8; 8];
        id.copy_from_slice(raw.get(2..10).ok_or("short key")?);
        Ok(Key {
            pk,
            b64: b64.to_string(),
            id,
        })
    }

    /// From a minisign `.pub` file: `untrusted comment: …` then the key line. Lines starting with `#` are ignored.
    /// `Ok(None)`: the file holds no key (the placeholder that ships until the owner adds one).
    pub fn from_pub_file(text: &str) -> Result<Option<Key>, String> {
        let mut lines = text
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty() && !l.starts_with('#'));
        let Some(first) = lines.next() else {
            return Ok(None);
        };
        let key_line = if first.starts_with("untrusted comment:") {
            lines.next().ok_or("the key line is missing")?
        } else {
            first
        };
        Key::from_base64(key_line).map(Some)
    }

    /// The key id as minisign prints it (`minisign -V` / the `.pub` comment): 16 upper-case hex digits.
    pub fn fingerprint(&self) -> String {
        let mut le = self.id;
        le.reverse();
        le.iter().map(|b| format!("{b:02X}")).collect()
    }

    /// Last 8 hex digits, for the one-line "Signed by … `ABCD1234`".
    pub fn short(&self) -> String {
        let f = self.fingerprint();
        f[f.len() - 8..].to_string()
    }

    pub fn base64(&self) -> &str {
        &self.b64
    }

    /// Verifies a minisign signature (pre-hashed mode only; legacy signatures are refused).
    pub fn verify(&self, data: &[u8], sig: &minisign_verify::Signature) -> Result<(), SigFailure> {
        self.pk.verify(data, sig, false).map_err(|e| match e {
            minisign_verify::Error::UnexpectedKeyId => SigFailure::OtherKey,
            _ => SigFailure::Invalid,
        })
    }
}

/// Why one key didn't verify a signature.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SigFailure {
    /// Made with a different key (key id differs).
    OtherKey,
    /// Right key id, but the signature doesn't match the data (tampered or truncated).
    Invalid,
}

/// The trust anchors of one build.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Anchors {
    pub root: Key,
    pub release: Key,
    pub release_seq: u32,
}

/// This build has no release or root key: it never trusts any update data.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NotConfigured;

impl fmt::Display for NotConfigured {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "Updates are not configured for this build (no signing keys)."
        )
    }
}

/// The compiled-in anchors.
pub fn compiled() -> Result<Anchors, NotConfigured> {
    anchors_from(ROOT_PUB, RELEASE_PUB, RELEASE_KEY_SEQ)
}

/// Anchors from `.pub` file texts (both must hold a key, and they must differ).
pub fn anchors_from(root: &str, release: &str, seq: u32) -> Result<Anchors, NotConfigured> {
    let root = Key::from_pub_file(root)
        .ok()
        .flatten()
        .ok_or(NotConfigured)?;
    let release = Key::from_pub_file(release)
        .ok()
        .flatten()
        .ok_or(NotConfigured)?;
    if root == release {
        return Err(NotConfigured);
    }
    Ok(Anchors {
        root,
        release,
        release_seq: seq,
    })
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A fresh unencrypted minisign key pair (test only).
    pub(crate) struct TestKey {
        pub pk: minisign::PublicKey,
        pub sk: minisign::SecretKey,
    }

    impl TestKey {
        pub(crate) fn new() -> TestKey {
            let kp = minisign::KeyPair::generate_unencrypted_keypair().expect("keypair");
            TestKey {
                pk: kp.pk,
                sk: kp.sk,
            }
        }

        pub(crate) fn key(&self) -> Key {
            Key::from_base64(&self.pk.to_base64()).expect("key")
        }

        pub(crate) fn pub_file(&self) -> String {
            self.pk.to_box().expect("box").into_string()
        }

        /// A detached signature file for `data`, as `minisign -S` writes it.
        pub(crate) fn sign(&self, data: &[u8]) -> String {
            minisign::sign(
                Some(&self.pk),
                &self.sk,
                std::io::Cursor::new(data),
                Some("timestamp:1764583200\tfile:latest.json"),
                None,
            )
            .expect("sign")
            .into_string()
        }
    }

    #[test]
    fn the_committed_key_files_are_the_owners_keys() {
        let has_key = |t: &str| Key::from_pub_file(t).ok().flatten().is_some();
        assert_eq!(
            compiled().is_ok(),
            has_key(ROOT_PUB) && has_key(RELEASE_PUB),
            "compiled() trusts exactly the committed keys"
        );
        assert_eq!(Key::from_pub_file("# placeholder\n\n"), Ok(None));
        // The owner's keys (docs/release/UPDATE_KEYS.md): this build must trust them and nothing else.
        let root = Key::from_pub_file(ROOT_PUB)
            .expect("root.pub parses")
            .expect("root key");
        let release = Key::from_pub_file(RELEASE_PUB)
            .expect("release.pub parses")
            .expect("release key");
        assert!(compiled().is_ok(), "updates are configured");
        assert!(
            ROOT_PUB.contains(&root.fingerprint())
                && root.fingerprint().contains("753A77D291127F54")
        );
        assert!(
            RELEASE_PUB.contains(&release.fingerprint())
                && release.fingerprint().contains("EFF1EAAB9C2FA7DF")
        );
        assert_ne!(root, release);
    }

    #[test]
    fn pub_files_parse_and_fingerprints_match_minisign() {
        let k = TestKey::new();
        let parsed = Key::from_pub_file(&k.pub_file()).expect("ok").expect("key");
        assert_eq!(parsed, k.key());
        // minisign writes "untrusted comment: minisign public key <ID>" with the same id.
        assert!(
            k.pub_file().contains(&parsed.fingerprint()),
            "{} in {}",
            parsed.fingerprint(),
            k.pub_file()
        );
        assert_eq!(parsed.short().len(), 8);
        assert!(Key::from_pub_file("untrusted comment: x\nnot-a-key").is_err());
        assert!(Key::from_base64("RWQ=").is_err());
    }

    #[test]
    fn anchors_need_two_different_keys() {
        let (a, b) = (TestKey::new(), TestKey::new());
        assert!(anchors_from(&a.pub_file(), &b.pub_file(), 0).is_ok());
        assert_eq!(
            anchors_from(&a.pub_file(), &a.pub_file(), 0),
            Err(NotConfigured)
        );
        assert_eq!(anchors_from("# none", &b.pub_file(), 0), Err(NotConfigured));
    }

    #[test]
    fn verify_accepts_only_the_right_key_and_unchanged_data() {
        let (a, b) = (TestKey::new(), TestKey::new());
        let sig = minisign_verify::Signature::decode(&a.sign(b"hello")).expect("sig");
        assert_eq!(a.key().verify(b"hello", &sig), Ok(()));
        assert_eq!(a.key().verify(b"hellO", &sig), Err(SigFailure::Invalid));
        assert_eq!(b.key().verify(b"hello", &sig), Err(SigFailure::OtherKey));
    }
}
