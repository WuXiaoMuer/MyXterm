//! Downloaded files: where a resumed download continues, and the SHA-256 + size check that must pass before a file
//! is used for anything. A file that fails is deleted (UPDATE_SYSTEM.md "hash mismatch after download (file
//! deleted, Retry)").

use crate::metadata::Target;
use sha2::{Digest, Sha256};
use std::fmt;
use std::io::Read;
use std::path::{Path, PathBuf};

/// Why a downloaded file was rejected.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FileError {
    Size { expected: u64, got: u64 },
    Hash,
    Io(String),
}

impl fmt::Display for FileError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            FileError::Size { expected, got } => {
                write!(f, "the download has {got} bytes, expected {expected}")
            }
            FileError::Hash => write!(
                f,
                "the download doesn't match its signed SHA-256 (deleted; try again)"
            ),
            FileError::Io(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for FileError {}

/// `<dir>/<name>.part` while downloading, `<dir>/<name>` once verified.
pub fn paths(dir: &Path, name: &str) -> (PathBuf, PathBuf) {
    (dir.join(format!("{name}.part")), dir.join(name))
}

/// Where to resume: the `.part` length if it is a plausible prefix (shorter than the target), else 0 (the
/// partial file is removed).
pub fn resume_offset(part: &Path, target: &Target) -> u64 {
    match std::fs::metadata(part) {
        Ok(m) if m.is_file() && m.len() < target.size => m.len(),
        Ok(_) => {
            let _ = std::fs::remove_file(part);
            0
        }
        Err(_) => 0,
    }
}

/// SHA-256 of a file, streamed.
pub fn sha256_file(path: &Path) -> std::io::Result<[u8; 32]> {
    sha256_reader(&mut std::fs::File::open(path)?)
}

/// SHA-256 of everything `r` yields.
pub fn sha256_reader(r: &mut dyn Read) -> std::io::Result<[u8; 32]> {
    let mut h = Sha256::new();
    let mut buf = vec![0u8; 64 * 1024];
    loop {
        let n = r.read(&mut buf)?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    Ok(h.finalize().into())
}

/// Checks size and SHA-256 through an already open handle (from its start), so what is checked is exactly what
/// the holder of that handle protects (Windows: opened without write/delete sharing until the installer has run).
pub fn verify_open(f: &mut std::fs::File, size: u64, sha256: &[u8; 32]) -> Result<(), FileError> {
    use std::io::Seek;
    let io = |e: std::io::Error| FileError::Io(e.to_string());
    let got = f.metadata().map_err(io)?.len();
    if got != size {
        return Err(FileError::Size {
            expected: size,
            got,
        });
    }
    f.seek(std::io::SeekFrom::Start(0)).map_err(io)?;
    if sha256_reader(f).map_err(io)? != *sha256 {
        return Err(FileError::Hash);
    }
    f.seek(std::io::SeekFrom::Start(0)).map_err(io)?;
    Ok(())
}

/// Checks size and SHA-256; deletes the file when either is wrong.
pub fn verify_file(path: &Path, target: &Target) -> Result<(), FileError> {
    let got = std::fs::metadata(path)
        .map_err(|e| FileError::Io(e.to_string()))?
        .len();
    let result = if got != target.size {
        Err(FileError::Size {
            expected: target.size,
            got,
        })
    } else {
        match sha256_file(path) {
            Ok(h) if h == target.sha256 => Ok(()),
            Ok(_) => Err(FileError::Hash),
            Err(e) => Err(FileError::Io(e.to_string())),
        }
    };
    if result.is_err() {
        let _ = std::fs::remove_file(path);
    }
    result
}

/// Parses `Content-Range: bytes START-END/TOTAL` and checks it continues at `start` for a `total`-byte file.
pub fn content_range_ok(header: &str, start: u64, total: u64) -> bool {
    let Some(spec) = header.trim().strip_prefix("bytes ") else {
        return false;
    };
    let Some((range, len)) = spec.split_once('/') else {
        return false;
    };
    let Some((a, b)) = range.split_once('-') else {
        return false;
    };
    match (a.parse::<u64>(), b.parse::<u64>(), len.parse::<u64>()) {
        (Ok(a), Ok(b), Ok(len)) => a == start && len == total && b + 1 == total && a <= b,
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::url::HttpsUrl;

    fn target_for(data: &[u8]) -> Target {
        Target {
            url: HttpsUrl::parse("https://github.com/x/a.zip").expect("u"),
            sha256: Sha256::digest(data).into(),
            size: data.len() as u64,
        }
    }

    #[test]
    fn a_matching_file_verifies_and_a_wrong_one_is_deleted() {
        let dir = tempfile::tempdir().expect("dir");
        let data = b"the new release".to_vec();
        let t = target_for(&data);
        let (_, done) = paths(dir.path(), "a.zip");
        std::fs::write(&done, &data).expect("w");
        assert_eq!(verify_file(&done, &t), Ok(()));
        std::fs::write(&done, b"the new releasE").expect("w");
        assert_eq!(verify_file(&done, &t), Err(FileError::Hash));
        assert!(!done.exists(), "deleted after a hash mismatch");
        std::fs::write(&done, b"short").expect("w");
        assert!(matches!(
            verify_file(&done, &t),
            Err(FileError::Size { .. })
        ));
        assert!(!done.exists());
    }

    #[test]
    fn resume_continues_a_shorter_partial_file_only() {
        let dir = tempfile::tempdir().expect("dir");
        let t = target_for(&[7u8; 100]);
        let (part, _) = paths(dir.path(), "a.zip");
        assert_eq!(resume_offset(&part, &t), 0);
        std::fs::write(&part, [7u8; 40]).expect("w");
        assert_eq!(resume_offset(&part, &t), 40);
        std::fs::write(&part, [7u8; 100]).expect("w");
        assert_eq!(
            resume_offset(&part, &t),
            0,
            "a full-size .part is not trusted"
        );
        assert!(!part.exists());
    }

    #[test]
    fn content_range_must_continue_where_we_stopped() {
        assert!(content_range_ok("bytes 40-99/100", 40, 100));
        assert!(!content_range_ok("bytes 0-99/100", 40, 100));
        assert!(!content_range_ok("bytes 40-98/100", 40, 100));
        assert!(!content_range_ok("bytes 40-99/*", 40, 100));
        assert!(!content_range_ok("items 40-99/100", 40, 100));
    }

    #[test]
    fn verification_through_an_open_handle_checks_size_and_hash() {
        let d = tempfile::tempdir().expect("d");
        let p = d.path().join("x.msi");
        std::fs::write(&p, b"installer").expect("w");
        let sha: [u8; 32] = Sha256::digest(b"installer").into();
        let mut f = std::fs::File::open(&p).expect("open");
        assert_eq!(verify_open(&mut f, 9, &sha), Ok(()));
        assert!(matches!(
            verify_open(&mut f, 10, &sha),
            Err(FileError::Size { .. })
        ));
        assert_eq!(verify_open(&mut f, 9, &[0; 32]), Err(FileError::Hash));
    }
}
