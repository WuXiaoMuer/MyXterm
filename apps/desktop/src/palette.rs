//! The command list shared by the main menu (☰) and the command palette, and the palette's fuzzy matcher.
//! One list, so the menu and the palette can never disagree about what exists or which shortcut it has.

use crate::platform::key;
use crate::*;

pub struct Cmd {
    pub id: &'static str,
    pub section: &'static str,
    pub icon: &'static str,
    pub label: &'static str,
    /// Shortcut text for this platform ("" when none).
    pub shortcut: &'static str,
    pub action: fn() -> Box<dyn gpui::Action>,
}

/// Every app command, in menu order.
pub fn commands() -> Vec<Cmd> {
    macro_rules! c {
        ($id:literal, $sec:literal, $icon:literal, $label:literal, $short:expr, $action:expr) => {
            Cmd {
                id: $id,
                section: $sec,
                icon: $icon,
                label: $label,
                shortcut: $short,
                action: || Box::new($action),
            }
        };
    }
    vec![
        c!(
            "a-new",
            "SESSIONS",
            "plus",
            "New session…",
            key("⌘N", "Ctrl+Shift+N"),
            NewSession
        ),
        c!(
            "a-connect",
            "SESSIONS",
            "bolt",
            "Quick connect…",
            key("⌘K", "Ctrl+Shift+K"),
            QuickConnect
        ),
        c!(
            "a-local",
            "SESSIONS",
            "terminal",
            "New local terminal",
            key("⌘T", "Ctrl+Shift+T"),
            NewTab
        ),
        c!(
            "a-hosts",
            "SESSIONS",
            "home",
            "Hosts",
            key("⌘⇧H", "Ctrl+Shift+H"),
            ShowHosts
        ),
        c!(
            "a-edit",
            "SESSIONS",
            "gear",
            "Edit selected session…",
            key("⌘E", "Ctrl+Shift+E"),
            EditSession
        ),
        c!(
            "a-dup",
            "SESSIONS",
            "copy",
            "Duplicate selected session",
            "",
            DuplicateSession
        ),
        c!(
            "a-actions",
            "SESSIONS",
            "list",
            "Session actions…",
            "⇧F10",
            SessionActions
        ),
        c!(
            "a-split-r",
            "SPLIT VIEW",
            "split-right",
            "Split right",
            key("⌘D", "Alt+Shift+="),
            SplitRight
        ),
        c!(
            "a-split-d",
            "SPLIT VIEW",
            "split-down",
            "Split down",
            key("⌘⇧D", "Alt+Shift+-"),
            SplitDown
        ),
        c!(
            "a-layout",
            "SPLIT VIEW",
            "grid",
            "Change split layout",
            "",
            CycleLayout
        ),
        c!(
            "a-next",
            "SPLIT VIEW",
            "chevron-right",
            "Next pane",
            key("⌘]", "Alt+]"),
            NextPane
        ),
        c!(
            "a-prev",
            "SPLIT VIEW",
            "chevron-left",
            "Previous pane",
            key("⌘[", "Alt+["),
            PrevPane
        ),
        c!(
            "a-multi",
            "SPLIT VIEW",
            "multi-input",
            "Multi-input (all panes)",
            key("⌘⌥I", "Ctrl+Shift+I"),
            ToggleMultiInput
        ),
        c!(
            "a-find",
            "VIEW",
            "search",
            "Find in scrollback",
            key("⌘F", "Ctrl+Shift+F"),
            Find
        ),
        c!(
            "a-files",
            "VIEW",
            "panel-right",
            "Files panel",
            key("⌘⇧L", "Ctrl+Shift+L"),
            ToggleFiles
        ),
        c!(
            "a-sidebar",
            "VIEW",
            "sidebar",
            "Sessions sidebar",
            key("⌘B", "Ctrl+Shift+B"),
            ToggleSidebar
        ),
        c!(
            "a-zoom-in",
            "VIEW",
            "plus",
            "Zoom in",
            key("⌘=", "Ctrl+="),
            ZoomIn
        ),
        c!(
            "a-zoom-out",
            "VIEW",
            "minus",
            "Zoom out",
            key("⌘-", "Ctrl+-"),
            ZoomOut
        ),
        c!(
            "a-zoom-0",
            "VIEW",
            "refresh",
            "Actual size",
            key("⌘0", "Ctrl+0"),
            ZoomReset
        ),
        c!(
            "a-clear",
            "VIEW",
            "refresh",
            "Clear scrollback",
            key("⌘⇧K", "Ctrl+Alt+K"),
            ClearScrollback
        ),
        c!(
            "a-creds",
            "TOOLS",
            "key",
            "Credentials",
            "",
            OpenCredentials
        ),
        c!(
            "a-tunnels",
            "TOOLS",
            "link",
            "Tunnels (port forwarding)",
            "",
            OpenTunnels
        ),
        c!(
            "a-nettools",
            "TOOLS",
            "globe",
            "Network tools (ping, ports, DNS, traceroute, WoL)",
            "",
            OpenNetTools
        ),
        c!(
            "a-theme-system",
            "VIEW",
            "eye",
            "Theme: follow system",
            "",
            ThemeSystem
        ),
        c!("a-theme-dark", "VIEW", "eye", "Theme: dark", "", ThemeDark),
        c!(
            "a-theme-light",
            "VIEW",
            "eye",
            "Theme: light",
            "",
            ThemeLight
        ),
        c!(
            "a-theme-hc",
            "VIEW",
            "eye",
            "Theme: high contrast",
            "",
            ThemeHighContrast
        ),
        c!(
            "a-imp-moba",
            "TOOLS",
            "import",
            "Import MobaXterm sessions…",
            "",
            ImportMobaXterm
        ),
        c!(
            "a-imp-putty",
            "TOOLS",
            "import",
            "Import PuTTY sessions…",
            "",
            ImportPutty
        ),
        c!(
            "a-imp-crt",
            "TOOLS",
            "import",
            "Import SecureCRT sessions…",
            "",
            ImportSecureCrt
        ),
        c!(
            "a-close",
            "WINDOW",
            "close",
            "Close tab or pane",
            key("⌘W", "Ctrl+Shift+W"),
            CloseTab
        ),
        c!(
            "a-next-tab",
            "WINDOW",
            "chevron-right",
            "Next tab",
            key("⌘⇧]", "Ctrl+PageDown"),
            NextTab
        ),
        c!("a-about", "HELP", "info", "About MyXterm", "", OpenAbout),
    ]
}

/// Fuzzy score of `query` against `text` (higher is better), or `None` when some query word does not match.
/// Each space-separated word must appear as an ordered subsequence; contiguous runs and word starts score higher.
pub fn fuzzy_score(query: &str, text: &str) -> Option<i32> {
    let hay: Vec<char> = text.to_lowercase().chars().collect();
    let mut total = 0;
    for word in query.to_lowercase().split_whitespace() {
        let mut score = 0;
        let mut pos = 0usize;
        let mut prev: Option<usize> = None;
        for qc in word.chars() {
            let i = (pos..hay.len()).find(|&i| hay[i] == qc)?;
            score += 1;
            if prev == Some(i.wrapping_sub(1)) {
                score += 3; // contiguous
            }
            if i == 0 || !hay[i - 1].is_alphanumeric() {
                score += 5; // start of a word
            }
            prev = Some(i);
            pos = i + 1;
        }
        total += score;
    }
    Some(total - (hay.len() as i32 / 8))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fuzzy_matches_words_in_order_and_prefers_word_starts() {
        assert!(fuzzy_score("spl dn", "Split down").is_some());
        assert!(fuzzy_score("sd", "Split down").is_some());
        assert!(fuzzy_score("zz", "Split down").is_none());
        assert!(
            fuzzy_score("down split", "Split down").is_some(),
            "words match independently"
        );
        let start = fuzzy_score("cred", "Credentials").unwrap_or(0);
        let middle = fuzzy_score("cred", "Secret credentials store").unwrap_or(0);
        assert!(start > middle, "{start} vs {middle}");
        assert_eq!(fuzzy_score("", "anything").map(|s| s >= -100), Some(true));
    }

    #[test]
    fn every_tool_tab_is_reachable_without_a_native_menu_bar() {
        // Windows/Linux have no native menu bar: the ☰ menu and the palette are the only way in (Fable R2 F2.1).
        let ids: Vec<&str> = commands().iter().map(|c| c.id).collect();
        for id in [
            "a-creds",
            "a-tunnels",
            "a-nettools",
            "a-new",
            "a-connect",
            "a-split-r",
            "a-multi",
            "a-about",
        ] {
            assert!(ids.contains(&id), "{id} missing from the command list");
        }
    }

    #[test]
    fn command_ids_are_unique_and_every_command_builds_its_action() {
        let cmds = commands();
        let mut ids: Vec<_> = cmds.iter().map(|c| c.id).collect();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), cmds.len());
        for c in &cmds {
            let _ = (c.action)();
            assert!(!c.label.is_empty());
            if !crate::platform::IS_MAC {
                assert!(!c.shortcut.contains('⌘'), "{}", c.id);
            }
        }
    }
}
