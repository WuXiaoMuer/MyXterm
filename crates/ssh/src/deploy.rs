//! Deploying a public key to a host's `~/.ssh/authorized_keys` (SSH-111, the `ssh-copy-id` equivalent).
//!
//! Over an existing, authenticated [`Connection`] (host key already verified by the connect path). The remote side is a
//! **constant** POSIX `sh` script: no user data is ever in the command string. The key line goes to the script's stdin,
//! re-serialised from the parsed key (KEY_MANAGER_R1 B4), so the fingerprint shown before sending is the fingerprint of the
//! bytes sent.
//!
//! The command string reaches the account's **login shell** first (sh, bash, zsh, csh/tcsh, fish …), which runs
//! `sh -c '<script>'`. The script therefore contains no `'`, `\`, `!` or newline (R1 answer 6), checked by a test.
//!
//! What the script does: `umask 077`; reads one line; takes its base64 field; creates `~/.ssh` (0700) and
//! `authorized_keys` (0600) only if missing (existing modes are left alone); if the base64 blob is already in the file it
//! stops ("already present", whatever the comment or options on that line); otherwise it appends a newline first when the
//! file does not end with one, then the line, with `>>`. Never rewrites the file. Runs `restorecon` when present (SELinux),
//! as `ssh-copy-id` does.
//!
//! Not atomic against a concurrent writer: two deploys of the same key at the same moment may both append it. The worst
//! case is a duplicate line, which is harmless; no lock is taken on the remote side.
//!
//! Not supported (the script fails and says so): hosts without a POSIX `sh` (network devices, Windows OpenSSH with cmd or
//! PowerShell, where the file may be `administrators_authorized_keys`). `AuthorizedKeysFile` may point elsewhere: only a
//! test login with the key proves the deploy.

use crate::keys::KeyInfo;
use crate::{ChannelEvent, Connection};
use std::time::Duration;

/// The remote script (one line; see the module docs for the constraints).
pub const DEPLOY_SCRIPT: &str = concat!(
    "umask 077; set -f; ",
    "IFS= read -r k; ",
    "set -- $k; ",
    "[ $# -ge 2 ] || exit 3; ",
    "b=\"$2\"; d=\"$HOME/.ssh\"; f=\"$d/authorized_keys\"; ",
    "[ -n \"$HOME\" ] && [ -d \"$HOME\" ] || exit 4; ",
    "[ -d \"$d\" ] || mkdir -p \"$d\" || exit 4; ",
    "[ -e \"$f\" ] || : > \"$f\" || exit 4; ",
    "[ -f \"$f\" ] || exit 4; ",
    "if grep -v \"^[[:space:]]*#\" \"$f\" | grep -qF -- \"$b\"; then exit 10; fi; ",
    "if [ -s \"$f\" ] && [ -n \"$(tail -c 1 \"$f\")\" ]; then echo >> \"$f\" || exit 5; fi; ",
    "echo \"$k\" >> \"$f\" || exit 5; ",
    "if command -v restorecon > /dev/null 2>&1; then restorecon -F \"$d\" \"$f\" > /dev/null 2>&1; fi; ",
    "exit 20"
);

/// Exit codes of [`DEPLOY_SCRIPT`].
/// "Added" is a distinctive non-zero code: a host that never ran the script (ForceCommand, a `command=` key, a device CLI
/// that takes the exec string as a command line, an rc file that exits) usually reports 0, which must not read as success
/// (KEY_MANAGER_R3 M1).
const EXIT_ADDED: u32 = 20;
const EXIT_PRESENT: u32 = 10;
const EXIT_BAD_INPUT: u32 = 3;
const EXIT_NO_FILE: u32 = 4;
const EXIT_NO_APPEND: u32 = 5;

/// Output the script may print (errors from mkdir/grep) before the channel is closed.
const MAX_OUTPUT: usize = 16 * 1024;

/// What a deploy did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeployOutcome {
    Added,
    AlreadyPresent,
}

/// The exact line sent: `<algorithm> <base64>` re-serialised from the parsed key, plus the comment only if it is made of
/// `A–Z a–z 0–9 @ . _ + -` (at most 128 characters), so nothing the remote `echo` could interpret ever reaches it.
pub fn deploy_line(info: &KeyInfo) -> String {
    let base = info.openssh_public();
    let c = &info.comment;
    let safe = !c.is_empty()
        && c.len() <= 128
        && c.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"@._+-".contains(&b));
    if safe { format!("{base} {c}") } else { base }
}

/// `user@host:port` of the connection's target hop: the account the key will be added to.
pub fn deploy_target(conn: &Connection) -> Option<String> {
    conn.hops()
        .last()
        .map(|h| format!("{}@{}:{}", h.label.user, h.label.host, h.label.port))
}

/// Runs the deploy on `conn`. Decided only by the script's exit status; output is capped and only used in errors.
pub async fn deploy_public_key(
    conn: &Connection,
    info: &KeyInfo,
    timeout: Duration,
) -> Result<DeployOutcome, String> {
    let line = deploy_line(info);
    if line.is_empty() || line.contains(['\n', '\r', '\'', '\\']) {
        return Err("the public key could not be encoded".into());
    }
    let run = async {
        let mut exec = conn
            .exec(&["sh", "-c", DEPLOY_SCRIPT])
            .await
            .map_err(|e| format!("could not start the remote command ({e})"))?;
        exec.writer
            .write(format!("{line}\n").as_bytes())
            .await
            .map_err(|e| format!("could not send the key ({e})"))?;
        let _ = exec.writer.eof().await;
        let mut status = None;
        let mut text = Vec::new();
        while let Some(ev) = exec.reader.recv().await {
            match ev {
                ChannelEvent::Data(d) | ChannelEvent::Stderr(d) => {
                    if text.len() + d.len() <= MAX_OUTPUT {
                        text.extend_from_slice(&d);
                    }
                }
                ChannelEvent::ExitStatus(s) => {
                    // Decided: a channel that stays open after the exit status must not turn this into a timeout
                    // (R3 S3).
                    status = Some(s);
                    break;
                }
                ChannelEvent::ExitSignal { signal, .. } => {
                    return Err(format!("the remote command was killed ({signal})"));
                }
                ChannelEvent::Eof => {}
            }
        }
        Ok::<_, String>((status, text))
    };
    let (status, text) = tokio::time::timeout(timeout, run).await.map_err(|_| {
        "the host did not answer in time; the key may or may not have been added".to_string()
    })??;
    let detail = || {
        let t = crate::keys::display_safe(String::from_utf8_lossy(&text).trim());
        if t.is_empty() {
            String::new()
        } else {
            format!(": {t}")
        }
    };
    outcome(status, &detail)
}

/// Maps the script's exit status to an outcome. Only the script's own codes are success.
fn outcome(status: Option<u32>, detail: &dyn Fn() -> String) -> Result<DeployOutcome, String> {
    match status {
        Some(EXIT_ADDED) => Ok(DeployOutcome::Added),
        Some(EXIT_PRESENT) => Ok(DeployOutcome::AlreadyPresent),
        Some(EXIT_BAD_INPUT) => Err(format!(
            "the host did not receive a valid key line{}",
            detail()
        )),
        Some(EXIT_NO_FILE) => Err(format!(
            "could not create ~/.ssh or authorized_keys on the host{}",
            detail()
        )),
        Some(EXIT_NO_APPEND) => Err(format!("could not append to authorized_keys{}", detail())),
        Some(0) => Err(format!(
            "the host did not run the deploy script (it exited with 0 without adding anything; a forced command, a restricted account or a device CLI does this); nothing is known to be added{}",
            detail()
        )),
        Some(n) => Err(format!(
            "the host could not run the deploy script (exit {n}; it needs a POSIX sh, so network devices and Windows hosts are not supported){}",
            detail()
        )),
        None => Err(format!(
            "the host closed the command without an exit status; the key may or may not have been added{}",
            detail()
        )),
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use crate::keys::{KeyGenRequest, KeyType, generate_key};
    use std::io::Write;
    use std::process::{Command, Stdio};

    #[test]
    fn script_is_safe_for_every_login_shell() {
        for bad in ['\'', '\\', '!', '\n', '\r', '`'] {
            assert!(!DEPLOY_SCRIPT.contains(bad), "script contains {bad:?}");
        }
        // The command string actually sent: `sh -c '<script>'`.
        let cmd = crate::shell_quote(&["sh", "-c", DEPLOY_SCRIPT]).unwrap();
        assert_eq!(cmd, format!("sh -c '{DEPLOY_SCRIPT}'"));
    }

    fn key(dir: &std::path::Path, comment: &str) -> KeyInfo {
        generate_key(&KeyGenRequest {
            key_type: KeyType::Ed25519,
            dir: dir.to_path_buf(),
            name: format!("k{}", comment.len()),
            comment: comment.into(),
            passphrase: None,
        })
        .unwrap()
        .info
    }

    #[test]
    fn deploy_line_drops_unsafe_comments() {
        let dir = tempfile::tempdir().unwrap();
        let k = key(dir.path(), "me@laptop");
        assert_eq!(deploy_line(&k), format!("{} me@laptop", k.openssh_public()));
        let k = key(dir.path(), "a $(x) `y` b");
        assert_eq!(deploy_line(&k), k.openssh_public());
    }

    /// Runs the deploy command line through `login_shell -c "sh -c '<script>'"` with HOME in a temp dir, as sshd would.
    fn run(login_shell: &str, home: &std::path::Path, line: &str) -> Option<i32> {
        let cmd = crate::shell_quote(&["sh", "-c", DEPLOY_SCRIPT]).unwrap();
        let mut child = Command::new(login_shell)
            .arg("-c")
            .arg(&cmd)
            .env("HOME", home)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .ok()?;
        child
            .stdin
            .take()
            .unwrap()
            .write_all(format!("{line}\n").as_bytes())
            .unwrap();
        child.wait().ok()?.code()
    }

    #[test]
    fn script_appends_once_and_creates_private_files() {
        use std::os::unix::fs::PermissionsExt;
        let keys = tempfile::tempdir().unwrap();
        let a = deploy_line(&key(keys.path(), "a@x"));
        let b = deploy_line(&key(keys.path(), "bb@x"));
        let shells: Vec<&str> = ["sh", "bash", "zsh", "dash", "tcsh", "csh", "fish"]
            .into_iter()
            .filter(|s| {
                Command::new(s)
                    .arg("-c")
                    .arg("exit 0")
                    .status()
                    .is_ok_and(|st| st.success())
            })
            .collect();
        assert!(shells.contains(&"sh"));
        for shell in shells {
            let home = tempfile::tempdir().unwrap();
            assert_eq!(run(shell, home.path(), &a), Some(20), "{shell}: first add");
            let f = home.path().join(".ssh/authorized_keys");
            let mode =
                |p: &std::path::Path| std::fs::metadata(p).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode(&home.path().join(".ssh")), 0o700, "{shell}");
            assert_eq!(mode(&f), 0o600, "{shell}");
            // Idempotent: the same key again (even with a different comment) is "already present".
            assert_eq!(run(shell, home.path(), &a), Some(10), "{shell}: repeat");
            let blob_only = a.split(' ').take(2).collect::<Vec<_>>().join(" ");
            assert_eq!(run(shell, home.path(), &blob_only), Some(10), "{shell}");
            // A file without a final newline gets one before the new line; earlier content is kept.
            let mut text = std::fs::read_to_string(&f).unwrap();
            text.push_str("# kept, no newline");
            std::fs::write(&f, &text).unwrap();
            assert_eq!(run(shell, home.path(), &b), Some(20), "{shell}: second key");
            let after = std::fs::read_to_string(&f).unwrap();
            assert_eq!(after, format!("{text}\n{b}\n"), "{shell}");
            // Garbage input is refused without touching the file.
            assert_eq!(run(shell, home.path(), "justoneword"), Some(3), "{shell}");
            assert_eq!(std::fs::read_to_string(&f).unwrap(), after);
        }
    }

    #[test]
    fn existing_modes_are_not_changed() {
        use std::os::unix::fs::PermissionsExt;
        let keys = tempfile::tempdir().unwrap();
        let home = tempfile::tempdir().unwrap();
        let d = home.path().join(".ssh");
        std::fs::create_dir(&d).unwrap();
        std::fs::set_permissions(&d, std::fs::Permissions::from_mode(0o750)).unwrap();
        assert_eq!(
            run("sh", home.path(), &deploy_line(&key(keys.path(), "c@x"))),
            Some(20)
        );
        assert_eq!(
            std::fs::metadata(&d).unwrap().permissions().mode() & 0o777,
            0o750
        );
    }

    #[test]
    fn only_the_scripts_codes_are_success() {
        let none = String::new;
        assert_eq!(outcome(Some(20), &none), Ok(DeployOutcome::Added));
        assert_eq!(outcome(Some(10), &none), Ok(DeployOutcome::AlreadyPresent));
        for s in [Some(0), Some(1), Some(7), Some(127), None] {
            assert!(outcome(s, &none).is_err(), "{s:?}");
        }
    }

    #[test]
    fn commented_out_key_is_not_present() {
        let keys = tempfile::tempdir().unwrap();
        let home = tempfile::tempdir().unwrap();
        let line = deploy_line(&key(keys.path(), "d@x"));
        std::fs::create_dir(home.path().join(".ssh")).unwrap();
        std::fs::write(
            home.path().join(".ssh/authorized_keys"),
            format!("  # {line}\n"),
        )
        .unwrap();
        assert_eq!(run("sh", home.path(), &line), Some(20));
        assert_eq!(run("sh", home.path(), &line), Some(10));
    }

    #[test]
    fn missing_home_is_not_created() {
        let keys = tempfile::tempdir().unwrap();
        let base = tempfile::tempdir().unwrap();
        let home = base.path().join("gone");
        assert_eq!(
            run("sh", &home, &deploy_line(&key(keys.path(), "e@x"))),
            Some(4)
        );
        assert!(!home.exists());
    }
}
