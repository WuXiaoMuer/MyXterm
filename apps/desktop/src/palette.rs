//! The command list shared by the command bar, the menus (in-window and macOS) and the command palette, and the
//! palette's fuzzy matcher. One list, so they can never disagree about what exists or which shortcut it has.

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

/// The in-window menus (Windows/Linux) and the native macOS menus, in menu-bar order (Fable DES-006).
pub const MENUS: [&str; 6] = ["Session", "Edit", "View", "Pane", "Tools", "Help"];

/// Every app command, grouped by `section` (one of [`MENUS`]) in menu order. The command bar, the menus, the macOS
/// menu bar and the palette are all built from this one list.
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
            "Session",
            "plus",
            "New session…",
            key("⌘N", "Ctrl+Shift+N"),
            NewSession
        ),
        c!(
            "a-connect",
            "Session",
            "bolt",
            "Quick connect…",
            key("⌘K", "Ctrl+Shift+K"),
            QuickConnect
        ),
        c!(
            "a-local",
            "Session",
            "terminal",
            "New local terminal",
            key("⌘T", "Ctrl+Shift+T"),
            NewTab
        ),
        c!(
            "a-hosts",
            "Session",
            "home",
            "Hosts",
            key("⌘⇧H", "Ctrl+Shift+H"),
            ShowHosts
        ),
        c!(
            "a-edit",
            "Session",
            "gear",
            "Edit selected session…",
            key("⌘E", "Ctrl+Shift+E"),
            EditSession
        ),
        c!(
            "a-dup",
            "Session",
            "copy",
            "Duplicate selected session",
            "",
            DuplicateSession
        ),
        c!(
            "a-actions",
            "Session",
            "list",
            "Session actions…",
            "⇧F10",
            SessionActions
        ),
        c!(
            "a-imp-moba",
            "Session",
            "import",
            "Import from MobaXterm…",
            "",
            ImportMobaXterm
        ),
        c!(
            "a-imp-putty",
            "Session",
            "import",
            "Import from PuTTY…",
            "",
            ImportPutty
        ),
        c!(
            "a-imp-crt",
            "Session",
            "import",
            "Import from SecureCRT…",
            "",
            ImportSecureCrt
        ),
        c!(
            "a-reconnect",
            "Session",
            "refresh",
            "Reconnect dropped in tab",
            "",
            ReconnectDropped
        ),
        c!(
            "a-close",
            "Session",
            "close",
            "Close tab or pane",
            key("⌘W", "Ctrl+Shift+W"),
            CloseTab
        ),
        c!(
            "a-copy",
            "Edit",
            "copy",
            "Copy",
            key("⌘C", "Ctrl+Shift+C"),
            Copy
        ),
        c!(
            "a-paste",
            "Edit",
            "file",
            "Paste",
            key("⌘V", "Ctrl+Shift+V"),
            Paste
        ),
        c!(
            "a-find",
            "Edit",
            "search",
            "Find in scrollback",
            key("⌘F", "Ctrl+Shift+F"),
            Find
        ),
        c!(
            "a-clear",
            "Edit",
            "refresh",
            "Clear scrollback",
            key("⌘⇧K", "Ctrl+Alt+K"),
            ClearScrollback
        ),
        c!(
            "a-palette",
            "Edit",
            "search",
            "Command palette…",
            key("⌘⇧P", "Ctrl+Shift+P"),
            OpenPalette
        ),
        c!(
            "a-sidebar",
            "View",
            "sidebar",
            "Sessions sidebar",
            key("⌘B", "Ctrl+Shift+B"),
            ToggleSidebar
        ),
        c!(
            "a-files",
            "View",
            "panel-right",
            "Files panel",
            key("⌘⇧L", "Ctrl+Shift+L"),
            ToggleFiles
        ),
        c!(
            "a-files-auto",
            "View",
            "panel-right",
            "Open Files automatically",
            "",
            ToggleFilesAuto
        ),
        c!(
            "a-bar-pin",
            "View",
            "pin",
            "Pin or unpin command bar",
            "",
            ToggleCommandBar
        ),
        c!(
            "a-bar-labels",
            "View",
            "list",
            "Command bar labels",
            "",
            ToggleCommandBarLabels
        ),
        c!(
            "a-zoom-in",
            "View",
            "plus",
            "Zoom in",
            key("⌘=", "Ctrl+="),
            ZoomIn
        ),
        c!(
            "a-zoom-out",
            "View",
            "minus",
            "Zoom out",
            key("⌘-", "Ctrl+-"),
            ZoomOut
        ),
        c!(
            "a-zoom-0",
            "View",
            "refresh",
            "Actual size",
            key("⌘0", "Ctrl+0"),
            ZoomReset
        ),
        c!(
            "a-theme-system",
            "View",
            "eye",
            "Theme: follow system",
            "",
            ThemeSystem
        ),
        c!("a-theme-dark", "View", "eye", "Theme: dark", "", ThemeDark),
        c!(
            "a-theme-light",
            "View",
            "eye",
            "Theme: light",
            "",
            ThemeLight
        ),
        c!(
            "a-theme-hc",
            "View",
            "eye",
            "Theme: high contrast",
            "",
            ThemeHighContrast
        ),
        c!(
            "a-split-r",
            "Pane",
            "split-right",
            "Split right",
            key("⌘D", "Alt+Shift+="),
            SplitRight
        ),
        c!(
            "a-split-d",
            "Pane",
            "split-down",
            "Split down",
            key("⌘⇧D", "Alt+Shift+-"),
            SplitDown
        ),
        c!(
            "a-layout",
            "Pane",
            "grid",
            "Change split layout",
            "",
            CycleLayout
        ),
        c!(
            "a-next",
            "Pane",
            "chevron-right",
            "Next pane",
            key("⌘]", "Alt+]"),
            NextPane
        ),
        c!(
            "a-prev",
            "Pane",
            "chevron-left",
            "Previous pane",
            key("⌘[", "Alt+["),
            PrevPane
        ),
        c!(
            "a-multi",
            "Pane",
            "multi-input",
            "Multi-input",
            key("⌘⌥I", "Ctrl+Shift+I"),
            ToggleMultiInput
        ),
        // TERM-014: per pane; the strip shows LOG while it runs.
        c!(
            "a-log",
            "Pane",
            "file",
            "Start or stop logging",
            "",
            ToggleLogging
        ),
        c!(
            "a-next-tab",
            "Pane",
            "chevron-right",
            "Next tab",
            key("⌘⇧]", "Ctrl+PageDown"),
            NextTab
        ),
        c!(
            "a-prev-tab",
            "Pane",
            "chevron-left",
            "Previous tab",
            key("⌘⇧[", "Ctrl+PgUp"),
            PrevTab
        ),
        c!(
            "a-creds",
            "Tools",
            "key",
            "Credentials",
            "",
            OpenCredentials
        ),
        c!("a-tunnels", "Tools", "link", "Tunnels", "", OpenTunnels),
        c!(
            "a-nettools",
            "Tools",
            "globe",
            "Network tools",
            "",
            OpenNetTools
        ),
        c!(
            "a-settings",
            "Tools",
            "gear",
            "Settings…",
            key("⌘,", "Ctrl+Shift+,"),
            OpenSettings
        ),
        // SFTP-005: the Session menu is at its 12-row cap, so this lives in Tools (and the palette, the dock header).
        c!(
            "a-commander",
            "Tools",
            "columns",
            "Open in Commander",
            "",
            OpenCommander
        ),
        c!("a-about", "Help", "info", "About MyXterm", "", OpenAbout),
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
            "a-commander",
            "a-new",
            "a-connect",
            "a-split-r",
            "a-multi",
            "a-about",
            "a-reconnect",
        ] {
            assert!(ids.contains(&id), "{id} missing from the command list");
        }
    }

    /// TERM-014: Start or stop logging is in the Pane menu (and so in the palette and the macOS menu bar).
    #[test]
    fn logging_is_a_pane_command() {
        let cmds = commands();
        let log = cmds.iter().find(|c| c.id == "a-log").expect("a-log");
        assert_eq!(log.section, "Pane");
        assert!(fuzzy_score("log", log.label).is_some());
        assert!(fuzzy_score("stop logging", log.label).is_some());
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

    /// Fable DES-006: short menus that never scroll, every command in exactly one of them, in menu order.
    #[test]
    fn menus_are_short_contiguous_and_cover_every_command() {
        let cmds = commands();
        let mut seen = Vec::new();
        for c in &cmds {
            assert!(
                MENUS.contains(&c.section),
                "{} is in unknown menu {}",
                c.id,
                c.section
            );
            if seen.last() != Some(&c.section) {
                assert!(!seen.contains(&c.section), "{} is split in two", c.section);
                seen.push(c.section);
            }
        }
        assert_eq!(
            seen,
            MENUS.to_vec(),
            "every menu has commands, in menu-bar order"
        );
        for m in MENUS {
            let n = cmds.iter().filter(|c| c.section == m).count();
            assert!(n <= 12, "{m} has {n} rows: menus must not scroll");
        }
        for c in &cmds {
            assert!(
                c.label.chars().count() <= 28,
                "{}: label too long for a menu row",
                c.id
            );
        }
    }
}
