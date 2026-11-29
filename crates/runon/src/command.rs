//! Making the exact command bytes visible before anything runs (SAFE-101 rules, as in the terminal paste guard): a
//! trailing newline, control characters, zero-width and bidirectional characters, and non-ASCII look-alikes.

/// Longest command accepted (one exec request; servers limit it too).
pub const MAX_COMMAND_BYTES: usize = 16 * 1024;

/// What the Preview says about the command.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct CommandCheck {
    pub bytes: usize,
    /// Lines, not counting a trailing newline.
    pub lines: usize,
    pub trailing_newline: bool,
    /// Control characters other than tab and newline, zero-width and bidirectional characters (SAFE-101).
    pub hidden: usize,
    /// Non-ASCII characters (look-alike quotes, dashes and letters; shown, not refused).
    pub non_ascii: usize,
    /// Why the command can't be sent at all.
    pub refused: Option<&'static str>,
}

/// SAFE-101 hidden characters: C0/C1 controls except tab and newline (CR included: it can hide text on a terminal),
/// zero-width characters and bidirectional overrides and isolates.
pub fn is_hidden(ch: char) -> bool {
    (ch.is_control() && !matches!(ch, '\t' | '\n'))
        || matches!(ch, '\u{200B}'..='\u{200F}' | '\u{2060}' | '\u{FEFF}' | '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}' | '\u{2028}' | '\u{2029}' | '\u{061C}' | '\u{180E}' | '\u{E0000}'..='\u{E007F}')
}

pub fn check_command(cmd: &str) -> CommandCheck {
    let body = cmd.trim_end_matches('\n');
    let refused = if cmd.trim().is_empty() {
        Some("Type a command.")
    } else if cmd.contains('\0') {
        Some("The command contains a NUL byte, which can't be sent.")
    } else if cmd.len() > MAX_COMMAND_BYTES {
        Some("The command is longer than 16 KiB.")
    } else {
        None
    };
    CommandCheck {
        bytes: cmd.len(),
        lines: if body.is_empty() {
            0
        } else {
            body.split('\n').count()
        },
        trailing_newline: cmd.ends_with('\n'),
        hidden: cmd.chars().filter(|c| is_hidden(*c)).count(),
        non_ascii: cmd
            .chars()
            .filter(|c| !c.is_ascii() && !is_hidden(*c))
            .count(),
        refused,
    }
}

/// Text with every hidden character and every non-ASCII character made visible: controls as `⟨ESC⟩`, `⟨CR⟩`,
/// `⟨0x07⟩`, other invisible and non-ASCII characters as `⟨U+201C “⟩` (the character itself after its code, unless it
/// is invisible). Newlines and tabs stay.
pub fn visible_command(cmd: &str) -> String {
    let mut out = String::with_capacity(cmd.len());
    for ch in cmd.chars() {
        match ch {
            '\n' | '\t' => out.push(ch),
            '\r' => out.push_str("\u{27E8}CR\u{27E9}"),
            '\u{1b}' => out.push_str("\u{27E8}ESC\u{27E9}"),
            c if c.is_control() => out.push_str(&format!("\u{27E8}0x{:02X}\u{27E9}", c as u32)),
            c if is_hidden(c) => out.push_str(&format!("\u{27E8}U+{:04X}\u{27E9}", c as u32)),
            c if !c.is_ascii() => out.push_str(&format!("\u{27E8}U+{:04X} {c}\u{27E9}", c as u32)),
            c => out.push(c),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hidden_and_look_alike_characters_are_counted_and_shown() {
        let c = check_command("echo \u{201C}hi\u{201D}\u{202E} \x1b[2J\n");
        assert!(c.trailing_newline);
        assert_eq!(c.lines, 1);
        assert_eq!(c.hidden, 2, "bidi override and ESC");
        assert_eq!(c.non_ascii, 2, "two curly quotes");
        assert_eq!(c.refused, None);
        let v = visible_command("rm\u{200B} -rf\r\x1b\x07 \u{2014}x");
        assert_eq!(
            v,
            "rm\u{27E8}U+200B\u{27E9} -rf\u{27E8}CR\u{27E9}\u{27E8}ESC\u{27E9}\u{27E8}0x07\u{27E9} \u{27E8}U+2014 \u{2014}\u{27E9}x"
        );
    }

    #[test]
    fn empty_nul_and_huge_commands_are_refused() {
        assert!(check_command("  \n").refused.is_some());
        assert!(check_command("a\0b").refused.is_some());
        assert!(
            check_command(&"x".repeat(MAX_COMMAND_BYTES + 1))
                .refused
                .is_some()
        );
        let c = check_command("a\nb\nc");
        assert_eq!((c.lines, c.trailing_newline, c.hidden), (3, false, 0));
    }
}
