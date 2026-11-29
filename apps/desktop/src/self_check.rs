//! `myxterm --self-check [--keep]`: a launch diagnostic with no window (ADR-0012). The MSIX job in
//! `.github/workflows/release-build.yml` runs it through the app execution alias of the installed, test-signed
//! package, so every check below runs with the package's identity, from `C:\Program Files\WindowsApps\…`:
//!
//! - the executable path the app uses for its helpers is the real one, inside the package folder;
//! - that path is accepted as a system-OpenSSH `ProxyCommand` program (`--proxy-connect` / `--proxy-exec`);
//! - the app can start itself again (`--version`), and through `--proxy-exec` (decode, then start with no shell);
//! - the RDP helper next to it starts (run without `--engine` it refuses with exit code 2, which proves the launch);
//! - the config and cache folders from `myxterm-paths` can be written and read back;
//! - Windows only: Credential Manager stores, returns and deletes a test entry (`org.myxterm.MyXterm/myxterm-self-check`).
//!
//! `--keep` leaves the two test files and the test credential in place, so the job can see from outside the package
//! where they landed (MSIX file-system virtualization) and that uninstalling keeps them. Nothing here reads a session,
//! a setting or a secret of the user's, and nothing is sent over the network.

use std::path::Path;
use std::process::{Command, Stdio};

/// The test file written into the config and cache folders.
pub const FILE: &str = "self-check.txt";
/// The Credential Manager entry id (stored as `<service>/<id>`).
pub const CREDENTIAL_ID: &str = "myxterm-self-check";
const CONTENT: &[u8] = b"MyXterm self-check: safe to delete\n";

#[derive(Default)]
struct Report {
    failed: usize,
}

impl Report {
    fn check(&mut self, what: &str, r: Result<String, String>) {
        match r {
            Ok(detail) => println!("ok   {what}: {detail}"),
            Err(why) => {
                self.failed += 1;
                println!("FAIL {what}: {why}");
            }
        }
    }
}

/// Runs every check; the exit code is 0 only when all of them pass.
pub fn main(args: &[String]) -> i32 {
    let keep = match args {
        [] => false,
        [k] if k == "--keep" => true,
        _ => {
            eprintln!("usage: myxterm --self-check [--keep]");
            return 2;
        }
    };
    let mut r = Report::default();
    println!(
        "{} {} ({})",
        crate::about::NAME,
        crate::about::version(),
        crate::about::commit()
    );
    let exe = match std::env::current_exe() {
        Ok(e) => e,
        Err(e) => {
            println!("FAIL exe: {e}");
            return 1;
        }
    };
    println!("exe: {}", exe.display());
    match myxterm_package_identity::current() {
        Some(p) => {
            println!("package: {}", p.full_name);
            println!("package family: {}", p.family_name);
            println!("package folder: {}", p.install_dir.display());
            r.check(
                "exe is the package's own file",
                inside(&exe, &p.install_dir)
                    .then(|| "helpers are found next to it".to_string())
                    .ok_or_else(|| {
                        format!(
                            "{} is not inside {}: helpers would be looked for in the wrong folder",
                            exe.display(),
                            p.install_dir.display()
                        )
                    }),
            );
        }
        None => println!("package: -"),
    }
    println!("data: {}", myxterm_paths::layout().summary());

    r.check("ProxyCommand program", crate::connect::quote_program(&exe));
    r.check("relaunch (--version)", own_version(&exe, &[]));
    r.check("relaunch through --proxy-exec", proxy_exec(&exe));
    r.check("RDP helper", rdp_engine());
    let l = myxterm_paths::layout();
    for (what, dir) in [
        ("config folder", l.config_dir()),
        ("cache folder", l.cache_dir()),
    ] {
        r.check(what, write_read(dir, keep));
    }
    r.check("Credential Manager", keychain(keep));

    if r.failed == 0 {
        println!("self-check passed");
        0
    } else {
        println!("self-check: {} check(s) failed", r.failed);
        1
    }
}

/// `exe` lies in `dir` (Windows paths compare without case).
fn inside(exe: &Path, dir: &Path) -> bool {
    let norm = |p: &Path| p.to_string_lossy().replace('/', "\\").to_lowercase();
    let (e, d) = (norm(exe), norm(dir));
    let d = d.trim_end_matches('\\');
    e.strip_prefix(d).is_some_and(|rest| rest.starts_with('\\'))
}

/// Starts `program args… --version`-like and expects this build's version line on stdout.
fn own_version(exe: &Path, prefix: &[&str]) -> Result<String, String> {
    let out = Command::new(exe)
        .args(prefix)
        .arg("--version")
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("can't start {}: {e}", exe.display()))?;
    let text = String::from_utf8_lossy(&out.stdout);
    let line = text.lines().next().unwrap_or("").trim().to_string();
    if out.status.success() && line.contains(crate::about::version()) {
        Ok(line)
    } else {
        Err(format!("exit {:?}, output {line:?}", out.status.code()))
    }
}

/// `myxterm --proxy-exec <hex [exe, --version]> localhost 22`: the path a system-OpenSSH ProxyCommand takes.
fn proxy_exec(exe: &Path) -> Result<String, String> {
    let program = exe
        .to_str()
        .ok_or("the program path isn't valid text")?
        .to_string();
    let hex = myxterm_ssh::proxy::encode_argv(&[program, "--version".into()])?;
    let out = Command::new(exe)
        .args(["--proxy-exec", &hex, "localhost", "22"])
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("can't start {}: {e}", exe.display()))?;
    let text = String::from_utf8_lossy(&out.stdout);
    let line = text.lines().next().unwrap_or("").trim().to_string();
    if out.status.success() && line.contains(crate::about::version()) {
        Ok(line)
    } else {
        Err(format!(
            "exit {:?}, output {line:?}, errors {:?}",
            out.status.code(),
            String::from_utf8_lossy(&out.stderr).trim()
        ))
    }
}

/// The helper refuses to run without `--engine` (exit 2, a one-line message): reaching that refusal proves it was
/// found and started. It is never given `--engine` here, so it never waits for a connection request.
fn rdp_engine() -> Result<String, String> {
    let engine = myxterm_rdp::engine_path()
        .ok_or_else(|| format!("{} is not next to the executable", myxterm_rdp::ENGINE_NAME))?;
    let out = Command::new(&engine)
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("can't start {}: {e}", engine.display()))?;
    let err = String::from_utf8_lossy(&out.stderr);
    if out.status.code() == Some(2) && err.contains("started by MyXterm") {
        Ok(format!("{} starts", engine.display()))
    } else {
        Err(format!(
            "{}: exit {:?}, {:?}",
            engine.display(),
            out.status.code(),
            err.trim()
        ))
    }
}

/// Writes [`FILE`] into `dir`, reads it back and (unless `keep`) removes it again.
fn write_read(dir: Option<&Path>, keep: bool) -> Result<String, String> {
    myxterm_paths::ensure_writable()?;
    let dir = dir.ok_or("not resolved (no profile folder)")?;
    std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let file = dir.join(FILE);
    std::fs::write(&file, CONTENT).map_err(|e| format!("{}: {e}", file.display()))?;
    let back = std::fs::read(&file).map_err(|e| format!("{}: {e}", file.display()))?;
    if !keep {
        std::fs::remove_file(&file).map_err(|e| format!("{}: {e}", file.display()))?;
    }
    if back == CONTENT {
        Ok(format!(
            "{}{}",
            file.display(),
            if keep { " (kept)" } else { "" }
        ))
    } else {
        Err(format!("{}: read back different bytes", file.display()))
    }
}

/// Windows: a test entry through the same store the app uses for saved passwords. Elsewhere: skipped (a keychain
/// prompt on macOS, a D-Bus service on Linux; neither is what this diagnostic is for).
fn keychain(keep: bool) -> Result<String, String> {
    if !cfg!(windows) {
        return Ok("skipped (Windows only)".into());
    }
    use myxterm_vault::{Secret, SecretStore};
    let store = myxterm_vault::platform_store();
    let target = format!("{}/{CREDENTIAL_ID}", myxterm_vault::service_name());
    let value = Secret::from_slice(b"MyXterm self-check (not a password)");
    store
        .set(CREDENTIAL_ID, &value)
        .map_err(|e| format!("store {target}: {e}"))?;
    let back = store
        .get(CREDENTIAL_ID)
        .map_err(|e| format!("read {target}: {e}"))?
        .ok_or_else(|| format!("{target} is missing right after it was stored"))?;
    if back.expose() != value.expose() {
        return Err(format!("{target}: read back a different value"));
    }
    if !keep {
        store
            .delete(CREDENTIAL_ID)
            .map_err(|e| format!("delete {target}: {e}"))?;
    }
    Ok(format!(
        "{target} stored and read back{}",
        if keep { " (kept)" } else { ", deleted" }
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inside_compares_whole_folder_names_without_case() {
        let dir = Path::new(r"C:\Program Files\WindowsApps\X.MyXterm_1.0.0.0_x64__ab");
        assert!(inside(
            Path::new(r"c:\program files\windowsapps\x.myxterm_1.0.0.0_x64__ab\myxterm.exe"),
            dir
        ));
        assert!(!inside(
            Path::new(r"C:\Program Files\WindowsApps\X.MyXterm_1.0.0.0_x64__abc\myxterm.exe"),
            dir
        ));
        assert!(!inside(
            Path::new(r"C:\Users\me\AppData\Local\Microsoft\WindowsApps\myxterm.exe"),
            dir
        ));
        assert!(inside(Path::new("/a/b/c"), Path::new("/a/b/")));
    }

    #[test]
    fn bad_arguments_are_refused_before_any_check() {
        assert_eq!(main(&["--nope".into()]), 2);
        assert_eq!(main(&["--keep".into(), "x".into()]), 2);
    }

    #[test]
    fn the_test_files_are_written_read_and_removed() {
        let dir =
            std::env::temp_dir().join(format!("myxterm-self-check-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let ok = write_read(Some(&dir), false).expect("write");
        assert!(ok.ends_with(FILE), "{ok}");
        assert!(!dir.join(FILE).exists(), "removed without --keep");
        let kept = write_read(Some(&dir), true).expect("write");
        assert!(kept.ends_with("(kept)"), "{kept}");
        assert_eq!(std::fs::read(dir.join(FILE)).expect("read"), CONTENT);
        assert!(write_read(None, false).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
