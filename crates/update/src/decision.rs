//! The user's answer to an available update (owner decision 1): **Update now**, **Skip this version**, **Remind me
//! later** (1 day or 1 week). None of them is modal and none takes focus; the indicator just reflects the state.
//!
//! Limits: a release with security severity high or critical, or one that fixes an installed version below
//! `min_safe_version`, can't be skipped for good. "Skip" then mutes it for at most 7 days, and so does any snooze.

use crate::Secs;
use crate::metadata::Severity;
use crate::schedule::DAY;
use crate::version::{self, Version};
use serde::{Deserialize, Serialize};

/// Longest mute for a security-relevant release.
pub const SECURITY_MUTE_MAX: Secs = 7 * DAY;
/// Most remembered skipped versions.
pub const SKIP_MAX: usize = 16;

/// An available, verified update as the decision logic sees it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Offer {
    pub version: Version,
    pub severity: Severity,
    /// The installed version is below the release's `min_safe_version`.
    pub installed_unsafe: bool,
}

impl Offer {
    /// "Skip" can't dismiss this one for good.
    pub fn security_relevant(&self) -> bool {
        self.severity.is_high() || self.installed_unsafe
    }
}

/// "Remind me later" lengths.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Snooze {
    Day,
    Week,
}

impl Snooze {
    pub fn secs(self) -> Secs {
        match self {
            Snooze::Day => DAY,
            Snooze::Week => 7 * DAY,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Snooze::Day => "Tomorrow",
            Snooze::Week => "In a week",
        }
    }
}

/// What "Skip this version" did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SkipOutcome {
    Skipped,
    /// Security-relevant: muted until then instead.
    MutedUntil(Secs),
}

/// Persisted decisions.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Decisions {
    /// Versions skipped for good (newest last, capped).
    pub skipped: Vec<String>,
    /// Hidden until a time: (version, until).
    pub snoozed: Option<(String, Secs)>,
    /// Versions that failed to start on this computer and were rolled back: shown as "failed to start here · Try
    /// again", never installed again without that click; security releases among them still raise the indicator.
    pub failed: Vec<String>,
}

impl Decisions {
    pub fn skip(&mut self, offer: &Offer, now: Secs) -> SkipOutcome {
        if offer.security_relevant() {
            let until = now + SECURITY_MUTE_MAX;
            self.snoozed = Some((offer.version.to_string(), until));
            return SkipOutcome::MutedUntil(until);
        }
        let v = offer.version.to_string();
        self.skipped.retain(|s| *s != v);
        self.skipped.push(v);
        if self.skipped.len() > SKIP_MAX {
            self.skipped.remove(0);
        }
        self.snoozed = None;
        SkipOutcome::Skipped
    }

    /// Hides the indicator until `now + snooze` (capped at 7 days for security releases).
    pub fn remind_later(&mut self, offer: &Offer, snooze: Snooze, now: Secs) -> Secs {
        let mut secs = snooze.secs();
        if offer.security_relevant() {
            secs = secs.min(SECURITY_MUTE_MAX);
        }
        let until = now + secs;
        self.snoozed = Some((offer.version.to_string(), until));
        until
    }

    /// "Update now" (or a newer version arriving) clears a snooze.
    pub fn update_now(&mut self) {
        self.snoozed = None;
    }

    pub fn unskip(&mut self, v: &str) {
        self.skipped.retain(|s| s != v);
    }

    pub fn mark_failed(&mut self, v: &str) {
        if !self.failed.iter().any(|f| f == v) {
            self.failed.push(v.to_string());
            if self.failed.len() > SKIP_MAX {
                self.failed.remove(0);
            }
        }
    }

    /// "Try again" on a version that failed to start here.
    pub fn retry(&mut self, v: &str) {
        self.failed.retain(|f| f != v);
    }

    /// Whether the indicator may show this version (security-relevant: always; else not skipped and not failed).
    pub fn offerable(&self, offer: &Offer) -> bool {
        let v = offer.version.to_string();
        offer.security_relevant() || !(self.skipped.contains(&v) || self.failed.contains(&v))
    }

    /// Whether the status-bar indicator shows the offer now.
    pub fn indicator_visible(&self, offer: &Offer, now: Secs) -> bool {
        if !self.offerable(offer) {
            return false;
        }
        match &self.snoozed {
            // A snooze is per version: a newer release shows at once.
            Some((v, until)) if *v == offer.version.to_string() => {
                let cap = if offer.security_relevant() {
                    SECURITY_MUTE_MAX
                } else {
                    Secs::MAX
                };
                // A hand-edited state file can't hide a security release for longer than 7 days from now.
                now >= *until || until.saturating_sub(now) > cap
            }
            _ => true,
        }
    }
}

/// Builds the offer view of a release for the installed version.
pub fn offer(
    installed: &Version,
    v: &Version,
    severity: Severity,
    min_safe: Option<&Version>,
) -> Offer {
    Offer {
        version: v.clone(),
        severity,
        installed_unsafe: min_safe
            .is_some_and(|m| version::compare(installed, m) == std::cmp::Ordering::Greater),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const T0: Secs = 1_800_000_000;

    fn o(v: &str, sev: Severity, unsafe_: bool) -> Offer {
        Offer {
            version: version::parse(v).expect("v"),
            severity: sev,
            installed_unsafe: unsafe_,
        }
    }

    #[test]
    fn skip_hides_an_ordinary_release_for_good_but_not_a_newer_one() {
        let mut d = Decisions::default();
        let a = o("1.3.0", Severity::None, false);
        assert_eq!(d.skip(&a, T0), SkipOutcome::Skipped);
        assert!(!d.indicator_visible(&a, T0));
        assert!(!d.indicator_visible(&a, T0 + 365 * DAY));
        assert!(d.indicator_visible(&o("1.3.1", Severity::None, false), T0));
        d.unskip("1.3.0");
        assert!(d.indicator_visible(&a, T0));
    }

    #[test]
    fn security_releases_can_only_be_muted_for_seven_days() {
        for offer in [
            o("1.3.1", Severity::High, false),
            o("1.3.1", Severity::Critical, false),
            o("1.3.1", Severity::Low, true),
        ] {
            let mut d = Decisions::default();
            assert_eq!(d.skip(&offer, T0), SkipOutcome::MutedUntil(T0 + 7 * DAY));
            assert!(d.skipped.is_empty());
            assert!(!d.indicator_visible(&offer, T0 + 6 * DAY));
            assert!(d.indicator_visible(&offer, T0 + 7 * DAY));
            assert!(d.offerable(&offer));
            // A tampered state file can't stretch the mute.
            d.snoozed = Some(("1.3.1".into(), T0 + 300 * DAY));
            assert!(d.indicator_visible(&offer, T0));
            // Even an old "skipped" entry doesn't hide it.
            d.skipped.push("1.3.1".into());
            d.snoozed = None;
            assert!(d.indicator_visible(&offer, T0));
        }
    }

    #[test]
    fn remind_me_later_snoozes_one_day_or_one_week() {
        let mut d = Decisions::default();
        let a = o("1.3.0", Severity::Medium, false);
        assert_eq!(d.remind_later(&a, Snooze::Day, T0), T0 + DAY);
        assert!(!d.indicator_visible(&a, T0 + DAY - 1));
        assert!(d.indicator_visible(&a, T0 + DAY));
        assert_eq!(d.remind_later(&a, Snooze::Week, T0), T0 + 7 * DAY);
        assert!(!d.indicator_visible(&a, T0 + 6 * DAY));
        // A newer version ignores the old snooze.
        assert!(d.indicator_visible(&o("1.3.1", Severity::None, false), T0));
        d.update_now();
        assert!(d.indicator_visible(&a, T0));
        let sec = o("1.3.2", Severity::High, false);
        assert_eq!(
            d.remind_later(&sec, Snooze::Week, T0),
            T0 + SECURITY_MUTE_MAX
        );
    }

    /// M5: a rolled-back ordinary version stays quiet until "Try again", but a security release that failed here
    /// still raises the indicator.
    #[test]
    fn failed_versions_stay_quiet_unless_they_fix_a_security_issue() {
        let mut d = Decisions::default();
        d.mark_failed("1.3.0");
        d.mark_failed("1.3.0");
        assert_eq!(d.failed, ["1.3.0"]);
        assert!(!d.offerable(&o("1.3.0", Severity::None, false)));
        assert!(d.offerable(&o("1.3.0", Severity::Critical, false)));
        assert!(d.offerable(&o("1.3.0", Severity::Low, true)));
        assert!(d.offerable(&o("1.3.1", Severity::None, false)));
        d.retry("1.3.0");
        assert!(d.offerable(&o("1.3.0", Severity::None, false)));
    }

    #[test]
    fn skip_list_is_capped_and_min_safe_is_computed_from_the_installed_version() {
        let mut d = Decisions::default();
        for i in 0..40 {
            d.skip(&o(&format!("1.{i}.0"), Severity::None, false), T0);
        }
        assert_eq!(d.skipped.len(), SKIP_MAX);
        let inst = version::parse("1.2.0").expect("v");
        let new = version::parse("1.3.0").expect("v");
        let min = version::parse("1.2.5").expect("v");
        assert!(offer(&inst, &new, Severity::None, Some(&min)).installed_unsafe);
        let min = version::parse("1.2.0").expect("v");
        assert!(!offer(&inst, &new, Severity::None, Some(&min)).installed_unsafe);
        assert!(!offer(&inst, &new, Severity::None, None).installed_unsafe);
    }
}
