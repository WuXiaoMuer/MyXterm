//! The local audit record of a run (B9): JSON lines in the session-log folder, owner-only.
//!
//! One file per run, `run-on-hosts/<UTC time>-<run id>.jsonl`:
//! - a **start** record, written and synced before anything is sent: run id, time, OS user, app version, the command
//!   (or a withheld marker with its length), options, the frozen stages (canary hosts), and every target with its
//!   resolved address, port, user, jump chain, environment and auth method, plus the excluded rows and why;
//! - a **stage** record each time a stage starts;
//! - one **host** record per host outcome: state, exit status, connected IP, host-key fingerprint, duration, output
//!   sizes (never the output);
//! - an **end** record: completed, cancelled, stopped by a rule, or ended because the plan changed.
//!
//! A crash mid-run still leaves the start record and every host line written so far. A write failure is returned to
//! the app, which says so loudly and does not start (or continue) a run that includes PROD hosts.

use crate::flow::{Options, Stage, StageKind};
use crate::outcome::HostResult;
use crate::plan::{RunPlan, Target};
use serde::Serialize;
use std::fs::{File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

/// Sub-folder of the session-log folder.
pub const AUDIT_DIR: &str = "run-on-hosts";

/// An open audit file for one run.
#[derive(Debug)]
pub struct AuditLog {
    file: File,
    path: PathBuf,
    run_id: String,
}

fn now() -> String {
    jiff::Timestamp::now().to_string()
}

#[derive(Serialize)]
struct TargetRec<'a> {
    id: usize,
    name: &'a str,
    session_id: &'a str,
    host: &'a str,
    port: u16,
    user: &'a str,
    route: Vec<String>,
    environment: String,
    auth: String,
    included: bool,
    also: &'a [String],
}

impl<'a> TargetRec<'a> {
    fn of(t: &'a Target, included: bool) -> TargetRec<'a> {
        TargetRec {
            id: t.id,
            name: &t.name,
            session_id: &t.session_id,
            host: &t.endpoint.host,
            port: t.endpoint.port,
            user: &t.endpoint.user,
            route: t.jumps.iter().map(|h| h.endpoint.display()).collect(),
            environment: t.env.plate(),
            auth: t.auth.describe(),
            included,
            also: &t.also,
        }
    }
}

fn kind(k: StageKind) -> &'static str {
    match k {
        StageKind::Canary => "canary",
        StageKind::Rest => "rest",
        StageKind::ProdCanary => "prod_canary",
        StageKind::ProdRest => "prod_rest",
    }
}

/// Who and what wrote the record.
#[derive(Debug, Clone)]
pub struct Origin {
    pub os_user: String,
    pub app_version: String,
}

impl AuditLog {
    /// Creates `<log_root>/run-on-hosts/` (0700 on Unix, when missing) and a new 0600 file for `plan`. Never opens an
    /// existing file or follows a link at the file's path.
    pub fn create(log_root: &Path, plan: &RunPlan) -> io::Result<AuditLog> {
        let dir = log_root.join(AUDIT_DIR);
        if !dir.is_dir() {
            let mut b = std::fs::DirBuilder::new();
            b.recursive(true);
            #[cfg(unix)]
            {
                use std::os::unix::fs::DirBuilderExt;
                b.mode(0o700);
            }
            b.create(&dir)?;
        }
        if std::fs::symlink_metadata(&dir)?.file_type().is_symlink() {
            return Err(io::Error::other("the audit folder is a link"));
        }
        let stamp = jiff::Timestamp::now()
            .strftime("%Y%m%dT%H%M%SZ")
            .to_string();
        let safe_id: String = plan
            .run_id
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || *c == '-')
            .take(40)
            .collect();
        let path = dir.join(format!("{stamp}-{safe_id}.jsonl"));
        let mut o = OpenOptions::new();
        o.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            o.mode(0o600);
        }
        let file = o.open(&path)?;
        Ok(AuditLog {
            file,
            path,
            run_id: plan.run_id.clone(),
        })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    fn write(&mut self, v: &impl Serialize) -> io::Result<()> {
        let mut line = serde_json::to_vec(v).map_err(io::Error::other)?;
        line.push(b'\n');
        self.file.write_all(&line)?;
        self.file.flush()?;
        self.file.sync_data()
    }

    /// The start record. `stages` are the ones the run will use ([`crate::Flow::planned_stages`]); `included` says
    /// which targets run (PROD ticks).
    pub fn start(
        &mut self,
        plan: &RunPlan,
        stages: &[Stage],
        options: &Options,
        included: impl Fn(usize) -> bool,
        origin: &Origin,
    ) -> io::Result<()> {
        #[derive(Serialize)]
        struct StageRec {
            kind: &'static str,
            targets: Vec<usize>,
        }
        #[derive(Serialize)]
        struct ExcludedRec<'a> {
            name: &'a str,
            session_id: &'a str,
            address: Option<String>,
            reason: String,
        }
        #[derive(Serialize)]
        struct Start<'a> {
            r#type: &'static str,
            run_id: &'a str,
            time: String,
            os_user: &'a str,
            app_version: &'a str,
            command: Option<&'a str>,
            command_withheld: bool,
            command_bytes: usize,
            concurrency: usize,
            timeout_secs: u64,
            stop_after_first_failure: bool,
            stop_after_failures: Option<usize>,
            canary_skipped: bool,
            stages: Vec<StageRec>,
            targets: Vec<TargetRec<'a>>,
            excluded: Vec<ExcludedRec<'a>>,
        }
        let rec = Start {
            r#type: "start",
            run_id: &plan.run_id,
            time: now(),
            os_user: &origin.os_user,
            app_version: &origin.app_version,
            command: (!options.withhold_command).then_some(plan.command.as_str()),
            command_withheld: options.withhold_command,
            command_bytes: plan.command.len(),
            concurrency: options.concurrency,
            timeout_secs: options.timeout.as_secs(),
            stop_after_first_failure: options.stop.first_failure,
            stop_after_failures: options.stop.max_failures,
            canary_skipped: !stages.iter().any(|s| s.kind.is_canary()),
            stages: stages
                .iter()
                .map(|s| StageRec {
                    kind: kind(s.kind),
                    targets: s.targets.clone(),
                })
                .collect(),
            targets: plan
                .targets
                .iter()
                .map(|t| TargetRec::of(t, included(t.id)))
                .collect(),
            excluded: plan
                .excluded
                .iter()
                .map(|e| ExcludedRec {
                    name: &e.name,
                    session_id: &e.session_id,
                    address: e.endpoint.as_ref().map(|p| p.display()),
                    reason: e.reason.reason(),
                })
                .collect(),
        };
        self.write(&rec)
    }

    /// A stage is starting.
    pub fn stage(&mut self, index: usize, stage: &Stage) -> io::Result<()> {
        #[derive(Serialize)]
        struct Rec<'a> {
            r#type: &'static str,
            run_id: &'a str,
            time: String,
            stage: usize,
            kind: &'static str,
            targets: &'a [usize],
        }
        let run_id = self.run_id.clone();
        self.write(&Rec {
            r#type: "stage",
            run_id: &run_id,
            time: now(),
            stage: index,
            kind: kind(stage.kind),
            targets: &stage.targets,
        })
    }

    /// One host's final outcome.
    pub fn host(&mut self, target: &Target, r: &HostResult) -> io::Result<()> {
        #[derive(Serialize)]
        struct Rec<'a> {
            r#type: &'static str,
            run_id: &'a str,
            time: String,
            target: usize,
            name: &'a str,
            host: &'a str,
            port: u16,
            user: &'a str,
            status: &'static str,
            knowledge: crate::outcome::Knowledge,
            exit: Option<u32>,
            detail: Option<String>,
            connected_ip: Option<&'a str>,
            host_key: Option<&'a str>,
            duration_ms: Option<u128>,
            stdout_bytes: u64,
            stderr_bytes: u64,
        }
        let run_id = self.run_id.clone();
        self.write(&Rec {
            r#type: "host",
            run_id: &run_id,
            time: now(),
            target: target.id,
            name: &target.name,
            host: &target.endpoint.host,
            port: target.endpoint.port,
            user: &target.endpoint.user,
            status: r.state.word(),
            knowledge: r.state.knowledge(),
            exit: r.state.exit(),
            detail: r.state.detail(),
            connected_ip: r.connected_ip.as_deref(),
            host_key: r.host_key.as_deref(),
            duration_ms: r.duration.map(|d| d.as_millis()),
            stdout_bytes: r.stdout.total,
            stderr_bytes: r.stderr.total,
        })
    }

    /// The end record.
    pub fn end(&mut self, reason: &str, summary: &str) -> io::Result<()> {
        #[derive(Serialize)]
        struct Rec<'a> {
            r#type: &'static str,
            run_id: &'a str,
            time: String,
            reason: &'a str,
            summary: &'a str,
        }
        let run_id = self.run_id.clone();
        self.write(&Rec {
            r#type: "end",
            run_id: &run_id,
            time: now(),
            reason,
            summary,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::flow::{Activation, Flow};
    use crate::outcome::HostState;
    use crate::plan::{AuthPlan, Candidate, Endpoint, Env, HopPlan, Resolved};

    fn plan() -> RunPlan {
        let c = |id: &str, env: &str| Candidate {
            session_id: id.into(),
            name: id.into(),
            folder: vec![],
            env: Env::from_tag(Some(env)),
            resolved: Ok(Resolved {
                endpoint: Endpoint::new(format!("{id}.example"), 2222, "ops"),
                jumps: vec![HopPlan {
                    endpoint: Endpoint::new("bastion", 22, "j"),
                    auth: AuthPlan::Agent,
                }],
                auth: AuthPlan::Agent,
            }),
        };
        RunPlan::build(
            "run-1",
            "systemctl restart x --password=hunter2",
            vec![c("a", "lab"), c("p", "prod")],
        )
    }

    fn origin() -> Origin {
        Origin {
            os_user: "me".into(),
            app_version: "0.0.0".into(),
        }
    }

    fn lines(path: &Path) -> Vec<serde_json::Value> {
        std::fs::read_to_string(path)
            .unwrap()
            .lines()
            .map(|l| serde_json::from_str(l).unwrap())
            .collect()
    }

    /// B9: the start record is on disk before anything runs, complete enough to identify every host; a "crash" after
    /// it (the log dropped without an end record) still leaves it readable.
    #[test]
    fn start_record_is_complete_and_survives_a_crash() {
        let d = tempfile::tempdir().unwrap();
        let p = plan();
        let mut f = Flow::new();
        f.set_audit_ok(true);
        f.preview(p.clone(), Activation::Pointer).unwrap();
        let mut log = AuditLog::create(d.path(), &p).unwrap();
        log.start(
            &p,
            &f.planned_stages(),
            &f.options,
            |id| f.included(id),
            &origin(),
        )
        .unwrap();
        let path = log.path().to_path_buf();
        let mut r = HostResult::new(HostState::Finished {
            exit: Some(0),
            signal: None,
        });
        r.connected_ip = Some("192.0.2.7".into());
        r.host_key = Some("SHA256:abc".into());
        log.host(&p.targets[1], &r).unwrap();
        drop(log); // crash: no end record
        let v = lines(&path);
        assert_eq!(v.len(), 2);
        assert_eq!(v[0]["type"], "start");
        assert_eq!(v[0]["command"], "systemctl restart x --password=hunter2");
        assert_eq!(v[0]["targets"][0]["environment"], "PROD");
        assert_eq!(v[0]["targets"][0]["included"], false, "PROD not ticked");
        assert_eq!(v[0]["targets"][1]["host"], "a.example");
        assert_eq!(v[0]["targets"][1]["port"], 2222);
        assert_eq!(v[0]["targets"][1]["route"][0], "j@bastion:22");
        assert_eq!(v[0]["stages"][0]["kind"], "canary");
        assert_eq!(v[1]["connected_ip"], "192.0.2.7");
        assert_eq!(v[1]["host_key"], "SHA256:abc");
        assert_eq!(v[1]["knowledge"], "finished");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(
                std::fs::metadata(&path).unwrap().permissions().mode() & 0o777,
                0o600
            );
        }
    }

    #[test]
    fn the_command_can_be_withheld_and_the_end_is_recorded() {
        let d = tempfile::tempdir().unwrap();
        let p = plan();
        let mut f = Flow::new();
        f.options.withhold_command = true;
        f.preview(p.clone(), Activation::Pointer).unwrap();
        let mut log = AuditLog::create(d.path(), &p).unwrap();
        log.start(
            &p,
            &f.planned_stages(),
            &f.options,
            |id| f.included(id),
            &origin(),
        )
        .unwrap();
        log.stage(0, &f.planned_stages()[0]).unwrap();
        log.end("completed", "Ran on 1 of 2").unwrap();
        let text = std::fs::read_to_string(log.path()).unwrap();
        assert!(!text.contains("hunter2"));
        let v = lines(log.path());
        assert_eq!(v[0]["command"], serde_json::Value::Null);
        assert_eq!(v[0]["command_withheld"], true);
        assert_eq!(v[0]["command_bytes"], p.command.len());
        assert_eq!(v[1]["type"], "stage");
        assert_eq!(v[2]["type"], "end");
    }

    #[test]
    fn a_write_failure_is_an_error() {
        let d = tempfile::tempdir().unwrap();
        // The audit folder's place is taken by a file: creating the log fails (and the app blocks PROD runs).
        std::fs::write(d.path().join(AUDIT_DIR), b"x").unwrap();
        assert!(AuditLog::create(d.path(), &plan()).is_err());
    }
}
