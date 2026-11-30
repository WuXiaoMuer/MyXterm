//! Certificate pins on disk: one line per `scope host:port`, the trusted certificate's SHA-256.
//!
//! Pins are not secrets (a fingerprint of a public certificate), so they live in a plain file next to the sessions
//! file, not in the keychain (RDP_EMBED research §5). The file is small, read whole, and rewritten atomically
//! (temp file + rename). Lines that don't parse are kept out of the map and dropped on the next write; a pin is only
//! ever looked up by the exact scope, host and port of one session, so it can't widen to another host.
//!
//! Format (`# comment` lines allowed):
//! ```text
//! rdp win-lab.example.test:3389 AB:CD:…:EF
//! ```

use crate::{CertPin, fingerprint_hex, parse_fingerprint};
use std::collections::BTreeMap;
use std::io::Write;
use std::path::{Path, PathBuf};

/// Pins for one protocol ("rdp", "ftps"): the scope keeps an RDP pin from applying to FTPS on the same port.
#[derive(Debug)]
pub struct PinStore {
    path: PathBuf,
    pins: BTreeMap<String, [u8; 32]>,
}

fn key(scope: &str, host: &str, port: u16) -> Option<String> {
    let ok = |s: &str| !s.is_empty() && !s.chars().any(|c| c.is_whitespace() || c.is_control());
    if !ok(scope) || !ok(host) {
        return None;
    }
    Some(format!("{scope} {}:{port}", host.to_ascii_lowercase()))
}

impl PinStore {
    /// Reads `path` (a missing file is an empty store).
    pub fn open(path: &Path) -> std::io::Result<PinStore> {
        let mut pins = BTreeMap::new();
        match std::fs::read_to_string(path) {
            Ok(text) => {
                for line in text.lines().take(100_000) {
                    let line = line.trim();
                    if line.is_empty() || line.starts_with('#') {
                        continue;
                    }
                    let mut parts = line.split_whitespace();
                    let (Some(scope), Some(addr), Some(fp), None) =
                        (parts.next(), parts.next(), parts.next(), parts.next())
                    else {
                        continue;
                    };
                    let Some(fp) = parse_fingerprint(fp) else {
                        continue;
                    };
                    pins.insert(format!("{scope} {}", addr.to_ascii_lowercase()), fp);
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(e),
        }
        Ok(PinStore {
            path: path.to_path_buf(),
            pins,
        })
    }

    pub fn get(&self, scope: &str, host: &str, port: u16) -> Option<CertPin> {
        self.pins
            .get(&key(scope, host, port)?)
            .copied()
            .map(CertPin)
    }

    /// First-use trust: pins `pin` for exactly `scope host:port` and saves the file, **only if nothing is pinned
    /// there yet** (re-read from disk first, so another window's pin counts). An existing pin is never replaced here:
    /// a changed certificate stays a hard stop that only [`PinStore::replace`] (an explicit, separate user action)
    /// can change. `Ok(false)`: something is already pinned (the same certificate or another one).
    pub fn insert_new(
        &mut self,
        scope: &str,
        host: &str,
        port: u16,
        pin: CertPin,
    ) -> std::io::Result<bool> {
        let k = key(scope, host, port)
            .ok_or_else(|| std::io::Error::other("a pin needs a plain host name"))?;
        let fresh = PinStore::open(&self.path)?;
        self.pins = fresh.pins;
        if self.pins.contains_key(&k) {
            return Ok(false);
        }
        self.pins.insert(k, pin.0);
        self.save()?;
        Ok(true)
    }

    /// Replaces whatever is pinned for `scope host:port` (an explicit "replace the trusted certificate" action,
    /// never the first-use card).
    pub fn replace(
        &mut self,
        scope: &str,
        host: &str,
        port: u16,
        pin: CertPin,
    ) -> std::io::Result<()> {
        let k = key(scope, host, port)
            .ok_or_else(|| std::io::Error::other("a pin needs a plain host name"))?;
        let fresh = PinStore::open(&self.path)?;
        self.pins = fresh.pins;
        self.pins.insert(k, pin.0);
        self.save()
    }

    pub fn remove(&mut self, scope: &str, host: &str, port: u16) -> std::io::Result<()> {
        if let Some(k) = key(scope, host, port)
            && self.pins.remove(&k).is_some()
        {
            return self.save();
        }
        Ok(())
    }

    fn save(&self) -> std::io::Result<()> {
        let mut text =
            String::from("# MyXterm trusted server certificates (SHA-256). Not secret.\n");
        for (k, fp) in &self.pins {
            text.push_str(k);
            text.push(' ');
            text.push_str(&fingerprint_hex(fp));
            text.push('\n');
        }
        if let Some(dir) = self.path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        // A name of our own: two windows saving at once never write the same temp file.
        static SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let n = SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let tmp = self
            .path
            .with_extension(format!("tmp.{}.{n}", std::process::id()));
        {
            let mut f = std::fs::File::create(&tmp)?;
            f.write_all(text.as_bytes())?;
            f.sync_all()?;
        }
        std::fs::rename(&tmp, &self.path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("myxterm-pins-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        d.join("cert_pins.txt")
    }

    #[test]
    fn pins_are_per_scope_host_and_port() {
        let p = tmp("scope");
        let mut s = PinStore::open(&p).unwrap();
        assert!(s.get("rdp", "Host.Example", 3389).is_none());
        assert!(
            s.insert_new("rdp", "Host.Example", 3389, CertPin([7; 32]))
                .unwrap()
        );
        let s = PinStore::open(&p).unwrap();
        assert_eq!(s.get("rdp", "host.example", 3389), Some(CertPin([7; 32])));
        assert!(s.get("rdp", "host.example", 3390).is_none());
        assert!(s.get("ftps", "host.example", 3389).is_none());
        assert!(s.get("rdp", "other.example", 3389).is_none());
    }

    #[test]
    fn first_use_trust_never_replaces_an_existing_pin() {
        let p = tmp("no-overwrite");
        let mut a = PinStore::open(&p).unwrap();
        // Another window (another store on the same file) pins first.
        let mut b = PinStore::open(&p).unwrap();
        assert!(b.insert_new("rdp", "h", 3389, CertPin([1; 32])).unwrap());
        // A stale store can't overwrite it with an attacker's certificate.
        assert!(!a.insert_new("rdp", "h", 3389, CertPin([2; 32])).unwrap());
        assert_eq!(
            PinStore::open(&p).unwrap().get("rdp", "h", 3389),
            Some(CertPin([1; 32]))
        );
        // Only the explicit replace changes it.
        a.replace("rdp", "h", 3389, CertPin([2; 32])).unwrap();
        assert_eq!(
            PinStore::open(&p).unwrap().get("rdp", "h", 3389),
            Some(CertPin([2; 32]))
        );
        // Saving leaves no temp file behind.
        let left: Vec<_> = std::fs::read_dir(p.parent().unwrap())
            .unwrap()
            .filter_map(|e| e.ok())
            .filter(|e| e.file_name().to_string_lossy().contains(".tmp"))
            .collect();
        assert!(left.is_empty());
    }

    #[test]
    fn bad_lines_are_ignored_and_names_with_spaces_refused() {
        let p = tmp("bad");
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(
            &p,
            "# c\nrdp a:1 nothex\nrdp b:2 AB\nrdp c:3 x y z w\n\nrdp ok:3389 ".to_string()
                + &fingerprint_hex(&[1; 32])
                + "\n",
        )
        .unwrap();
        let mut s = PinStore::open(&p).unwrap();
        assert_eq!(s.get("rdp", "ok", 3389), Some(CertPin([1; 32])));
        assert!(s.get("rdp", "a", 1).is_none());
        assert!(
            s.insert_new("rdp", "two words", 1, CertPin([0; 32]))
                .is_err()
        );
        s.remove("rdp", "ok", 3389).unwrap();
        assert!(PinStore::open(&p).unwrap().get("rdp", "ok", 3389).is_none());
    }
}
