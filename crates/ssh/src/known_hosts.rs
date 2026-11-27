//! OpenSSH `known_hosts` reading, matching and atomic appending (SSH-008).
//!
//! Supported: plain host patterns with `*` / `?` wildcards and `!` negation, `[host]:port` entries, hashed `|1|salt|hash`
//! entries (HMAC-SHA1, as OpenSSH's `HashKnownHosts`), `#` comments and the `@revoked` / `@cert-authority` markers.
//! Host certificates are not validated yet, so a host that is covered only by an `@cert-authority` line is **refused**
//! rather than offered as "unknown": trust-on-first-use there would silently downgrade the administrator's CA policy.
//!
//! A line whose host field parses but whose key does not (an `ssh-dss` key this build can't read, a truncated blob, a broken
//! `@revoked` line) still pins its host: such a host is never offered as first use, it is refused as
//! [`HostKeyCheck::Unverifiable`] (SSH_ENGINE_R1 B2). Lines whose host field can't be parsed are skipped and reported.
//! A UTF-8 byte-order mark at the start of a file is ignored.

use data_encoding::BASE64;
use hmac::{Hmac, KeyInit, Mac};
use russh::keys::ssh_key::{Algorithm, HashAlg, PublicKey};
use sha1::Sha1;
use std::fmt;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

/// Hard cap on a known_hosts file we read (bounded everything). 10k hosts with three keys each is about 3 MiB.
const MAX_FILE_BYTES: u64 = 32 * 1024 * 1024;
/// SHA-1 output size, which is also the salt size OpenSSH writes.
const HASH_LEN: usize = 20;

/// A server's public host key.
#[derive(Clone, PartialEq, Eq)]
pub struct HostKey(PublicKey);

impl HostKey {
    pub(crate) fn new(key: PublicKey) -> HostKey {
        // Comments never take part in comparisons or in what we write.
        HostKey(PublicKey::new(key.key_data().clone(), ""))
    }

    pub(crate) fn public(&self) -> &PublicKey {
        &self.0
    }

    /// Parses `"<algorithm> <base64>"` (an optional trailing comment is ignored).
    pub fn from_openssh(text: &str) -> Result<HostKey, String> {
        let mut it = text.split_whitespace();
        let (Some(alg), Some(b64)) = (it.next(), it.next()) else {
            return Err("expected \"<algorithm> <base64>\"".into());
        };
        parse_key(alg, b64).map(HostKey::new)
    }

    /// `SHA256:<base64>`, exactly as OpenSSH prints it.
    pub fn fingerprint(&self) -> String {
        self.0.fingerprint(HashAlg::Sha256).to_string()
    }

    /// Key algorithm name, for example `ssh-ed25519` or `ssh-rsa`.
    pub fn algorithm(&self) -> String {
        self.0.algorithm().as_str().to_string()
    }

    /// `"<algorithm> <base64>"`.
    pub fn to_openssh(&self) -> String {
        self.openssh_text().unwrap_or_default()
    }

    fn openssh_text(&self) -> io::Result<String> {
        self.0
            .to_openssh()
            .map(|s| s.trim().to_string())
            .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e.to_string()))
    }
}

impl fmt::Debug for HostKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "HostKey({} {})", self.algorithm(), self.fingerprint())
    }
}

/// Result of looking a presented host key up.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HostKeyCheck {
    /// A plain entry for this host carries exactly this key.
    Known,
    /// Nothing is recorded for this host. Carries the presented key's SHA256 fingerprint.
    Unknown(String),
    /// The host has recorded keys and none of them is the presented one. Always refused.
    Changed {
        /// Fingerprint of the recorded key (one of the same algorithm when there is one).
        expected: String,
        /// Fingerprint of the key the server presented.
        got: String,
        /// 1-based line of the recorded key.
        line: usize,
    },
    /// The presented key is listed under `@revoked` for this host. Always refused.
    Revoked(String),
    /// The host is only covered by `@cert-authority`, which this engine cannot validate yet. Always refused.
    CertAuthorityUnsupported(String),
    /// A recorded entry for this host (plain or `@revoked`) has a key this build cannot read, so the presented key cannot
    /// be compared with it. Always refused, like Changed: the host is pinned, it is not a first use.
    Unverifiable {
        /// Fingerprint of the presented key.
        got: String,
        /// 1-based line of the unreadable entry.
        line: usize,
        reason: String,
    },
}

/// What [`KnownHosts::add`] did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AddOutcome {
    /// The line was appended.
    Added,
    /// The exact key is already recorded for this host; nothing was written.
    AlreadyKnown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Marker {
    None,
    CertAuthority,
    Revoked,
}

#[derive(Debug, Clone)]
struct Pattern {
    negated: bool,
    /// Lower-cased.
    text: String,
}

#[derive(Debug, Clone)]
enum Hosts {
    Patterns(Vec<Pattern>),
    Hashed { salt: Vec<u8>, hash: Vec<u8> },
}

#[derive(Debug, Clone)]
struct Entry {
    line: usize,
    marker: Marker,
    hosts: Hosts,
    /// `Err(reason)`: the host field is valid but the key can't be used. The entry still pins its host.
    key: Result<PublicKey, String>,
}

impl Entry {
    fn usable(&self) -> Option<&PublicKey> {
        self.key.as_ref().ok()
    }
}

/// A line that was not used, with the reason (shown in a known-hosts manager; never contains key material).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SkippedLine {
    pub line: usize,
    pub reason: String,
}

/// Parsed known_hosts data (possibly from several files, in order).
#[derive(Debug, Clone, Default)]
pub struct KnownHosts {
    entries: Vec<Entry>,
    skipped: Vec<SkippedLine>,
}

/// The name OpenSSH looks up: `host` on port 22, `[host]:port` otherwise. Host names compare case-insensitively.
pub fn lookup_name(host: &str, port: u16) -> String {
    let host = host.to_ascii_lowercase();
    if port == 22 {
        host
    } else {
        format!("[{host}]:{port}")
    }
}

fn parse_key(alg: &str, b64: &str) -> Result<PublicKey, String> {
    let key = russh::keys::parse_public_key_base64(b64).map_err(|e| format!("bad key: {e}"))?;
    // The type field must agree with the blob, or a line could claim one algorithm and carry another.
    if key.algorithm().as_str() != alg {
        return Err(format!(
            "key type field `{alg}` does not match the key blob `{}`",
            key.algorithm().as_str()
        ));
    }
    Ok(key)
}

fn parse_hosts(field: &str) -> Result<Hosts, String> {
    if let Some(rest) = field.strip_prefix("|1|") {
        let (salt, hash) = rest.split_once('|').ok_or("hashed entry without hash")?;
        let salt = BASE64
            .decode(salt.as_bytes())
            .map_err(|_| "hashed entry: bad salt")?;
        let hash = BASE64
            .decode(hash.as_bytes())
            .map_err(|_| "hashed entry: bad hash")?;
        if hash.len() != HASH_LEN || salt.is_empty() {
            return Err("hashed entry: wrong length".into());
        }
        return Ok(Hosts::Hashed { salt, hash });
    }
    if field.starts_with('|') {
        return Err("unsupported hash format".into());
    }
    let patterns: Vec<Pattern> = field
        .split(',')
        .filter(|p| !p.is_empty())
        .map(|p| match p.strip_prefix('!') {
            Some(rest) => Pattern {
                negated: true,
                text: rest.to_ascii_lowercase(),
            },
            None => Pattern {
                negated: false,
                text: p.to_ascii_lowercase(),
            },
        })
        .collect();
    if patterns.is_empty() {
        return Err("empty host field".into());
    }
    Ok(Hosts::Patterns(patterns))
}

/// OpenSSH `match_pattern`: `*` matches any run (including empty), `?` exactly one character. Inputs are lower-cased.
fn wildcard_match(name: &[u8], pattern: &[u8]) -> bool {
    let (mut n, mut p) = (0usize, 0usize);
    let mut star: Option<(usize, usize)> = None;
    while n < name.len() {
        match pattern.get(p) {
            Some(b'*') => {
                star = Some((p, n));
                p += 1;
            }
            Some(&c) if c == b'?' || c == name[n] => {
                n += 1;
                p += 1;
            }
            _ => match star {
                Some((sp, sn)) => {
                    p = sp + 1;
                    n = sn + 1;
                    star = Some((sp, sn + 1));
                }
                None => return false,
            },
        }
    }
    pattern[p..].iter().all(|&c| c == b'*')
}

fn hashed_match(name: &str, salt: &[u8], hash: &[u8]) -> bool {
    let Ok(mut mac) = <Hmac<Sha1> as KeyInit>::new_from_slice(salt) else {
        return false;
    };
    mac.update(name.as_bytes());
    // Constant-time comparison.
    mac.verify_slice(hash).is_ok()
}

impl Hosts {
    /// OpenSSH `match_hostname` semantics: a matching negated pattern excludes the line even if another pattern matches.
    fn matches(&self, name: &str) -> bool {
        match self {
            Hosts::Hashed { salt, hash } => hashed_match(name, salt, hash),
            Hosts::Patterns(patterns) => {
                let mut positive = false;
                for p in patterns {
                    if wildcard_match(name.as_bytes(), p.text.as_bytes()) {
                        if p.negated {
                            return false;
                        }
                        positive = true;
                    }
                }
                positive
            }
        }
    }
}

impl KnownHosts {
    /// Parses known_hosts text. Never fails: unusable lines are listed in [`KnownHosts::skipped_lines`].
    pub fn parse(text: &str) -> KnownHosts {
        let mut kh = KnownHosts::default();
        kh.extend_from(text);
        kh
    }

    fn extend_from(&mut self, text: &str) {
        // Notepad writes a BOM; `trim` does not remove U+FEFF, and the first host would then never match.
        let text = text.strip_prefix('\u{feff}').unwrap_or(text);
        for (idx, raw) in text.lines().enumerate() {
            let line = idx + 1;
            let trimmed = raw.trim();
            if trimmed.is_empty() || trimmed.starts_with('#') {
                continue;
            }
            match Self::parse_line(trimmed, line) {
                Ok(entry) => {
                    if let Err(reason) = &entry.key {
                        self.skipped.push(SkippedLine {
                            line,
                            reason: format!("{reason} (the host stays pinned)"),
                        });
                    }
                    self.entries.push(entry);
                }
                Err(reason) => self.skipped.push(SkippedLine { line, reason }),
            }
        }
    }

    fn parse_line(text: &str, line: usize) -> Result<Entry, String> {
        let mut fields = text.split_whitespace();
        let mut first = fields.next().ok_or("empty line")?;
        let marker = if first.starts_with('@') {
            let m = match first {
                "@cert-authority" => Marker::CertAuthority,
                "@revoked" => Marker::Revoked,
                other => return Err(format!("unknown marker `{other}`")),
            };
            first = fields.next().ok_or("marker without host field")?;
            m
        } else {
            Marker::None
        };
        let hosts = parse_hosts(first)?;
        let key = match (fields.next(), fields.next()) {
            (Some(alg), Some(b64)) => parse_key(alg, b64),
            (Some(_), None) => Err("missing key".to_string()),
            _ => Err("missing key type".to_string()),
        };
        Ok(Entry {
            line,
            marker,
            hosts,
            key,
        })
    }

    /// Loads and concatenates the given files in order. A missing file counts as empty; any other I/O error is returned.
    pub fn load(paths: &[PathBuf]) -> io::Result<KnownHosts> {
        let mut kh = KnownHosts::default();
        for path in paths {
            match read_bounded(path) {
                Ok(text) => kh.extend_from(&text),
                Err(e) if e.kind() == io::ErrorKind::NotFound => {}
                Err(e) => return Err(e),
            }
        }
        Ok(kh)
    }

    /// Lines that were skipped (malformed, unsupported key types, unknown markers).
    pub fn skipped_lines(&self) -> &[SkippedLine] {
        &self.skipped
    }

    /// Number of entries with a usable key.
    pub fn len(&self) -> usize {
        self.entries.iter().filter(|e| e.usable().is_some()).count()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Looks the presented key up for `host:port`.
    pub fn check(&self, host: &str, port: u16, key: &HostKey) -> HostKeyCheck {
        let name = lookup_name(host, port);
        let got = key.fingerprint();
        let presented = key.public().key_data();
        let matching: Vec<&Entry> = self
            .entries
            .iter()
            .filter(|e| e.hosts.matches(&name))
            .collect();

        let same = |e: &&Entry| e.usable().is_some_and(|k| k.key_data() == presented);
        if matching
            .iter()
            .any(|e| e.marker == Marker::Revoked && same(e))
        {
            return HostKeyCheck::Revoked(got);
        }
        // An unreadable @revoked line might be revoking exactly this key: fail closed.
        if let Some(e) = matching
            .iter()
            .find(|e| e.marker == Marker::Revoked && e.usable().is_none())
        {
            return HostKeyCheck::Unverifiable {
                got,
                line: e.line,
                reason: e.key.clone().err().unwrap_or_default(),
            };
        }
        let plain: Vec<&&Entry> = matching
            .iter()
            .filter(|e| e.marker == Marker::None)
            .collect();
        if plain.iter().any(|e| same(e)) {
            return HostKeyCheck::Known;
        }
        // Any recorded plain key for this host that differs is a change, whatever its algorithm: a MITM must not be able to
        // turn a hard stop into a first-use question by presenting another key type. Callers order host-key algorithms so
        // that a genuine server presents a type we already know (see `known_algorithms`), as OpenSSH does.
        let usable: Vec<(&&&Entry, &PublicKey)> = plain
            .iter()
            .filter_map(|e| e.usable().map(|k| (e, k)))
            .collect();
        let same_alg = usable
            .iter()
            .find(|(_, k)| k.algorithm().as_str() == key.public().algorithm().as_str());
        if let Some((e, k)) = same_alg.or(usable.first()) {
            return HostKeyCheck::Changed {
                expected: HostKey::new((*k).clone()).fingerprint(),
                got,
                line: e.line,
            };
        }
        if let Some(e) = plain.iter().find(|e| e.usable().is_none()) {
            return HostKeyCheck::Unverifiable {
                got,
                line: e.line,
                reason: e.key.clone().err().unwrap_or_default(),
            };
        }
        if matching.iter().any(|e| e.marker == Marker::CertAuthority) {
            return HostKeyCheck::CertAuthorityUnsupported(got);
        }
        HostKeyCheck::Unknown(got)
    }

    /// Algorithms of the plain keys recorded for `host:port`, in file order, without duplicates.
    pub fn known_algorithms(&self, host: &str, port: u16) -> Vec<Algorithm> {
        let name = lookup_name(host, port);
        let mut out: Vec<Algorithm> = Vec::new();
        for e in &self.entries {
            if e.marker == Marker::None
                && let Some(k) = e.usable()
                && e.hosts.matches(&name)
            {
                let alg = k.algorithm();
                if !out.contains(&alg) {
                    out.push(alg);
                }
            }
        }
        out
    }

    /// Records `host:port key` in the known_hosts file at `path`, the way OpenSSH does: one appended line (the file is
    /// opened for append, so a symlinked file is followed and its other lines, owner and ACLs are untouched), then fsync.
    /// With `hashed`, the host is written as `|1|salt|hash`. Creates the file (mode 0600 on Unix) if missing; the parent
    /// directory must exist.
    ///
    /// Refuses unless the host is currently **unknown** for this key, re-checked under an exclusive lock on the file: a
    /// recorded different key (Changed), `@revoked`, `@cert-authority` or an unreadable entry for the host is an error, so
    /// this can never turn a hard stop into Known. The exact key already recorded is [`AddOutcome::AlreadyKnown`]. Writers
    /// in this process are serialised, and other MyXterm processes wait on the file lock (OpenSSH itself does not lock).
    ///
    /// This is a separate, explicit call on purpose: connecting never writes to known_hosts by itself. Replacing a changed
    /// key is a different operation and is not offered yet.
    pub fn add(
        path: &Path,
        host: &str,
        port: u16,
        key: &HostKey,
        hashed: bool,
    ) -> io::Result<AddOutcome> {
        static IN_PROCESS: std::sync::Mutex<()> = std::sync::Mutex::new(());
        validate_host_for_entry(host)?;
        let name = lookup_name(host, port);
        let host_field = if hashed {
            let mut salt = [0u8; HASH_LEN];
            getrandom::fill(&mut salt).map_err(|e| io::Error::other(e.to_string()))?;
            let mut mac = <Hmac<Sha1> as KeyInit>::new_from_slice(&salt)
                .map_err(|e| io::Error::other(e.to_string()))?;
            mac.update(name.as_bytes());
            let hash = mac.finalize().into_bytes();
            format!("|1|{}|{}", BASE64.encode(&salt), BASE64.encode(&hash))
        } else {
            name
        };
        let entry = format!("{host_field} {}\n", key.openssh_text()?);

        let _guard = IN_PROCESS.lock().unwrap_or_else(|p| p.into_inner());
        let mut opts = std::fs::OpenOptions::new();
        opts.read(true).append(true).create(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            opts.mode(0o600);
        }
        let mut file = opts.open(path)?;
        if !file.metadata()?.is_file() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "known_hosts is not a regular file",
            ));
        }
        file.lock()?;
        let existing = read_text(&mut file)?;
        match KnownHosts::parse(&existing).check(host, port, key) {
            HostKeyCheck::Unknown(_) => {}
            HostKeyCheck::Known => return Ok(AddOutcome::AlreadyKnown),
            other => {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    format!("refusing to add: the host is not unknown ({other:?})"),
                ));
            }
        }
        let mut line = String::with_capacity(entry.len() + 1);
        if !existing.is_empty() && !existing.ends_with('\n') {
            line.push('\n');
        }
        line.push_str(&entry);
        // One write of one short line, as OpenSSH does; O_APPEND puts it at the current end even if another writer ran.
        file.write_all(line.as_bytes())?;
        file.sync_all()?;
        Ok(AddOutcome::Added)
    }
}

/// A host written into a known_hosts entry must be a single literal name: no pattern characters (a `*` would trust the key
/// for every host), no separators, no markers, no whitespace or control characters.
fn validate_host_for_entry(host: &str) -> io::Result<()> {
    let bad = host.is_empty()
        || host.len() > 255
        || host.starts_with(['@', '|', '#', '!'])
        || host.chars().any(|c| {
            c.is_whitespace() || c.is_control() || matches!(c, '*' | '?' | ',' | '[' | ']')
        });
    if bad {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "host name is not a literal host for a known_hosts entry",
        ));
    }
    Ok(())
}

fn read_bounded(path: &Path) -> io::Result<String> {
    let mut file = std::fs::File::open(path)?;
    if !file.metadata()?.is_file() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "known_hosts is not a regular file",
        ));
    }
    read_text(&mut file)
}

/// Reads at most [`MAX_FILE_BYTES`] through the open handle (no second open, no size race).
fn read_text(file: &mut std::fs::File) -> io::Result<String> {
    let mut bytes = Vec::new();
    file.take(MAX_FILE_BYTES + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MAX_FILE_BYTES {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "known_hosts file is larger than 32 MiB",
        ));
    }
    String::from_utf8(bytes).map_err(|_| {
        io::Error::new(
            io::ErrorKind::InvalidData,
            "known_hosts is not UTF-8 (a UTF-16 file, e.g. from PowerShell redirection, must be re-saved as UTF-8)",
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    // Throwaway public keys generated for these tests only.
    const ED_A: &str =
        "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIIM8/1OxuVJfoJwfOegTJmVYKog1p11Ojnp0PmCJDhdF";
    const ED_B: &str =
        "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIPOIg36O6MaZxjR3Cg5nLT8tYqCOGpDJB9EDUZIMaiIo";

    const RSA: &str = "ssh-rsa AAAAB3NzaC1yc2EAAAADAQABAAABAQCiquW1kVP+2c5r3qPwHEnMZoSOemKj80hWf7dIfm2ktPge3Tw0lHMS7ESoWwsdClZpOAhux7mPpGiK9T/dV+e5SSqcM13otNSiV2PX+XGsi64eGzFMh1nUGCDpBl/myLyxGE1jDbL28GOqoYQ/LjonCvCgCYFlvomStFPi5kf4k4QGbqXbg+U4iLQNovtK2/H1Pgo9Ihh0Y6SCt4C7S8KSLfVKBihHZepb9VfmzbPZvdNDnvl/iRUkKi1Gz2TkMLNS2YZaQfCEVFeVxR9Lsm5kWz/6vuGpSnx3zXCuViltlWrs1oOQAp0btS6QId0HuYxYOYqx0MizcweBjjFkOsWp";

    fn key(s: &str) -> HostKey {
        HostKey::from_openssh(s).expect("test key parses")
    }

    fn hashed_field(name: &str, salt: &[u8]) -> String {
        let mut mac = <Hmac<Sha1> as KeyInit>::new_from_slice(salt).unwrap();
        mac.update(name.as_bytes());
        format!(
            "|1|{}|{}",
            BASE64.encode(salt),
            BASE64.encode(&mac.finalize().into_bytes())
        )
    }

    #[test]
    fn wildcard_semantics() {
        assert!(wildcard_match(b"host.example.com", b"*.example.com"));
        assert!(wildcard_match(b"a", b"?"));
        assert!(!wildcard_match(b"ab", b"?"));
        assert!(wildcard_match(b"", b"*"));
        assert!(wildcard_match(b"[10.0.0.1]:2222", b"[10.0.0.?]:2222"));
        assert!(!wildcard_match(b"example.com", b"*.example.com"));
        assert!(wildcard_match(b"aXbXc", b"a*b*c"));
        assert!(!wildcard_match(b"aXbXd", b"a*b*c"));
    }

    #[test]
    fn plain_entry_known_unknown_changed() {
        let kh = KnownHosts::parse(&format!("server1,192.0.2.10 {ED_A} comment here\n"));
        assert_eq!(kh.check("server1", 22, &key(ED_A)), HostKeyCheck::Known);
        assert_eq!(kh.check("SERVER1", 22, &key(ED_A)), HostKeyCheck::Known);
        assert_eq!(kh.check("192.0.2.10", 22, &key(ED_A)), HostKeyCheck::Known);
        match kh.check("server1", 22, &key(ED_B)) {
            HostKeyCheck::Changed {
                expected,
                got,
                line,
            } => {
                assert_eq!(expected, key(ED_A).fingerprint());
                assert_eq!(got, key(ED_B).fingerprint());
                assert_eq!(line, 1);
            }
            other => panic!("expected Changed, got {other:?}"),
        }
        assert_eq!(
            kh.check("server2", 22, &key(ED_A)),
            HostKeyCheck::Unknown(key(ED_A).fingerprint())
        );
    }

    #[test]
    fn ports_use_bracket_form() {
        let kh = KnownHosts::parse(&format!("[server1]:2222 {ED_A}\nserver1 {ED_B}\n"));
        assert_eq!(kh.check("server1", 2222, &key(ED_A)), HostKeyCheck::Known);
        assert_eq!(kh.check("server1", 22, &key(ED_B)), HostKeyCheck::Known);
        // The port-22 entry does not cover port 2222 and vice versa.
        assert!(matches!(
            kh.check("server1", 2222, &key(ED_B)),
            HostKeyCheck::Changed { .. }
        ));
        assert!(matches!(
            kh.check("server2", 2222, &key(ED_A)),
            HostKeyCheck::Unknown(_)
        ));
    }

    #[test]
    fn hashed_entries_plain_and_port() {
        let salt = [7u8; 20];
        let text = format!(
            "{} {ED_A}\n{} {ED_B}\n",
            hashed_field("server1", &salt),
            hashed_field("[server1]:2201", &salt)
        );
        let kh = KnownHosts::parse(&text);
        assert!(kh.skipped_lines().is_empty(), "{:?}", kh.skipped_lines());
        assert_eq!(kh.check("server1", 22, &key(ED_A)), HostKeyCheck::Known);
        assert_eq!(kh.check("Server1", 22, &key(ED_A)), HostKeyCheck::Known);
        assert_eq!(kh.check("server1", 2201, &key(ED_B)), HostKeyCheck::Known);
        assert!(matches!(
            kh.check("server1", 22, &key(ED_B)),
            HostKeyCheck::Changed { .. }
        ));
        assert!(matches!(
            kh.check("server9", 22, &key(ED_A)),
            HostKeyCheck::Unknown(_)
        ));
    }

    #[test]
    fn wildcards_and_negation() {
        let kh = KnownHosts::parse(&format!("*.lab.example,!bad.lab.example {ED_A}\n"));
        assert_eq!(
            kh.check("db1.lab.example", 22, &key(ED_A)),
            HostKeyCheck::Known
        );
        // Negated: the line does not apply at all.
        assert!(matches!(
            kh.check("bad.lab.example", 22, &key(ED_A)),
            HostKeyCheck::Unknown(_)
        ));
        assert!(matches!(
            kh.check("db1.lab.example", 22, &key(ED_B)),
            HostKeyCheck::Changed { .. }
        ));
    }

    #[test]
    fn revoked_wins_over_known() {
        let kh = KnownHosts::parse(&format!("server1 {ED_A}\n@revoked * {ED_A}\n"));
        assert_eq!(
            kh.check("server1", 22, &key(ED_A)),
            HostKeyCheck::Revoked(key(ED_A).fingerprint())
        );
        // A different key for another host is unaffected.
        assert!(matches!(
            kh.check("other", 22, &key(ED_B)),
            HostKeyCheck::Unknown(_)
        ));
    }

    #[test]
    fn cert_authority_is_refused_not_tofu() {
        let kh = KnownHosts::parse(&format!("@cert-authority *.corp.example {ED_A}\n"));
        assert_eq!(
            kh.check("web.corp.example", 22, &key(ED_B)),
            HostKeyCheck::CertAuthorityUnsupported(key(ED_B).fingerprint())
        );
        // The CA key itself is not a host key for the host either.
        assert!(matches!(
            kh.check("web.corp.example", 22, &key(ED_A)),
            HostKeyCheck::CertAuthorityUnsupported(_)
        ));
        assert!(matches!(
            kh.check("elsewhere", 22, &key(ED_B)),
            HostKeyCheck::Unknown(_)
        ));
    }

    #[test]
    fn changed_regardless_of_algorithm() {
        // Only an RSA key is recorded; an ed25519 key from the same host is a change, not a first use.
        let kh = KnownHosts::parse(&format!("server1 {RSA}\n"));
        assert!(kh.skipped_lines().is_empty(), "{:?}", kh.skipped_lines());
        assert!(matches!(
            kh.check("server1", 22, &key(ED_A)),
            HostKeyCheck::Changed { .. }
        ));
        assert_eq!(kh.check("server1", 22, &key(RSA)), HostKeyCheck::Known);
        assert_eq!(kh.known_algorithms("server1", 22).len(), 1);
    }

    #[test]
    fn malformed_lines_are_skipped_not_fatal() {
        let text = format!(
            "# comment\n\n@bogus host {ED_A}\nhost-only\nhost ssh-ed25519 !!!notbase64\nhost ssh-rsa {}\n|1|onlysalt {ED_A}\n|2|x|y {ED_A}\n  server1 {ED_A}\n",
            ED_A.split_whitespace().nth(1).unwrap()
        );
        let kh = KnownHosts::parse(&text);
        assert_eq!(kh.len(), 1);
        let lines: Vec<usize> = kh.skipped_lines().iter().map(|s| s.line).collect();
        assert_eq!(lines, vec![3, 4, 5, 6, 7, 8]);
        assert_eq!(kh.check("server1", 22, &key(ED_A)), HostKeyCheck::Known);
    }

    #[test]
    fn known_algorithms_listed() {
        let kh = KnownHosts::parse(&format!("server1 {ED_A}\nserver1 {ED_B}\n"));
        assert_eq!(kh.known_algorithms("server1", 22), vec![Algorithm::Ed25519]);
        assert!(kh.known_algorithms("server2", 22).is_empty());
    }

    #[test]
    fn add_plain_and_hashed_round_trip_atomically() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("known_hosts");
        std::fs::write(&path, format!("existing {ED_B}")).unwrap(); // no trailing newline
        KnownHosts::add(&path, "Server1", 2201, &key(ED_A), false).unwrap();
        KnownHosts::add(&path, "server2", 22, &key(ED_A), true).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines.len(), 3);
        assert_eq!(lines[0], format!("existing {ED_B}"));
        assert_eq!(lines[1], format!("[server1]:2201 {ED_A}"));
        assert!(lines[2].starts_with("|1|"));
        let kh = KnownHosts::load(std::slice::from_ref(&path)).unwrap();
        assert_eq!(kh.check("server1", 2201, &key(ED_A)), HostKeyCheck::Known);
        assert_eq!(kh.check("server2", 22, &key(ED_A)), HostKeyCheck::Known);
        assert_eq!(kh.check("existing", 22, &key(ED_B)), HostKeyCheck::Known);
        // No temporary files left behind.
        let names: Vec<_> = std::fs::read_dir(dir.path())
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect();
        assert_eq!(names.len(), 1, "{names:?}");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let p2 = dir.path().join("fresh");
            KnownHosts::add(&p2, "h", 22, &key(ED_A), false).unwrap();
            let mode = std::fs::metadata(&p2).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode, 0o600);
        }
    }

    #[test]
    fn add_refuses_patterns_and_injection() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("known_hosts");
        for bad in [
            "*",
            "a*",
            "h?",
            "a,b",
            "a b",
            "a\nb",
            "@cert-authority",
            "|1|x",
            "!h",
            "",
            "[h]:22",
        ] {
            assert!(
                KnownHosts::add(&path, bad, 22, &key(ED_A), false).is_err(),
                "{bad:?}"
            );
        }
        assert!(!path.exists());
    }

    #[test]
    fn missing_file_is_empty() {
        let dir = tempfile::tempdir().unwrap();
        let kh = KnownHosts::load(&[dir.path().join("nope")]).unwrap();
        assert!(kh.is_empty());
    }

    #[test]
    fn host_key_text_round_trip() {
        let k = key(&format!("{ED_A} some comment"));
        assert_eq!(k.to_openssh(), ED_A);
        assert_eq!(k.algorithm(), "ssh-ed25519");
        assert!(k.fingerprint().starts_with("SHA256:"));
        assert!(
            HostKey::from_openssh(
                "ssh-rsa AAAAC3NzaC1lZDI1NTE5AAAAIIM8/1OxuVJfoJwfOegTJmVYKog1p11Ojnp0PmCJDhdF"
            )
            .is_err()
        );
    }

    // A syntactically valid DSA public key blob (p, q, g, y as small mpints): this build has no DSA support, so it parses as
    // "unsupported", which is what an old network device's `ssh-dss` entry looks like to us.
    fn dss_line(host: &str) -> String {
        let mut blob = Vec::new();
        for part in [&b"ssh-dss"[..], &[0x01], &[0x01], &[0x01], &[0x01]] {
            blob.extend_from_slice(&(part.len() as u32).to_be_bytes());
            blob.extend_from_slice(part);
        }
        format!("{host} ssh-dss {}", BASE64.encode(&blob))
    }

    #[test]
    fn unreadable_key_still_pins_its_host() {
        // `ssh-dss` (old network gear): the key blob is readable even without DSA support, so the host is pinned and a
        // different key is a hard stop. It must never be a first use.
        let kh = KnownHosts::parse(&format!("{}\n", dss_line("oldswitch")));
        assert!(
            matches!(
                kh.check("oldswitch", 22, &key(ED_A)),
                HostKeyCheck::Changed { .. } | HostKeyCheck::Unverifiable { .. }
            ),
            "{:?}",
            kh.check("oldswitch", 22, &key(ED_A))
        );
        // An unknown key type and a corrupt blob can't be read at all: still pinned, as Unverifiable.
        let kh = KnownHosts::parse("oldswitch ssh-future-alg AAAAD3NzaC1mdXR1cmUtYWxn\n");
        assert_eq!(kh.len(), 0);
        assert_eq!(kh.skipped_lines().len(), 1);
        match kh.check("oldswitch", 22, &key(ED_A)) {
            HostKeyCheck::Unverifiable { line, got, .. } => {
                assert_eq!(line, 1);
                assert_eq!(got, key(ED_A).fingerprint());
            }
            other => panic!("a pinned host must not be first use: {other:?}"),
        }
        // Truncated blob and missing key type pin too.
        let kh = KnownHosts::parse("h1 ssh-ed25519 AAAA\nh2\n");
        assert!(matches!(
            kh.check("h1", 22, &key(ED_A)),
            HostKeyCheck::Unverifiable { .. }
        ));
        assert!(matches!(
            kh.check("h2", 22, &key(ED_A)),
            HostKeyCheck::Unverifiable { .. }
        ));
        // A usable matching key still wins; other hosts are unaffected.
        let kh = KnownHosts::parse(&format!("{}\noldswitch {ED_A}\n", dss_line("oldswitch")));
        assert_eq!(kh.check("oldswitch", 22, &key(ED_A)), HostKeyCheck::Known);
        assert!(matches!(
            kh.check("other", 22, &key(ED_A)),
            HostKeyCheck::Unknown(_)
        ));
    }

    #[test]
    fn broken_revoked_line_fails_closed() {
        let kh = KnownHosts::parse(&format!(
            "server1 {ED_A}\n@revoked server1 ssh-ed25519 AAAA\n"
        ));
        assert!(matches!(
            kh.check("server1", 22, &key(ED_A)),
            HostKeyCheck::Unverifiable { line: 2, .. }
        ));
    }

    #[test]
    fn bom_is_ignored() {
        let kh = KnownHosts::parse(&format!("\u{feff}server1 {ED_A}\n"));
        assert_eq!(kh.check("server1", 22, &key(ED_A)), HostKeyCheck::Known);
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("known_hosts");
        std::fs::write(&path, format!("\u{feff}server1 {ED_A}\r\n")).unwrap();
        let kh = KnownHosts::load(std::slice::from_ref(&path)).unwrap();
        assert_eq!(kh.check("server1", 22, &key(ED_A)), HostKeyCheck::Known);
    }

    #[test]
    fn add_refuses_anything_but_unknown() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("known_hosts");
        assert_eq!(
            KnownHosts::add(&path, "server1", 22, &key(ED_A), false).unwrap(),
            AddOutcome::Added
        );
        // Same key again: no-op, no duplicate line.
        assert_eq!(
            KnownHosts::add(&path, "server1", 22, &key(ED_A), true).unwrap(),
            AddOutcome::AlreadyKnown
        );
        // A different key for a recorded host would turn Changed into Known: refused.
        assert!(KnownHosts::add(&path, "server1", 22, &key(ED_B), false).is_err());
        std::fs::write(
            &path,
            format!("{}\n@revoked * {ED_B}\n", dss_line("pinned")),
        )
        .unwrap();
        assert!(KnownHosts::add(&path, "pinned", 22, &key(ED_A), false).is_err());
        assert!(
            KnownHosts::add(&path, "fresh", 22, &key(ED_B), false).is_err(),
            "revoked key"
        );
        assert_eq!(
            KnownHosts::add(&path, "fresh", 22, &key(ED_A), false).unwrap(),
            AddOutcome::Added
        );
        assert_eq!(std::fs::read_to_string(&path).unwrap().lines().count(), 3);
    }

    #[cfg(unix)]
    #[test]
    fn add_appends_through_a_symlink() {
        let dir = tempfile::tempdir().unwrap();
        let real = dir.path().join("dotfiles_known_hosts");
        std::fs::write(&real, format!("existing {ED_B}\n")).unwrap();
        let link = dir.path().join("known_hosts");
        std::os::unix::fs::symlink(&real, &link).unwrap();
        KnownHosts::add(&link, "server1", 22, &key(ED_A), false).unwrap();
        assert!(
            std::fs::symlink_metadata(&link)
                .unwrap()
                .file_type()
                .is_symlink()
        );
        let text = std::fs::read_to_string(&real).unwrap();
        assert_eq!(text, format!("existing {ED_B}\nserver1 {ED_A}\n"));
    }

    #[test]
    fn concurrent_adds_lose_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("known_hosts");
        let threads: Vec<_> = (0..16)
            .map(|i| {
                let path = path.clone();
                std::thread::spawn(move || {
                    KnownHosts::add(&path, &format!("host{i}"), 22, &key(ED_A), i % 2 == 0).unwrap()
                })
            })
            .collect();
        for t in threads {
            assert_eq!(t.join().unwrap(), AddOutcome::Added);
        }
        let kh = KnownHosts::load(&[path]).unwrap();
        assert_eq!(kh.len(), 16);
        for i in 0..16 {
            assert_eq!(
                kh.check(&format!("host{i}"), 22, &key(ED_A)),
                HostKeyCheck::Known
            );
        }
    }

    #[test]
    fn non_utf8_file_is_an_error_with_advice() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("known_hosts");
        std::fs::write(&path, [0xFFu8, 0xFE, b'h', 0]).unwrap();
        let e = KnownHosts::load(&[path]).unwrap_err();
        assert!(e.to_string().contains("UTF-16"));
    }
}
