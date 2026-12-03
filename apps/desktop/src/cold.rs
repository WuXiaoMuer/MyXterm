//! Cold tabs (WS-001, UI_SPEC §10) and bulk connect (SESS-102): the pure rules, tested without a window.
//!
//! A cold tab shows a saved tab's identity (titles, environment, split layout) and connects nothing until the user
//! asks for that tab (WORKSPACES_R1). Rules:
//! - Focusing a cold tab never connects a remote session; only local shells start on first activation (R1 N4).
//! - Bulk connect (restore with "connect automatically", "Connect all eligible", Open all / Open selected) takes only
//!   **eligible** tabs: no PROD pane (current entry *or* saved snapshot), no startup command, no unsaved destination,
//!   nothing missing ([`exclusion`]). Everything else waits for its own Connect button.
//! - Bulk connect goes through one [`ConnectQueue`]: at most [`MAX_CONCURRENT`] tabs signing in at once. A started
//!   tab holds its slot until it is signed in ([`pane_slot`]: connecting, waiting for the user and checking an answer
//!   all count), and a tab that fails or ends while signing in pauses the whole queue (an expired password must not
//!   be tried thirty times: account lockout; R1 M3, RC2 S12.07).

use std::collections::VecDeque;
use std::time::{Duration, Instant};

/// Tabs connecting or waiting for sign-in at the same time (OpenSSH `MaxStartups` starts dropping at 10).
pub(crate) const MAX_CONCURRENT: usize = 4;
/// A started tab holds its slot at least this long, so a connection that fails at once is seen as a failure.
pub(crate) const MIN_SLOT: Duration = Duration::from_millis(1500);
/// How often the queue looks at its slots while it has work (no timer when it is empty: idle stays at zero).
pub(crate) const TICK: Duration = Duration::from_millis(250);
/// Opening more tabs than this at once asks first (SESS-102).
pub(crate) const ASK_ABOVE: usize = 10;

/// Why a cold tab is not connected in bulk (it still connects with its own Connect button, unless `Missing`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Exclusion {
    /// A pane's session no longer exists, or saved sessions are unavailable: the tab can't connect as saved.
    Missing,
    /// A pane is PROD: PROD never connects in bulk.
    Prod,
    /// A pane runs a command on connect (`RemoteCommand`): never run without consent (M07 T7.3, R1 M2).
    StartupCommand,
    /// A pane is an unsaved destination: nothing ever classified it (R1 M9).
    Unsaved,
}

impl Exclusion {
    /// How the restore bar names a group of excluded tabs ("2 PROD").
    pub(crate) fn noun(self, n: usize) -> String {
        let s = |one: &str, many: &str| format!("{n} {}", if n == 1 { one } else { many });
        match self {
            Exclusion::Missing => s("missing a session", "missing a session"),
            Exclusion::Prod => format!("{n} PROD"),
            Exclusion::StartupCommand => s("with a startup command", "with startup commands"),
            Exclusion::Unsaved => s("unsaved", "unsaved"),
        }
    }
}

/// What one pane contributes to the decision.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct PaneFacts {
    pub missing: bool,
    pub prod: bool,
    pub startup_command: bool,
    pub unsaved: bool,
}

/// Why a tab with these panes is not eligible for bulk connect (the most important reason first), or `None`.
pub(crate) fn exclusion(panes: &[PaneFacts]) -> Option<Exclusion> {
    if panes.iter().any(|p| p.missing) {
        Some(Exclusion::Missing)
    } else if panes.iter().any(|p| p.prod) {
        Some(Exclusion::Prod)
    } else if panes.iter().any(|p| p.startup_command) {
        Some(Exclusion::StartupCommand)
    } else if panes.iter().any(|p| p.unsaved) {
        Some(Exclusion::Unsaved)
    } else {
        None
    }
}

/// The restore bar's sentence: "22 tabs not connected · 2 PROD, 1 with a startup command stay manual".
pub(crate) fn bar_text(cold: usize, excluded: &[(Exclusion, usize)]) -> String {
    let mut s = format!(
        "{cold} {} not connected",
        if cold == 1 { "tab" } else { "tabs" }
    );
    let parts: Vec<String> = excluded
        .iter()
        .filter(|(_, n)| *n > 0)
        .map(|(e, n)| e.noun(*n))
        .collect();
    if !parts.is_empty() {
        s.push_str(" \u{b7} ");
        s.push_str(&parts.join(", "));
        s.push_str(" stay manual");
    }
    s
}

/// The confirmation sheet's lines for opening `n` sessions at once (SESS-102, R1 S4): per mode, with the PROD count.
pub(crate) fn open_many_lines(
    n: usize,
    prod: usize,
    cold_mode: bool,
    cut_from: Option<usize>,
) -> Vec<String> {
    let mut lines = Vec::new();
    if let Some(total) = cut_from {
        lines.push(format!("Only the first {n} of {total} open at once."));
    }
    if cold_mode {
        lines.push(
            "They open as tabs without connecting; press Connect in each, or Connect all.".into(),
        );
    } else {
        lines.push(format!(
            "They connect a few at a time ({MAX_CONCURRENT} at once); a failed sign-in pauses the rest."
        ));
        if prod > 0 {
            lines.push(format!(
                "{prod} {} PROD: {} without connecting; press Connect in each.",
                if prod == 1 { "is" } else { "are" },
                if prod == 1 { "it opens" } else { "they open" }
            ));
        }
    }
    lines
}

/// Whether a folder a local shell reported (OSC 7) is on this machine: no host, `localhost`, or this host's name (a
/// remote shell inside a local one reports its own host, R1 M9).
pub(crate) fn cwd_is_local(reported_host: &str, this_host: &str) -> bool {
    let h = reported_host.trim().to_ascii_lowercase();
    let me = this_host.trim().to_ascii_lowercase();
    let short = |s: &str| s.split('.').next().unwrap_or("").to_string();
    h.is_empty() || h == "localhost" || (!me.is_empty() && (h == me || short(&h) == short(&me)))
}

/// What asks a cold tab to connect.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Trigger {
    /// The tab was shown (activated, Ctrl+Tab, restore): only local shells start (R1 Q2/N4).
    Looked,
    /// The user asked for this tab: its Connect, its menu, or opening that session explicitly. PROD included.
    Asked,
    /// The bulk queue: eligible tabs only, checked at dequeue (R1 M3).
    Queue,
}

/// Whether a cold tab may start now. Looking never starts a remote session; the queue never starts PROD, a startup
/// command, an unsaved host or a missing session.
pub(crate) fn may_start(trigger: Trigger, local_only: bool, exclusion: Option<Exclusion>) -> bool {
    match trigger {
        Trigger::Looked => local_only,
        Trigger::Queue => exclusion.is_none(),
        Trigger::Asked => true,
    }
}

/// Where the keyboard is on a cold tab's card: the card itself, or its Connect button.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CardFocus {
    Body,
    Connect,
}

/// Where a cold tab's keyboard starts: Connect (one Enter connects) unless PROD, which starts on the card so that
/// Enter alone does nothing ("PROD: Tab to Connect, then ↩", RC2 S7.06).
pub(crate) fn card_start(prod: bool) -> CardFocus {
    if prod {
        CardFocus::Body
    } else {
        CardFocus::Connect
    }
}

/// Tab and Shift+Tab on a cold card: the card and its Connect button are the only two stops, so focus never leaves
/// the card for another control (RC2 S7.06: Tab used to land on "New session", and Enter opened the editor).
pub(crate) fn card_tab(at: CardFocus) -> CardFocus {
    match at {
        CardFocus::Body => CardFocus::Connect,
        CardFocus::Connect => CardFocus::Body,
    }
}

/// How many of `total` sessions open at once (at most `cap`), and whether to ask first (more than [`ASK_ABOVE`]).
pub(crate) fn open_many_plan(total: usize, cap: usize) -> (usize, bool) {
    let n = total.min(cap);
    (n, n > ASK_ABOVE)
}

/// Why a pane whose saved session can't be found doesn't connect (R1 M10/Q5): "unavailable" is not "deleted".
pub(crate) fn missing_session_text(store_available: bool, name: Option<&str>, id: &str) -> String {
    if !store_available {
        return "Saved sessions are unavailable right now".into();
    }
    let name = name.filter(|n| !n.is_empty()).unwrap_or(id);
    format!("\u{201c}{name}\u{201d} no longer exists in your saved sessions")
}

/// Which saved tabs become cold tabs (in order; a tab with no pane is skipped) and which of them is shown.
pub(crate) fn restore_order(tabs: &[usize], active: usize) -> (Vec<usize>, usize) {
    let keep: Vec<usize> = tabs
        .iter()
        .enumerate()
        .filter(|(_, panes)| **panes > 0)
        .map(|(i, _)| i)
        .collect();
    let shown = keep.iter().position(|&i| i >= active).unwrap_or(0);
    let shown = shown.min(keep.len().saturating_sub(1));
    (keep, shown)
}

/// How a started tab is doing, as the workspace sees it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Slot {
    /// Connecting or waiting for the user (sign-in card, host key): keeps its slot.
    Busy,
    /// Up (or gone, or skipped): frees the slot.
    Done,
    /// Ended while signing in: frees the slot and pauses the queue.
    Failed,
}

/// A system-ssh pane that nothing confirms as signed in (it rides another tab's connection, or runs without a
/// control master, or asks in the terminal) holds its place this long after its last sign-in question.
pub(crate) const SETTLE: Duration = Duration::from_secs(10);

/// What a pane's in-pane sign-in knows (SSH panes; read from the sign-in cards).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct AuthFacts {
    /// A card waits for the user (password, host key, passphrase).
    pub card: bool,
    /// The sign-in failed (wrong password too often, host key refused).
    pub failed: bool,
    /// Signed in: the built-in engine connected, or OpenSSH confirmed it.
    pub signed_in: bool,
    /// System OpenSSH through MyXterm's askpass: a sign-in is confirmed only when the pane's own control master
    /// comes up, so there may be no confirmation at all.
    pub system: bool,
    /// Since the pane opened or a card was last shown or answered.
    pub quiet: Duration,
}

/// One pane of a tab the queue started, as the workspace reads it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct PaneState {
    pub exited: bool,
    /// The user disconnected it (not a failure).
    pub by_user: bool,
    /// Another question waits for the user in the pane (a ZMODEM card).
    pub attention: bool,
    pub auth: Option<AuthFacts>,
    /// An SSH or mosh pane without in-pane sign-in: ssh asks in the terminal and nothing reports the outcome.
    pub unreported_ssh: bool,
    /// Since the pane opened.
    pub age: Duration,
}

/// How one started pane holds its tab's place in the queue (RC2 S12.07): until it is signed in, a tab is still
/// connecting and keeps its slot, so no more than [`MAX_CONCURRENT`] tabs reach their servers before signing in.
/// A pane that ends or fails before it was signed in is a failure, which pauses the queue.
pub(crate) fn pane_slot(p: &PaneState) -> Slot {
    let signed_in = p.auth.is_some_and(|a| a.signed_in);
    if p.auth.is_some_and(|a| a.failed) {
        return Slot::Failed;
    }
    if p.exited {
        return if p.by_user || signed_in {
            Slot::Done
        } else {
            Slot::Failed
        };
    }
    if p.attention || p.auth.is_some_and(|a| a.card) {
        return Slot::Busy;
    }
    if signed_in {
        return Slot::Done;
    }
    let settled = |since: Duration| {
        if since >= SETTLE {
            Slot::Done
        } else {
            Slot::Busy
        }
    };
    match p.auth {
        // The built-in engine says when it is signed in or failed.
        Some(a) if !a.system => Slot::Busy,
        Some(a) => settled(a.quiet),
        None if p.unreported_ssh => settled(p.age),
        // Local shells, serial and telnet: nothing to sign in to here ([`MIN_SLOT`] still applies).
        None => Slot::Done,
    }
}

/// A tab's slot from its panes: any failure fails it, any pane still signing in keeps it busy.
pub(crate) fn tab_slot(panes: impl IntoIterator<Item = Slot>) -> Slot {
    let mut out = Slot::Done;
    for s in panes {
        match s {
            Slot::Failed => return Slot::Failed,
            Slot::Busy => out = Slot::Busy,
            Slot::Done => {}
        }
    }
    out
}

/// The bulk-connect queue (tab keys).
#[derive(Debug, Default)]
pub(crate) struct ConnectQueue {
    waiting: VecDeque<u64>,
    slots: Vec<(u64, Instant)>,
    paused: Option<String>,
}

impl ConnectQueue {
    /// Adds tabs at the end (each once).
    pub fn push(&mut self, keys: impl IntoIterator<Item = u64>) {
        for k in keys {
            if !self.waiting.contains(&k) && !self.slots.iter().any(|(s, _)| *s == k) {
                self.waiting.push_back(k);
            }
        }
    }

    /// Whether there is anything to do (the workspace keeps its timer only while this is true).
    pub fn is_active(&self) -> bool {
        !self.waiting.is_empty() || !self.slots.is_empty()
    }

    /// Tabs still waiting to start.
    pub fn waiting(&self) -> usize {
        self.waiting.len()
    }

    /// Where `key` is in the queue (1-based) and how many wait, if it waits.
    pub fn position(&self, key: u64) -> Option<(usize, usize)> {
        self.waiting
            .iter()
            .position(|k| *k == key)
            .map(|i| (i + 1, self.waiting.len()))
    }

    /// Why the queue is paused, if it is.
    pub fn paused(&self) -> Option<&str> {
        self.paused.as_deref()
    }

    pub fn resume(&mut self) {
        self.paused = None;
    }

    /// Drops every waiting tab (they stay cold); returns how many.
    pub fn cancel(&mut self) -> usize {
        let n = self.waiting.len();
        self.waiting.clear();
        self.paused = None;
        n
    }

    /// Forgets `key` (its tab closed or connected by hand).
    pub fn remove(&mut self, key: u64) {
        self.waiting.retain(|k| *k != key);
        self.slots.retain(|(k, _)| *k != key);
    }

    /// Frees the slot of a tab that turned out not to start (ineligible at dequeue, R1 M3).
    pub fn release(&mut self, key: u64) {
        self.slots.retain(|(k, _)| *k != key);
    }

    /// One step: frees finished slots (a failure pauses, naming `failed_name(key)`), then returns the tabs to start
    /// now. Eligibility is the caller's, checked when it starts each one.
    pub fn step(
        &mut self,
        now: Instant,
        state: impl Fn(u64) -> Slot,
        failed_name: impl Fn(u64) -> String,
    ) -> Vec<u64> {
        let mut failed = None;
        self.slots.retain(|(k, since)| {
            let s = state(*k);
            if s == Slot::Failed {
                failed.get_or_insert(*k);
                return false;
            }
            now.duration_since(*since) < MIN_SLOT || s == Slot::Busy
        });
        if let Some(k) = failed
            && !self.waiting.is_empty()
        {
            self.paused = Some(format!(
                "Paused: \u{201c}{}\u{201d} ended while signing in. The other tabs wait so a wrong password isn't tried on each.",
                failed_name(k)
            ));
        }
        if self.paused.is_some() {
            return Vec::new();
        }
        let mut out = Vec::new();
        while self.slots.len() < MAX_CONCURRENT
            && let Some(k) = self.waiting.pop_front()
        {
            self.slots.push((k, now));
            out.push(k);
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn f(prod: bool, cmd: bool, unsaved: bool, missing: bool) -> PaneFacts {
        PaneFacts {
            prod,
            startup_command: cmd,
            unsaved,
            missing,
        }
    }

    #[test]
    fn looking_at_a_cold_tab_never_connects_a_remote_session() {
        // Activation / Ctrl+Tab through 30 cold tabs: nothing remote starts.
        assert!(!may_start(Trigger::Looked, false, None));
        assert!(!may_start(Trigger::Looked, false, Some(Exclusion::Prod)));
        // Local shells start when shown (no network, no credentials).
        assert!(may_start(Trigger::Looked, true, None));
        // The queue never starts PROD, startup commands, unsaved or missing.
        for e in [
            Exclusion::Prod,
            Exclusion::StartupCommand,
            Exclusion::Unsaved,
            Exclusion::Missing,
        ] {
            assert!(!may_start(Trigger::Queue, false, Some(e)), "{e:?}");
        }
        assert!(may_start(Trigger::Queue, false, None));
        // Its own Connect is consent, PROD included.
        assert!(may_start(Trigger::Asked, false, Some(Exclusion::Prod)));
    }

    #[test]
    fn opening_a_folder_asks_above_ten_and_caps_at_the_limit() {
        assert_eq!(open_many_plan(3, 50), (3, false));
        assert_eq!(open_many_plan(10, 50), (10, false));
        assert_eq!(open_many_plan(11, 50), (11, true));
        assert_eq!(open_many_plan(80, 50), (50, true));
    }

    #[test]
    fn a_deleted_session_is_explained_and_unavailable_is_not_deleted() {
        assert_eq!(
            missing_session_text(true, Some("old-router"), "s-1"),
            "\u{201c}old-router\u{201d} no longer exists in your saved sessions"
        );
        assert_eq!(
            missing_session_text(true, None, "s-1"),
            "\u{201c}s-1\u{201d} no longer exists in your saved sessions"
        );
        assert_eq!(
            missing_session_text(false, Some("old-router"), "s-1"),
            "Saved sessions are unavailable right now"
        );
    }

    #[test]
    fn restore_keeps_tab_order_and_shows_the_saved_active_tab() {
        assert_eq!(restore_order(&[1, 2, 1], 1), (vec![0, 1, 2], 1));
        // An empty tab is skipped; the active index follows the tabs that remain.
        assert_eq!(restore_order(&[1, 0, 3], 2), (vec![0, 2], 1));
        assert_eq!(restore_order(&[1, 1], 9), (vec![0, 1], 0));
        assert_eq!(restore_order(&[], 0), (vec![], 0));
    }

    #[test]
    fn only_folders_on_this_machine_count_as_local() {
        assert!(cwd_is_local("", "mac.local"));
        assert!(cwd_is_local("localhost", "mac.local"));
        assert!(cwd_is_local("MAC", "mac.local"));
        assert!(!cwd_is_local("fw-edge-01", "mac.local"));
    }

    #[test]
    fn prod_startup_commands_unsaved_and_missing_never_connect_in_bulk() {
        assert_eq!(exclusion(&[f(false, false, false, false)]), None);
        assert_eq!(
            exclusion(&[f(false, false, false, false), f(true, false, false, false)]),
            Some(Exclusion::Prod),
            "one PROD pane gates the whole tab"
        );
        assert_eq!(
            exclusion(&[f(false, true, false, false)]),
            Some(Exclusion::StartupCommand)
        );
        assert_eq!(
            exclusion(&[f(false, false, true, false)]),
            Some(Exclusion::Unsaved)
        );
        assert_eq!(
            exclusion(&[f(true, true, true, true)]),
            Some(Exclusion::Missing)
        );
        assert_eq!(exclusion(&[]), None);
    }

    #[test]
    fn the_bar_says_what_stays_manual_and_why() {
        assert_eq!(bar_text(1, &[]), "1 tab not connected");
        assert_eq!(
            bar_text(
                22,
                &[
                    (Exclusion::Prod, 2),
                    (Exclusion::StartupCommand, 1),
                    (Exclusion::Unsaved, 0)
                ]
            ),
            "22 tabs not connected \u{b7} 2 PROD, 1 with a startup command stay manual"
        );
    }

    #[test]
    fn open_many_text_never_says_prod_connects() {
        let live = open_many_lines(12, 2, false, None).join(" ");
        assert!(live.contains("2 are PROD: they open without connecting"));
        assert!(!live.contains("connects right away"));
        let cold = open_many_lines(12, 2, true, Some(80)).join(" ");
        assert!(cold.starts_with("Only the first 12 of 80"));
        assert!(cold.contains("without connecting"));
    }

    #[test]
    fn at_most_four_start_and_busy_tabs_hold_their_slots() {
        let mut q = ConnectQueue::default();
        q.push(1..=10);
        q.push([3]); // already queued: once
        let t0 = Instant::now();
        let first = q.step(t0, |_| Slot::Busy, |_| String::new());
        assert_eq!(first, [1, 2, 3, 4]);
        assert_eq!(q.position(5), Some((1, 6)));
        // Done but inside the minimum slot: nothing new.
        assert!(
            q.step(
                t0 + Duration::from_millis(100),
                |_| Slot::Done,
                |_| String::new()
            )
            .is_empty()
        );
        // Waiting for the user: still held.
        assert!(
            q.step(
                t0 + Duration::from_secs(5),
                |_| Slot::Busy,
                |_| String::new()
            )
            .is_empty()
        );
        // Two came up: two more start.
        let next = q.step(
            t0 + Duration::from_secs(6),
            |k| if k <= 2 { Slot::Done } else { Slot::Busy },
            |_| String::new(),
        );
        assert_eq!(next, [5, 6]);
        assert!(q.is_active());
    }

    #[test]
    fn a_failed_sign_in_pauses_everything_until_resumed() {
        let mut q = ConnectQueue::default();
        q.push(1..=6);
        let t0 = Instant::now();
        assert_eq!(q.step(t0, |_| Slot::Busy, |_| String::new()).len(), 4);
        let none = q.step(
            t0 + Duration::from_millis(200),
            |k| if k == 2 { Slot::Failed } else { Slot::Busy },
            |k| format!("tab {k}"),
        );
        assert!(none.is_empty(), "a failure inside the slot pauses at once");
        assert!(q.paused().unwrap().contains("tab 2"));
        assert!(
            q.step(
                t0 + Duration::from_secs(9),
                |_| Slot::Done,
                |_| String::new()
            )
            .is_empty()
        );
        q.resume();
        assert_eq!(
            q.step(
                t0 + Duration::from_secs(10),
                |_| Slot::Done,
                |_| String::new()
            ),
            [5, 6]
        );
        assert_eq!(q.cancel(), 0);
    }

    fn ssh(system: bool) -> PaneState {
        PaneState {
            auth: Some(AuthFacts {
                system,
                ..AuthFacts::default()
            }),
            age: Duration::from_secs(1),
            ..PaneState::default()
        }
    }

    fn with(mut p: PaneState, f: impl FnOnce(&mut AuthFacts)) -> PaneState {
        if let Some(a) = p.auth.as_mut() {
            f(a);
        }
        p
    }

    /// RC2 S12.07: a started tab keeps its place until it is signed in, not until 1.5 s passed or its first card
    /// was answered. Failing or ending before the sign-in is a failure; ending after it, or by the user, is not.
    #[test]
    fn a_tab_holds_its_slot_until_signed_in() {
        // Built-in engine: connecting, then a card, then the answer is being checked: busy all along.
        let connecting = ssh(false);
        assert_eq!(pane_slot(&connecting), Slot::Busy);
        assert_eq!(
            pane_slot(&with(ssh(false), |a| a.quiet = Duration::from_secs(60))),
            Slot::Busy,
            "the engine says when it is signed in; time alone never frees the slot"
        );
        assert_eq!(pane_slot(&with(ssh(false), |a| a.card = true)), Slot::Busy);
        assert_eq!(
            pane_slot(&with(ssh(false), |a| a.signed_in = true)),
            Slot::Done
        );
        // Wrong password too often, or a refused host key: failed.
        assert_eq!(
            pane_slot(&with(ssh(false), |a| a.failed = true)),
            Slot::Failed
        );
        // Ended before signing in: failed; after signing in, or by the user: done.
        let ended = PaneState {
            exited: true,
            ..ssh(false)
        };
        assert_eq!(pane_slot(&ended), Slot::Failed);
        assert_eq!(pane_slot(&with(ended, |a| a.signed_in = true)), Slot::Done);
        assert_eq!(
            pane_slot(&PaneState {
                by_user: true,
                ..ended
            }),
            Slot::Done
        );
        // System OpenSSH: confirmed by OpenSSH, or settled once no question came for a while.
        assert_eq!(pane_slot(&ssh(true)), Slot::Busy);
        assert_eq!(
            pane_slot(&with(ssh(true), |a| a.signed_in = true)),
            Slot::Done
        );
        assert_eq!(
            pane_slot(&with(ssh(true), |a| a.quiet = SETTLE - Duration::from_millis(1))),
            Slot::Busy
        );
        assert_eq!(
            pane_slot(&with(ssh(true), |a| a.quiet = SETTLE)),
            Slot::Done
        );
        assert_eq!(
            pane_slot(&with(ssh(true), |a| {
                a.quiet = SETTLE * 3;
                a.card = true;
            })),
            Slot::Busy,
            "a card up always holds"
        );
        // ssh asking in the terminal (no in-pane sign-in): held for a while from the start.
        let plain = PaneState {
            unreported_ssh: true,
            age: Duration::from_secs(2),
            ..PaneState::default()
        };
        assert_eq!(pane_slot(&plain), Slot::Busy);
        assert_eq!(
            pane_slot(&PaneState {
                age: SETTLE,
                ..plain
            }),
            Slot::Done
        );
        // A local shell, serial or telnet: nothing to sign in to; a ZMODEM question still holds.
        assert_eq!(pane_slot(&PaneState::default()), Slot::Done);
        assert_eq!(
            pane_slot(&PaneState {
                attention: true,
                ..PaneState::default()
            }),
            Slot::Busy
        );
        assert_eq!(
            pane_slot(&PaneState {
                exited: true,
                ..PaneState::default()
            }),
            Slot::Failed
        );
        // A tab: any failure fails it, any pane signing in keeps it.
        assert_eq!(tab_slot([Slot::Done, Slot::Busy]), Slot::Busy);
        assert_eq!(tab_slot([Slot::Busy, Slot::Failed]), Slot::Failed);
        assert_eq!(tab_slot([Slot::Done, Slot::Done]), Slot::Done);
        assert_eq!(tab_slot([]), Slot::Done);
    }

    /// RC2 S12.07, as the tester ran it: eight tabs queued behind four slots, every server slow to sign in. No fifth
    /// tab starts while the first four are still signing in, however long that takes; the first tab that runs out of
    /// password attempts pauses the rest (with Resume / Cancel the rest on the bar), and only Resume goes on.
    #[test]
    fn open_all_signs_in_four_at_a_time_and_a_failed_sign_in_pauses() {
        let mut q = ConnectQueue::default();
        q.push(1..=8);
        let t0 = Instant::now();
        let at = |s: u64| t0 + Duration::from_secs(s);
        // Each started tab's one pane, by tab key.
        let mut panes: std::collections::HashMap<u64, PaneState> = Default::default();
        let step =
            |q: &mut ConnectQueue, now, panes: &std::collections::HashMap<u64, PaneState>| {
                q.step(
                    now,
                    |k| panes.get(&k).map_or(Slot::Done, pane_slot),
                    |k| format!("lab-{k:02}"),
                )
            };
        let first = step(&mut q, t0, &panes);
        assert_eq!(first, [1, 2, 3, 4]);
        for k in &first {
            panes.insert(*k, ssh(false));
        }
        // Well past the minimum slot: the four are still connecting or waiting at their password cards.
        for k in 1..=4 {
            panes.insert(k, with(ssh(false), |a| a.card = k % 2 == 0));
        }
        for s in [2, 5, 30] {
            assert!(
                step(&mut q, at(s), &panes).is_empty(),
                "nothing more reaches a server while four sign in ({s} s)"
            );
        }
        assert_eq!(q.waiting(), 4);
        // Tab 2 signed in: exactly one more starts.
        panes.insert(2, with(ssh(false), |a| a.signed_in = true));
        assert_eq!(step(&mut q, at(31), &panes), [5]);
        panes.insert(5, ssh(false));
        // Tab 1 ran out of password attempts: the queue pauses with three still waiting.
        panes.insert(1, with(ssh(false), |a| a.failed = true));
        assert!(step(&mut q, at(40), &panes).is_empty());
        let why = q.paused().expect("paused");
        assert!(
            why.starts_with("Paused: \u{201c}lab-01\u{201d} ended while signing in"),
            "{why}"
        );
        assert_eq!(q.waiting(), 3);
        // Others signing in meanwhile doesn't resume it.
        for k in [3, 4, 5] {
            panes.insert(k, with(ssh(false), |a| a.signed_in = true));
        }
        assert!(step(&mut q, at(50), &panes).is_empty());
        q.resume();
        assert_eq!(step(&mut q, at(51), &panes), [6, 7, 8]);
    }

    /// RC2 S7.06: a PROD cold tab starts on the card (Enter alone does nothing); Tab and Shift+Tab move between the
    /// card and Connect only, never to another control, so "Tab to Connect, then ↩" connects.
    #[test]
    fn a_prod_cold_card_is_tab_then_enter() {
        assert_eq!(card_start(true), CardFocus::Body);
        assert_eq!(card_start(false), CardFocus::Connect);
        assert_eq!(card_tab(CardFocus::Body), CardFocus::Connect);
        assert_eq!(card_tab(CardFocus::Connect), CardFocus::Body);
        let src = include_str!("workspaces_view.rs");
        let card = src
            .split("pub(super) fn cold_card(")
            .nth(1)
            .and_then(|b| b.split("\n    pub(super) fn ").next())
            .expect("fn cold_card");
        // Tab / Shift+Tab are workspace actions that run before key handlers: the card must take them itself.
        assert!(card.contains("_: &FocusNextControl"));
        assert!(card.contains("_: &FocusPrevControl"));
        assert!(card.contains("ws.cold_card_tab(key, window, cx)"));
        assert!(
            card.contains("\"PROD: Tab to Connect, then \\u{21a9}. Nothing connects by itself.\""),
            "the card says how"
        );
    }

    #[test]
    fn cancel_and_remove_leave_nothing_to_do() {
        let mut q = ConnectQueue::default();
        q.push([1, 2, 3, 4, 5, 6]);
        let t0 = Instant::now();
        q.step(t0, |_| Slot::Busy, |_| String::new());
        assert_eq!(q.cancel(), 2);
        for k in 1..=4 {
            q.remove(k);
        }
        assert!(!q.is_active(), "no timer keeps running for an empty queue");
    }
}
