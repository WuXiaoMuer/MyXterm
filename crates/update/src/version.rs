//! SemVer versions and their order. Precedence ignores build metadata (`1.2.0+abc` == `1.2.0`), so a rebuild is never
//! "newer"; a pre-release sorts before its release (`1.3.0-rc.1` < `1.3.0`). Nothing is ever offered unless it is
//! strictly newer than the installed version: there are no downgrades through the update channel.

use std::cmp::Ordering;

pub use semver::Version;

/// Parses a strict SemVer version (no leading `v`, no spaces, at most 64 characters).
pub fn parse(s: &str) -> Result<Version, String> {
    if s.len() > 64 {
        return Err("version is longer than 64 characters".into());
    }
    Version::parse(s).map_err(|e| format!("not a SemVer version ({e})"))
}

/// `offered` compared with `installed` by SemVer precedence.
pub fn compare(installed: &Version, offered: &Version) -> Ordering {
    offered.cmp_precedence(installed)
}

/// Whether `offered` is strictly newer than `installed`.
pub fn is_newer(installed: &Version, offered: &Version) -> bool {
    compare(installed, offered) == Ordering::Greater
}

/// Whether `v` is a pre-release (`1.3.0-rc.1`).
pub fn is_prerelease(v: &Version) -> bool {
    !v.pre.is_empty()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(s: &str) -> Version {
        parse(s).expect(s)
    }

    #[test]
    fn newer_means_strictly_greater_precedence() {
        assert!(is_newer(&v("1.2.4"), &v("1.3.0")));
        assert!(is_newer(&v("1.3.0-rc.1"), &v("1.3.0")));
        assert!(is_newer(&v("0.9.9"), &v("1.0.0-alpha.1")));
        assert!(!is_newer(&v("1.3.0"), &v("1.3.0")));
        assert!(
            !is_newer(&v("1.3.0"), &v("1.3.0+rebuild.2")),
            "build metadata is no newer"
        );
        assert!(!is_newer(&v("1.3.0"), &v("1.2.9")), "downgrade");
        assert!(
            !is_newer(&v("1.3.0"), &v("1.3.0-rc.9")),
            "the pre-release of an installed release"
        );
        assert!(is_prerelease(&v("1.3.0-rc.1")) && !is_prerelease(&v("1.3.0")));
    }

    #[test]
    fn parsing_is_strict() {
        for bad in ["v1.2.3", "1.2", " 1.2.3", "1.2.3 ", "01.2.3", ""] {
            assert!(parse(bad).is_err(), "{bad:?}");
        }
        assert!(parse(&format!("1.2.3-{}", "a".repeat(80))).is_err());
        assert_eq!(v("0.0.0-dev+abc1234").pre.as_str(), "dev");
    }
}
