//! `FEAT` (RFC 2389) → [`Features`] → [`Caps`] (FTP_COMMANDER_R1 §3 Q1).
//!
//! [`Features`] is what the server says it supports. [`Caps`] is the back-end-neutral shape the integrity layer
//! will consume (R1 Q1), filled in for FTP: no handles, no exclusive create, no lstat, commits by checked rename.

use crate::reply::Reply;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Features {
    /// `MLST` (RFC 3659; the feature covers both MLST and MLSD), or a non-standard `MLSD` line.
    pub mlsd: bool,
    /// MLST facts the server offers, lower-case, `*` (enabled) marker removed.
    pub mlst_facts: Vec<String>,
    pub utf8: bool,
    pub epsv: bool,
    pub mdtm: bool,
    pub size: bool,
    pub mfmt: bool,
    /// `HASH` (draft-bryan-ftpext-hash) listing SHA-256. Other algorithms (MD5, SHA-1, CRC) never count.
    pub hash_sha256: bool,
    /// The older `XSHA256` command.
    pub xsha256: bool,
    pub rest_stream: bool,
    /// `AUTH TLS` advertised. Informational only: in TLS mode `AUTH TLS` is always sent, whatever FEAT says.
    pub auth_tls: bool,
}

/// How a temp file can be committed onto a free name without overwriting.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoclobberCommit {
    Link,
    /// Probe the target, then rename: a window remains (shown as "checked just before; not guaranteed").
    CheckedRename,
    None,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HashCap {
    Sha256,
    None,
}

/// R1 Q1 capability shape, as it applies to an FTP connection.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Caps {
    pub exclusive_create: bool,
    pub verify_by_handle: bool,
    pub noclobber_commit: NoclobberCommit,
    /// Unknown for FTP until probed (RNTO over an existing file differs per server), so `false`.
    pub atomic_replace: bool,
    pub hash: HashCap,
    /// Exact modification times: MLSD/MLST `modify` or `MDTM`. LIST times are never exact (M7).
    pub exact_mtime: bool,
    pub set_mtime: bool,
    pub set_mode: bool,
    pub lstat: bool,
    /// Several operations at once on one login. FTP: no (M11 uses a second login instead).
    pub concurrent_ops: bool,
    pub utf8_names: bool,
}

impl Features {
    /// Parses a FEAT reply. A refused FEAT (5xx) means "no features".
    pub fn parse(reply: &Reply) -> Features {
        let mut f = Features::default();
        if !reply.is_ok() || reply.lines().len() < 2 {
            return f;
        }
        let lines = reply.lines();
        for raw in &lines[1..lines.len() - 1] {
            let Ok(line) = std::str::from_utf8(raw) else {
                continue;
            };
            let line = line.trim();
            let (name, params) = match line.split_once(' ') {
                Some((n, p)) => (n, p.trim()),
                None => (line, ""),
            };
            match name.to_ascii_uppercase().as_str() {
                "MLST" => {
                    f.mlsd = true;
                    f.mlst_facts = params
                        .split(';')
                        .map(|s| s.trim().trim_end_matches('*').to_ascii_lowercase())
                        .filter(|s| !s.is_empty())
                        .take(32)
                        .collect();
                }
                "MLSD" => f.mlsd = true,
                "UTF8" => f.utf8 = true,
                "EPSV" => f.epsv = true,
                "MDTM" => f.mdtm = true,
                "SIZE" => f.size = true,
                "MFMT" => f.mfmt = true,
                "XSHA256" => f.xsha256 = true,
                "HASH" => {
                    f.hash_sha256 = params.split(';').any(|a| {
                        a.trim()
                            .trim_end_matches('*')
                            .eq_ignore_ascii_case("SHA-256")
                    });
                }
                "REST" => f.rest_stream = params.eq_ignore_ascii_case("STREAM"),
                "AUTH" => {
                    f.auth_tls = params
                        .split(|c: char| c == ';' || c == ',' || c.is_whitespace())
                        .any(|m| m.eq_ignore_ascii_case("TLS"));
                }
                _ => {}
            }
        }
        f
    }

    pub fn caps(&self) -> Caps {
        Caps {
            exclusive_create: false,
            verify_by_handle: false,
            noclobber_commit: NoclobberCommit::CheckedRename,
            atomic_replace: false,
            hash: if self.hash_sha256 || self.xsha256 {
                HashCap::Sha256
            } else {
                HashCap::None
            },
            exact_mtime: (self.mlsd
                && (self.mlst_facts.is_empty() || self.mlst_facts.iter().any(|f| f == "modify")))
                || self.mdtm,
            set_mtime: self.mfmt,
            set_mode: false,
            lstat: false,
            concurrent_ops: false,
            utf8_names: self.utf8,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::reply::ReplyParser;

    fn feat(lines: &[&str]) -> Features {
        let mut p = ReplyParser::default();
        let mut reply = None;
        for l in lines {
            reply = p.push(l.as_bytes()).unwrap();
        }
        Features::parse(&reply.unwrap())
    }

    #[test]
    fn typical_server() {
        let f = feat(&[
            "211-Features:",
            " AUTH TLS",
            " EPSV",
            " MDTM",
            " MLST type*;size*;modify*;perm*;unix.mode*;",
            " PBSZ",
            " PROT",
            " REST STREAM",
            " SIZE",
            " UTF8",
            " HASH SHA-1;SHA-256*;MD5",
            "211 End",
        ]);
        assert!(
            f.mlsd
                && f.utf8
                && f.epsv
                && f.mdtm
                && f.size
                && f.rest_stream
                && f.auth_tls
                && f.hash_sha256
        );
        assert!(!f.mfmt && !f.xsha256);
        assert_eq!(
            f.mlst_facts,
            ["type", "size", "modify", "perm", "unix.mode"]
        );
        let c = f.caps();
        assert_eq!(c.hash, HashCap::Sha256);
        assert!(
            c.exact_mtime
                && c.utf8_names
                && !c.set_mtime
                && !c.verify_by_handle
                && !c.exclusive_create
        );
        assert_eq!(c.noclobber_commit, NoclobberCommit::CheckedRename);
    }

    #[test]
    fn weak_hashes_do_not_count() {
        let f = feat(&[
            "211-x",
            " HASH MD5;SHA-1;CRC32",
            " XMD5",
            " XCRC",
            "211 End",
        ]);
        assert!(!f.hash_sha256 && !f.xsha256);
        assert_eq!(f.caps().hash, HashCap::None);
        let f = feat(&[
            "211-x",
            " XSHA256",
            " MFMT",
            " AUTH SSL;TLS",
            " REST",
            "211 End",
        ]);
        assert!(f.xsha256 && f.mfmt && f.auth_tls && !f.rest_stream);
        assert_eq!(f.caps().hash, HashCap::Sha256);
        assert!(f.caps().set_mtime);
    }

    #[test]
    fn refused_or_empty_feat_means_nothing() {
        assert_eq!(feat(&["500 FEAT not understood"]), Features::default());
        assert_eq!(feat(&["211 no features"]), Features::default());
        let f = feat(&["211-x", " MLST type*;size*;", "211 End"]);
        assert!(f.mlsd);
        assert!(
            !f.caps().exact_mtime,
            "MLST without modify and no MDTM is not exact"
        );
    }
}
