//! `cargo xtask bundle-macos [--fast]`: builds the binary and wraps it in `target/<profile>/MyXterm.app`.
//! `release` = shipping build (fat LTO, 1 CGU, ~75 s after any change); `fast` = everyday build (no LTO, 16 CGUs,
//! incremental, ~2 s after a one-file change).
//! Identity values mirror docs/PROJECT_INFO.md. Ad-hoc signed here; release CI re-signs with the Developer ID and
//! notarizes when its secrets exist (scripts/release/macos-sign.sh, docs/release/SIGNING.md).

use std::path::Path;
use std::process::Command;

const BUNDLE_ID: &str = "org.myxterm.MyXterm";

pub fn macos(root: &Path, profile: &str) -> Result<String, String> {
    let version = workspace_version(root)?;
    let commit = Command::new("git")
        .args(["rev-parse", "--short", "HEAD"])
        .current_dir(root)
        .output()
        .ok()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .unwrap_or_else(|| "unknown".into());
    let status = Command::new("cargo")
        .args(["build", "--profile", profile, "-p", "myxterm-desktop"])
        .env("MYXTERM_COMMIT", &commit)
        .current_dir(root)
        .status()
        .map_err(|e| format!("cargo: {e}"))?;
    if !status.success() {
        return Err(format!("{profile} build failed"));
    }
    build_rdp_engine(root, profile)?;
    let out = root.join("target").join(profile);
    let app = out.join("MyXterm.app");
    let macos = app.join("Contents/MacOS");
    let resources = app.join("Contents/Resources");
    if app.exists() {
        std::fs::remove_dir_all(&app).map_err(|e| format!("{}: {e}", app.display()))?;
    }
    std::fs::create_dir_all(&macos).map_err(|e| e.to_string())?;
    std::fs::create_dir_all(&resources).map_err(|e| e.to_string())?;
    std::fs::copy(out.join("myxterm"), macos.join("MyXterm"))
        .map_err(|e| format!("copy binary: {e}"))?;
    // The RDP helper sits next to the app's executable, where the app looks for it (PROTO-003).
    std::fs::copy(
        out.join("myxterm-rdp-engine"),
        macos.join("myxterm-rdp-engine"),
    )
    .map_err(|e| format!("copy RDP engine: {e}"))?;
    for doc in ["LICENSE", "NOTICE", "THIRD_PARTY_LICENSES.md"] {
        let _ = std::fs::copy(root.join(doc), resources.join(doc));
    }
    std::fs::write(
        app.join("Contents/Info.plist"),
        info_plist(&version, &commit),
    )
    .map_err(|e| e.to_string())?;
    // MYXTERM_SKIP_ADHOC_SIGN=1: release CI signs with the Developer ID right after this (it would re-sign with
    // --force anyway; skipping just avoids a signature that is thrown away).
    if std::env::var("MYXTERM_SKIP_ADHOC_SIGN").is_ok_and(|v| v == "1") {
        return Ok(format!(
            "built {} ({version}, {commit}, {profile}); NOT signed (MYXTERM_SKIP_ADHOC_SIGN=1: Developer ID signing follows)",
            app.display()
        ));
    }
    adhoc_sign(&app, &macos.join("myxterm-rdp-engine"))?;
    Ok(format!(
        "built {} ({version}, {commit}, {profile}); ad-hoc signed, not notarized",
        app.display()
    ))
}

/// Ad-hoc signs the bundle (the fallback when no Developer ID is configured) and checks the result. Without it only the linker's signature on
/// the executable exists, the resources are not sealed, and macOS calls a downloaded (quarantined) copy "damaged"
/// with no Open Anyway (seen 2026-11-30 on a second Mac). Ad-hoc signed, Gatekeeper shows its normal "can't be
/// verified" prompt and Privacy & Security offers Open Anyway. Nested code first, then the bundle (no `--deep`).
fn adhoc_sign(app: &Path, helper: &Path) -> Result<(), String> {
    let run = |args: &[&std::ffi::OsStr]| -> Result<(), String> {
        let status = Command::new("codesign")
            .args(args)
            .status()
            .map_err(|e| format!("codesign: {e}"))?;
        if status.success() {
            Ok(())
        } else {
            Err(format!("codesign {args:?} failed"))
        }
    };
    use std::ffi::OsStr;
    run(&[
        OsStr::new("--force"),
        OsStr::new("--sign"),
        OsStr::new("-"),
        helper.as_os_str(),
    ])?;
    run(&[
        OsStr::new("--force"),
        OsStr::new("--sign"),
        OsStr::new("-"),
        app.as_os_str(),
    ])?;
    run(&[
        OsStr::new("--verify"),
        OsStr::new("--deep"),
        OsStr::new("--strict"),
        OsStr::new("--verbose=2"),
        app.as_os_str(),
    ])
}

/// Builds `myxterm-rdp-engine` (its own workspace, RDP_EMBED_R1 B1) into the same `target/<profile>`.
pub fn build_rdp_engine(root: &Path, profile: &str) -> Result<(), String> {
    let status = Command::new("cargo")
        .args([
            "build",
            "--profile",
            profile,
            "--manifest-path",
            "engines/rdp-engine/Cargo.toml",
            "--target-dir",
            "target",
        ])
        .current_dir(root)
        .status()
        .map_err(|e| format!("cargo: {e}"))?;
    if !status.success() {
        return Err(format!("RDP engine {profile} build failed"));
    }
    Ok(())
}

/// `MYXTERM_VERSION` (set by the release workflow from the tag), else the desktop crate's version.
fn workspace_version(root: &Path) -> Result<String, String> {
    if let Ok(v) = std::env::var("MYXTERM_VERSION")
        && !v.is_empty()
    {
        return Ok(v);
    }
    let manifest =
        std::fs::read_to_string(root.join("apps/desktop/Cargo.toml")).map_err(|e| e.to_string())?;
    manifest
        .lines()
        .find_map(|l| {
            l.strip_prefix("version = \"")
                .and_then(|v| v.strip_suffix('"'))
        })
        .map(str::to_string)
        .ok_or_else(|| "no version in apps/desktop/Cargo.toml".into())
}

fn info_plist(version: &str, commit: &str) -> String {
    // CFBundleShortVersionString is "major.minor.patch" only; the full version (pre-release, build) goes in CFBundleVersion.
    let short = version.split(['-', '+']).next().unwrap_or(version);
    let build = if version.contains('+') {
        version.to_string()
    } else {
        format!("{version}+{commit}")
    };
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleName</key><string>MyXterm</string>
  <key>CFBundleDisplayName</key><string>MyXterm</string>
  <key>CFBundleIdentifier</key><string>{BUNDLE_ID}</string>
  <key>CFBundleExecutable</key><string>MyXterm</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>{short}</string>
  <key>CFBundleVersion</key><string>{build}</string>
  <key>LSMinimumSystemVersion</key><string>13.0</string>
  <key>LSApplicationCategoryType</key><string>public.app-category.developer-tools</string>
  <key>NSHighResolutionCapable</key><true/>
  <key>NSSupportsAutomaticGraphicsSwitching</key><true/>
  <key>NSHumanReadableCopyright</key><string>© 2026 Pavel Stegnii and MyXterm contributors. Apache-2.0. Free and open source forever.</string>
</dict>
</plist>
"#
    )
}
