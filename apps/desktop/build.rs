//! Windows only: embeds the app icon and the version resource (Explorer › Properties › Details) into myxterm.exe.
//! The version comes from `MYXTERM_VERSION` (set by the release workflow from the tag), else the crate version.
//! The icon, packaging/windows/myxterm.ico, is written by packaging/icon/build.sh (docs/design/APP_ICON.md).

fn main() {
    println!("cargo:rerun-if-env-changed=MYXTERM_VERSION");
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=../../packaging/windows/myxterm.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let version = std::env::var("MYXTERM_VERSION")
        .ok()
        .filter(|v| !v.is_empty())
        .unwrap_or_else(|| std::env::var("CARGO_PKG_VERSION").expect("cargo sets it"));
    let [major, minor, patch] = numeric_version(&version);
    let manifest =
        std::path::PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").expect("cargo sets it"));
    // Not canonicalized: on Windows that gives a `\\?\` path, which rc.exe does not take.
    let icon = manifest
        .join("..")
        .join("..")
        .join("packaging")
        .join("windows")
        .join("myxterm.ico");
    // rc.exe string literals: backslashes doubled, quotes doubled.
    let rc_str = |s: &str| s.replace('\\', "\\\\").replace('"', "\"\"");
    // The version resource stays in the neutral language block (040904B0, en-US) although the app's UI ships in
    // 8 languages: every string here is a product name, a file name or a licence line, none of which is
    // translated anywhere, and a single block keeps Explorer's Properties > Details correct on every Windows.
    // The UI language is chosen at run time (crates/i18n), not by this resource.
    let rc = format!(
        r#"#pragma code_page(65001)
1 ICON "{icon}"
1 VERSIONINFO
FILEVERSION {major},{minor},{patch},0
PRODUCTVERSION {major},{minor},{patch},0
FILEOS 0x40004
FILETYPE 0x1
BEGIN
  BLOCK "StringFileInfo"
  BEGIN
    BLOCK "040904B0"
    BEGIN
      VALUE "CompanyName", "Pavel Stegnii"
      VALUE "FileDescription", "MyXterm"
      VALUE "FileVersion", "{version}"
      VALUE "InternalName", "myxterm"
      VALUE "LegalCopyright", "(c) 2026 Pavel Stegnii and MyXterm contributors. Apache-2.0."
      VALUE "OriginalFilename", "myxterm.exe"
      VALUE "ProductName", "MyXterm"
      VALUE "ProductVersion", "{version}"
    END
  END
  BLOCK "VarFileInfo"
  BEGIN
    VALUE "Translation", 0x409, 1200
  END
END
"#,
        icon = rc_str(&icon.display().to_string()),
        version = rc_str(&version),
    );
    let out = std::path::PathBuf::from(std::env::var("OUT_DIR").expect("cargo sets it"))
        .join("myxterm.rc");
    std::fs::write(&out, rc).expect("write myxterm.rc");
    embed_resource::compile(&out, embed_resource::NONE)
        .manifest_optional()
        .expect("compile the Windows resource (rc.exe from the Windows SDK)");
}

/// `0.4.0`, `0.4.0-rc.1`, `0.0.0-dev+abc1234` → `[0, 4, 0]` (a part that isn't a 16-bit number becomes 0).
fn numeric_version(v: &str) -> [u16; 3] {
    let core = v.split(['-', '+']).next().unwrap_or("");
    let mut parts = core.split('.').map(|p| p.parse::<u16>().unwrap_or(0));
    [
        parts.next().unwrap_or(0),
        parts.next().unwrap_or(0),
        parts.next().unwrap_or(0),
    ]
}
