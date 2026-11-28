//! Where update metadata comes from, in order (UPDATE_SYSTEM.md "Source"):
//! 1. policy mirror(s): if any is configured, **only** mirrors are used, never the public internet;
//! 2. GitHub: `releases/latest/download/latest.json` (stable), or, with "Include preview builds" on, the newest
//!    release's `latest.json` found through the releases API (pre-releases included);
//! 3. `https://myxterm.org/latest.json`.
//!
//! Each source serves `latest.json` and `latest.json.minisig`. Redirects are followed only to the allow-list below.

use crate::url::HttpsUrl;
use serde::Deserialize;

pub const REPO: &str = "adramelech/MyXterm";
pub const GITHUB_STABLE: &str =
    "https://github.com/adramelech/MyXterm/releases/latest/download/latest.json";
/// The releases list (newest first; drafts are not visible without a token). No query string: the same request for
/// everyone.
pub const GITHUB_RELEASES_API: &str = "https://api.github.com/repos/adramelech/MyXterm/releases";
pub const WEBSITE: &str = "https://myxterm.org/latest.json";
/// Hosts GitHub release downloads redirect to (named for firewall admins in docs/release/UPDATE_KEYS.md).
pub const GITHUB_HOSTS: [&str; 4] = [
    "github.com",
    "api.github.com",
    "objects.githubusercontent.com",
    "release-assets.githubusercontent.com",
];
/// The releases API listing can be large (every asset of up to 30 releases); it is parsed for three fields.
pub const RELEASES_API_MAX: usize = 2 * 1024 * 1024;

/// Admin policy for updates (`[updates]` in the machine-wide policy file, [`crate::policy`]). Unknown keys are an
/// error: a misspelt `mirror =` must not silently drop the mirror restriction.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Policy {
    /// Base URLs (`https://mirror.corp/myxterm/`) serving `latest.json` + `.minisig` and the artifacts.
    pub mirrors: Vec<String>,
    /// `"off"`: no checks at all; `"manual"`: only "Check now"; `"on"`: preset consent (no first-run question).
    pub checks: Option<String>,
    /// `false`: the "Include preview builds" switch is locked off.
    pub allow_previews: Option<bool>,
    /// Shown on the Updates page ("Updates are managed by your organisation. Contact …").
    pub contact: Option<String>,
}

/// One place to fetch metadata from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Source {
    /// `latest.json` at this URL, its signature at the same URL + `.minisig`.
    Direct { metadata: HttpsUrl, label: String },
    /// Look up the newest release through the GitHub releases API first.
    GithubNewest,
}

impl Source {
    pub fn label(&self) -> String {
        match self {
            Source::Direct { label, .. } => label.clone(),
            Source::GithubNewest => "github.com".into(),
        }
    }
}

/// The sources to try, in order, and the host allow-list for redirects.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Plan {
    pub sources: Vec<Source>,
    pub allow: Vec<String>,
    /// True when a mirror is configured: no public fallback.
    pub mirror_only: bool,
}

/// `latest.json` under a mirror base URL (a base ending in `.json` is used as is).
pub fn mirror_metadata_url(base: &str) -> Result<HttpsUrl, String> {
    let base = base.trim();
    let u = if base.ends_with(".json") {
        base.to_string()
    } else if base.ends_with('/') {
        format!("{base}latest.json")
    } else {
        format!("{base}/latest.json")
    };
    let url = HttpsUrl::parse(&u)?;
    if url.has_query() {
        return Err("a mirror URL must not have a query string".into());
    }
    Ok(url)
}

/// Builds the source plan. Invalid mirror URLs are skipped but still count as "a mirror is configured", so a typo
/// in the policy never sends a request to the internet.
pub fn plan(policy: &Policy, previews: bool) -> Plan {
    if !policy.mirrors.is_empty() {
        let mut sources = Vec::new();
        let mut allow = Vec::new();
        for m in &policy.mirrors {
            if let Ok(url) = mirror_metadata_url(m) {
                allow.push(url.host().to_string());
                sources.push(Source::Direct {
                    label: url.host().to_string(),
                    metadata: url,
                });
            }
        }
        return Plan {
            sources,
            allow,
            mirror_only: true,
        };
    }
    let previews = previews && policy.allow_previews != Some(false);
    let stable = || Source::Direct {
        metadata: HttpsUrl::parse(GITHUB_STABLE).expect("constant URL"),
        label: "github.com".into(),
    };
    let mut sources = if previews {
        vec![Source::GithubNewest, stable()]
    } else {
        vec![stable()]
    };
    sources.push(Source::Direct {
        metadata: HttpsUrl::parse(WEBSITE).expect("constant URL"),
        label: "myxterm.org".into(),
    });
    let mut allow: Vec<String> = GITHUB_HOSTS.iter().map(|h| h.to_string()).collect();
    allow.push("myxterm.org".into());
    Plan {
        sources,
        allow,
        mirror_only: false,
    }
}

/// The signature URL for a metadata URL.
pub fn signature_url(metadata: &HttpsUrl) -> Result<HttpsUrl, String> {
    HttpsUrl::parse(&format!("{metadata}.minisig"))
}

#[derive(Deserialize)]
struct ApiAsset {
    name: String,
    browser_download_url: String,
}

#[derive(Deserialize)]
struct ApiRelease {
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    assets: Vec<ApiAsset>,
}

/// From the releases API listing: the `latest.json` and `latest.json.minisig` download URLs of the newest
/// non-draft release that has both. Only GitHub download URLs are accepted.
pub fn newest_from_api(json: &[u8]) -> Result<Option<(HttpsUrl, HttpsUrl)>, String> {
    if json.len() > RELEASES_API_MAX {
        return Err("release list is too large".into());
    }
    let list: Vec<ApiRelease> = serde_json::from_slice(json).map_err(|e| e.to_string())?;
    for r in list.iter().filter(|r| !r.draft) {
        let find = |name: &str| {
            r.assets
                .iter()
                .find(|a| a.name == name)
                .and_then(|a| HttpsUrl::parse(&a.browser_download_url).ok())
                .filter(|u| u.host() == "github.com" && !u.has_query())
        };
        if let (Some(m), Some(s)) = (find("latest.json"), find("latest.json.minisig")) {
            return Ok(Some((m, s)));
        }
    }
    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_plan_is_github_then_the_website() {
        let p = plan(&Policy::default(), false);
        assert!(!p.mirror_only);
        assert_eq!(
            p.sources.iter().map(Source::label).collect::<Vec<_>>(),
            ["github.com", "myxterm.org"]
        );
        assert!(
            p.allow
                .contains(&"release-assets.githubusercontent.com".to_string())
        );
        let pre = plan(&Policy::default(), true);
        assert_eq!(pre.sources[0], Source::GithubNewest);
        assert_eq!(pre.sources.len(), 3);
        let locked = Policy {
            allow_previews: Some(false),
            ..Policy::default()
        };
        assert_eq!(
            plan(&locked, true).sources.len(),
            2,
            "policy locks previews off"
        );
    }

    #[test]
    fn a_configured_mirror_never_falls_back_to_the_internet() {
        let p = plan(
            &Policy {
                mirrors: vec!["https://mirror.corp.test/myxterm".into()],
                ..Policy::default()
            },
            true,
        );
        assert!(p.mirror_only);
        assert_eq!(p.allow, ["mirror.corp.test"]);
        assert_eq!(p.sources.len(), 1);
        match &p.sources[0] {
            Source::Direct { metadata, .. } => {
                assert_eq!(
                    metadata.to_string(),
                    "https://mirror.corp.test/myxterm/latest.json"
                );
                assert_eq!(
                    signature_url(metadata).expect("sig").to_string(),
                    "https://mirror.corp.test/myxterm/latest.json.minisig"
                );
            }
            other => panic!("{other:?}"),
        }
        // A typo in the policy: still no public source.
        let typo = plan(
            &Policy {
                mirrors: vec!["htp://mirror".into()],
                ..Policy::default()
            },
            false,
        );
        assert!(typo.mirror_only && typo.sources.is_empty() && typo.allow.is_empty());
        assert!(mirror_metadata_url("https://m.test/x?token=1").is_err());
    }

    #[test]
    fn the_newest_release_with_signed_metadata_is_picked_from_the_api() {
        let json = br#"[
          {"draft": false, "prerelease": true, "assets": [{"name": "myxterm.zip", "browser_download_url": "https://github.com/a/b/releases/download/v0.5.0/myxterm.zip"}]},
          {"draft": false, "prerelease": true, "assets": [
            {"name": "latest.json", "browser_download_url": "https://github.com/adramelech/MyXterm/releases/download/v0.4.0/latest.json"},
            {"name": "latest.json.minisig", "browser_download_url": "https://github.com/adramelech/MyXterm/releases/download/v0.4.0/latest.json.minisig"}
          ]},
          {"draft": false, "assets": [
            {"name": "latest.json", "browser_download_url": "https://github.com/x/releases/download/v0.3.0/latest.json"},
            {"name": "latest.json.minisig", "browser_download_url": "https://github.com/x/releases/download/v0.3.0/latest.json.minisig"}
          ]}
        ]"#;
        let (m, s) = newest_from_api(json).expect("ok").expect("found");
        assert!(m.target().contains("v0.4.0/latest.json"));
        assert!(s.target().ends_with("v0.4.0/latest.json.minisig"));
        let foreign = br#"[{"assets": [
            {"name": "latest.json", "browser_download_url": "https://evil.example/latest.json"},
            {"name": "latest.json.minisig", "browser_download_url": "https://evil.example/latest.json.minisig"}]}]"#;
        assert_eq!(newest_from_api(foreign), Ok(None));
        assert_eq!(newest_from_api(b"[]"), Ok(None));
        assert!(newest_from_api(b"<html>").is_err());
    }
}
