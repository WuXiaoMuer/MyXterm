//! File names chosen by the remote end are untrusted: a name becomes one plain file name inside the destination
//! folder, or nothing.

/// Longest name kept, in bytes: leaves room for " (999)" and for the temporary name around it within 255 bytes.
pub const MAX_NAME: usize = 200;

/// Characters never kept: controls, zero-width characters and bidirectional overrides (a name like
/// `gpj.exe` shown as `exe.jpg`).
pub(crate) fn hidden(ch: char) -> bool {
    ch.is_control()
        || matches!(ch, '\u{200B}'..='\u{200F}' | '\u{2028}'..='\u{202E}' | '\u{2060}'..='\u{2064}'
            | '\u{2066}'..='\u{2069}' | '\u{FEFF}' | '\u{061C}')
}

/// Names Windows reserves for devices, with any extension.
fn reserved(stem: &str) -> bool {
    let s = stem.to_ascii_uppercase();
    matches!(
        s.as_str(),
        "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
    ) || ((s.starts_with("COM") || s.starts_with("LPT"))
        && s.len() == 4
        && s.as_bytes()[3].is_ascii_digit())
}

/// The local file name for a name the remote end sent: the last path component only, without controls, bidi or
/// zero-width characters, Windows-invalid characters replaced, no leading dot (hidden file), no trailing dot or space,
/// no device name, at most [`MAX_NAME`] bytes (the extension kept). Never empty, never `.` or `..`.
pub fn sanitize(raw: &[u8]) -> String {
    let text = String::from_utf8_lossy(raw);
    let base = text.rsplit(['/', '\\']).next().unwrap_or("");
    let mut name: String = base
        .chars()
        .filter(|c| !hidden(*c))
        .map(|c| match c {
            '<' | '>' | ':' | '"' | '|' | '?' | '*' => '_',
            c => c,
        })
        .collect();
    // Each rule can undo another one (cutting a long name can leave a trailing dot or space, or uncover a device
    // name; marking a device name adds a byte): repeat until nothing changes (BUG-013). Every pass shortens the name
    // or makes a one-time replacement, so this ends after a few passes; the bound is a backstop.
    for _ in 0..8 {
        let next = tidy(&name);
        if next == name {
            return name;
        }
        name = next;
    }
    "download".into()
}

/// One pass of the rules of [`sanitize`] over a name that is already a single component without hidden or invalid
/// characters.
fn tidy(name: &str) -> String {
    let mut name = name
        .trim_end_matches(['.', ' '])
        .trim_start_matches(' ')
        .to_string();
    if name.starts_with('.') {
        name.replace_range(..1, "_");
    }
    if name.is_empty() {
        name = "download".into();
    }
    let stem = name.split('.').next().unwrap_or("");
    if reserved(stem.trim_end()) {
        name.insert(0, '_');
    }
    truncate(&name, MAX_NAME)
}

/// Shortens `name` to `max` bytes on a character boundary, keeping a short extension.
fn truncate(name: &str, max: usize) -> String {
    if name.len() <= max {
        return name.to_string();
    }
    let ext = name
        .rfind('.')
        .filter(|&i| i > 0 && name.len() - i <= 16)
        .map(|i| &name[i..])
        .unwrap_or("");
    let mut cut = max - ext.len();
    while !name.is_char_boundary(cut) {
        cut -= 1;
    }
    format!("{}{ext}", &name[..cut])
}

/// The `n`-th alternative for `name`: `report (1).txt`, `report (2).txt`, …
pub fn numbered(name: &str, n: u32) -> String {
    if n == 0 {
        return name.to_string();
    }
    match name.rfind('.').filter(|&i| i > 0) {
        Some(i) => format!("{} ({n}){}", &name[..i], &name[i..]),
        None => format!("{name} ({n})"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths_and_traversal_become_a_plain_name() {
        assert_eq!(sanitize(b"../../etc/passwd"), "passwd");
        assert_eq!(sanitize(b"C:\\Windows\\system32\\evil.dll"), "evil.dll");
        assert_eq!(sanitize(b".."), "download");
        assert_eq!(sanitize(b"."), "download");
        assert_eq!(sanitize(b"dir/"), "download");
        assert_eq!(sanitize(b""), "download");
        assert_eq!(sanitize(b"a/.."), "download");
    }

    #[test]
    fn hostile_characters_are_removed_or_replaced() {
        assert_eq!(sanitize(b"evil\x1b[31m.txt"), "evil[31m.txt");
        assert_eq!(sanitize("gpj\u{202E}exe.scr".as_bytes()), "gpjexe.scr");
        assert_eq!(sanitize(b"a<b>c:d|e?f*g\"h"), "a_b_c_d_e_f_g_h");
        assert_eq!(sanitize(b"\xff\xfename"), "\u{FFFD}\u{FFFD}name");
        assert_eq!(sanitize(b".bashrc"), "_bashrc");
        assert_eq!(sanitize(b"trailing. . "), "trailing");
        assert_eq!(sanitize(b"zero\x00width"), "zerowidth");
    }

    #[test]
    fn windows_device_names_are_defused() {
        assert_eq!(sanitize(b"CON"), "_CON");
        assert_eq!(sanitize(b"nul.txt"), "_nul.txt");
        assert_eq!(sanitize(b"com1.log"), "_com1.log");
        assert_eq!(sanitize(b"LPT9"), "_LPT9");
        assert_eq!(sanitize(b"console.txt"), "console.txt");
        assert_eq!(sanitize(b"com10"), "com10");
    }

    /// BUG-013 (found by the `name` fuzz target): cutting a long name could leave a trailing dot or space, or a
    /// device name, which Windows then changes or refuses.
    #[test]
    fn a_cut_long_name_still_follows_every_rule() {
        let ends_at_the_cut =
            |tail: &str| format!("{}{tail}{}", "a".repeat(MAX_NAME - 1), "b".repeat(40));
        for raw in [
            ends_at_the_cut("."),
            ends_at_the_cut(" "),
            format!("{}. . . {}", "a".repeat(MAX_NAME - 6), "b".repeat(40)),
            format!("COM1{}x", " ".repeat(MAX_NAME + 50)),
            format!("nul{}x", ".".repeat(MAX_NAME + 50)),
            format!("CON.{}", "x".repeat(MAX_NAME + 50)),
            format!(".{}", ".".repeat(MAX_NAME + 50)),
        ] {
            let s = sanitize(raw.as_bytes());
            assert!(!s.is_empty() && s.len() <= MAX_NAME, "{s:?}");
            assert!(!s.ends_with('.') && !s.ends_with(' '), "{s:?}");
            assert!(!s.starts_with('.') && !s.starts_with(' '), "{s:?}");
            let stem = s.split('.').next().unwrap_or("");
            assert!(!reserved(stem.trim_end()), "{s:?}");
            assert_eq!(
                sanitize(s.as_bytes()),
                s,
                "sanitizing again changes nothing"
            );
        }
        assert_eq!(
            sanitize(format!("COM1{}x", " ".repeat(300)).as_bytes()),
            "_COM1"
        );
    }

    #[test]
    fn long_names_keep_their_extension_and_char_boundaries() {
        let long = format!("{}.tar.gz", "é".repeat(300));
        let s = sanitize(long.as_bytes());
        assert!(s.len() <= MAX_NAME && s.ends_with(".gz"), "{s}");
        assert!(s.starts_with('é'));
    }

    #[test]
    fn numbered_alternatives() {
        assert_eq!(numbered("a.txt", 0), "a.txt");
        assert_eq!(numbered("a.txt", 2), "a (2).txt");
        assert_eq!(numbered("Makefile", 1), "Makefile (1)");
        assert_eq!(numbered("_bashrc", 1), "_bashrc (1)");
    }
}
