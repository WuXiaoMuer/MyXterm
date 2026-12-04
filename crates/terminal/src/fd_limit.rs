//! The process's open-file limit (BUG-045).
//!
//! Every terminal tab holds a few descriptors for as long as it is open (on macOS a local shell or a system-ssh tab:
//! the PTY master, the event loop's kqueue and the two ends of its SIGCHLD socket pair; Linux adds the poller's eventfd
//! and timerfd). A macOS app started from Finder or the Dock inherits launchd's soft `RLIMIT_NOFILE` of 256, so ~47
//! tabs used to exhaust it ("Too many open files"). The app calls [`raise`] once at startup; it lifts the soft limit
//! towards the hard one, capped at [`TARGET`].
//!
//! Why a cap instead of the hard limit itself: child processes (every shell, `ssh`, `sftp`) inherit the soft limit,
//! and some programs walk every possible descriptor up to it (close-all-fds loops before `exec`), which gets slow at
//! the 524 288 or "unlimited" hard limits of current Linux distributions and macOS. 10 240 is Apple's `OPEN_MAX`, the
//! largest value `setrlimit` documents for macOS, and covers several hundred tabs.
//!
//! Windows has no per-process descriptor limit of this kind (handles are bounded by memory), so [`raise`] does nothing
//! there.

/// The soft limit asked for: Apple's `OPEN_MAX` (`sys/syslimits.h`). `setrlimit(RLIMIT_NOFILE)` on macOS refuses
/// `RLIM_INFINITY` and recommends `min(OPEN_MAX, rlim_max)`.
pub const TARGET: u64 = 10_240;

/// What [`raise`] did. `None` = unlimited.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limits {
    pub soft_before: Option<u64>,
    pub soft_after: Option<u64>,
    pub hard: Option<u64>,
}

/// The soft limit to ask for, from the current soft and hard limits (`None` = unlimited), or `None` when the soft limit
/// is already at least that high.
pub fn wanted(soft: Option<u64>, hard: Option<u64>) -> Option<u64> {
    let want = hard.map_or(TARGET, |h| h.min(TARGET));
    match soft {
        Some(s) if s < want => Some(want),
        _ => None,
    }
}

/// Raises the soft open-file limit towards [`TARGET`] (never above the hard limit, never lowers it). Never fails: when
/// the kernel refuses a value (macOS: above `kern.maxfilesperproc`), smaller ones are tried, down to the current limit.
/// Call it early in `main`, before threads start; the limit is process-wide, so it covers every thread either way.
#[cfg(unix)]
pub fn raise() -> Limits {
    use rustix::process::{Resource, Rlimit, getrlimit, setrlimit};
    let now = getrlimit(Resource::Nofile);
    let mut limits = Limits {
        soft_before: now.current,
        soft_after: now.current,
        hard: now.maximum,
    };
    let (Some(soft), Some(mut want)) = (now.current, wanted(now.current, now.maximum)) else {
        return limits;
    };
    while want > soft {
        let new = Rlimit {
            current: Some(want),
            maximum: now.maximum,
        };
        if setrlimit(Resource::Nofile, new).is_ok() {
            limits.soft_after = getrlimit(Resource::Nofile).current;
            break;
        }
        // Lower kernel ceiling than the hard limit says (kern.maxfilesperproc, fs.nr_open): try half as many.
        want /= 2;
    }
    limits
}

#[cfg(not(unix))]
pub fn raise() -> Limits {
    Limits {
        soft_before: None,
        soft_after: None,
        hard: None,
    }
}

/// The current soft open-file limit (`None`: unlimited, or no such limit on this OS).
pub fn soft_limit() -> Option<u64> {
    #[cfg(unix)]
    {
        rustix::process::getrlimit(rustix::process::Resource::Nofile).current
    }
    #[cfg(not(unix))]
    {
        None
    }
}

/// Whether `e` says the process (EMFILE) or the system (ENFILE) ran out of file descriptors. Also recognises errors
/// that only kept the OS message (alacritty wraps a failed spawn as "Failed to spawn command …: Too many open files
/// (os error 24)").
pub fn is_exhausted(e: &std::io::Error) -> bool {
    #[cfg(unix)]
    {
        use rustix::io::Errno;
        let codes = [Errno::MFILE.raw_os_error(), Errno::NFILE.raw_os_error()];
        if e.raw_os_error().is_some_and(|c| codes.contains(&c)) {
            return true;
        }
        let text = e.to_string();
        codes
            .iter()
            .any(|c| text.ends_with(&format!("(os error {c})")))
    }
    #[cfg(not(unix))]
    {
        let _ = e;
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wanted_caps_at_the_target_and_the_hard_limit() {
        // macOS from Finder: soft 256, hard unlimited.
        assert_eq!(wanted(Some(256), None), Some(TARGET));
        // Linux under systemd: soft 1024, hard 524288.
        assert_eq!(wanted(Some(1024), Some(524_288)), Some(TARGET));
        // A low hard limit: up to it, never above.
        assert_eq!(wanted(Some(256), Some(4096)), Some(4096));
        // Already high enough, or unlimited: left alone (never lowered).
        assert_eq!(wanted(Some(TARGET), None), None);
        assert_eq!(wanted(Some(1_048_576), None), None);
        assert_eq!(wanted(None, None), None);
        // Soft already at a hard limit below the target.
        assert_eq!(wanted(Some(512), Some(512)), None);
    }

    #[test]
    fn exhaustion_is_recognised_raw_or_wrapped() {
        #[cfg(unix)]
        {
            let emfile = rustix::io::Errno::MFILE.raw_os_error();
            assert!(is_exhausted(&std::io::Error::from_raw_os_error(emfile)));
            let nfile = rustix::io::Errno::NFILE.raw_os_error();
            assert!(is_exhausted(&std::io::Error::from_raw_os_error(nfile)));
            let wrapped = std::io::Error::other(format!(
                "Failed to spawn command '/bin/zsh': {}",
                std::io::Error::from_raw_os_error(emfile)
            ));
            assert!(is_exhausted(&wrapped));
            let other = rustix::io::Errno::NOENT.raw_os_error();
            assert!(!is_exhausted(&std::io::Error::from_raw_os_error(other)));
        }
        assert!(!is_exhausted(&std::io::Error::other("no such file")));
    }
}
