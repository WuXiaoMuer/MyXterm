//! Summary statistics and the regression comparator (PERFORMANCE_BUDGET "CI gates").

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Summary {
    pub n: usize,
    pub min: f64,
    pub median: f64,
    pub p95: f64,
    pub p99: f64,
    pub max: f64,
    pub mean: f64,
    pub stdev: f64,
}

/// Nearest-rank percentile on a sorted slice (p in 0..=100).
fn percentile(sorted: &[f64], p: f64) -> f64 {
    debug_assert!(!sorted.is_empty());
    let rank = ((p / 100.0) * sorted.len() as f64).ceil() as usize;
    sorted[rank.clamp(1, sorted.len()) - 1]
}

pub fn summarize(samples: &[f64]) -> Option<Summary> {
    if samples.is_empty() || samples.iter().any(|x| !x.is_finite()) {
        return None;
    }
    let mut s = samples.to_vec();
    s.sort_by(f64::total_cmp);
    let n = s.len();
    let mean = s.iter().sum::<f64>() / n as f64;
    let var = if n > 1 {
        s.iter().map(|x| (x - mean).powi(2)).sum::<f64>() / (n - 1) as f64
    } else {
        0.0
    };
    let median = if n % 2 == 1 {
        s[n / 2]
    } else {
        (s[n / 2 - 1] + s[n / 2]) / 2.0
    };
    Some(Summary {
        n,
        min: s[0],
        median,
        p95: percentile(&s, 95.0),
        p99: percentile(&s, 99.0),
        max: s[n - 1],
        mean,
        stdev: var.sqrt(),
    })
}

/// Whether bigger numbers are better for a metric (throughput) or worse (time, memory).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Direction {
    HigherIsBetter,
    LowerIsBetter,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Verdict {
    /// Within the noise threshold.
    Same,
    Improved(f64),
    Regressed(f64),
}

/// Compares medians. `threshold_pct` is the noise band (e.g. 5.0); outside it the change is real.
/// Returns the signed relative change in percent, positive = better.
pub fn compare(base: f64, head: f64, direction: Direction, threshold_pct: f64) -> Verdict {
    if base == 0.0 {
        return Verdict::Same;
    }
    let raw = (head - base) / base * 100.0;
    let better = match direction {
        Direction::HigherIsBetter => raw,
        Direction::LowerIsBetter => -raw,
    };
    if better.abs() <= threshold_pct {
        Verdict::Same
    } else if better > 0.0 {
        Verdict::Improved(better)
    } else {
        Verdict::Regressed(-better)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn summary_of_known_values() {
        let s = summarize(&[5.0, 1.0, 3.0, 2.0, 4.0]).expect("non-empty");
        assert_eq!(
            (s.n, s.min, s.median, s.max, s.mean),
            (5, 1.0, 3.0, 5.0, 3.0)
        );
        assert!((s.stdev - 1.5811).abs() < 1e-3);
        let even = summarize(&[1.0, 2.0, 3.0, 4.0]).expect("non-empty");
        assert_eq!(even.median, 2.5);
    }

    #[test]
    fn percentiles_use_nearest_rank() {
        let v: Vec<f64> = (1..=100).map(f64::from).collect();
        let s = summarize(&v).expect("non-empty");
        assert_eq!((s.p95, s.p99), (95.0, 99.0));
    }

    #[test]
    fn rejects_empty_and_non_finite() {
        assert!(summarize(&[]).is_none());
        assert!(summarize(&[1.0, f64::NAN]).is_none());
    }

    #[test]
    fn compare_respects_direction_and_threshold() {
        use Direction::*;
        assert_eq!(compare(100.0, 103.0, HigherIsBetter, 5.0), Verdict::Same);
        assert_eq!(
            compare(100.0, 110.0, HigherIsBetter, 5.0),
            Verdict::Improved(10.0)
        );
        assert_eq!(
            compare(100.0, 90.0, HigherIsBetter, 5.0),
            Verdict::Regressed(10.0)
        );
        assert_eq!(
            compare(100.0, 90.0, LowerIsBetter, 5.0),
            Verdict::Improved(10.0)
        );
        assert_eq!(
            compare(100.0, 120.0, LowerIsBetter, 5.0),
            Verdict::Regressed(20.0)
        );
        assert_eq!(compare(0.0, 5.0, LowerIsBetter, 5.0), Verdict::Same);
    }
}
