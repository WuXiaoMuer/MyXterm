//! Resource sampler: RSS and CPU of a process (optionally its whole process tree) over time.
//! Used for the idle budgets (1/25/100 tabs) and for fairness with multi-process apps
//! (webview helpers count against the app that spawned them).

use crate::result::{BenchResult, Meta, Metric};
use crate::stats::{Direction, summarize};
use std::collections::{BTreeMap, HashSet};
use std::time::{Duration, Instant};
use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System};

pub struct Options {
    pub pid: u32,
    pub seconds: u64,
    pub interval_ms: u64,
    pub tree: bool,
    pub subject: String,
    pub commit: Option<String>,
    pub notes: Option<String>,
}

/// Returns `root` and, when `tree` is set, every descendant (transitively), using parent links.
pub fn family(parents: &[(u32, Option<u32>)], root: u32, tree: bool) -> HashSet<u32> {
    let mut set = HashSet::from([root]);
    if !tree {
        return set;
    }
    loop {
        let before = set.len();
        for &(pid, parent) in parents {
            if parent.is_some_and(|p| set.contains(&p)) {
                set.insert(pid);
            }
        }
        if set.len() == before {
            return set;
        }
    }
}

pub fn run(opts: &Options) -> Result<BenchResult, String> {
    if opts.interval_ms == 0 || opts.seconds == 0 {
        return Err("seconds and interval must be > 0".into());
    }
    let mut sys = System::new().map_err(|e| format!("sysinfo: {e}"))?;
    let refresh = ProcessRefreshKind::nothing().with_cpu().with_memory();
    sys.refresh_processes_specifics(ProcessesToUpdate::All, true, refresh);
    if sys.process(Pid::from_u32(opts.pid)).is_none() {
        return Err(format!("no process with pid {}", opts.pid));
    }

    let mut rss_mb = Vec::new();
    let mut cpu_pct = Vec::new();
    let mut max_procs = 0usize;
    let end = Instant::now() + Duration::from_secs(opts.seconds);
    // The first CPU reading needs a previous one to diff against, so wait one interval first.
    std::thread::sleep(Duration::from_millis(opts.interval_ms));
    while Instant::now() < end {
        sys.refresh_processes_specifics(ProcessesToUpdate::All, true, refresh);
        if sys.process(Pid::from_u32(opts.pid)).is_none() {
            return Err(format!("process {} exited during sampling", opts.pid));
        }
        let parents: Vec<(u32, Option<u32>)> = sys
            .processes()
            .iter()
            .map(|(pid, p)| (pid.as_u32(), p.parent().map(|pp| pp.as_u32())))
            .collect();
        let members = family(&parents, opts.pid, opts.tree);
        max_procs = max_procs.max(members.len());
        let (mut rss, mut cpu) = (0u64, 0f32);
        for pid in &members {
            if let Some(p) = sys.process(Pid::from_u32(*pid)) {
                rss += p.memory();
                cpu += p.cpu_usage();
            }
        }
        rss_mb.push(rss as f64 / 1_048_576.0);
        cpu_pct.push(f64::from(cpu));
        std::thread::sleep(Duration::from_millis(opts.interval_ms));
    }

    let mut metrics = BTreeMap::new();
    let rss_summary = summarize(&rss_mb).ok_or("no samples (duration shorter than interval?)")?;
    metrics.insert(
        "rss".to_string(),
        Metric {
            unit: "MiB".into(),
            direction: Direction::LowerIsBetter,
            summary: rss_summary,
            samples: rss_mb,
        },
    );
    let cpu_summary = summarize(&cpu_pct).ok_or("no samples")?;
    metrics.insert(
        "cpu".to_string(),
        Metric {
            unit: "% of one core".into(),
            direction: Direction::LowerIsBetter,
            summary: cpu_summary,
            samples: cpu_pct,
        },
    );

    let mut meta = Meta::collect(&opts.subject, opts.commit.clone(), opts.notes.clone());
    for (k, v) in [
        ("pid", opts.pid.to_string()),
        ("seconds", opts.seconds.to_string()),
        ("interval_ms", opts.interval_ms.to_string()),
        ("tree", opts.tree.to_string()),
        ("max_processes", max_procs.to_string()),
        (
            "rss_definition",
            "sum of resident set size (sysinfo)".to_string(),
        ),
    ] {
        meta.params.insert(k.to_string(), v);
    }
    Ok(BenchResult {
        schema: crate::result::SCHEMA,
        tool: format!("mxbench {}", env!("CARGO_PKG_VERSION")),
        benchmark: "resources".to_string(),
        meta,
        metrics,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn family_walks_descendants_only_when_asked() {
        // 1 ─ 2 ─ 4, 1 ─ 3, 5 unrelated
        let parents = [
            (1, None),
            (2, Some(1)),
            (3, Some(1)),
            (4, Some(2)),
            (5, Some(9)),
        ];
        assert_eq!(family(&parents, 1, false), HashSet::from([1]));
        assert_eq!(family(&parents, 1, true), HashSet::from([1, 2, 3, 4]));
        assert_eq!(family(&parents, 2, true), HashSet::from([2, 4]));
    }

    #[test]
    fn samples_own_process() {
        let opts = Options {
            pid: std::process::id(),
            seconds: 1,
            interval_ms: 200,
            tree: false,
            subject: "test".into(),
            commit: None,
            notes: None,
        };
        let r = run(&opts).expect("sampling self works");
        let rss = &r.metrics["rss"];
        assert!(rss.summary.n >= 1);
        assert!(rss.summary.min > 0.0);
    }
}
