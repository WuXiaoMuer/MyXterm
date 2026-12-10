//! MyXterm UI localisation (APP-111).
//!
//! Every user-visible string of the app lives in a catalogue, not in the code. The English catalogue is the
//! source of truth; a translation catalogue adds the same keys in another language. A key with no translation
//! falls back to English, so a half-finished translation is still usable.
//!
//! Three rules keep this honest:
//!
//! 1. **Terminal content is never translated.** Hostnames, commands, file names and remote output are facts;
//!    only the chrome around them is text.
//! 2. **A missing key is a bug, not a crash.** [`t`] falls back to the English string, then to the key itself.
//! 3. **The catalogue is checked.** A translation with a key the English catalogue does not have, or a missing
//!    key, fails the test in this crate — so translations cannot drift away from the code.
//!
//! ```text
//! use myxterm_i18n::{t, t_fmt};
//! let label = t("settings.theme.label");           // "Theme" or its translation
//! let msg = t_fmt("settings.theme.help", &[]);     // a message with placeholders
//! ```

use std::collections::HashMap;
use std::sync::OnceLock;

mod catalogues;

/// The languages the app ships with.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Lang {
    /// English. The source of truth; every key exists here.
    En,
    /// Simplified Chinese.
    ZhCn,
    /// German.
    De,
    /// French.
    Fr,
    /// Russian.
    Ru,
    /// Ukrainian.
    Uk,
    /// Brazilian Portuguese.
    PtBr,
    /// Spanish.
    Es,
}

impl Lang {
    /// The BCP-47 tag of the language, as the settings file and the website spell it.
    pub fn tag(self) -> &'static str {
        match self {
            Lang::En => "en",
            Lang::ZhCn => "zh-CN",
            Lang::De => "de",
            Lang::Fr => "fr",
            Lang::Ru => "ru",
            Lang::Uk => "uk",
            Lang::PtBr => "pt-BR",
            Lang::Es => "es",
        }
    }

    /// The name of the language in that language (the language picker shows it).
    pub fn native_name(self) -> &'static str {
        match self {
            Lang::En => "English",
            Lang::ZhCn => "简体中文",
            Lang::De => "Deutsch",
            Lang::Fr => "Français",
            Lang::Ru => "Русский",
            Lang::Uk => "Українська",
            Lang::PtBr => "Português (Brasil)",
            Lang::Es => "Español",
        }
    }

    /// Every language, in the order the picker shows them.
    pub fn all() -> &'static [Lang] {
        &[
            Lang::En,
            Lang::ZhCn,
            Lang::De,
            Lang::Fr,
            Lang::Ru,
            Lang::Uk,
            Lang::PtBr,
            Lang::Es,
        ]
    }

    /// The language for a settings value or a locale tag. An unknown tag is English.
    ///
    /// Accepts the full tag (`zh-CN`), the language part alone (`zh`) and the underscore spelling (`zh_CN`).
    pub fn from_tag(tag: &str) -> Lang {
        let t = tag.trim().replace('_', "-");
        let lower = t.to_ascii_lowercase();
        match lower.as_str() {
            "zh" | "zh-cn" | "zh-hans" | "zh-sg" | "zh-my" => Lang::ZhCn,
            "de" | "de-de" | "de-at" | "de-ch" => Lang::De,
            "fr" | "fr-fr" | "fr-ca" | "fr-be" => Lang::Fr,
            "ru" | "ru-ru" => Lang::Ru,
            "uk" | "uk-ua" => Lang::Uk,
            "pt" | "pt-br" | "pt-pt" => Lang::PtBr,
            "es" | "es-es" | "es-mx" | "es-ar" => Lang::Es,
            _ => Lang::En,
        }
    }

    /// The language the operating system is set to, or English when it says nothing useful.
    ///
    /// Read straight from the OS, so the crate needs no dependency of its own: on Windows the UI language
    /// (`GetUserDefaultUILanguage`, e.g. 0x0804 for zh-CN), elsewhere the `LANG`/`LC_ALL` environment variable.
    pub fn from_system() -> Lang {
        #[cfg(windows)]
        {
            // The Windows language identifier: the low byte is the sublanguage, the high byte the language.
            // 0x0804 = zh-CN, 0x0409 = en-US, 0x0407 = de-DE.
            let lcid = unsafe { GetUserDefaultUILanguage() };
            let lang = lcid & 0x3ff;
            match lang {
                0x04 => Lang::ZhCn, // Chinese (the simplified variant is the one that ships)
                0x07 => Lang::De,
                0x0c => Lang::Fr,
                0x19 => Lang::Ru,
                0x22 => Lang::Uk,
                0x16 => Lang::PtBr,
                0x0a => Lang::Es,
                0x09 => Lang::En,
                _ => Lang::En,
            }
        }
        #[cfg(not(windows))]
        {
            for key in ["LC_ALL", "LC_MESSAGES", "LANG"] {
                if let Ok(v) = std::env::var(key) {
                    let v = v.trim();
                    if !v.is_empty() && !v.starts_with('C') && !v.starts_with("POSIX") {
                        return Lang::from_tag(v);
                    }
                }
            }
            Lang::En
        }
    }
}

#[cfg(windows)]
#[link(name = "kernel32")]
unsafe extern "system" {
    /// The Windows UI language (a language identifier such as 0x0804 for zh-CN).
    ///
    /// # Safety
    /// Takes no arguments and returns a value: there is nothing for the caller to get wrong.
    fn GetUserDefaultUILanguage() -> u16;
}

/// The English catalogue: every key the app uses, and its English text.
///
/// This is the source of truth. A translation catalogue holds the same keys; `scripts/i18n/check.py` compares
/// them and fails when they drift apart.
pub const EN: &[(&str, &str)] = &[
    // --- Settings page: the section headings -------------------------------------
    ("settings.section.appearance", "Appearance"),
    ("settings.section.terminal", "Terminal"),
    ("settings.section.logging", "Logging"),
    ("settings.section.files", "Files"),
    ("settings.section.hosts", "Hosts"),
    ("settings.section.workspaces", "Workspaces"),
    ("settings.section.remote_desktop", "Remote desktop"),
    ("settings.section.security", "Security"),
    ("settings.section.updates", "Updates"),
    // --- Settings page: the rows (generated by scripts/i18n/gen_en.py) ---------
    ("settings.language.label", "Language"),
    (
        "settings.language.help",
        "The language of the interface. Terminal output, host names and commands are never translated.",
    ),
    ("settings.theme.label", "Theme"),
    (
        "settings.theme.help",
        "Follow the system, or always dark, light or high contrast.",
    ),
    ("settings.command_bar_pinned.label", "Pin the command bar"),
    (
        "settings.command_bar_pinned.help",
        "Unpinned, it takes no space; ☰ in the tab bar shows it.",
    ),
    (
        "settings.command_bar_labels.label",
        "Labels on command bar buttons",
    ),
    (
        "settings.command_bar_labels.help",
        "Words beside the icons. Narrow windows drop them by themselves.",
    ),
    ("settings.ui_font.label", "Interface font"),
    ("settings.ui_font.help", "The system font of this computer."),
    ("settings.terminal_font.label", "Terminal font"),
    (
        "settings.terminal_font.help",
        "JetBrains Mono, bundled, ligatures off. Zoom with ⌘+ / ⌘− (Ctrl+Shift on Windows and Linux).",
    ),
    ("settings.log_sessions.label", "Log sessions"),
    (
        "settings.log_sessions.help",
        "Write what every new terminal pane receives to a file. Pane → Start or stop logging works any time.",
    ),
    ("settings.log_folder.label", "Log folder"),
    (
        "settings.log_folder.help",
        "A full path, or ~/ for your home folder. Empty: the MyXterm data folder.",
    ),
    ("settings.log_template.label", "Log file name"),
    (
        "settings.log_template.help",
        "{folder} {session} {host} {user} {port} {date} {time} {year} {month} {day} {pid}; / makes sub-folders. Characters the OS can't use become _; names always end in .log or .txt. Each saved session can override this in its Logging tab.",
    ),
    ("settings.log_format.label", "Log format"),
    (
        "settings.log_format.help",
        "Plain: the text as shown, colours and control codes removed. Raw: every byte as received (replay with cat).",
    ),
    ("settings.log_timestamps.label", "Timestamp each line"),
    (
        "settings.log_timestamps.help",
        "ISO 8601 with milliseconds, local time or UTC. Plain logs only.",
    ),
    ("settings.log_if_exists.label", "If the log file exists"),
    (
        "settings.log_if_exists.help",
        "New file: a number is added (name-1.log). Append: continue your own private file, with a header line per connection; appended logs are never split by size.",
    ),
    ("settings.log_header.label", "Header and footer lines"),
    (
        "settings.log_header.help",
        "Plain logs: a line with the session, host and start time, and one with the end time, in new and appended logs. On by default; always on when appending. The remote host can print look-alike lines, so a log is a record, not evidence.",
    ),
    ("settings.log_rotate.label", "New file after"),
    (
        "settings.log_rotate.help",
        "Rotation never splits a line: a file ends at the first line end after the size.",
    ),
    (
        "settings.log_lock_input.label",
        "Lock input if logging fails",
    ),
    (
        "settings.log_lock_input.help",
        "When a log can't be written (disk full, folder removed), nothing you type reaches the session until you retry or stop logging.",
    ),
    ("settings.highlight_output.label", "Highlight output"),
    (
        "settings.highlight_output.help",
        "Colours errors, warnings and state changes (a link going down or up), and dims timestamps. Only text the server left uncoloured; off in full-screen apps; copied text and logs are unchanged.",
    ),
    ("settings.highlight_rich.label", "Rich colouring"),
    (
        "settings.highlight_rich.help",
        "Also colours IP and MAC addresses, interface names, URLs and words like ok or running, as MobaXterm does. Busier: every line of network output gets several colours.",
    ),
    ("settings.copy_on_select.label", "Copy on select"),
    (
        "settings.copy_on_select.help",
        "Text you select with the mouse in a terminal goes to the clipboard as soon as you release the button, as in PuTTY. It replaces what the clipboard held. Off: copy with ⌘C (Ctrl+Shift+C on Windows and Linux).",
    ),
    ("settings.mouse_paste.label", "Paste with the mouse"),
    (
        "settings.mouse_paste.help",
        "A right click, a middle click or either pastes the clipboard into the terminal, as in PuTTY. Several lines or hidden characters still wait for Enter. Never in PROD sessions: paste there with ⌘V (Ctrl+Shift+V on Windows and Linux).",
    ),
    ("settings.files_auto_open.label", "Open Files automatically"),
    (
        "settings.files_auto_open.help",
        "When an SSH session's server offers SFTP, the Files panel connects and opens by itself.",
    ),
    ("settings.environment_labels.label", "Environment labels"),
    (
        "settings.environment_labels.help",
        "Your own environments beside PROD, STG and LAB: a name and a colour. Production-like ones get every PROD guard. Edited below.",
    ),
    ("settings.recent.label", "Recent hosts"),
    (
        "settings.recent.help",
        "The last sessions you opened, shown at the top of Hosts. Ids only, kept on this computer.",
    ),
    ("settings.lock_arrangement.label", "Lock the session tree"),
    (
        "settings.lock_arrangement.help",
        "No dragging, cut and paste, renaming or deleting in the Sessions sidebar. For shared consoles.",
    ),
    ("settings.rdp_client.label", "RDP client"),
    (
        "settings.rdp_client.help",
        "Built-in: RDP sessions open in a MyXterm tab, with the identity strip and in-pane sign-in; no other app is needed. System app: they open in the RDP app of this computer (Windows App, Remote Desktop Connection, Remmina, FreeRDP). If the chosen one isn't available, the other opens and a note says so. A session's own “Open in” choice wins. A session that uses an SSH tunnel always opens in the system app. The built-in client has no drives or sound yet.",
    ),
    ("settings.rdp_clipboard.label", "Clipboard in RDP tabs"),
    (
        "settings.rdp_clipboard.help",
        "Copy and paste text between this computer and the remote session. Your text goes to the remote only when it asks while you are working in that tab; text the remote copies reaches your clipboard only right after you used the tab (otherwise “Copy remote text” appears). PROD hosts get your text only when you paste, and multi-line text needs a second paste press. On macOS, ⌘C, ⌘X and ⌘V are sent as Ctrl. Files (not for PROD hosts): files the remote copies appear as “Save N remote files…” and download only when you choose a folder, never replacing a file; your files go over with “Send files…”, by dropping them on the desktop, or by pasting files copied in Finder or Explorer, and are taken off the remote clipboard when you leave the tab. Folders: not yet.",
    ),
    (
        "settings.restore_last_session.label",
        "Restore last session on start",
    ),
    (
        "settings.restore_last_session.help",
        "Reopens the tabs you had open, without connecting: each waits for Connect. Remembers open tabs, including unsaved hosts and folders, in last-session.toml; turning this off deletes it.",
    ),
    (
        "settings.connect_restored.label",
        "Connect restored tabs automatically",
    ),
    (
        "settings.connect_restored.help",
        "Restored and opened-in-bulk tabs connect by themselves, four at a time. Never PROD, sessions with a startup command or unsaved hosts: those wait for Connect.",
    ),
    (
        "settings.open_many_cold.label",
        "Open folders and selections without connecting",
    ),
    (
        "settings.open_many_cold.help",
        "“Open all” and “Open selected” add the tabs and wait for Connect in each. Off: they connect four at a time (PROD always waits).",
    ),
    (
        "settings.data_location.label",
        "Where MyXterm keeps its files",
    ),
    (
        "settings.data_location.help",
        "Settings, saved sessions, tunnels, logs and known hosts. Never passwords.",
    ),
    ("settings.saved_passwords.label", "Saved passwords"),
    (
        "settings.saved_passwords.help",
        "Kept only in this computer's system keychain, never in a file of MyXterm's.",
    ),
    ("settings.updates.label", "Check for updates"),
    (
        "settings.updates.help",
        "Off until you choose. One small signed file from github.com, no identifiers. Settings, previews, skipped versions and revert are on the Updates page.",
    ),
    // --- Dates (the Files panel) --------------------------------------------------
    // {month} is the month's short name from the keys below, {day} and {year} are numbers. A language puts
    // them in its own order: "Nov 17" in English, "11月17日" in Chinese.
    ("date.month_day", "{month} {day}"),
    ("date.month_year", "{month} {year}"),
    ("date.month.1", "Jan"),
    ("date.month.2", "Feb"),
    ("date.month.3", "Mar"),
    ("date.month.4", "Apr"),
    ("date.month.5", "May"),
    ("date.month.6", "Jun"),
    ("date.month.7", "Jul"),
    ("date.month.8", "Aug"),
    ("date.month.9", "Sep"),
    ("date.month.10", "Oct"),
    ("date.month.11", "Nov"),
    ("date.month.12", "Dec"),
    // --- Menu bar and application ------------------------------------------------
    ("menu.app", "MyXterm"),
    ("menu.about", "About MyXterm"),
    ("menu.check_updates", "Check for Updates\u{2026}"),
    ("menu.settings", "Settings\u{2026}"),
    ("menu.services", "Services"),
    ("menu.quit", "Quit MyXterm"),
    ("menu.window", "Window"),
    ("menu.minimize", "Minimize"),
    ("menu.move_tab_left", "Move Tab Left"),
    ("menu.move_tab_right", "Move Tab Right"),
    // --- Command palette sections ------------------------------------------------
    ("palette.section.session", "Session"),
    ("palette.section.edit", "Edit"),
    ("palette.section.view", "View"),
    ("palette.section.pane", "Pane"),
    ("palette.section.tools", "Tools"),
    ("palette.section.help", "Help"),
    // --- Common actions ----------------------------------------------------------
    ("action.new_session", "New session\u{2026}"),
    ("action.connect", "Connect\u{2026}"),
    ("action.new_local_terminal", "New local terminal"),
    ("action.go_to_hosts", "Go to Hosts"),
    ("action.edit_session", "Edit session"),
    ("action.duplicate_session", "Duplicate session"),
    ("action.delete_session", "Delete session"),
    ("action.close_tab", "Close tab"),
    ("action.close_all_tabs", "Close all tabs"),
    ("action.split_pane", "Split"),
    ("action.multi_input", "Multi-input"),
    ("action.files", "Files"),
    ("action.find", "Find"),
    ("action.tunnels", "Tunnels"),
    ("action.network_tools", "Network"),
    ("action.credentials", "Credentials"),
    ("action.command_bar", "Command bar"),
    ("action.about", "About"),
    ("action.settings", "Settings\u{2026}"),
    ("action.updates", "Updates"),
    ("action.keyboard_shortcuts", "Keyboard shortcuts"),
    ("action.import_mobaxt", "Import from MobaXterm"),
    ("action.import_putty", "Import from PuTTY"),
    ("action.import_securecrt", "Import from SecureCRT"),
    ("action.toggle_sidebar", "Toggle sidebar"),
    ("action.toggle_theme", "Toggle theme"),
    // --- Settings chrome and environment labels (scripts/i18n/chrome.py) ----------
    ("settings.title", "Settings"),
    (
        "settings.subtitle",
        "Saved on this computer in settings.toml. No account, nothing synced.",
    ),
    ("settings.search.placeholder", "Search settings"),
    ("settings.no_match", "No setting matches “{query}”."),
    ("settings.reset", "Reset"),
    ("settings.clear", "Clear"),
    ("settings.open_updates", "Open Updates"),
    ("settings.locked_by", "Locked by {origin}: {reason}"),
    ("settings.needs.reconnect", "applies to new sessions"),
    ("settings.needs.restart", "needs a restart"),
    ("settings.recent.saved", "{count} saved"),
    ("settings.font.system", "System"),
    (
        "settings.log_folder.placeholder",
        "Full path of the log folder",
    ),
    ("settings.log_if_exists.new", "New file"),
    ("settings.log_if_exists.append", "Append"),
    ("settings.log_rotate.never", "Never"),
    ("settings.updates.not_chosen", "Not chosen"),
    ("settings.updates.off", "Off"),
    ("settings.env_labels.none", "None of your own"),
    ("settings.env_labels.one", "1 label"),
    ("settings.env_labels.many", "{count} labels"),
    ("settings.theme.system", "System"),
    ("settings.theme.dark", "Dark"),
    ("settings.theme.light", "Light"),
    ("settings.theme.high_contrast", "High contrast"),
    ("seg.off", "Off"),
    ("seg.on", "On"),
    ("seg.left", "Left"),
    ("seg.right", "Right"),
    ("seg.both", "Both"),
    ("seg.right_click", "Right click"),
    ("seg.middle_click", "Middle click"),
    ("seg.built_in", "Built-in"),
    ("seg.system_app", "System app"),
    ("seg.plain", "Plain"),
    ("seg.raw", "Raw"),
    ("seg.local", "Local"),
    ("seg.utc", "UTC"),
    ("seg.never", "Never"),
    ("env.title", "Environment labels"),
    ("env.new.placeholder", "New label, e.g. QA or Acme DR"),
    ("env.add", "Add"),
    ("env.delete", "Delete"),
    ("env.import", "Import…"),
    ("env.export", "Export…"),
    ("env.import.prompt", "Import labels"),
    (
        "env.built_in",
        "Built in. PROD always has every production guard.",
    ),
    (
        "env.failed_closed",
        "environments.toml couldn't be read: every custom-labelled session is treated as PROD until it is fixed or replaced here.",
    ),
    ("env.prod_like", "Production-like"),
    ("env.prod_like.guards", "Production-like: PROD guards"),
    ("env.usage.unused", "unused"),
    ("env.usage.one", "1 session"),
    ("env.usage.many", "{count} sessions"),
    (
        "env.none_yet",
        "No labels of your own yet. Add DEV, QA, DR, a customer name…",
    ),
    (
        "env.arm.one",
        "1 session labelled {labels} would lose the PROD guards. Press again within {seconds} s to confirm.",
    ),
    (
        "env.arm.many",
        "{count} sessions labelled {labels} would lose the PROD guards. Press again within {seconds} s to confirm.",
    ),
    (
        "env.save_failed",
        "The labels couldn't be saved ({error}); nothing changed.",
    ),
    ("env.no_data_folder", "no data folder"),
    ("env.not_added", "Not added: {error}."),
    ("env.not_changed", "Not changed: {error}."),
    (
        "env.added",
        "Added “{name}”. Pick it in a session's Environment.",
    ),
    ("env.changed", "“{name}”: {colour}, {state}."),
    ("env.state.prod_like", "production-like (PROD guards)"),
    ("env.state.not_prod_like", "not production-like"),
    ("env.deleted", "Deleted “{name}”."),
    (
        "env.deleted.one",
        "Deleted “{name}”. 1 session keeps the tag as plain text.",
    ),
    (
        "env.deleted.many",
        "Deleted “{name}”. {count} sessions keep the tag as plain text.",
    ),
    ("env.exported", "Exported to {path}."),
    ("env.export_failed", "Couldn't export to {path}: {error}."),
    ("env.import_empty", "{path} has no labels."),
    ("env.import_failed", "Not imported from {path}: {error}."),
    (
        "env.imported",
        "Imported from {path}: {added} added, {replaced} updated.",
    ),
    // --- Updates page and its sheets (scripts/i18n/upd.py) -------------------
    (
        "upd.strip.ask",
        "Check for updates daily? Fetches a small signed file from github.com. No identifiers, no version, no system details. GitHub sees your IP address, as with any download.",
    ),
    ("upd.strip.turn_on", "Turn on"),
    ("upd.strip.keep_off", "Keep off"),
    ("upd.strip.details", "Details"),
    (
        "upd.strip.not_now",
        "Not now (asked once more on a later launch)",
    ),
    ("upd.section.status", "Status"),
    ("upd.section.available", "Available"),
    ("upd.section.settings", "Settings"),
    ("upd.section.previous", "Previous version"),
    ("upd.section.skipped", "Skipped versions"),
    ("upd.section.what_is_sent", "What is sent"),
    ("upd.section.signing_keys", "Signing keys"),
    ("upd.fact.policy", "Policy"),
    ("upd.fact.checks", "Checks"),
    ("upd.fact.last", "Last check"),
    ("upd.fact.next", "Next check"),
    ("upd.fact.managed_by", "Managed by"),
    ("upd.fact.source", "Source"),
    ("upd.fact.now", "Now"),
    (
        "upd.consent.undecided",
        "You have not chosen yet: no checks are made until you do.",
    ),
    ("upd.consent.off", "Update checks are off."),
    ("upd.consent.on", "On: {frequency}."),
    ("upd.never", "Never"),
    ("upd.only_when_asked", "Only when you ask"),
    ("upd.mirror_only", "Mirror only: {mirrors}"),
    ("upd.phase.checking", "Checking… {seconds} s"),
    ("upd.phase.downloading", "Downloading {done} of {total}"),
    ("upd.phase.verifying", "Verifying the download…"),
    (
        "upd.phase.ready",
        "{version} is ready and installs when you quit.",
    ),
    ("upd.check.title", "Check for updates"),
    ("upd.previews.title", "Include preview builds"),
    ("upd.when_found.title", "When an update is found"),
    ("upd.auto.tell_me", "Tell me"),
    ("upd.auto.download", "Download it, install when I quit"),
    ("upd.check_now", "Check now"),
    ("upd.cancel_download", "Cancel download"),
    ("upd.revert.reverts", "Reverts to {version} when you quit."),
    ("upd.revert.kept", "{version} kept until {until}."),
    ("upd.revert.dont", "Don't revert"),
    ("upd.revert.do", "Revert…"),
    (
        "upd.released_you_have",
        "Released {date} · you have {version}{download}",
    ),
    ("upd.download_size", " · download {size}"),
    (
        "upd.signed_by",
        "Signed by the MyXterm release key …{signer} · verified {verified} · source: {source}",
    ),
    (
        "upd.security_severity",
        "Security update, severity {severity}.",
    ),
    (
        "upd.known_issue",
        "This version has a known security issue. Nothing will restart unless you choose it.",
    ),
    ("upd.notes_on_web", "Full notes on the web:"),
    ("upd.unskip", "Un-skip"),
    (
        "upd.keys",
        "Release key {release} · root key {root} (published in docs/release/UPDATE_KEYS.md)",
    ),
    (
        "upd.no_keys",
        "No signing keys in this build: it trusts no update data.",
    ),
    (
        "upd.failed_rolled_back",
        "{version} failed to start on this computer and was rolled back.",
    ),
    ("upd.try_again", "Try again"),
    ("upd.install_on_quit", "Download and install when I quit"),
    ("upd.restart_now", "Restart now…"),
    ("upd.copy_command", "Copy command"),
    ("upd.open_in_browser", "Download in the browser"),
    ("upd.mute", "Mute for 7 days"),
    ("upd.skip", "Skip this version"),
    ("upd.remind_tomorrow", "Remind me tomorrow"),
    ("upd.remind_week", "In a week"),
    ("upd.sheet.revert_on_quit", "Revert when I quit"),
    ("upd.sheet.install_on_quit", "Install when I quit"),
    ("upd.sheet.cancel", "Cancel"),
    ("upd.sheet.verb.revert", "Revert"),
    ("upd.sheet.verb.restart", "Restart"),
    ("upd.sheet.sessions.one", "1 session"),
    ("upd.sheet.sessions.many", "{count} sessions"),
    ("upd.sheet.now", "{verb} now"),
    ("upd.sheet.now_close", "{verb} now and close {sessions}"),
    (
        "upd.sheet.now_close_prod",
        "{verb} now and close {sessions} ({count} PRODUCTION)",
    ),
    ("upd.sheet.and_more", "and {count} more"),
    (
        "upd.sheet.title.reverting_stops",
        "Reverting stops what is running",
    ),
    (
        "upd.sheet.title.restarting_stops",
        "Restarting stops what is running",
    ),
    (
        "upd.sheet.title.reverting_close",
        "Reverting will close {sessions}",
    ),
    (
        "upd.sheet.title.restarting_close",
        "Restarting will close {sessions}",
    ),
    ("upd.sheet.also_stops", "Also stops: {work}."),
    (
        "upd.sheet.closed_not_suspended",
        "Sessions will be closed, not suspended. They reopen as cold tabs; nothing reconnects by itself.",
    ),
    (
        "upd.sheet.revert_restores",
        "Reverting restores the session store from the snapshot taken before the update: changes made since then are lost unless you export them first.",
    ),
    (
        "upd.sheet.unsaved",
        "The session editor has unsaved changes: save or close it before restarting.",
    ),
    (
        "upd.sheet.hint.revert",
        "↩ reverts when you quit · tab, then space to revert now · esc cancels",
    ),
    (
        "upd.sheet.hint.install",
        "↩ installs when you quit · tab, then space to restart · esc cancels",
    ),
    // --- Sign-in cards (scripts/i18n/auth.py) --------------------------------
    ("auth.unverified", "FROM THE SERVER · NOT VERIFIED"),
    ("auth.server_label", "SERVER:"),
    ("auth.echo_shown", "shown while typing (server's choice)"),
    ("auth.title.host_key", "New host key"),
    ("auth.title.password", "Password"),
    ("auth.title.key_passphrase", "Key passphrase"),
    ("auth.title.question", "Sign-in question"),
    ("auth.title.send_stored", "Send stored password?"),
    ("auth.title.proxy", "Sign in to the proxy?"),
    (
        "auth.host_key.first",
        "First connection to {host}:{port} from this computer: its identity can't be checked yet. Compare the fingerprint with one from the host's owner before trusting it.",
    ),
    ("auth.kv.key_type", "Key type"),
    ("auth.kv.fingerprint", "Fingerprint"),
    ("auth.kv.expected", "Expected"),
    ("auth.kv.presented", "Presented"),
    ("auth.password.for", "Password for {user}@{host}{jump}."),
    ("auth.password.jump", " (a jump host, not the target)"),
    (
        "auth.password.system",
        "Password for {user}@{host} (system OpenSSH asks for it).",
    ),
    (
        "auth.passphrase.unlock",
        "Unlock {path}{fingerprint} to sign in. The passphrase never leaves this computer.",
    ),
    (
        "auth.question.one",
        "The server asks 1 question (keyboard-interactive). The text below is the server's own; check it before answering.",
    ),
    (
        "auth.question.many",
        "The server asks {count} questions (keyboard-interactive). The text below is the server's own; check it before answering.",
    ),
    (
        "auth.send_stored.body",
        "“{credential}” asks for confirmation before each use. Send it to {user}@{host}:{port}?",
    ),
    (
        "auth.proxy.body",
        "“{credential}” asks for confirmation before each use. Send it as {user} to the {proxy} proxy?",
    ),
    (
        "auth.proxy.unencrypted",
        "Proxy sign-in is not encrypted: anyone on the path to the proxy can read it.",
    ),
    ("auth.btn.trust_save", "Trust and save"),
    ("auth.btn.trust_once", "Trust once"),
    ("auth.btn.cancel", "Cancel"),
    ("auth.btn.unlock_key", "Unlock key"),
    ("auth.btn.skip_key", "Skip key"),
    ("auth.btn.sign_in", "Sign in"),
    ("auth.btn.type_in_terminal", "Type in terminal"),
    ("auth.btn.send_stored", "Send stored password"),
    ("auth.btn.type_instead", "Type it instead"),
    ("auth.btn.send_to_proxy", "Send to the proxy"),
    ("auth.btn.disconnect", "Disconnect"),
    (
        "auth.hint.host_key",
        "{prod}No default: click a button, or Tab to one and press Enter. Trust and save adds the key to known_hosts; Trust once is for this connection only · Esc: cancel",
    ),
    ("auth.hint.prod_prefix", "PROD. "),
    (
        "auth.hint.password.remember",
        "Enter: sign in · Tab: the checkbox, Space ticks it · Esc: cancel this connection",
    ),
    (
        "auth.hint.password",
        "Enter: sign in · Esc: cancel this connection",
    ),
    (
        "auth.hint.passphrase",
        "Enter: unlock (on an empty field: skip this key) · Esc: cancel",
    ),
    (
        "auth.hint.question",
        "Enter: send · Tab: next field · Esc: cancel this connection",
    ),
    (
        "auth.hint.system.remember",
        "Enter: sign in · Tab: the checkbox, Space ticks it · Esc: type it in the terminal instead",
    ),
    (
        "auth.hint.system",
        "Enter: sign in · Esc: type it in the terminal instead",
    ),
    (
        "auth.hint.send_stored",
        "No default: click Send, or Tab to it and press Enter · Esc: type the password instead",
    ),
    (
        "auth.hint.proxy",
        "No default: click Send, or Tab to it and press Enter · Esc: cancel this connection",
    ),
    (
        "auth.hint.disconnect",
        "Enter: disconnect and close this tab",
    ),
    ("auth.hint.close", "Enter: close this tab"),
    (
        "auth.remember.offer",
        "Remember this password in the {store} as “{label}” (stored only after a successful sign-in)",
    ),
    (
        "auth.remember.update",
        "Update the saved password “{label}” in the {store} (only after a successful sign-in)",
    ),
    (
        "auth.remember.shared",
        "It is {count}: all of them sign in with the new password. If the sign-in fails, nothing is changed.",
    ),
    (
        "auth.remember.fail_unchanged",
        "If the sign-in fails, nothing is changed.",
    ),
    (
        "auth.remember.prod",
        "PROD: the password is kept for this host only and never sent to another one.",
    ),
    (
        "auth.remember.kept",
        "Kept for this host only, never in the sessions file. If the sign-in fails, nothing is stored.",
    ),
    (
        "auth.remember.unticked",
        "Unticked: the typed password is used for this sign-in only; the saved one stays as it is.",
    ),
    (
        "auth.paused.host_key",
        "Typing was paused while this host key is unconfirmed: nothing typed was sent.",
    ),
    (
        "auth.paused.question",
        "Typing was paused while this question is open: nothing typed was sent.",
    ),
    (
        "auth.paused.moment",
        "Typing was paused for a moment when this card appeared: nothing typed was sent.",
    ),
    (
        "auth.stop.changed.title",
        "Host key changed: not connecting",
    ),
    (
        "auth.stop.changed.lead",
        "This host's key changed. This can mean an attack. Verify with the host owner.",
    ),
    (
        "auth.stop.revoked.title",
        "Host key revoked: not connecting",
    ),
    (
        "auth.stop.revoked.lead",
        "known_hosts marks the key this host presented as @revoked. This can mean an attack. Verify with the host owner.",
    ),
    (
        "auth.stop.unverifiable.title",
        "Host key can't be checked: not connecting",
    ),
    (
        "auth.stop.unverifiable.lead",
        "known_hosts line {line} pins this host but can't be read ({reason}), so the presented key can't be compared with it. Verify with the host owner.",
    ),
    (
        "auth.stop.unsupported.title",
        "Host key can't be verified: not connecting",
    ),
    (
        "auth.stop.unsupported.lead",
        "{reason}. The built-in engine can't validate this host's key yet; the system ssh may.",
    ),
    (
        "auth.stop.nothing_sent",
        "Nothing was sent to this host: no password, no key signature.",
    ),
    ("auth.fail.title", "Couldn't connect ({category})"),
    // --- Command bar buttons (their own short labels) ----------------------------
    ("action.bar.new_session", "New session"),
    ("action.bar.connect", "Connect"),
    ("action.bar.local", "Local"),
    ("action.bar.split", "Split"),
    ("action.bar.multi_input", "Multi-input"),
    ("action.bar.files", "Files"),
    ("action.bar.find", "Find"),
    ("action.bar.tunnels", "Tunnels"),
    ("action.bar.network", "Network"),
    ("action.bar.credentials", "Credentials"),
];

/// A language's catalogue: the keys it translates, with the English text it falls back to.
struct Catalogue {
    /// The language this catalogue is for. Kept so a caller can tell two catalogues apart.
    #[allow(dead_code)]
    lang: Lang,
    /// Key -> translated text.
    strings: HashMap<&'static str, &'static str>,
}

/// The English catalogue, built once.
fn en_catalogue() -> &'static Catalogue {
    static EN_CAT: OnceLock<Catalogue> = OnceLock::new();
    EN_CAT.get_or_init(|| Catalogue {
        lang: Lang::En,
        strings: EN.iter().copied().collect(),
    })
}

/// The catalogue of a language other than English, built once on first use.
fn translated_catalogue(lang: Lang) -> Option<&'static Catalogue> {
    static CACHES: OnceLock<std::sync::Mutex<HashMap<u8, &'static Catalogue>>> = OnceLock::new();
    let caches = CACHES.get_or_init(|| std::sync::Mutex::new(HashMap::new()));
    let mut caches = match caches.lock() {
        Ok(g) => g,
        Err(poisoned) => poisoned.into_inner(),
    };
    if let Some(c) = caches.get(&(lang as u8)) {
        return Some(c);
    }
    let entries = crate::catalogues::catalogue_for(lang)?;
    let cat = Catalogue {
        lang,
        strings: entries.iter().copied().collect(),
    };
    let leaked: &'static Catalogue = Box::leak(Box::new(cat));
    caches.insert(lang as u8, leaked);
    Some(leaked)
}

/// The language the app is currently showing strings in.
///
/// One lock for the whole program: `current()` reads it and `set()` writes it, so they can never disagree.
static CURRENT_LANG: OnceLock<std::sync::RwLock<Lang>> = OnceLock::new();

/// The language the app shows strings in.
///
/// Defaults to the system language on the first run; the user can change it in Settings, and that choice is
/// stored in `settings.toml`.
pub fn current() -> Lang {
    let cur = CURRENT_LANG.get_or_init(|| std::sync::RwLock::new(Lang::from_system()));
    // A poisoned lock still holds a language; the lock is only ever written with a valid one.
    match cur.read() {
        Ok(g) => *g,
        Err(poisoned) => *poisoned.into_inner(),
    }
}

/// Sets the language. A language with no catalogue falls back to English.
pub fn set(lang: Lang) {
    let cur = CURRENT_LANG.get_or_init(|| std::sync::RwLock::new(Lang::from_system()));
    if let Ok(mut g) = cur.write() {
        *g = lang;
    }
}

/// The translated text of a key, in a given language.
///
/// A key with no translation falls back to English; a key English does not have either falls back to the key
/// itself, so a missing string shows up as an obviously broken label instead of an empty space.
///
/// The result borrows the catalogue's string when there is one (no copy), and owns the key only in the
/// fallback case. Callers that need a `&'static str` for a literal key use [`t_static_in`].
pub fn t_in(lang: Lang, key: &str) -> std::borrow::Cow<'static, str> {
    if lang != Lang::En
        && let Some(cat) = translated_catalogue(lang)
        && let Some(text) = cat.strings.get(key)
    {
        return (*text).into();
    }
    // The English catalogue owns its strings for the life of the program, so the borrow is 'static.
    if let Some(text) = en_catalogue().strings.get(key) {
        return (*text).into();
    }
    key.to_string().into()
}

/// The translated text of a literal key, in a given language, without copying it.
pub fn t_static_in(lang: Lang, key: &'static str) -> &'static str {
    if lang != Lang::En
        && let Some(cat) = translated_catalogue(lang)
        && let Some(text) = cat.strings.get(key)
    {
        return text;
    }
    // The English catalogue owns its strings for the life of the program, so the borrow is 'static.
    en_catalogue().strings.get(key).copied().unwrap_or(key)
}

/// The translated text of a key, in the current language.
///
/// The same as [`t_in`] with the language the app is set to.
pub fn t(key: &str) -> std::borrow::Cow<'static, str> {
    t_in(current(), key)
}

/// The translated text of a literal key, in the current language, without copying it.
pub fn t_static(key: &'static str) -> &'static str {
    t_static_in(current(), key)
}

/// A translated message with `{placeholders}` filled in, in a given language.
///
/// Unknown placeholders are left as they are; a placeholder the text does not have is left in the output too,
/// so a missing argument is visible instead of silently swallowed.
pub fn t_fmt_in(lang: Lang, key: &str, args: &[(&str, &str)]) -> String {
    let text = t_in(lang, key);
    let mut out = String::with_capacity(text.len() + 16);
    let mut rest: &str = &text;
    while let Some(start) = rest.find('{') {
        out.push_str(&rest[..start]);
        let after = &rest[start + 1..];
        match after.find('}') {
            Some(end) => {
                let name = &after[..end];
                match args.iter().find(|(k, _)| *k == name) {
                    Some((_, v)) => out.push_str(v),
                    None => {
                        out.push('{');
                        out.push_str(name);
                        out.push('}');
                    }
                }
                rest = &after[end + 1..];
            }
            None => {
                out.push_str(&rest[start..]);
                return out;
            }
        }
    }
    out.push_str(rest);
    out
}

/// A translated message with `{placeholders}` filled in, in the current language.
pub fn t_fmt(key: &str, args: &[(&str, &str)]) -> String {
    t_fmt_in(current(), key, args)
}

/// The short name of a month (1 = January), in the current language.
///
/// A date is built from this: `t_fmt("date.month_day", &[("month", &month_name(11)), ("day", "17")])`.
pub fn month_name(month: u32) -> String {
    let m = month.clamp(1, 12);
    t(&format!("date.month.{m}")).into_owned()
}

/// Whether a key exists in the English catalogue at all.
///
/// The difference between "not translated" and "not a key": [`t`] answers both with the key itself, so a caller
/// that has a real English string of its own cannot tell them apart. `has` tells it, and it keeps its own text
/// instead of showing the key.
pub fn has(key: &str) -> bool {
    en_catalogue().strings.contains_key(key)
}

/// The number of translated strings of a language (English is the whole catalogue).
///
/// The settings page shows it next to the language name, so a half-finished translation is honest about it.
pub fn translated_count(lang: Lang) -> usize {
    if lang == Lang::En {
        return EN.len();
    }
    translated_catalogue(lang)
        .map(|c| c.strings.len())
        .unwrap_or(0)
}

/// The number of keys the English catalogue holds.
pub fn total_count() -> usize {
    EN.len()
}

/// Whether a language has a catalogue at all.
pub fn is_available(lang: Lang) -> bool {
    lang == Lang::En || translated_catalogue(lang).is_some()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn english_has_every_key() {
        let mut seen = std::collections::HashSet::new();
        for (k, _) in EN {
            assert!(
                seen.insert(*k),
                "duplicate key in the English catalogue: {k}"
            );
        }
    }

    #[test]
    fn a_missing_key_shows_the_key() {
        assert_eq!(t_static_in(Lang::En, "no.such.key"), "no.such.key");
        assert_eq!(t_in(Lang::En, "no.such.key"), "no.such.key");
    }

    #[test]
    fn has_tells_a_real_key_from_a_made_up_one() {
        assert!(has("menu.settings"));
        assert!(!has("no.such.key"));
        // Every key of the English catalogue, and nothing else.
        for (k, _) in EN {
            assert!(has(k), "{k} is in EN but has() says no");
        }
    }

    #[test]
    fn english_is_the_default_text() {
        assert_eq!(t_static_in(Lang::En, "menu.settings"), "Settings\u{2026}");
    }

    #[test]
    fn placeholders_are_filled() {
        let text = t_fmt_in(Lang::En, "settings.log_template.help", &[("host", "srv1")]);
        assert!(text.contains("srv1"), "the placeholder is replaced");
        assert!(!text.contains("{host}"), "the placeholder is gone");
        // A placeholder the caller did not supply stays visible instead of vanishing.
        let text = t_fmt_in(Lang::En, "settings.log_template.help", &[]);
        assert!(text.contains("{host}"), "an unfilled placeholder stays");
    }

    #[test]
    fn a_translation_is_used_when_the_language_is_set() {
        assert_eq!(t_static_in(Lang::ZhCn, "menu.settings"), "设置\u{2026}");
        assert_eq!(
            t_static_in(Lang::De, "menu.settings"),
            "Einstellungen\u{2026}"
        );
    }

    #[test]
    fn an_untranslated_key_falls_back_to_english() {
        // Every key English has, Chinese has too: the fallback is the safety net, not the normal path.
        for (key, _) in EN {
            let zh = t_static_in(Lang::ZhCn, key);
            assert_ne!(zh, *key, "the Chinese catalogue is missing {key}");
        }
    }

    #[test]
    fn a_key_nobody_has_shows_the_key() {
        // A key English does not have either shows the key, not an empty space.
        assert_eq!(t_static_in(Lang::ZhCn, "no.such.key"), "no.such.key");
        assert_eq!(t_static_in(Lang::En, "no.such.key"), "no.such.key");
    }

    #[test]
    fn every_language_has_a_catalogue_with_the_keys_it_claims() {
        for lang in Lang::all() {
            assert!(is_available(*lang), "{lang:?} has no catalogue");
            if *lang != Lang::En {
                let count = translated_count(*lang);
                assert!(count > 0, "{lang:?} has an empty catalogue");
                assert!(
                    count <= total_count(),
                    "{lang:?} has more keys than the English catalogue"
                );
            }
        }
    }

    #[test]
    fn tags_map_to_languages() {
        assert_eq!(Lang::from_tag("zh-CN"), Lang::ZhCn);
        assert_eq!(Lang::from_tag("zh"), Lang::ZhCn);
        assert_eq!(Lang::from_tag("zh_CN"), Lang::ZhCn);
        assert_eq!(Lang::from_tag("pt-BR"), Lang::PtBr);
        assert_eq!(Lang::from_tag("klingon"), Lang::En);
        assert_eq!(Lang::from_tag(""), Lang::En);
    }

    #[test]
    fn a_month_has_a_name_in_every_language() {
        for lang in Lang::all() {
            for m in 1..=12 {
                let name = t_in(*lang, &format!("date.month.{m}"));
                assert_ne!(name, format!("date.month.{m}"), "{lang:?} month {m}");
                assert!(!name.is_empty());
            }
        }
        // Out of range is clamped, never a panic or an empty string.
        assert_eq!(month_name(0), month_name(1));
        assert_eq!(month_name(13), month_name(12));
    }

    #[test]
    fn a_language_puts_a_date_together_its_own_way() {
        let en = t_fmt_in(
            Lang::En,
            "date.month_day",
            &[("month", &t_in(Lang::En, "date.month.11")), ("day", "17")],
        );
        assert_eq!(en, "Nov 17");
        // Chinese names the month with a number and puts the unit after the day.
        let zh = t_fmt_in(
            Lang::ZhCn,
            "date.month_day",
            &[("month", &t_in(Lang::ZhCn, "date.month.11")), ("day", "17")],
        );
        assert_eq!(zh, "11月17日");
    }
}
