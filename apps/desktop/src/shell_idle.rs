//! Whether a local shell is idle at its prompt (S3.01): its own process group owns the terminal, so no command runs
//! in the foreground. Closing such a tab asks nothing, like Terminal.app and iTerm2; anything running (top, vim, a
//! build, ssh) or anything this can't tell keeps the close confirmation.
//!
//! - Linux: `/proc/<pid>/stat`, fields `pgrp` and `tpgid` (no process started).
//! - macOS (and other Unix): `ps -o pgid=,tpgid= -p <pid>`, structured arguments, no shell.
//! - Windows: unknown (ConPTY has no foreground process group), so the close always asks.
//!
//! Background jobs (`cmd &`) leave the shell in the foreground; they end with the tab, as in other terminals.

/// The shells among `pids` that are certainly in the foreground of their terminal (idle at the prompt). One `ps`
/// for all of them on macOS; a shell missing from the answer counts as busy.
pub fn idle_of(pids: &[u32]) -> std::collections::HashSet<u32> {
    groups(pids)
        .into_iter()
        .filter(|&(_, pgrp, tpgid)| foreground_is_own(pgrp, tpgid))
        .map(|(pid, _, _)| pid)
        .collect()
}

/// The process's group and its terminal's foreground group: the shell is idle when they are the same group.
#[cfg_attr(not(unix), allow(dead_code))]
pub fn foreground_is_own(pgrp: i64, tpgid: i64) -> bool {
    pgrp > 0 && tpgid > 0 && pgrp == tpgid
}

/// `pgrp` and `tpgid` from the text of `/proc/<pid>/stat`. The command name (field 2) is in parentheses and may hold
/// spaces or ')' itself, so the fields after it are counted from the last ')'. (Linux; tested everywhere.)
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub fn parse_proc_stat(stat: &str) -> Option<(i64, i64)> {
    let rest = &stat[stat.rfind(')')? + 1..];
    let f: Vec<&str> = rest.split_whitespace().collect();
    // After the name: state(3) ppid(4) pgrp(5) session(6) tty_nr(7) tpgid(8).
    Some((f.get(2)?.parse().ok()?, f.get(5)?.parse().ok()?))
}

/// `(pid, pgid, tpgid)` rows from `ps -o pid=,pgid=,tpgid= -p <pids>` output; a line that isn't three numbers is
/// skipped. (macOS and other non-Linux Unix; tested everywhere.)
#[cfg_attr(any(target_os = "linux", not(unix)), allow(dead_code))]
pub fn parse_ps(out: &str) -> Vec<(u32, i64, i64)> {
    out.lines()
        .filter_map(|l| {
            let f: Vec<&str> = l.split_whitespace().collect();
            if f.len() != 3 {
                return None;
            }
            Some((f[0].parse().ok()?, f[1].parse().ok()?, f[2].parse().ok()?))
        })
        .collect()
}

#[cfg(target_os = "linux")]
fn groups(pids: &[u32]) -> Vec<(u32, i64, i64)> {
    pids.iter()
        .filter_map(|&pid| {
            let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
            let (pgrp, tpgid) = parse_proc_stat(&stat)?;
            Some((pid, pgrp, tpgid))
        })
        .collect()
}

#[cfg(all(unix, not(target_os = "linux")))]
fn groups(pids: &[u32]) -> Vec<(u32, i64, i64)> {
    if pids.is_empty() {
        return Vec::new();
    }
    let list = pids
        .iter()
        .map(u32::to_string)
        .collect::<Vec<_>>()
        .join(",");
    let Ok(out) = std::process::Command::new("/bin/ps")
        .args(["-o", "pid=,pgid=,tpgid=", "-p", &list])
        .stdin(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .output()
    else {
        return Vec::new();
    };
    // ps exits 1 when one of the pids is gone; the rows it printed still count.
    parse_ps(&String::from_utf8_lossy(&out.stdout))
}

#[cfg(not(unix))]
fn groups(_pids: &[u32]) -> Vec<(u32, i64, i64)> {
    Vec::new()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn idle_only_when_the_shell_group_owns_the_terminal() {
        assert!(foreground_is_own(4242, 4242));
        assert!(
            !foreground_is_own(4242, 5151),
            "vim / top in the foreground"
        );
        assert!(!foreground_is_own(4242, -1), "no controlling terminal");
        assert!(!foreground_is_own(0, 0));
    }

    #[test]
    fn proc_stat_fields_are_counted_from_the_last_parenthesis() {
        let stat = "4242 (zsh) S 4200 4242 4242 34816 4242 4194560 1 2 3";
        assert_eq!(parse_proc_stat(stat), Some((4242, 4242)));
        // A command name with spaces and a ')' in it.
        let stat = "77 (a b) c)) S 1 77 77 34817 99 0";
        assert_eq!(parse_proc_stat(stat), Some((77, 99)));
        assert_eq!(parse_proc_stat("garbage"), None);
    }

    #[test]
    fn ps_rows_are_three_numbers() {
        assert_eq!(
            parse_ps("  4242  4242  4242\n 5000 5000 5151\n"),
            vec![(4242, 4242, 4242), (5000, 5000, 5151)]
        );
        assert_eq!(parse_ps(""), vec![]);
        assert_eq!(parse_ps("PID PGID TPGID\n1 2"), vec![]);
    }

    /// A real process with no controlling terminal is never "idle" (the close keeps asking when unsure).
    #[cfg(unix)]
    #[test]
    fn a_process_without_a_terminal_is_not_idle() {
        let mut child = std::process::Command::new("sleep")
            .arg("5")
            .stdin(std::process::Stdio::null())
            .spawn()
            .expect("sleep");
        let idle = idle_of(&[child.id()]).contains(&child.id());
        let _ = child.kill();
        let _ = child.wait();
        assert!(!idle);
    }

    /// S3.01 end to end on a real PTY: an interactive shell at its prompt is idle; with `sleep` in the foreground it
    /// is not; back at the prompt it is idle again.
    #[cfg(unix)]
    #[test]
    fn a_shell_at_its_prompt_is_idle_and_a_running_command_is_not() {
        use myxterm_terminal::{Command, Session, Size};
        let cmd = Command {
            program: Some("/bin/sh".into()),
            args: vec!["-i".into()],
            ..Default::default()
        };
        let size = Size {
            cols: 80,
            rows: 24,
            cell_width: 8,
            cell_height: 16,
        };
        let s = Session::spawn(&cmd, size, |_| {}).expect("spawn");
        let pid = s.child_pid().expect("pid");
        let until = |want: bool| {
            let end = std::time::Instant::now() + std::time::Duration::from_secs(10);
            while std::time::Instant::now() < end {
                if idle_of(&[pid]).contains(&pid) == want {
                    return true;
                }
                std::thread::sleep(std::time::Duration::from_millis(50));
            }
            false
        };
        assert!(until(true), "the shell at its prompt");
        s.write(&b"sleep 30\r"[..]);
        assert!(until(false), "sleep in the foreground");
        s.write(&b"\x03"[..]);
        assert!(until(true), "back at the prompt after Ctrl+C");
    }
}
