//! Windows package identity (APP-102, ADR-0012): whether this process was started from an installed MSIX package
//! (the Microsoft Store build) and which one.
//!
//! Windows gives every process started from a package an identity, and `GetCurrentPackageFullName` answers
//! `APPMODEL_ERROR_NO_PACKAGE` for every other process. The answer comes from the OS, not from a file the user (or
//! anyone who can write next to the executable) could add or remove, so the same `myxterm.exe` behaves as the Store
//! build inside the package and as the zip/MSI build outside it. What changes inside a package: the portable marker
//! is ignored (`myxterm-paths`), and the built-in updater stands down because the Store delivers updates
//! (`myxterm-update`, the desktop app).
//!
//! macOS, Linux and an unpackaged Windows process: [`current`] is `None`.
//!
//! This crate exists so that the `unsafe` these OS calls need lives in one small reviewed file and the rest of the
//! app stays `#![forbid(unsafe_code)]` (the same arrangement as `myxterm-kbd-probe`). It reads state only.

#![deny(unsafe_code)]

use std::path::PathBuf;
use std::sync::OnceLock;

/// The package this process runs from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Package {
    /// `<Name>_<Version>_<Arch>_<ResourceId>_<PublisherId>`, e.g. `Example.MyXterm_0.5.0.0_x64__1a2b3c4d5e6f7`.
    pub full_name: String,
    /// `<Name>_<PublisherId>`: names the per-package folder under `%LOCALAPPDATA%\Packages`.
    pub family_name: String,
    /// Where Windows installed the package's files (`C:\Program Files\WindowsApps\<full name>`); read-only.
    pub install_dir: PathBuf,
}

/// This process's package, asked once and fixed for the life of the process.
pub fn current() -> Option<&'static Package> {
    static PACKAGE: OnceLock<Option<Package>> = OnceLock::new();
    PACKAGE.get_or_init(imp::query).as_ref()
}

/// Whether this process runs from an installed package.
pub fn is_packaged() -> bool {
    current().is_some()
}

/// The longest answer accepted, in UTF-16 units (full names are at most 127; a package path is a normal path).
/// Anything longer is treated as "no package" rather than allocating whatever a broken call claims.
#[cfg_attr(not(windows), allow(dead_code))]
const MAX_UNITS: u32 = 32 * 1024;

/// The text in a UTF-16 buffer up to its first NUL (the OS counts the terminator in its length).
#[cfg_attr(not(windows), allow(dead_code))]
fn until_nul(buf: &[u16]) -> &[u16] {
    let n = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    &buf[..n]
}

#[cfg(windows)]
#[allow(unsafe_code)]
mod imp {
    use super::{MAX_UNITS, Package, until_nul};
    use std::ffi::OsString;
    use std::os::windows::ffi::OsStringExt;
    use std::path::PathBuf;

    // appmodel.h, kernel32.dll (Windows 8 and later). raw-dylib: no import library needed.
    #[link(name = "kernel32", kind = "raw-dylib")]
    unsafe extern "system" {
        fn GetCurrentPackageFullName(length: *mut u32, name: *mut u16) -> i32;
        fn GetCurrentPackageFamilyName(length: *mut u32, name: *mut u16) -> i32;
        fn GetCurrentPackagePath(length: *mut u32, path: *mut u16) -> i32;
    }

    const ERROR_SUCCESS: i32 = 0;
    const ERROR_INSUFFICIENT_BUFFER: i32 = 122;

    type Query = unsafe extern "system" fn(*mut u32, *mut u16) -> i32;

    /// The two-call pattern of these functions: ask for the length, then fill a buffer of that length. Any other
    /// answer (`APPMODEL_ERROR_NO_PACKAGE` = 15700 for an unpackaged process) is `None`.
    fn text(f: Query) -> Option<OsString> {
        let mut len: u32 = 0;
        // SAFETY: a zero length with a null buffer is the documented way to ask for the length; nothing is written
        // through the null pointer.
        let r = unsafe { f(&mut len, std::ptr::null_mut()) };
        if r != ERROR_INSUFFICIENT_BUFFER || len == 0 || len > MAX_UNITS {
            return None;
        }
        let mut buf = vec![0u16; len as usize];
        // SAFETY: the buffer holds exactly `len` UTF-16 units, the length passed; the call writes at most that many,
        // NUL included.
        let r = unsafe { f(&mut len, buf.as_mut_ptr()) };
        if r != ERROR_SUCCESS {
            return None;
        }
        let used = (len as usize).min(buf.len());
        let s = until_nul(&buf[..used]);
        (!s.is_empty()).then(|| OsString::from_wide(s))
    }

    pub fn query() -> Option<Package> {
        let full_name = text(GetCurrentPackageFullName)?.into_string().ok()?;
        let family_name = text(GetCurrentPackageFamilyName)?.into_string().ok()?;
        let install_dir = PathBuf::from(text(GetCurrentPackagePath)?);
        Some(Package {
            full_name,
            family_name,
            install_dir,
        })
    }
}

#[cfg(not(windows))]
mod imp {
    use super::Package;

    pub fn query() -> Option<Package> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_ends_at_the_first_nul() {
        assert_eq!(until_nul(&[0x41, 0x42, 0, 0x43]), &[0x41, 0x42]);
        assert_eq!(until_nul(&[0x41]), &[0x41]);
        assert!(until_nul(&[0]).is_empty());
    }

    /// `cargo test` never runs inside a package: every OS answers "not packaged" here, and asking twice gives the
    /// same (cached) answer. The packaged answer is checked by the MSIX job in release-build.yml.
    #[test]
    fn a_test_process_is_not_packaged() {
        assert_eq!(current(), None);
        assert!(!is_packaged());
        assert!(!is_packaged());
    }
}
