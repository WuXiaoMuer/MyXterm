//! One update check (feature `checker`): try the sources in order, verify the signature, check freshness and the
//! channel, compare versions. Plus the download of the chosen artifact.
//!
//! The app runs it in three steps so the attempt is persisted before any packet leaves:
//! [`begin`] (UI thread: gate + stamp, returns the [`Permit`]) → [`check`] (worker thread) → [`finish`] (UI thread).

use crate::keys::Anchors;
use crate::metadata::{Channel, Target};
use crate::net::{Client, NetError};
use crate::schedule::{self, Environment, Gate, Permit, Trigger};
use crate::source::{self, Policy, Source};
use crate::state::{LastResult, SavedOffer, State};
use crate::target::{self, Arch, InstallKind, Method, Os};
use crate::url::HttpsUrl;
use crate::verify::{self, Freshness, KeyRecord, KeyState, Verified, VerifyError};
use crate::version::{self, Version};
use crate::{METADATA_MAX, SIGNATURE_MAX, Secs};
use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

/// What a check needs to know about this copy.
#[derive(Debug, Clone)]
pub struct Context {
    pub installed: Version,
    pub os: Os,
    pub arch: Arch,
    pub kind: InstallKind,
    pub anchors: Anchors,
    pub policy: Policy,
    pub previews: bool,
}

/// A verified, newer release for this copy.
#[derive(Debug, Clone)]
pub struct Found {
    pub verified: Verified,
    pub metadata: Vec<u8>,
    pub signature: String,
    /// Host the metadata came from.
    pub source: String,
    pub target_id: Option<String>,
    /// This version failed to start on this computer and was rolled back. Still reported (a security release must
    /// not disappear), but installing it again takes an explicit "Try again".
    pub failed_here: bool,
}

impl Found {
    pub fn version(&self) -> &Version {
        &self.verified.release.version
    }

    pub fn target(&self) -> Option<&Target> {
        target::select(&self.verified.release, self.target_id.as_deref())
    }

    pub fn method(&self, kind: &InstallKind) -> Method {
        target::method(kind, self.target())
    }

    /// Where to download the target from, and the hosts that download may touch, decided from the **current**
    /// policy (not from where the offer was found: an offer saved before a restart, or before the admin added a
    /// mirror, must not reach the internet). With a mirror configured the file comes from the mirror's folder under
    /// its release name, or not at all; without one only from this repository's GitHub releases.
    pub fn download_url(&self, policy: &Policy) -> Result<(HttpsUrl, Vec<String>), String> {
        let t = self
            .target()
            .ok_or("the release has no download for this system")?;
        let name = t.url.file_name().ok_or("the release names no plain file")?;
        if !policy.mirrors.is_empty() {
            let mirrors: Vec<HttpsUrl> = policy
                .mirrors
                .iter()
                .filter_map(|m| source::mirror_metadata_url(m).ok())
                .collect();
            let base = mirrors
                .iter()
                .find(|m| m.host() == self.source)
                .or(mirrors.first())
                .ok_or("the update mirror address in the policy is invalid")?
                .to_string();
            let dir = &base[..base.rfind('/').ok_or("invalid mirror address")? + 1];
            let url = HttpsUrl::parse(&format!("{dir}{name}"))?;
            let host = url.host().to_string();
            return Ok((url, vec![host]));
        }
        let prefix = format!("/{}/releases/download/", source::REPO);
        if t.url.host() != "github.com"
            || t.url.port() != 443
            || !t.url.target().starts_with(&prefix)
        {
            return Err("the release's download address is not a MyXterm release on GitHub".into());
        }
        Ok((
            t.url.clone(),
            source::GITHUB_HOSTS.iter().map(|h| h.to_string()).collect(),
        ))
    }
}

/// Why a check didn't produce an answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Failure {
    /// Mirror mode with no usable mirror URL.
    NoSource,
    /// Every source failed; the last error.
    Network { source: String, error: NetError },
    /// Signed data was rejected: "Do not install from this source." (the attention state).
    Rejected { source: String, error: VerifyError },
    /// The newest metadata is past `expires`: can't confirm it's current.
    Expired { source: String },
    /// The clock is earlier than the signing date.
    ClockWrong { source: String },
    /// Signed and fresh, but older than metadata already seen: a replayed, superseded file.
    Older { source: String },
}

impl Failure {
    /// The "Update check needs attention" state (shown even after automatic checks): signed data refused, expired
    /// or older than already seen, or a clock that makes it unverifiable. Network failures are not.
    pub fn needs_attention(&self) -> bool {
        matches!(
            self,
            Failure::Rejected { .. }
                | Failure::Older { .. }
                | Failure::Expired { .. }
                | Failure::ClockWrong { .. }
        )
    }
}

impl fmt::Display for Failure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Failure::NoSource => write!(f, "No update source is configured that can be reached."),
            Failure::Network { source, error } => write!(f, "{source}: {error}"),
            Failure::Rejected { source, error } => {
                write!(f, "{source}: {error}. Do not install from this source.")
            }
            Failure::Expired { source } => write!(
                f,
                "{source}: the update information is older than its validity, so it can't confirm this is the newest version."
            ),
            Failure::ClockWrong { source } => write!(
                f,
                "{source}: the system clock looks wrong (earlier than the update's signing date)."
            ),
            Failure::Older { source } => write!(
                f,
                "{source} serves older update information than already seen here. Do not install from this source."
            ),
        }
    }
}

/// The result of one check.
#[derive(Debug, Clone)]
pub enum Outcome {
    UpToDate {
        latest: Version,
        source: String,
        /// Root-signed key rotation accepted in this file: persist it even though nothing is offered.
        key_state: Option<KeyState>,
        /// The verified signing date (for "newest seen").
        date: Secs,
    },
    Available(Box<Found>),
    Failed(Failure),
}

impl Outcome {
    /// A key rotation to remember, whatever the outcome.
    pub fn key_state(&self) -> Option<&KeyState> {
        match self {
            Outcome::UpToDate { key_state, .. } => key_state.as_ref(),
            Outcome::Available(f) => f.verified.new_key_state.as_ref(),
            Outcome::Failed(_) => None,
        }
    }
}

/// Judges signed bytes (fresh from the network or saved in the state).
pub fn evaluate(
    metadata: &[u8],
    signature: &str,
    source: &str,
    ctx: &Context,
    state: &State,
    now: Secs,
) -> Outcome {
    let v = match verify::verify(metadata, Some(signature), &ctx.anchors, &state.keys) {
        Ok(v) => v,
        Err(error) => {
            return Outcome::Failed(Failure::Rejected {
                source: source.into(),
                error,
            });
        }
    };
    match verify::freshness(&v.release, now) {
        Freshness::Fresh => {}
        Freshness::Expired => {
            return Outcome::Failed(Failure::Expired {
                source: source.into(),
            });
        }
        Freshness::ClockBehind => {
            return Outcome::Failed(Failure::ClockWrong {
                source: source.into(),
            });
        }
    }
    if let Some((seen, _)) = &state.newest_seen
        && v.release.date < *seen
    {
        return Outcome::Failed(Failure::Older {
            source: source.into(),
        });
    }
    let channel_ok = v.release.channel == Channel::Stable || ctx.previews;
    let newer = version::is_newer(&ctx.installed, &v.release.version);
    if !channel_ok || !newer {
        return Outcome::UpToDate {
            latest: if channel_ok {
                v.release.version.clone()
            } else {
                ctx.installed.clone()
            },
            source: source.into(),
            key_state: v.new_key_state,
            date: v.release.date,
        };
    }
    let failed_here = state
        .decisions
        .failed
        .contains(&v.release.version.to_string());
    Outcome::Available(Box::new(Found {
        target_id: target::target_id(ctx.os, ctx.arch, &ctx.kind),
        verified: v,
        metadata: metadata.to_vec(),
        signature: signature.to_string(),
        source: source.into(),
        failed_here,
    }))
}

/// UI thread, before the request: the schedule's answer; when allowed, the attempt is stamped (persist `state`
/// before handing the permit to the worker).
pub fn begin(
    state: &mut State,
    env: Environment,
    trigger: Trigger,
    now: Secs,
) -> Result<Permit, Gate> {
    match schedule::gate(
        state.consent,
        state.frequency,
        &state.schedule,
        env,
        trigger,
        now,
    ) {
        Gate::Allowed(p) => {
            state.schedule.attempt(now, trigger);
            Ok(p)
        }
        other => Err(other),
    }
}

/// Worker thread: the network part.
pub fn check(client: &Client, permit: &Permit, ctx: &Context, state: &State, now: Secs) -> Outcome {
    let plan = source::plan(&ctx.policy, ctx.previews);
    if plan.sources.is_empty() {
        return Outcome::Failed(Failure::NoSource);
    }
    let mut last = Failure::NoSource;
    for src in &plan.sources {
        let label = src.label();
        let urls = match src {
            Source::Direct { metadata, .. } => {
                source::signature_url(metadata).map(|s| (metadata.clone(), s))
            }
            Source::GithubNewest => {
                let api = HttpsUrl::parse(source::GITHUB_RELEASES_API).expect("constant URL");
                match client.get(permit, &api, &plan.allow, source::RELEASES_API_MAX) {
                    Ok(json) => match source::newest_from_api(&json) {
                        Ok(Some(pair)) => Ok(pair),
                        Ok(None) => Err("no release with signed update data".into()),
                        Err(e) => Err(e),
                    },
                    Err(error) => {
                        last = Failure::Network {
                            source: label,
                            error,
                        };
                        continue;
                    }
                }
            }
        };
        let (meta_url, sig_url) = match urls {
            Ok(p) => p,
            Err(e) => {
                last = Failure::Network {
                    source: label,
                    error: NetError::BadResponse(e),
                };
                continue;
            }
        };
        let fetched = client
            .get(permit, &meta_url, &plan.allow, METADATA_MAX)
            .and_then(|m| {
                let s = client.get(permit, &sig_url, &plan.allow, SIGNATURE_MAX)?;
                Ok((m, s))
            });
        match fetched {
            Ok((meta, sig)) => {
                let sig = String::from_utf8_lossy(&sig).into_owned();
                return evaluate(&meta, &sig, &label, ctx, state, now);
            }
            Err(error) => {
                last = Failure::Network {
                    source: label,
                    error,
                }
            }
        }
    }
    // "Not found" everywhere: name every source, not only the last one tried.
    if let Failure::Network {
        error: NetError::NotFound,
        ..
    } = &last
    {
        let mut hosts: Vec<String> = plan.sources.iter().map(Source::label).collect();
        hosts.dedup();
        last = Failure::Network {
            source: hosts.join(", "),
            error: NetError::NotFound,
        };
    }
    Outcome::Failed(last)
}

/// UI thread, after the worker: record the result in the state (persist it afterwards).
pub fn finish(state: &mut State, outcome: &Outcome, now: Secs) {
    // A root-signed key rotation is remembered whatever else the check found (the app writes `keys.json` first).
    if let Some(k) = outcome.key_state() {
        state.keys = KeyRecord::Known(k.clone());
    }
    let date = match outcome {
        Outcome::UpToDate { date, .. } => Some(*date),
        Outcome::Available(f) => Some(f.verified.release.date),
        Outcome::Failed(_) => None,
    };
    if let Some(d) = date
        && state.newest_seen.as_ref().is_none_or(|(s, _)| d > *s)
    {
        let v = match outcome {
            Outcome::UpToDate { latest, .. } => latest.to_string(),
            Outcome::Available(f) => f.version().to_string(),
            Outcome::Failed(_) => String::new(),
        };
        state.newest_seen = Some((d, v));
    }
    let (text, ok, source) = match outcome {
        Outcome::UpToDate { latest, source, .. } => (
            format!("Up to date (newest: {latest}). Verified."),
            true,
            source.clone(),
        ),
        Outcome::Available(f) => (
            format!("{} is available. Verified.", f.version()),
            true,
            f.source.clone(),
        ),
        Outcome::Failed(e) => (e.to_string(), false, String::new()),
    };
    if ok {
        state.schedule.succeeded(now);
    } else {
        state.schedule.failed();
    }
    match outcome {
        Outcome::Available(f) => {
            state.offer = Some(SavedOffer {
                metadata: String::from_utf8_lossy(&f.metadata).into_owned(),
                signature: f.signature.clone(),
                source: f.source.clone(),
                verified_at: now,
            });
        }
        Outcome::UpToDate { .. } => state.offer = None,
        Outcome::Failed(_) => {}
    }
    state.last_result = Some(LastResult {
        at: now,
        text,
        ok,
        source,
        attention: matches!(outcome, Outcome::Failed(f) if f.needs_attention()),
    });
}

/// The saved offer, re-verified (no network): what the indicator shows after a restart.
pub fn restore(state: &State, ctx: &Context, now: Secs) -> Option<Found> {
    let o = state.offer.as_ref()?;
    match evaluate(
        o.metadata.as_bytes(),
        &o.signature,
        &o.source,
        ctx,
        state,
        now,
    ) {
        Outcome::Available(f) => Some(*f),
        _ => None,
    }
}

/// Downloads and verifies the target of `found` into `dir`. `policy` is the policy in force now.
#[allow(clippy::too_many_arguments)]
pub fn download(
    client: &Client,
    permit: &Permit,
    found: &Found,
    policy: &Policy,
    dir: &Path,
    progress: &mut dyn FnMut(u64),
    cancel: &AtomicBool,
) -> Result<PathBuf, NetError> {
    let target = found
        .target()
        .ok_or_else(|| NetError::Url("no download for this system in the release".into()))?;
    let (url, allow) = found.download_url(policy).map_err(NetError::Url)?;
    client.download(permit, &url, &allow, target, dir, progress, cancel)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::metadata::tests::sample;
    use crate::net::{Config, ProxyMode};
    use crate::schedule::Consent;
    use crate::testserver::{ProxyServer, Reply, Server};
    use crate::verify::tests::{World, world};
    use std::sync::Arc;
    use std::sync::atomic::AtomicUsize;
    use std::time::Duration;

    const NOW: Secs = 1_796_220_000; // 2026-12-02, inside the sample's validity

    fn ctx(w: &World, installed: &str, policy: Policy, previews: bool) -> Context {
        Context {
            installed: version::parse(installed).expect("v"),
            os: Os::Macos,
            arch: Arch::Arm64,
            kind: InstallKind::MacApp {
                bundle: "/Applications/MyXterm.app".into(),
            },
            anchors: w.anchors.clone(),
            policy,
            previews,
        }
    }

    fn client(s: &Server, proxy: ProxyMode) -> Client {
        Client::new(Config {
            tls: s.client_tls(),
            resolver: s.resolver(),
            proxy,
            timeout: Duration::from_secs(5),
            idle: Duration::from_secs(5),
            connects: Arc::new(AtomicUsize::new(0)),
        })
    }

    /// Serves signed metadata for `version` at every `latest.json` path, unless `route` answers first.
    fn signed_server(
        w: &World,
        version: &str,
        route: impl Fn(&str) -> Option<Reply> + Send + Sync + 'static,
    ) -> Server {
        let meta = sample(version, "stable");
        let sig = w.release.sign(meta.as_bytes());
        Server::start(move |r| {
            if let Some(reply) = route(&format!("{}{}", r.host, r.path)) {
                return reply;
            }
            if r.path.ends_with("latest.json") {
                Reply::ok(meta.clone().into_bytes())
            } else if r.path.ends_with("latest.json.minisig") {
                Reply::ok(sig.clone().into_bytes())
            } else {
                Reply::status(404)
            }
        })
    }

    #[test]
    fn a_newer_signed_release_is_available_and_recorded() {
        let w = world();
        let s = signed_server(&w, "1.3.0", |_| None);
        let c = client(&s, ProxyMode::Direct);
        let cx = ctx(&w, "1.2.4", Policy::default(), false);
        let mut st = State {
            consent: Consent::On,
            ..State::default()
        };
        let permit = begin(&mut st, Environment::default(), Trigger::Launch, NOW).expect("allowed");
        assert_eq!(
            st.schedule.last_attempt,
            Some(NOW),
            "stamped before the request"
        );
        let out = check(&c, &permit, &cx, &st, NOW);
        let Outcome::Available(found) = &out else {
            panic!("{out:?}");
        };
        assert_eq!(found.version().to_string(), "1.3.0");
        assert_eq!(found.target_id.as_deref(), Some("macos-arm64-app"));
        assert_eq!(found.method(&cx.kind), Method::SelfReplace);
        assert_eq!(found.source, "github.com");
        finish(&mut st, &out, NOW);
        assert_eq!(st.schedule.last_success, Some(NOW));
        assert!(st.last_result.as_ref().is_some_and(|r| r.ok));
        // After a restart the offer comes back from the state, re-verified, with no network.
        let n = s.requests().len();
        assert!(restore(&st, &cx, NOW + 60).is_some());
        assert_eq!(s.requests().len(), n);
        // A tampered saved offer is not restored.
        let mut bad = st.clone();
        if let Some(o) = bad.offer.as_mut() {
            o.metadata = o.metadata.replace("1.3.0", "9.9.9");
        }
        assert!(restore(&bad, &cx, NOW).is_none());
    }

    #[test]
    fn downgrades_same_versions_and_wrong_channels_are_up_to_date() {
        let w = world();
        let s = signed_server(&w, "1.3.0", |_| None);
        let c = client(&s, ProxyMode::Direct);
        let st = State::default();
        for installed in ["1.3.0", "1.4.0", "1.3.0+local"] {
            let out = check(
                &c,
                &Permit::test(),
                &ctx(&w, installed, Policy::default(), false),
                &st,
                NOW,
            );
            assert!(
                matches!(out, Outcome::UpToDate { .. }),
                "{installed}: {out:?}"
            );
        }
        let meta = sample("1.4.0-rc.1", "preview");
        let sig = w.release.sign(meta.as_bytes());
        let stable_ctx = ctx(&w, "1.3.0", Policy::default(), false);
        assert!(matches!(
            evaluate(meta.as_bytes(), &sig, "x", &stable_ctx, &st, NOW),
            Outcome::UpToDate { .. }
        ));
        let preview_ctx = ctx(&w, "1.3.0", Policy::default(), true);
        assert!(matches!(
            evaluate(meta.as_bytes(), &sig, "x", &preview_ctx, &st, NOW),
            Outcome::Available(_)
        ));
        // A version that failed to start here is still reported (marked), so a security release can't vanish.
        let mut failed = State::default();
        failed.decisions.mark_failed("1.4.0-rc.1");
        let Outcome::Available(f) =
            evaluate(meta.as_bytes(), &sig, "x", &preview_ctx, &failed, NOW)
        else {
            panic!("a failed version is still reported");
        };
        assert!(f.failed_here);
    }

    #[test]
    fn expired_metadata_and_a_wrong_clock_are_never_installable() {
        let w = world();
        let meta = sample("1.3.0", "stable");
        let sig = w.release.sign(meta.as_bytes());
        let cx = ctx(&w, "1.2.4", Policy::default(), false);
        let st = State::default();
        let r = crate::metadata::parse(meta.as_bytes()).expect("r");
        assert!(matches!(
            evaluate(meta.as_bytes(), &sig, "github.com", &cx, &st, r.expires + 1),
            Outcome::Failed(Failure::Expired { .. })
        ));
        assert!(matches!(
            evaluate(meta.as_bytes(), &sig, "github.com", &cx, &st, 1_000_000_000),
            Outcome::Failed(Failure::ClockWrong { .. })
        ));
    }

    #[test]
    fn a_bad_signature_stops_the_check_without_falling_back() {
        let w = world();
        let s = signed_server(&w, "1.3.0", |p| {
            p.starts_with("github.com/")
                .then(|| p.ends_with(".minisig"))
                .filter(|m| *m)
                .map(|_| {
                    Reply::ok(
                        crate::keys::tests::TestKey::new()
                            .sign(b"other")
                            .into_bytes(),
                    )
                })
        });
        let c = client(&s, ProxyMode::Direct);
        let out = check(
            &c,
            &Permit::test(),
            &ctx(&w, "1.2.4", Policy::default(), false),
            &State::default(),
            NOW,
        );
        assert!(
            matches!(out, Outcome::Failed(Failure::Rejected { .. })),
            "{out:?}"
        );
        assert!(out_text(&out).contains("Do not install from this source"));
        assert!(
            !s.resolved().contains(&"myxterm.org".to_string()),
            "no fallback after a signature failure"
        );
        // A missing signature file is rejected too (never "unsigned is fine").
        let s = signed_server(&w, "1.3.0", |p| {
            p.ends_with(".minisig").then(|| Reply::ok(Vec::new()))
        });
        let c = client(&s, ProxyMode::Direct);
        let out = check(
            &c,
            &Permit::test(),
            &ctx(&w, "1.2.4", Policy::default(), false),
            &State::default(),
            NOW,
        );
        assert!(matches!(
            out,
            Outcome::Failed(Failure::Rejected {
                error: VerifyError::MissingSignature,
                ..
            })
        ));
    }

    fn out_text(o: &Outcome) -> String {
        match o {
            Outcome::Failed(f) => f.to_string(),
            _ => String::new(),
        }
    }

    #[test]
    fn github_not_found_falls_back_to_the_website() {
        let w = world();
        let s = signed_server(&w, "1.3.0", |p| {
            p.starts_with("github.com/").then(|| Reply::status(404))
        });
        let c = client(&s, ProxyMode::Direct);
        let out = check(
            &c,
            &Permit::test(),
            &ctx(&w, "1.2.4", Policy::default(), false),
            &State::default(),
            NOW,
        );
        let Outcome::Available(f) = out else {
            panic!("{out:?}")
        };
        assert_eq!(f.source, "myxterm.org");
    }

    #[test]
    fn previews_use_the_newest_release_from_the_api() {
        let w = world();
        let meta = sample("1.4.0-rc.1", "preview");
        let sig = w.release.sign(meta.as_bytes());
        let api = r#"[{"tag_name":"v1.4.0-rc.1","draft":false,"prerelease":true,"assets":[
            {"name":"latest.json","browser_download_url":"https://github.com/adramelech/MyXterm/releases/download/v1.4.0-rc.1/latest.json"},
            {"name":"latest.json.minisig","browser_download_url":"https://github.com/adramelech/MyXterm/releases/download/v1.4.0-rc.1/latest.json.minisig"}]}]"#;
        let s = Server::start(move |r| match r.path.as_str() {
            "/repos/adramelech/MyXterm/releases" => Reply::chunked(api.as_bytes().to_vec()),
            p if p.ends_with("v1.4.0-rc.1/latest.json") => Reply::ok(meta.clone().into_bytes()),
            p if p.ends_with("v1.4.0-rc.1/latest.json.minisig") => {
                Reply::ok(sig.clone().into_bytes())
            }
            _ => Reply::status(404),
        });
        let c = client(&s, ProxyMode::Direct);
        let out = check(
            &c,
            &Permit::test(),
            &ctx(&w, "1.3.0", Policy::default(), true),
            &State::default(),
            NOW,
        );
        let Outcome::Available(f) = out else {
            panic!("{out:?}")
        };
        assert_eq!(f.version().to_string(), "1.4.0-rc.1");
        assert!(
            s.requests()
                .iter()
                .any(|r| r.starts_with("GET /repos/adramelech/MyXterm/releases HTTP/1.1"))
        );
    }

    /// Today's situation (BUG-051): only release candidates are published, each with signed `preview` metadata; the
    /// stable URLs answer 404; GitHub lists the releases by date with test builds in between.
    fn rc_only_server(w: &World) -> Server {
        let mut files = std::collections::HashMap::new();
        for rc in ["0.1.0-rc.2", "0.1.0-rc.3", "0.1.0-rc.4"] {
            let meta = sample(rc, "preview");
            let sig = w.release.sign(meta.as_bytes());
            files.insert(format!("v{rc}/latest.json"), meta.into_bytes());
            files.insert(format!("v{rc}/latest.json.minisig"), sig.into_bytes());
        }
        let entry = |tag: &str, signed: bool| {
            let base = format!("https://github.com/adramelech/MyXterm/releases/download/{tag}");
            let files = if signed {
                format!(
                    r#"{{"name":"latest.json","browser_download_url":"{base}/latest.json"}},{{"name":"latest.json.minisig","browser_download_url":"{base}/latest.json.minisig"}}"#
                )
            } else {
                format!(r#"{{"name":"x.tar.gz","browser_download_url":"{base}/x.tar.gz"}}"#)
            };
            format!(r#"{{"tag_name":"{tag}","draft":false,"prerelease":true,"assets":[{files}]}}"#)
        };
        // Deliberately not by version: rc.3 first, rc.4 after a test build.
        let api = format!(
            "[{},{},{},{}]",
            entry("v0.1.0-rc.3", true),
            entry("preview-1773c83", false),
            entry("v0.1.0-rc.4", true),
            entry("v0.1.0-rc.2", true)
        );
        Server::start(move |r| {
            if r.path == "/repos/adramelech/MyXterm/releases" {
                return Reply::chunked(api.clone().into_bytes());
            }
            match r.path.rsplit_once("/download/") {
                Some((_, file)) if files.contains_key(file) => Reply::ok(files[file].clone()),
                _ => Reply::status(404),
            }
        })
    }

    /// The context the app builds: "Include preview builds" in effect as the state and the policy decide.
    fn app_ctx(w: &World, installed: &str, policy: Policy, state: &State) -> Context {
        let v = version::parse(installed).expect("v");
        let previews = state.previews(&policy, &v);
        ctx(w, installed, policy, previews)
    }

    #[test]
    fn an_rc_install_with_default_settings_is_offered_the_next_rc() {
        let w = world();
        let s = rc_only_server(&w);
        let c = client(&s, ProxyMode::Direct);
        let st = State {
            consent: Consent::On,
            ..State::default()
        };
        let cx = app_ctx(&w, "0.1.0-rc.3", Policy::default(), &st);
        assert!(cx.previews, "untouched switch on an RC install");
        let out = check(&c, &Permit::test(), &cx, &st, NOW);
        let Outcome::Available(f) = &out else {
            panic!("{out:?}")
        };
        assert_eq!(
            f.version().to_string(),
            "0.1.0-rc.4",
            "the highest, not the first listed"
        );
        assert_eq!(f.source, "github.com");
        // Restored at the next launch, with no network.
        let mut after = st.clone();
        finish(&mut after, &out, NOW);
        let n = s.requests().len();
        assert!(restore(&after, &cx, NOW + 60).is_some());
        assert_eq!(s.requests().len(), n);

        // Never the installed version or an older one.
        for installed in ["0.1.0-rc.4", "0.1.0-rc.4+rebuild", "0.1.0"] {
            let out = check(
                &c,
                &Permit::test(),
                &app_ctx(&w, installed, Policy::default(), &st),
                &st,
                NOW,
            );
            assert!(
                !matches!(out, Outcome::Available(_)),
                "{installed}: {out:?}"
            );
        }
    }

    #[test]
    fn explicit_off_the_policy_lock_and_stable_installs_get_no_pre_release() {
        let w = world();
        let s = rc_only_server(&w);
        let c = client(&s, ProxyMode::Direct);
        let mut off = State {
            consent: Consent::On,
            ..State::default()
        };
        off.set_previews(false);
        let locked = Policy {
            allow_previews: Some(false),
            ..Policy::default()
        };
        let mut on = off.clone();
        on.set_previews(true);
        let cases = [
            (
                "explicit off",
                app_ctx(&w, "0.1.0-rc.3", Policy::default(), &off),
                &off,
            ),
            (
                "policy lock",
                app_ctx(&w, "0.1.0-rc.3", locked.clone(), &on),
                &on,
            ),
            (
                "stable install, default",
                app_ctx(&w, "0.0.9", Policy::default(), &State::default()),
                &off,
            ),
        ];
        for (name, cx, st) in cases {
            assert!(!cx.previews, "{name}");
            let out = check(&c, &Permit::test(), &cx, st, NOW);
            assert!(!matches!(out, Outcome::Available(_)), "{name}: {out:?}");
        }
        assert!(
            !s.requests().iter().any(|r| r.contains("/releases HTTP")),
            "the release list is never read with previews off"
        );
    }

    #[test]
    fn an_unreachable_mirror_never_falls_back_to_the_public_internet() {
        let w = world();
        let s = signed_server(&w, "1.3.0", |p| {
            p.starts_with("mirror.corp.test")
                .then(|| Reply::status(503))
        });
        let c = client(&s, ProxyMode::Direct);
        let policy = Policy {
            mirrors: vec!["https://mirror.corp.test/myxterm/".into()],
            ..Policy::default()
        };
        let out = check(
            &c,
            &Permit::test(),
            &ctx(&w, "1.2.4", policy, true),
            &State::default(),
            NOW,
        );
        assert!(
            matches!(out, Outcome::Failed(Failure::Network { .. })),
            "{out:?}"
        );
        let hosts = s.resolved();
        assert!(!hosts.is_empty());
        assert!(hosts.iter().all(|h| h == "mirror.corp.test"), "{hosts:?}");
        // A mirror that works: downloads come from the mirror's folder, not the URLs in the file.
        let s = signed_server(&w, "1.3.0", |_| None);
        let c = client(&s, ProxyMode::Direct);
        let policy = Policy {
            mirrors: vec!["https://mirror.corp.test/myxterm/".into()],
            ..Policy::default()
        };
        let Outcome::Available(f) = check(
            &c,
            &Permit::test(),
            &ctx(&w, "1.2.4", policy, false),
            &State::default(),
            NOW,
        ) else {
            panic!("mirror check");
        };
        let (url, allow) = f.download_url(&cx_mirror_policy()).expect("url");
        assert_eq!(
            url.to_string(),
            "https://mirror.corp.test/myxterm/myxterm-macos-arm64-v1.3.0.zip"
        );
        assert_eq!(allow, ["mirror.corp.test"]);
        assert!(s.resolved().iter().all(|h| h == "mirror.corp.test"));
    }

    fn cx_mirror_policy() -> Policy {
        Policy {
            mirrors: vec!["https://mirror.corp.test/myxterm/".into()],
            ..Policy::default()
        }
    }

    /// B1: an offer found through the mirror, saved, and restored after a restart still downloads from the mirror;
    /// and an offer found on GitHub before the admin added a mirror downloads from the mirror too (or not at all).
    #[test]
    fn a_restored_offer_downloads_from_the_mirror_in_the_current_policy() {
        let w = world();
        let s = signed_server(&w, "1.3.0", |_| None);
        let c = client(&s, ProxyMode::Direct);
        let cx = ctx(&w, "1.2.4", cx_mirror_policy(), false);
        let mut st = State::default();
        let out = check(&c, &Permit::test(), &cx, &st, NOW);
        assert!(matches!(out, Outcome::Available(_)), "{out:?}");
        finish(&mut st, &out, NOW);
        let back = restore(&st, &cx, NOW + 60).expect("restored after a restart");
        let (url, allow) = back.download_url(&cx.policy).expect("url");
        assert_eq!(url.host(), "mirror.corp.test");
        assert_eq!(allow, ["mirror.corp.test"]);
        // Found on GitHub, then the policy gained a mirror.
        let s = signed_server(&w, "1.3.0", |_| None);
        let c = client(&s, ProxyMode::Direct);
        let open = ctx(&w, "1.2.4", Policy::default(), false);
        let Outcome::Available(f) = check(&c, &Permit::test(), &open, &State::default(), NOW)
        else {
            panic!("github check");
        };
        assert_eq!(
            f.download_url(&Policy::default()).expect("gh").0.host(),
            "github.com"
        );
        assert_eq!(
            f.download_url(&cx_mirror_policy())
                .expect("mirror")
                .0
                .host(),
            "mirror.corp.test"
        );
        // A mirror policy whose address is invalid: no download at all, never the internet.
        let typo = Policy {
            mirrors: vec!["htp://mirror".into()],
            ..Policy::default()
        };
        assert!(f.download_url(&typo).is_err());
    }

    /// M2: an up-to-date client still learns a root-signed key rotation, so the retired key stops working for it.
    #[test]
    fn a_rotation_is_remembered_even_when_nothing_is_offered() {
        let w = world();
        let next = crate::keys::tests::TestKey::new();
        let st_text = verify::rotation_statement(1, next.key().base64());
        let rot = w.root.sign(st_text.as_bytes());
        let meta = sample("1.3.0", "stable").replacen(
            "\"schema\": 1,",
            &format!(
                "\"schema\": 1, \"key_rotations\": [{{\"statement\":{},\"signature\":{}}}],",
                serde_json::to_string(&st_text).expect("s"),
                serde_json::to_string(&rot).expect("s")
            ),
            1,
        );
        let sig = next.sign(meta.as_bytes());
        let cx = ctx(&w, "1.3.0", Policy::default(), false); // already on the newest version
        let mut st = State::default();
        let out = evaluate(meta.as_bytes(), &sig, "github.com", &cx, &st, NOW);
        assert!(matches!(out, Outcome::UpToDate { .. }), "{out:?}");
        finish(&mut st, &out, NOW);
        assert!(matches!(st.keys, KeyRecord::Known(ref k) if k.seq == 1));
        // Later metadata signed by the retired key is refused.
        let plain = sample("1.3.1", "stable");
        let old = w.release.sign(plain.as_bytes());
        assert!(matches!(
            evaluate(plain.as_bytes(), &old, "github.com", &cx, &st, NOW),
            Outcome::Failed(Failure::Rejected {
                error: VerifyError::UnknownKey,
                ..
            })
        ));
    }

    /// Minor 1: once newer signed metadata was seen, an older (replayed) file is refused, not offered.
    #[test]
    fn an_older_signed_file_than_already_seen_is_refused() {
        let w = world();
        let cx = ctx(&w, "1.2.0", Policy::default(), false);
        let newer = sample("1.3.0", "stable");
        let older =
            sample("1.2.5", "stable").replace("2026-12-01T10:00:00Z", "2026-11-20T10:00:00Z");
        let mut st = State::default();
        let out = evaluate(
            newer.as_bytes(),
            &w.release.sign(newer.as_bytes()),
            "github.com",
            &cx,
            &st,
            NOW,
        );
        finish(&mut st, &out, NOW);
        let out = evaluate(
            older.as_bytes(),
            &w.release.sign(older.as_bytes()),
            "mirror",
            &cx,
            &st,
            NOW,
        );
        assert!(
            matches!(out, Outcome::Failed(Failure::Older { .. })),
            "{out:?}"
        );
        assert!(match &out {
            Outcome::Failed(f) => f.needs_attention(),
            _ => false,
        });
    }

    /// Fresh profile → zero connections before the first-run answer. Every connection the update client could make
    /// goes through a sentinel proxy socket; the app's real path (begin → check) runs for a simulated week of
    /// launches and timers while undecided, then once after "Turn on" as the positive control.
    #[test]
    fn zero_sockets_before_consent() {
        let w = world();
        let s = signed_server(&w, "1.3.0", |_| None);
        let sentinel = ProxyServer::start(None, false);
        let c = client(&s, ProxyMode::Fixed(sentinel.addr()));
        let cx = ctx(&w, "1.2.4", Policy::default(), false);
        let mut st = State::default();
        let env = Environment::default();
        let mut now = NOW;
        for _ in 0..7 * 24 {
            for trigger in [Trigger::Launch, Trigger::Timer] {
                if let Ok(p) = begin(&mut st, env, trigger, now) {
                    let _ = check(&c, &p, &cx, &st, now);
                }
            }
            now += 3600;
        }
        assert_eq!(c.connects(), 0);
        assert_eq!(
            sentinel.accepted(),
            0,
            "no TCP connection reached the socket"
        );
        assert!(s.requests().is_empty());
        // Offline with consent on: still nothing.
        st.consent = Consent::On;
        let offline = Environment {
            offline: true,
            ..Environment::default()
        };
        assert!(begin(&mut st, offline, Trigger::Manual, now).is_err());
        assert_eq!(sentinel.accepted(), 0);
        // Positive control: after "Turn on", the launch check reaches the sentinel.
        let p = begin(&mut st, env, Trigger::Launch, now).expect("allowed");
        let _ = check(&c, &p, &cx, &st, now);
        std::thread::sleep(Duration::from_millis(50));
        assert!(sentinel.accepted() >= 1);
    }

    #[test]
    fn a_verified_download_comes_from_the_allowed_hosts_only() {
        use sha2::Digest;
        let w = world();
        let artifact = b"zip bytes of 1.3.0".to_vec();
        let meta = sample("1.3.0", "stable")
            .replace(
                &"ab".repeat(32),
                &crate::metadata::hex(&sha2::Sha256::digest(&artifact)),
            )
            .replace("\"size\": 1000", &format!("\"size\": {}", artifact.len()));
        let sig = w.release.sign(meta.as_bytes());
        let body = artifact.clone();
        let s = Server::start(move |r| {
            if r.path.ends_with("latest.json") {
                Reply::ok(meta.clone().into_bytes())
            } else if r.path.ends_with(".minisig") {
                Reply::ok(sig.clone().into_bytes())
            } else if r.path.ends_with(".zip") {
                Reply::redirect("https://release-assets.githubusercontent.com/blob?sig=1")
            } else if r.path.starts_with("/blob") || r.path.ends_with(".deb") {
                Reply::ok(body.clone())
            } else {
                Reply::status(404)
            }
        });
        let c = client(&s, ProxyMode::Direct);
        let cx = ctx(&w, "1.2.4", Policy::default(), false);
        let Outcome::Available(f) = check(&c, &Permit::test(), &cx, &State::default(), NOW) else {
            panic!("check");
        };
        let dir = tempfile::tempdir().expect("d");
        let path = download(
            &c,
            &Permit::test(),
            &f,
            &Policy::default(),
            dir.path(),
            &mut |_| {},
            &AtomicBool::new(false),
        )
        .expect("download");
        assert_eq!(std::fs::read(path).expect("r"), artifact);
        // The deb target in the same file has a different hash: a wrong-target download fails verification.
        let mut linux = (*f).clone();
        linux.target_id = Some("linux-x86_64-deb".into());
        let r = download(
            &c,
            &Permit::test(),
            &linux,
            &Policy::default(),
            dir.path(),
            &mut |_| {},
            &AtomicBool::new(false),
        );
        assert!(matches!(r, Err(NetError::File(_))), "{r:?}");
    }
}
