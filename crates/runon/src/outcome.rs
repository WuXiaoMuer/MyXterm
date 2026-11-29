//! Per-host states (B8), stop rules (B5) and bounded output capture (S1).

use crate::plan::Exclusion;
use serde::Serialize;
use std::sync::Arc;
use std::time::Duration;

/// Stop after this many authentication failures in a row, always (B5: one wrong key must not become N failed logins).
pub const AUTH_FAILURE_STOP: usize = 3;

/// Output kept per stream per host: the first and the last half of this (errors are at the end, B7).
pub const STREAM_CAP: usize = 512 * 1024;

/// Why a host failed before the command was sent. Nothing ran there.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize)]
#[serde(tag = "kind", content = "detail", rename_all = "snake_case")]
pub enum Failure {
    /// TCP, DNS, jump channel or timeout while connecting.
    Network(String),
    /// Unknown, changed or revoked host key: never accepted during a run.
    HostKey(String),
    /// The method shown at Preview was refused (or would have needed a prompt).
    Auth(String),
    /// The server refused the exec request ("exec not supported by this host", Q2).
    ExecRefused(String),
    Other(String),
}

impl Failure {
    pub fn text(&self) -> String {
        match self {
            Failure::Network(m) => format!("couldn't connect: {m}"),
            Failure::HostKey(m) => format!("host key not trusted: {m}"),
            Failure::Auth(m) => format!("sign-in failed: {m}"),
            Failure::ExecRefused(m) => format!("exec not supported by this host: {m}"),
            Failure::Other(m) => m.clone(),
        }
    }
}

/// One host's state. Three different truths are never folded together (B8): **never started** (nothing was sent),
/// **sent, outcome unknown** (the command may be running or may have run), **finished** (exit status known).
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum HostState {
    /// Waiting for its stage or for a free slot. Never started.
    Queued,
    /// Connecting or signing in. Nothing sent yet.
    Connecting,
    /// The exec request went out.
    Running,
    /// The command ended. `exit: None` = the server reported no exit status (a signal, or nothing).
    Finished {
        exit: Option<u32>,
        signal: Option<String>,
    },
    /// Failed before the command was sent. Never started.
    NotStarted { failure: Failure },
    /// The per-host time limit passed. `sent` says whether the command had gone out.
    TimedOut { sent: bool },
    /// Cancelled by the user. `sent` says whether the command had gone out.
    Cancelled { sent: bool },
    /// Sent, then the connection was lost before the end: the remote process may still be running.
    OutcomeUnknown { why: String },
    /// Not run: a stop rule fired, or the run ended before this host's stage. Never started.
    Skipped { why: String },
    /// Not a target (Preview exclusion). Never started.
    Excluded { reason: Exclusion },
}

/// What is known about whether the command ran on a host.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Knowledge {
    NeverStarted,
    InProgress,
    SentOutcomeUnknown,
    Finished,
}

impl HostState {
    pub fn knowledge(&self) -> Knowledge {
        match self {
            HostState::Queued
            | HostState::Connecting
            | HostState::NotStarted { .. }
            | HostState::Skipped { .. }
            | HostState::Excluded { .. }
            | HostState::TimedOut { sent: false }
            | HostState::Cancelled { sent: false } => Knowledge::NeverStarted,
            HostState::Running => Knowledge::InProgress,
            HostState::TimedOut { sent: true }
            | HostState::Cancelled { sent: true }
            | HostState::OutcomeUnknown { .. } => Knowledge::SentOutcomeUnknown,
            HostState::Finished { .. } => Knowledge::Finished,
        }
    }

    /// Finished with exit status 0.
    pub fn is_ok(&self) -> bool {
        matches!(self, HostState::Finished { exit: Some(0), .. })
    }

    /// No further change will come.
    pub fn is_terminal(&self) -> bool {
        !matches!(
            self,
            HostState::Queued | HostState::Connecting | HostState::Running
        )
    }

    /// Counts against the stop rules: every terminal state except ok, a user cancel, a skip and an exclusion.
    /// "Sent, outcome unknown" counts (B8).
    pub fn is_failure(&self) -> bool {
        self.is_terminal()
            && !self.is_ok()
            && !matches!(
                self,
                HostState::Cancelled { .. }
                    | HostState::Skipped { .. }
                    | HostState::Excluded { .. }
            )
    }

    pub fn is_auth_failure(&self) -> bool {
        matches!(
            self,
            HostState::NotStarted {
                failure: Failure::Auth(_)
            }
        )
    }

    /// A short word for the state column (the table adds a glyph; state is never colour alone, S6).
    pub fn word(&self) -> &'static str {
        match self {
            HostState::Queued => "queued",
            HostState::Connecting => "connecting",
            HostState::Running => "running",
            HostState::Finished { exit: Some(0), .. } => "ok",
            HostState::Finished { .. } => "failed",
            HostState::NotStarted { failure } => match failure {
                Failure::HostKey(_) => "host key not trusted",
                Failure::Auth(_) => "sign-in failed",
                Failure::ExecRefused(_) => "exec not supported",
                Failure::Network(_) | Failure::Other(_) => "couldn't connect",
            },
            HostState::TimedOut { sent: true } => "timed out, outcome unknown",
            HostState::TimedOut { sent: false } => "timed out connecting",
            HostState::Cancelled { sent: true } => "cancelled, outcome unknown",
            HostState::Cancelled { sent: false } => "cancelled, not started",
            HostState::OutcomeUnknown { .. } => "sent, outcome unknown",
            HostState::Skipped { .. } => "not run",
            HostState::Excluded { .. } => "excluded",
        }
    }

    /// The exit status, when the command finished with one.
    pub fn exit(&self) -> Option<u32> {
        match self {
            HostState::Finished { exit, .. } => *exit,
            _ => None,
        }
    }

    /// The longer explanation (failure text, skip reason), if any.
    pub fn detail(&self) -> Option<String> {
        match self {
            HostState::Finished {
                exit: None,
                signal: Some(s),
            } => Some(format!("ended by signal {s}")),
            HostState::Finished {
                exit: None,
                signal: None,
            } => Some("no exit status reported".into()),
            HostState::NotStarted { failure } => Some(failure.text()),
            HostState::TimedOut { sent: true } | HostState::Cancelled { sent: true } => {
                Some("the channel was closed; the remote command may still be running".into())
            }
            HostState::OutcomeUnknown { why } | HostState::Skipped { why } => Some(why.clone()),
            HostState::Excluded { reason } => Some(reason.reason()),
            _ => None,
        }
    }
}

/// The user's stop rule. "Stop after the first failure" is on by default.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct StopRule {
    pub first_failure: bool,
    /// Stop when more than this many hosts failed.
    pub max_failures: Option<usize>,
}

impl Default for StopRule {
    fn default() -> StopRule {
        StopRule {
            first_failure: true,
            max_failures: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "rule", content = "count", rename_all = "snake_case")]
pub enum StopReason {
    FirstFailure,
    TooManyFailures(usize),
    ConsecutiveAuthFailures(usize),
}

impl StopReason {
    pub fn text(&self) -> String {
        match self {
            StopReason::FirstFailure => "stopped after the first failure".into(),
            StopReason::TooManyFailures(n) => format!("stopped: more than {n} hosts failed"),
            StopReason::ConsecutiveAuthFailures(n) => {
                format!(
                    "stopped: sign-in failed on {n} hosts in a row (a wrong key or password must not lock accounts)"
                )
            }
        }
    }
}

/// Counts outcomes in completion order and says when to stop. Once stopped, it stays stopped.
#[derive(Debug, Clone, Default)]
pub struct StopTracker {
    rule: StopRule,
    failures: usize,
    auth_in_a_row: usize,
    stopped: Option<StopReason>,
}

impl StopTracker {
    pub fn new(rule: StopRule) -> StopTracker {
        StopTracker {
            rule,
            ..StopTracker::default()
        }
    }

    /// Sign-in failures in a row so far (the runner keeps this plus the hosts still signing in below the stop).
    pub fn auth_in_a_row(&self) -> usize {
        self.auth_in_a_row
    }

    pub fn stopped(&self) -> Option<&StopReason> {
        self.stopped.as_ref()
    }

    /// Records one terminal state; returns the reason the first time a rule fires.
    pub fn record(&mut self, s: &HostState) -> Option<StopReason> {
        if s.is_auth_failure() {
            self.auth_in_a_row += 1;
        } else if s.is_terminal()
            && !matches!(s, HostState::Skipped { .. } | HostState::Excluded { .. })
        {
            self.auth_in_a_row = 0;
        }
        if s.is_failure() {
            self.failures += 1;
        }
        if self.stopped.is_some() {
            return None;
        }
        let reason = if self.auth_in_a_row >= AUTH_FAILURE_STOP {
            Some(StopReason::ConsecutiveAuthFailures(self.auth_in_a_row))
        } else if self.rule.first_failure && self.failures > 0 {
            Some(StopReason::FirstFailure)
        } else {
            self.rule
                .max_failures
                .filter(|m| self.failures > *m)
                .map(StopReason::TooManyFailures)
        };
        self.stopped = reason.clone();
        reason
    }
}

/// Captured output of one stream: complete, or the first and last [`STREAM_CAP`]/2 bytes with the size of the gap.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default, Serialize)]
pub struct Output {
    #[serde(skip)]
    pub head: Arc<[u8]>,
    #[serde(skip)]
    pub tail: Arc<[u8]>,
    pub total: u64,
}

impl Output {
    pub fn truncated(&self) -> bool {
        self.total > (self.head.len() + self.tail.len()) as u64
    }

    pub fn is_empty(&self) -> bool {
        self.total == 0
    }

    /// Head and tail for display, each at most `cap` bytes, with "N bytes not shown" in between (C5: an opened row
    /// never lays out megabytes; the export has everything kept).
    pub fn preview(&self, cap: usize) -> String {
        let h = &self.head[..self.head.len().min(cap)];
        // With no separate tail kept, the end of the output is the end of the head.
        let t: &[u8] = if self.tail.is_empty() {
            &self.head[h.len().max(self.head.len().saturating_sub(cap))..]
        } else {
            &self.tail[self.tail.len().saturating_sub(cap)..]
        };
        let shown = (h.len() + t.len()) as u64;
        let mut s = String::from_utf8_lossy(h).into_owned();
        if self.total > shown {
            s.push_str(&format!(
                "\n\u{2026} {} bytes not shown (export the results for everything kept) \u{2026}\n",
                self.total - shown
            ));
        }
        s.push_str(&String::from_utf8_lossy(t));
        s
    }

    /// The first non-blank line, looking only at the first 4 KiB of the head (then the tail), never copying a stream.
    pub fn first_line(&self) -> Option<String> {
        for part in [
            &self.head[..self.head.len().min(4096)],
            &self.tail[self.tail.len().saturating_sub(4096)..],
        ] {
            if let Some(l) = String::from_utf8_lossy(part)
                .lines()
                .find(|l| !l.trim().is_empty())
            {
                return Some(l.trim_end().to_string());
            }
        }
        None
    }

    /// Head and tail joined, with a marker for the omitted middle.
    pub fn text(&self) -> String {
        let mut s = String::from_utf8_lossy(&self.head).into_owned();
        if self.truncated() {
            let gap = self.total - (self.head.len() + self.tail.len()) as u64;
            s.push_str(&format!(
                "\n\u{2026} output truncated: {gap} bytes not kept \u{2026}\n"
            ));
        }
        s.push_str(&String::from_utf8_lossy(&self.tail));
        s
    }
}

/// Bounded capture: keeps the first `cap/2` bytes and a rolling last `cap/2`.
#[derive(Debug)]
pub struct Capture {
    half: usize,
    head: Vec<u8>,
    tail: Vec<u8>,
    total: u64,
}

impl Capture {
    pub fn new(cap: usize) -> Capture {
        Capture {
            half: (cap / 2).max(1),
            head: Vec::new(),
            tail: Vec::new(),
            total: 0,
        }
    }

    pub fn push(&mut self, mut data: &[u8]) {
        self.total += data.len() as u64;
        if self.head.len() < self.half {
            let n = (self.half - self.head.len()).min(data.len());
            self.head.extend_from_slice(&data[..n]);
            data = &data[n..];
        }
        if data.is_empty() {
            return;
        }
        if data.len() >= self.half {
            self.tail.clear();
            self.tail.extend_from_slice(&data[data.len() - self.half..]);
            return;
        }
        self.tail.extend_from_slice(data);
        if self.tail.len() > 2 * self.half {
            let cut = self.tail.len() - self.half;
            self.tail.drain(..cut);
        }
    }

    pub fn finish(mut self) -> Output {
        if self.tail.len() > self.half {
            let cut = self.tail.len() - self.half;
            self.tail.drain(..cut);
        }
        Output {
            head: self.head.into(),
            tail: self.tail.into(),
            total: self.total,
        }
    }
}

/// Everything known about one host after (or during) a run.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct HostResult {
    pub state: HostState,
    pub stdout: Output,
    pub stderr: Output,
    #[serde(skip)]
    pub duration: Option<Duration>,
    /// The address the connection went to (first hop; through a jump host the jump host resolves it).
    pub connected_ip: Option<String>,
    /// SHA256 fingerprint of the target's host key, as verified.
    pub host_key: Option<String>,
    /// Something the state alone doesn't say (e.g. "the channel stayed open after the exit status").
    pub note: Option<String>,
}

impl HostResult {
    pub fn new(state: HostState) -> HostResult {
        HostResult {
            state,
            stdout: Output::default(),
            stderr: Output::default(),
            duration: None,
            connected_ip: None,
            host_key: None,
            note: None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn auth() -> HostState {
        HostState::NotStarted {
            failure: Failure::Auth("refused".into()),
        }
    }
    fn ok() -> HostState {
        HostState::Finished {
            exit: Some(0),
            signal: None,
        }
    }

    #[test]
    fn three_states_of_knowledge_are_distinct() {
        assert_eq!(HostState::Queued.knowledge(), Knowledge::NeverStarted);
        assert_eq!(
            HostState::Cancelled { sent: false }.knowledge(),
            Knowledge::NeverStarted
        );
        assert_eq!(
            HostState::Cancelled { sent: true }.knowledge(),
            Knowledge::SentOutcomeUnknown
        );
        assert_eq!(
            HostState::TimedOut { sent: true }.knowledge(),
            Knowledge::SentOutcomeUnknown
        );
        assert_eq!(
            HostState::OutcomeUnknown { why: "lost".into() }.knowledge(),
            Knowledge::SentOutcomeUnknown
        );
        assert_eq!(ok().knowledge(), Knowledge::Finished);
        assert_ne!(
            HostState::Cancelled { sent: true }.word(),
            HostState::Cancelled { sent: false }.word()
        );
    }

    #[test]
    fn stop_after_first_failure_and_outcome_unknown_counts() {
        let mut t = StopTracker::new(StopRule::default());
        assert_eq!(t.record(&ok()), None);
        assert_eq!(
            t.record(&HostState::OutcomeUnknown { why: "lost".into() }),
            Some(StopReason::FirstFailure)
        );
        assert_eq!(t.record(&ok()), None, "fires once");
        assert!(t.stopped().is_some());
    }

    #[test]
    fn three_auth_failures_in_a_row_always_stop() {
        let rule = StopRule {
            first_failure: false,
            max_failures: None,
        };
        let mut t = StopTracker::new(rule);
        assert_eq!(t.record(&auth()), None);
        assert_eq!(t.record(&auth()), None);
        assert_eq!(
            t.record(&ok()),
            None,
            "a success resets the run of auth failures"
        );
        assert_eq!(t.record(&auth()), None);
        assert_eq!(t.record(&auth()), None);
        assert_eq!(
            t.record(&auth()),
            Some(StopReason::ConsecutiveAuthFailures(3))
        );
        // A cancel or skip does not reset it, and never counts as a failure.
        let mut t = StopTracker::new(rule);
        t.record(&auth());
        t.record(&HostState::Skipped { why: "x".into() });
        t.record(&auth());
        assert!(!HostState::Cancelled { sent: true }.is_failure());
        assert_eq!(
            t.record(&auth()),
            Some(StopReason::ConsecutiveAuthFailures(3))
        );
    }

    #[test]
    fn more_than_n_failures() {
        let mut t = StopTracker::new(StopRule {
            first_failure: false,
            max_failures: Some(1),
        });
        let fail = HostState::Finished {
            exit: Some(1),
            signal: None,
        };
        assert_eq!(t.record(&fail), None);
        assert_eq!(t.record(&fail), Some(StopReason::TooManyFailures(1)));
    }

    /// C5: display never lays out a whole stream, and the first line never copies one.
    #[test]
    fn preview_and_first_line_are_bounded() {
        let mut c = Capture::new(1 << 20);
        c.push(b"\n\n  \nfirst line\n");
        c.push(&vec![b'x'; 300_000]);
        c.push(b"\nLAST\n");
        let o = c.finish();
        assert_eq!(o.first_line().as_deref(), Some("first line"));
        let p = o.preview(1000);
        assert!(p.len() < 2200, "{}", p.len());
        assert!(p.contains("bytes not shown") && p.ends_with("LAST\n"));
        let mut small = Capture::new(1 << 20);
        small.push(b"a\nb\n");
        let s = small.finish();
        assert_eq!(s.preview(1000), "a\nb\n");
        assert_eq!(Output::default().first_line(), None);
    }

    #[test]
    fn capture_keeps_head_and_tail() {
        let mut c = Capture::new(8);
        c.push(b"ab");
        c.push(b"cdefgh");
        c.push(b"ijklmnop");
        c.push(b"qr");
        let o = c.finish();
        assert_eq!(&*o.head, b"abcd");
        assert_eq!(&*o.tail, b"opqr");
        assert_eq!(o.total, 18);
        assert!(o.truncated());
        assert!(o.text().contains("10 bytes not kept"));
        let mut c = Capture::new(8);
        c.push(b"abcdef");
        let o = c.finish();
        assert!(!o.truncated());
        assert_eq!(o.text(), "abcdef");
        let mut c = Capture::new(8);
        c.push(&[b'x'; 100]);
        let o = c.finish();
        assert_eq!((o.head.len(), o.tail.len(), o.total), (4, 4, 100));
    }
}
