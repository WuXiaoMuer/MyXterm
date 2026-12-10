//! The Settings tab (APP-007): every preference in one searchable page, grouped in sections, each with a reset to
//! its default and the "needs reconnect / restart" marker its schema says. Settings live in `settings.toml`
//! (`app_settings`, written atomically). A policy scope can lock a row (padlock, origin, reason); there is no
//! policy file yet (P1), so the lock path is exercised by tests.

use super::*;
use crate::app_settings::{LOG_ROTATE_MB, LogFormat, LogStamps, ThemeChoice};

/// When a change takes effect.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Needs {
    Now,
    Reconnect,
    Restart,
}

/// One setting's schema row. `synonyms` make it findable by the words people actually type.
pub(crate) struct SettingDef {
    pub id: &'static str,
    pub section: &'static str,
    pub label: &'static str,
    pub help: &'static str,
    pub synonyms: &'static [&'static str],
    pub needs: Needs,
}

pub(crate) const SETTINGS: [SettingDef; 32] = [
    SettingDef {
        id: "language",
        section: "Appearance",
        label: "Language",
        help: "The language of the interface. Terminal output, host names and commands are never translated.",
        synonyms: &[
            "language",
            "locale",
            "i18n",
            "translation",
            "chinese",
            "中文",
            "english",
            "deutsch",
            "français",
            "русский",
        ],
        needs: Needs::Now,
    },
    SettingDef {
        id: "theme",
        section: "Appearance",
        label: "Theme",
        help: "Follow the system, or always dark, light or high contrast.",
        synonyms: &[
            "color",
            "colour",
            "dark",
            "light",
            "mode",
            "appearance",
            "high contrast",
            "night",
        ],
        needs: Needs::Now,
    },
    SettingDef {
        id: "command_bar_pinned",
        section: "Appearance",
        label: "Pin the command bar",
        help: "Unpinned, it takes no space; ☰ in the tab bar shows it.",
        synonyms: &["toolbar", "ribbon", "menu bar", "hide", "buttons"],
        needs: Needs::Now,
    },
    SettingDef {
        id: "command_bar_labels",
        section: "Appearance",
        label: "Labels on command bar buttons",
        help: "Words beside the icons. Narrow windows drop them by themselves.",
        synonyms: &["toolbar text", "icons only", "captions"],
        needs: Needs::Now,
    },
    SettingDef {
        id: "ui_font",
        section: "Appearance",
        label: "Interface font",
        help: "The system font of this computer.",
        synonyms: &["font", "typeface", "text"],
        needs: Needs::Restart,
    },
    SettingDef {
        id: "terminal_font",
        section: "Terminal",
        label: "Terminal font",
        help: "JetBrains Mono, bundled, ligatures off. Zoom with ⌘+ / ⌘− (Ctrl+Shift on Windows and Linux).",
        synonyms: &["font", "typeface", "mono", "size", "zoom"],
        needs: Needs::Now,
    },
    // TERM-014 session logging.
    SettingDef {
        id: "log_sessions",
        section: "Logging",
        label: "Log sessions",
        help: "Write what every new terminal pane receives to a file. Pane → Start or stop logging works any time.",
        synonyms: &[
            "log",
            "record",
            "transcript",
            "capture",
            "save output",
            "history",
        ],
        needs: Needs::Reconnect,
    },
    SettingDef {
        id: "log_folder",
        section: "Logging",
        label: "Log folder",
        help: "A full path, or ~/ for your home folder. Empty: the MyXterm data folder.",
        synonyms: &["log", "directory", "path", "location"],
        needs: Needs::Reconnect,
    },
    SettingDef {
        id: "log_template",
        section: "Logging",
        label: "Log file name",
        help: "{folder} {session} {host} {user} {port} {date} {time} {year} {month} {day} {pid}; / makes sub-folders. Characters the OS can't use become _; names always end in .log or .txt. Each saved session can override this in its Logging tab.",
        synonyms: &["log", "template", "file name", "pattern", "naming"],
        needs: Needs::Reconnect,
    },
    SettingDef {
        id: "log_format",
        section: "Logging",
        label: "Log format",
        help: "Plain: the text as shown, colours and control codes removed. Raw: every byte as received (replay with cat).",
        synonyms: &["log", "plain", "raw", "ansi", "escape", "text"],
        needs: Needs::Reconnect,
    },
    SettingDef {
        id: "log_timestamps",
        section: "Logging",
        label: "Timestamp each line",
        help: "ISO 8601 with milliseconds, local time or UTC. Plain logs only.",
        synonyms: &["log", "time", "timestamp", "date", "utc", "iso"],
        needs: Needs::Reconnect,
    },
    SettingDef {
        id: "log_if_exists",
        section: "Logging",
        label: "If the log file exists",
        help: "New file: a number is added (name-1.log). Append: continue your own private file, with a header line per connection; appended logs are never split by size.",
        synonyms: &["log", "append", "overwrite", "exists", "existing", "putty"],
        needs: Needs::Reconnect,
    },
    SettingDef {
        id: "log_header",
        section: "Logging",
        label: "Header and footer lines",
        help: "Plain logs: a line with the session, host and start time, and one with the end time, in new and appended logs. On by default; always on when appending. The remote host can print look-alike lines, so a log is a record, not evidence.",
        synonyms: &["log", "header", "footer", "banner", "start", "end"],
        needs: Needs::Reconnect,
    },
    SettingDef {
        id: "log_rotate",
        section: "Logging",
        label: "New file after",
        help: "Rotation never splits a line: a file ends at the first line end after the size.",
        synonyms: &["log", "rotate", "rotation", "size", "split", "limit"],
        needs: Needs::Reconnect,
    },
    SettingDef {
        id: "log_lock_input",
        section: "Logging",
        label: "Lock input if logging fails",
        help: "When a log can't be written (disk full, folder removed), nothing you type reaches the session until you retry or stop logging.",
        synonyms: &["log", "lock", "audit", "compliance", "failure", "block"],
        needs: Needs::Reconnect,
    },
    SettingDef {
        id: "highlight_output",
        section: "Terminal",
        label: "Highlight output",
        help: "Colours errors, warnings and state changes (a link going down or up), and dims timestamps. Only text the server left uncoloured; off in full-screen apps; copied text and logs are unchanged.",
        synonyms: &[
            "syntax",
            "keywords",
            "colour",
            "color",
            "errors",
            "warnings",
            "highlighting",
        ],
        needs: Needs::Now,
    },
    SettingDef {
        id: "highlight_rich",
        section: "Terminal",
        label: "Rich colouring",
        help: "Also colours IP and MAC addresses, interface names, URLs and words like ok or running, as MobaXterm does. Busier: every line of network output gets several colours.",
        synonyms: &[
            "rich",
            "mobaxterm",
            "addresses",
            "interfaces",
            "urls",
            "colour",
            "color",
        ],
        needs: Needs::Now,
    },
    // TERM-124: PuTTY-style mouse clipboard, opt-in.
    SettingDef {
        id: "copy_on_select",
        section: "Terminal",
        label: "Copy on select",
        help: "Text you select with the mouse in a terminal goes to the clipboard as soon as you release the button, as in PuTTY. It replaces what the clipboard held. Off: copy with ⌘C (Ctrl+Shift+C on Windows and Linux).",
        synonyms: &[
            "putty",
            "copy",
            "select",
            "selection",
            "clipboard",
            "mouse",
            "auto copy",
            "highlight to copy",
        ],
        needs: Needs::Now,
    },
    SettingDef {
        id: "mouse_paste",
        section: "Terminal",
        label: "Paste with the mouse",
        help: "A right click, a middle click or either pastes the clipboard into the terminal, as in PuTTY. Several lines or hidden characters still wait for Enter. Never in PROD sessions: paste there with ⌘V (Ctrl+Shift+V on Windows and Linux).",
        synonyms: &[
            "putty",
            "paste",
            "right click",
            "middle click",
            "mouse",
            "clipboard",
            "button",
        ],
        needs: Needs::Now,
    },
    SettingDef {
        id: "option_as_meta",
        section: "Terminal",
        label: crate::platform::key("Option as Meta", "Alt as Meta"),
        help: crate::platform::key(
            "Option+key sends ESC and the key (Option+B: ESC b, word back in a shell), as the remote program expects, instead of the character the layout gives (∫). Choose one side to keep the other for characters like @ or €. Off by default.",
            "Alt+key sends ESC and the key (Alt+B: ESC b, word back in a shell) instead of the character the input system gives. Off by default.",
        ),
        synonyms: &[
            "option", "alt", "meta", "escape", "esc", "emacs", "readline", "word", "modifier",
        ],
        needs: Needs::Now,
    },
    SettingDef {
        id: "files_auto_open",
        section: "Files",
        label: "Open Files automatically",
        help: "When an SSH session's server offers SFTP, the Files panel connects and opens by itself.",
        synonyms: &["sftp", "browser", "file manager", "auto", "panel", "dock"],
        needs: Needs::Reconnect,
    },
    SettingDef {
        id: "environment_labels",
        section: "Hosts",
        label: "Environment labels",
        help: "Your own environments beside PROD, STG and LAB: a name and a colour. Production-like ones get every PROD guard. Edited below.",
        synonyms: &[
            "environment",
            "label",
            "tag",
            "prod",
            "production",
            "colour",
            "color",
            "custom",
            "qa",
            "dev",
            "dr",
        ],
        needs: Needs::Now,
    },
    SettingDef {
        id: "recent",
        section: "Hosts",
        label: "Recent hosts",
        help: "The last sessions you opened, shown at the top of Hosts. Ids only, kept on this computer.",
        synonyms: &["history", "recent", "last used"],
        needs: Needs::Now,
    },
    SettingDef {
        id: "lock_arrangement",
        section: "Hosts",
        label: "Lock the session tree",
        help: "No dragging, cut and paste, renaming or deleting in the Sessions sidebar. For shared consoles.",
        synonyms: &[
            "arrangement",
            "drag",
            "drop",
            "freeze",
            "folders",
            "read only",
        ],
        needs: Needs::Now,
    },
    SettingDef {
        id: "rdp_client",
        section: "Remote desktop",
        label: "RDP client",
        help: "Built-in: RDP sessions open in a MyXterm tab, with the identity strip and in-pane sign-in; no other app is needed. System app: they open in the RDP app of this computer (Windows App, Remote Desktop Connection, Remmina, FreeRDP). If the chosen one isn't available, the other opens and a note says so. A session's own \u{201c}Open in\u{201d} choice wins. A session that uses an SSH tunnel always opens in the system app. The built-in client has no drives or sound yet.",
        synonyms: &[
            "rdp",
            "remote desktop",
            "windows",
            "windows app",
            "embedded",
            "built-in",
            "mstsc",
            "tab",
        ],
        needs: Needs::Reconnect,
    },
    SettingDef {
        id: "rdp_clipboard",
        section: "Remote desktop",
        label: "Clipboard in RDP tabs",
        help: "Copy and paste text between this computer and the remote session. Your text goes to the remote only when it asks while you are working in that tab; text the remote copies reaches your clipboard only right after you used the tab (otherwise \u{201c}Copy remote text\u{201d} appears). PROD hosts get your text only when you paste, and multi-line text needs a second paste press. On macOS, \u{2318}C, \u{2318}X and \u{2318}V are sent as Ctrl. Files (not for PROD hosts): files the remote copies appear as \u{201c}Save N remote files\u{2026}\u{201d} and download only when you choose a folder, never replacing a file; your files go over with \u{201c}Send files\u{2026}\u{201d}, by dropping them on the desktop, or by pasting files copied in Finder or Explorer, and are taken off the remote clipboard when you leave the tab. Folders: not yet.",
        synonyms: &["clipboard", "copy", "paste", "rdp", "remote desktop"],
        needs: Needs::Reconnect,
    },
    // WS-001 / SESS-102 (WORKSPACES_R1): PROD never connects by itself; that is not a setting.
    SettingDef {
        id: "restore_last_session",
        section: "Workspaces",
        label: "Restore last session on start",
        help: "Reopens the tabs you had open, without connecting: each waits for Connect. Remembers open tabs, including unsaved hosts and folders, in last-session.toml; turning this off deletes it.",
        synonyms: &["reopen", "startup", "tabs", "resume", "session restore"],
        needs: Needs::Now,
    },
    SettingDef {
        id: "connect_restored",
        section: "Workspaces",
        label: "Connect restored tabs automatically",
        help: "Restored and opened-in-bulk tabs connect by themselves, four at a time. Never PROD, sessions with a startup command or unsaved hosts: those wait for Connect.",
        synonyms: &["auto connect", "reconnect", "cold tabs", "startup"],
        needs: Needs::Now,
    },
    SettingDef {
        id: "open_many_cold",
        section: "Workspaces",
        label: "Open folders and selections without connecting",
        help: "\u{201c}Open all\u{201d} and \u{201c}Open selected\u{201d} add the tabs and wait for Connect in each. Off: they connect four at a time (PROD always waits).",
        synonyms: &["open all", "folder", "bulk", "cold tabs", "many"],
        needs: Needs::Now,
    },
    // APP-101: where everything is kept, and what portable mode means for passwords. Information rows, no control.
    SettingDef {
        id: "data_location",
        section: "Security",
        label: "Where MyXterm keeps its files",
        help: "Settings, saved sessions, tunnels, logs and known hosts. Never passwords.",
        synonyms: &[
            "portable",
            "usb",
            "data folder",
            "profile",
            "appdata",
            "location",
            "config",
        ],
        needs: Needs::Now,
    },
    SettingDef {
        id: "saved_passwords",
        section: "Security",
        label: "Saved passwords",
        help: "Kept only in this computer's system keychain, never in a file of MyXterm's.",
        synonyms: &[
            "password",
            "keychain",
            "credential manager",
            "secrets",
            "vault",
            "portable",
        ],
        needs: Needs::Now,
    },
    // UPD-001: the full page is Tools → Updates; this row is how Settings finds it.
    SettingDef {
        id: "updates",
        section: "Updates",
        label: "Check for updates",
        help: "Off until you choose. One small signed file from github.com, no identifiers. Settings, previews, skipped versions and revert are on the Updates page.",
        synonyms: &[
            "update",
            "upgrade",
            "new version",
            "release",
            "preview",
            "beta",
            "auto update",
        ],
        needs: Needs::Now,
    },
];

/// Sections in page order.
const SECTIONS: [&str; 9] = [
    "Appearance",
    "Terminal",
    "Logging",
    "Files",
    "Hosts",
    "Workspaces",
    "Remote desktop",
    "Security",
    "Updates",
];

/// Width of the Settings page's scrollbar thumb, and the gap between it and the window's right edge.
const SCROLLBAR_W: f32 = 6.0;
const SCROLLBAR_INSET: f32 = 3.0;
/// Width of the strip that takes the scrollbar's clicks: wider than the thumb, so a 6 px bar is still easy to grab.
const SCROLLBAR_HIT: f32 = 16.0;
/// A thumb never gets shorter than this, however long the page is.
const SCROLLBAR_MIN: f32 = 28.0;

/// The scrollbar thumb for a scroller: `(thumb top, thumb height, track height)`, all in px.
///
/// `view_h` is the visible height, `max` how far the content can scroll, `offset_y` where it is now (0 at the top,
/// `-max` at the bottom). `(0, 0, 0)` when there is nothing to scroll: no thumb, nothing to drag.
fn thumb_geometry(view_h: f32, max: f32, offset_y: f32) -> (f32, f32, f32) {
    // The first frame has no bounds yet, and a page that fits has nothing to scroll.
    if view_h <= 0.0 || max <= 0.0 {
        return (0.0, 0.0, 0.0);
    }
    // The thumb shows the visible share of the content: half the content visible, half the track.
    let content_h = view_h + max;
    let thumb_h = (view_h * view_h / content_h).clamp(SCROLLBAR_MIN, view_h);
    // Clamped, so a stale handle can never put the thumb off the track.
    let at = (-offset_y / max).clamp(0.0, 1.0);
    (at * (view_h - thumb_h), thumb_h, view_h)
}

/// The translation key of a section heading: "Appearance" -> "settings.section.appearance".
///
/// The English heading is the fallback, so a section without a translation keeps its English name.
fn section_key(section: &str) -> String {
    // "Remote desktop" -> "remote_desktop": one pass over the lowercase name.
    let slug: String = section
        .to_ascii_lowercase()
        .chars()
        .map(|ch| if ch == ' ' || ch == '-' { '_' } else { ch })
        .collect();
    format!("settings.section.{slug}")
}

/// The translation key of a setting row: "theme" -> "settings.theme.label" / "settings.theme.help".
fn label_key(id: &str) -> String {
    format!("settings.{id}.label")
}

/// The translation key of a setting row's help text.
fn help_key(id: &str) -> String {
    format!("settings.{id}.help")
}

/// The translated label of a setting row.
///
/// `SettingDef` carries the English text, so a row the catalogues do not know yet shows that instead of the
/// bare key: a row is never broken while a translation is still missing.
fn tr_label(def: &SettingDef) -> String {
    let key = label_key(def.id);
    if myxterm_i18n::has(&key) {
        myxterm_i18n::t(&key).into_owned()
    } else {
        def.label.to_string()
    }
}

/// The translated help text of a setting row. Falls back to the English help, like [`tr_label`].
fn tr_help(def: &SettingDef) -> String {
    let key = help_key(def.id);
    if myxterm_i18n::has(&key) {
        myxterm_i18n::t(&key).into_owned()
    } else {
        def.help.to_string()
    }
}

/// The translated heading of a section. Falls back to the English heading.
fn tr_section(section: &str) -> String {
    let key = section_key(section);
    if myxterm_i18n::has(&key) {
        myxterm_i18n::t(&key).into_owned()
    } else {
        section.to_string()
    }
}

/// Whether `def` matches the search: every word must appear in its label, section, help or synonyms.
///
/// The search looks at the translated text **and** the English one, so a user can type either.
pub(crate) fn matches(def: &SettingDef, query: &str) -> bool {
    let hay = format!(
        "{} {} {} {} {} {} {}",
        def.label,
        def.section,
        def.help,
        def.synonyms.join(" "),
        tr_label(def),
        tr_section(def.section),
        tr_help(def),
    )
    .to_lowercase();
    query
        .to_lowercase()
        .split_whitespace()
        .all(|w| hay.contains(w))
}

/// Settings locked by an administrator policy: id → reason. Empty until policy files exist (P1).
#[derive(Default)]
pub(crate) struct Policy {
    pub origin: &'static str,
    pub locked: Vec<(&'static str, &'static str)>,
}

impl Policy {
    pub fn lock_of(&self, id: &str) -> Option<&'static str> {
        self.locked.iter().find(|(i, _)| *i == id).map(|(_, r)| *r)
    }
}

impl Workspace {
    pub(super) fn open_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.menu = None;
        self.env_labels_init(cx);
        if self.settings_search.is_none() {
            let placeholder = myxterm_i18n::t("settings.search.placeholder").into_owned();
            let input = cx.new(|cx| TextInput::new(&placeholder, "", cx).max_len(80));
            self._subs.push(
                cx.subscribe(&input, |_, _, _: &crate::text_input::InputEvent, cx| {
                    cx.notify()
                }),
            );
            self.settings_search = Some(input);
        }
        if self.log_inputs.is_none() {
            let placeholder = crate::app_settings::default_log_folder()
                .map(|p| p.display().to_string())
                .unwrap_or_else(|| myxterm_i18n::t("settings.log_folder.placeholder").into_owned());
            let folder = cx.new(|cx| {
                TextInput::new(&placeholder, &self.log_settings.folder, cx)
                    .mono()
                    .first_line_paste()
                    .max_len(1024)
            });
            let template = cx.new(|cx| {
                TextInput::new(
                    myxterm_sessionlog::DEFAULT_TEMPLATE,
                    &self.log_settings.template,
                    cx,
                )
                .mono()
                .first_line_paste()
                .max_len(256)
            });
            self._subs.push(cx.subscribe(
                &folder,
                |ws, input, _: &crate::text_input::InputEvent, cx| {
                    ws.log_settings.folder = input.read(cx).text();
                    ws.save_settings();
                    cx.notify();
                },
            ));
            self._subs.push(cx.subscribe(
                &template,
                |ws, input, _: &crate::text_input::InputEvent, cx| {
                    // Only a valid template is saved; the row shows why another isn't.
                    let t = input.read(cx).text();
                    if myxterm_sessionlog::validate(&t).is_ok() {
                        ws.log_settings.template = t;
                        ws.save_settings();
                    }
                    cx.notify();
                },
            ));
            self.log_inputs = Some((folder, template));
        }
        let i = match self.tabs.iter().position(|t| matches!(t, Tab::Settings)) {
            Some(i) => i,
            None => {
                self.tabs.push(Tab::Settings);
                self.tabs.len() - 1
            }
        };
        self.activate(i, window, cx);
        if let Some(s) = &self.settings_search {
            window.focus(&s.focus_handle(cx), cx);
        }
    }

    /// Whether a setting differs from its default (shows the Reset button).
    fn setting_changed(&self, id: &str) -> bool {
        let d = crate::app_settings::Settings::default();
        match id {
            "language" => self.lang != myxterm_i18n::Lang::from_system(),
            "theme" => self.theme_choice != d.theme,
            "command_bar_pinned" => self.bar_pinned != d.command_bar_pinned,
            "command_bar_labels" => self.bar_labels != d.command_bar_labels,
            "files_auto_open" => self.files_auto != d.files_auto_open,
            "highlight_output" => self.highlight != d.highlight_output,
            "highlight_rich" => self.highlight_rich != d.highlight_rich,
            "copy_on_select" => self.copy_on_select != d.copy_on_select,
            "mouse_paste" => self.mouse_paste != d.mouse_paste,
            "recent" => !self.recent.is_empty(),
            "log_sessions" => self.log_settings.enabled != d.logging.enabled,
            "log_folder" => self.log_settings.folder != d.logging.folder,
            "log_template" => self.log_settings.template != d.logging.template,
            "log_format" => self.log_settings.format != d.logging.format,
            "log_timestamps" => self.log_settings.timestamps != d.logging.timestamps,
            "log_rotate" => self.log_settings.rotate_mb != d.logging.rotate_mb,
            "log_if_exists" => self.log_settings.if_exists != d.logging.if_exists,
            "log_header" => self.log_settings.header != d.logging.header,
            "log_lock_input" => self.log_settings.lock_input != d.logging.lock_input,
            "lock_arrangement" => self.tree.locked != d.lock_arrangement,
            "rdp_client" => self.rdp_client != d.rdp_client,
            "rdp_clipboard" => self.rdp_clipboard != d.rdp_clipboard,
            "restore_last_session" => self.restore_last != d.restore_last_session,
            "option_as_meta" => self.option_as_meta != d.option_as_meta,
            "connect_restored" => self.connect_restored != d.connect_restored,
            "open_many_cold" => self.open_many_cold != d.open_many_cold,
            _ => false,
        }
    }

    fn reset_setting(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let d = crate::app_settings::Settings::default();
        match id {
            "theme" => return self.set_theme_choice(d.theme, window, cx),
            "command_bar_pinned" => self.bar_pinned = d.command_bar_pinned,
            "command_bar_labels" => self.bar_labels = d.command_bar_labels,
            "files_auto_open" => self.files_auto = d.files_auto_open,
            "rdp_client" => self.rdp_client = d.rdp_client,
            "copy_on_select" => {
                self.copy_on_select = d.copy_on_select;
                crate::terminal_view::set_copy_on_select(self.copy_on_select);
            }
            "mouse_paste" => {
                self.mouse_paste = d.mouse_paste;
                crate::terminal_view::set_mouse_paste(self.mouse_paste);
            }
            "rdp_clipboard" => {
                self.rdp_clipboard = d.rdp_clipboard;
                crate::rdp_view::set_clipboard_allowed(self.rdp_clipboard);
            }
            "restore_last_session" => self.set_restore_last(d.restore_last_session),
            "option_as_meta" => {
                self.option_as_meta = d.option_as_meta;
                crate::terminal_view::set_option_as_meta(self.option_as_meta);
            }
            "connect_restored" => self.connect_restored = d.connect_restored,
            "open_many_cold" => self.open_many_cold = d.open_many_cold,
            "language" => {
                // Back to the system's language.
                return self.set_language(myxterm_i18n::Lang::from_system(), cx);
            }
            "highlight_output" => {
                self.highlight = d.highlight_output;
                crate::terminal_view::set_highlight(self.highlight);
                window.refresh();
            }
            "highlight_rich" => {
                self.highlight_rich = d.highlight_rich;
                crate::terminal_view::set_highlight_rich(self.highlight_rich);
                window.refresh();
            }
            "recent" => self.recent.clear(),
            "log_sessions" => self.log_settings.enabled = d.logging.enabled,
            "log_folder" | "log_template" => {
                let folder = id == "log_folder";
                let value = if folder {
                    d.logging.folder.clone()
                } else {
                    d.logging.template.clone()
                };
                if let Some((f, t)) = self.log_inputs.clone() {
                    let input = if folder { f } else { t };
                    input.update(cx, |i, cx| i.set_text(&value, cx));
                }
                if folder {
                    self.log_settings.folder = value;
                } else {
                    self.log_settings.template = value;
                }
            }
            "log_format" => self.log_settings.format = d.logging.format,
            "log_timestamps" => self.log_settings.timestamps = d.logging.timestamps,
            "log_rotate" => self.log_settings.rotate_mb = d.logging.rotate_mb,
            "log_if_exists" => self.log_settings.if_exists = d.logging.if_exists,
            "log_header" => self.log_settings.header = d.logging.header,
            "log_lock_input" => self.log_settings.lock_input = d.logging.lock_input,
            "lock_arrangement" => {
                if self.tree.locked != d.lock_arrangement {
                    self.toggle_tree_lock(cx);
                }
                return;
            }
            _ => return,
        }
        self.save_settings();
        cx.notify();
    }

    pub(super) fn settings_page(&self, cx: &mut Context<Self>) -> gpui::AnyElement {
        let query = self
            .settings_search
            .as_ref()
            .map(|s| s.read(cx).text())
            .unwrap_or_default();
        let policy = Policy::default();
        let mut page = div()
            .w(px(size::TOOL_PAGE))
            .max_w_full()
            .px_6()
            .pt_8()
            .pb_8()
            .flex()
            .flex_col()
            .gap_5()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(
                        div()
                            .text_size(px(20.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(c(color::TEXT))
                            .child(myxterm_i18n::t("settings.title")),
                    )
                    .child(
                        div()
                            .text_color(c(color::TEXT_SECONDARY))
                            .child(myxterm_i18n::t("settings.subtitle")),
                    ),
            )
            .children(
                self.settings_search
                    .clone()
                    .map(|s| div().max_w(px(420.0)).child(s)),
            );
        let mut any = false;
        for section in SECTIONS {
            let rows: Vec<&SettingDef> = SETTINGS
                .iter()
                .filter(|d| d.section == section && matches(d, &query))
                .collect();
            if rows.is_empty() {
                continue;
            }
            any = true;
            let n = rows.len();
            let mut card = div()
                .rounded(px(size::R_LG))
                .bg(c(color::SURFACE))
                .border_1()
                .border_color(c(color::BORDER))
                .shadow(theme::elevation(1))
                .flex()
                .flex_col();
            let labels_row = rows.iter().any(|d| d.id == "environment_labels");
            for (i, def) in rows.into_iter().enumerate() {
                card = card.child(self.setting_row(def, i + 1 == n, &policy, cx));
            }
            page = page.child(
                div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .child(
                        div()
                            .text_size(px(size::UI_TEXT))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(c(color::TEXT))
                            .child(tr_section(section)),
                    )
                    .child(card)
                    .when(labels_row, |d| {
                        d.child(
                            div()
                                .pt_2()
                                .text_size(px(size::UI_TEXT))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(c(color::TEXT))
                                .child(myxterm_i18n::t("env.title")),
                        )
                        .child(self.env_labels_card(cx))
                    }),
            );
        }
        if !any {
            page = page.child(
                div()
                    .pt_8()
                    .flex()
                    .justify_center()
                    .text_color(c(color::TEXT_SECONDARY))
                    .child(myxterm_i18n::t_fmt(
                        "settings.no_match",
                        &[("query", query.trim())],
                    )),
            );
        }
        // The scroll container (Windows fix): `min_h_0()` is what makes the box scrollable.
        //
        // The content column above this page is a flex item without a height constraint, so a flex item's
        // default `min-height: auto` lets it grow to the content's height. The scroller then measures itself as
        // tall as its content, `scroll_max` is 0, and the wheel moves nothing — the page looks cut off and
        // cannot be pulled down. `min_h_0()` lets the box shrink to the viewport, so the content overflows it and
        // the box scrolls. The Hosts page already does this (workspace.rs: "home-scroll").
        //
        // `track_scroll` is not needed for the wheel, but it makes the scroll extent observable (and lets the
        // page be scrolled from the keyboard later).
        //
        // GPUI reserves space for a scrollbar (`scrollbar_width`, 0 by default) but never draws one, so the page
        // scrolls with no sign that there is more below. The thumb is drawn here, as a sibling of the scroller so
        // the scroll offset does not carry it away, and dragged by the handlers below.
        let (thumb_top, thumb_h, track_h) = self.settings_thumb();
        div()
            .size_full()
            .min_h_0()
            .relative()
            .flex()
            // A drag wanders off the 16 px strip and over the content, so the move and release handlers live on
            // the whole page; `settings_scroll_drag` makes them no-ops unless a drag is in progress.
            .on_mouse_move(cx.listener(Self::settings_scroll_move))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(Self::settings_scroll_release),
            )
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(Self::settings_scroll_release),
            )
            .child(
                div()
                    .id("settings-page")
                    .flex_1()
                    .min_w_0()
                    .min_h_0()
                    .overflow_y_scroll()
                    .track_scroll(&self.settings_scroll)
                    .bg(c(color::TERMINAL))
                    .flex()
                    .justify_center()
                    .text_size(px(size::UI_TEXT))
                    .child(page),
            )
            .child(
                div()
                    .id("settings-thumb")
                    .absolute()
                    .top(px(thumb_top))
                    .right(px(SCROLLBAR_INSET))
                    .w(px(SCROLLBAR_W))
                    .h(px(thumb_h))
                    .rounded(px(SCROLLBAR_W / 2.0))
                    .bg(c(color::SEPARATOR_STRONG))
                    .cursor_pointer()
                    .hover(|s| s.bg(c(color::TEXT_TERTIARY)))
                    .when(track_h <= 0.0, |d| d.hidden()),
            )
            // Only the press is tied to the strip: it is what starts a drag. The content below keeps its own
            // clicks because this strip is `SCROLLBAR_HIT` wide, at the window's right edge.
            .child(
                div()
                    .id("settings-scrollbar-hit")
                    .absolute()
                    .top_0()
                    .right_0()
                    .bottom_0()
                    .w(px(SCROLLBAR_HIT))
                    .on_mouse_down(MouseButton::Left, cx.listener(Self::settings_scroll_press)),
            )
            .into_any_element()
    }

    /// The Settings page's scrollbar thumb: its top and height in px, and the height of the track it travels.
    fn settings_thumb(&self) -> (f32, f32, f32) {
        thumb_geometry(
            f32::from(self.settings_scroll.bounds().size.height),
            f32::from(self.settings_scroll.max_offset().y),
            f32::from(self.settings_scroll.offset().y),
        )
    }

    /// Scrolls the page so the thumb sits at `y` (a y inside the track, in px).
    fn settings_scroll_to(&mut self, y: f32, cx: &mut Context<Self>) {
        let (_, thumb_h, track_h) = self.settings_thumb();
        if track_h <= 0.0 || thumb_h >= track_h {
            return;
        }
        let max = f32::from(self.settings_scroll.max_offset().y);
        let at = ((y - thumb_h / 2.0) / (track_h - thumb_h)).clamp(0.0, 1.0);
        let x = f32::from(self.settings_scroll.offset().x);
        self.settings_scroll
            .set_offset(gpui::point(px(x), px(-at * max)));
        cx.notify();
    }

    /// A press on the scrollbar track: the thumb jumps there and follows the pointer until it is released.
    fn settings_scroll_press(
        &mut self,
        ev: &gpui::MouseDownEvent,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.settings_scroll_drag = true;
        let track = self.settings_scroll.bounds();
        self.settings_scroll_to(f32::from(ev.position.y) - f32::from(track.top()), cx);
    }

    fn settings_scroll_move(
        &mut self,
        ev: &gpui::MouseMoveEvent,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.settings_scroll_drag {
            return;
        }
        let track = self.settings_scroll.bounds();
        self.settings_scroll_to(f32::from(ev.position.y) - f32::from(track.top()), cx);
    }

    fn settings_scroll_release(
        &mut self,
        _: &gpui::MouseUpEvent,
        _: &mut Window,
        _: &mut Context<Self>,
    ) {
        self.settings_scroll_drag = false;
    }

    fn setting_row(
        &self,
        def: &SettingDef,
        last: bool,
        policy: &Policy,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let id = def.id;
        let locked = policy.lock_of(id);
        let changed = self.setting_changed(id);
        let control: gpui::AnyElement = match id {
            "language" => self.language_chips(locked.is_none(), cx).into_any_element(),
            "theme" => self.theme_segments(locked.is_none(), cx).into_any_element(),
            "command_bar_pinned" => self
                .switch(
                    "set-pin",
                    self.bar_pinned,
                    locked.is_none(),
                    cx,
                    |ws, w, cx| {
                        w.dispatch_action(Box::new(ToggleCommandBar), cx);
                        let _ = ws;
                    },
                )
                .into_any_element(),
            "command_bar_labels" => self
                .switch(
                    "set-labels",
                    self.bar_labels,
                    locked.is_none(),
                    cx,
                    |ws, w, cx| {
                        w.dispatch_action(Box::new(ToggleCommandBarLabels), cx);
                        let _ = ws;
                    },
                )
                .into_any_element(),
            "highlight_output" => self
                .switch(
                    "set-highlight",
                    self.highlight,
                    locked.is_none(),
                    cx,
                    |ws, w, cx| {
                        ws.highlight = !ws.highlight;
                        crate::terminal_view::set_highlight(ws.highlight);
                        ws.save_settings();
                        w.refresh();
                        cx.notify();
                    },
                )
                .into_any_element(),
            "highlight_rich" => self
                .switch(
                    "set-highlight-rich",
                    self.highlight_rich,
                    locked.is_none() && self.highlight,
                    cx,
                    |ws, w, cx| {
                        ws.highlight_rich = !ws.highlight_rich;
                        crate::terminal_view::set_highlight_rich(ws.highlight_rich);
                        ws.save_settings();
                        w.refresh();
                        cx.notify();
                    },
                )
                .into_any_element(),
            "copy_on_select" => self
                .switch(
                    "set-copy-on-select",
                    self.copy_on_select,
                    locked.is_none(),
                    cx,
                    |ws, _, cx| {
                        ws.copy_on_select = !ws.copy_on_select;
                        crate::terminal_view::set_copy_on_select(ws.copy_on_select);
                        ws.save_settings();
                        cx.notify();
                    },
                )
                .into_any_element(),
            "mouse_paste" => self
                .segments_i18n(
                    "set-mouse-paste",
                    &[
                        ("seg.off", "Off"),
                        ("seg.right_click", "Right click"),
                        ("seg.middle_click", "Middle click"),
                        ("seg.both", "Both"),
                    ],
                    crate::app_settings::MousePaste::ALL
                        .iter()
                        .position(|c| *c == self.mouse_paste)
                        .unwrap_or(0),
                    locked.is_none(),
                    cx,
                    |ws, i| {
                        ws.mouse_paste = crate::app_settings::MousePaste::ALL
                            .get(i)
                            .copied()
                            .unwrap_or_default();
                        crate::terminal_view::set_mouse_paste(ws.mouse_paste);
                    },
                )
                .into_any_element(),
            "files_auto_open" => self
                .switch(
                    "set-files",
                    self.files_auto,
                    locked.is_none(),
                    cx,
                    |ws, _, cx| {
                        ws.files_auto = !ws.files_auto;
                        ws.save_settings();
                        cx.notify();
                    },
                )
                .into_any_element(),
            "option_as_meta" => {
                use crate::app_settings::OptionAsMeta as O;
                // Left and Right only where the sides can be told apart (macOS); elsewhere Off or On (both Alts).
                if crate::platform::IS_MAC {
                    let at = [O::Off, O::Left, O::Right, O::Both]
                        .iter()
                        .position(|o| *o == self.option_as_meta)
                        .unwrap_or(0);
                    self.segments_i18n(
                        "set-option-meta",
                        &[
                            ("seg.off", "Off"),
                            ("seg.left", "Left"),
                            ("seg.right", "Right"),
                            ("seg.both", "Both"),
                        ],
                        at,
                        locked.is_none(),
                        cx,
                        |ws, i| {
                            ws.option_as_meta = [O::Off, O::Left, O::Right, O::Both][i.min(3)];
                            crate::terminal_view::set_option_as_meta(ws.option_as_meta);
                        },
                    )
                    .into_any_element()
                } else {
                    self.segments_i18n(
                        "set-option-meta",
                        &[("seg.off", "Off"), ("seg.on", "On")],
                        usize::from(self.option_as_meta != O::Off),
                        locked.is_none(),
                        cx,
                        |ws, i| {
                            ws.option_as_meta = if i == 1 { O::Both } else { O::Off };
                            crate::terminal_view::set_option_as_meta(ws.option_as_meta);
                        },
                    )
                    .into_any_element()
                }
            }
            "rdp_client" => self
                .segments_i18n(
                    "set-rdp-client",
                    &[
                        ("seg.built_in", "Built-in"),
                        ("seg.system_app", "System app"),
                    ],
                    usize::from(self.rdp_client == crate::app_settings::RdpClient::System),
                    locked.is_none(),
                    cx,
                    |ws, i| {
                        ws.rdp_client = if i == 1 {
                            crate::app_settings::RdpClient::System
                        } else {
                            crate::app_settings::RdpClient::Builtin
                        };
                    },
                )
                .into_any_element(),
            "rdp_clipboard" => self
                .switch(
                    "set-rdp-clipboard",
                    self.rdp_clipboard,
                    locked.is_none(),
                    cx,
                    |ws, _, cx| {
                        ws.rdp_clipboard = !ws.rdp_clipboard;
                        crate::rdp_view::set_clipboard_allowed(ws.rdp_clipboard);
                        ws.save_settings();
                        cx.notify();
                    },
                )
                .into_any_element(),
            "restore_last_session" => self
                .switch(
                    "set-restore-last",
                    self.restore_last,
                    locked.is_none(),
                    cx,
                    |ws, _, cx| {
                        let on = !ws.restore_last;
                        ws.set_restore_last(on);
                        ws.save_settings();
                        cx.notify();
                    },
                )
                .into_any_element(),
            "connect_restored" => self
                .switch(
                    "set-connect-restored",
                    self.connect_restored,
                    locked.is_none(),
                    cx,
                    |ws, _, cx| {
                        ws.connect_restored = !ws.connect_restored;
                        ws.save_settings();
                        cx.notify();
                    },
                )
                .into_any_element(),
            "open_many_cold" => self
                .switch(
                    "set-open-cold",
                    self.open_many_cold,
                    locked.is_none(),
                    cx,
                    |ws, _, cx| {
                        ws.open_many_cold = !ws.open_many_cold;
                        ws.save_settings();
                        cx.notify();
                    },
                )
                .into_any_element(),
            "lock_arrangement" => self
                .switch(
                    "set-tree-lock",
                    self.tree.locked,
                    locked.is_none(),
                    cx,
                    |ws, _, cx| ws.toggle_tree_lock(cx),
                )
                .into_any_element(),
            "recent" => div()
                .text_color(c(color::TEXT_SECONDARY))
                .child(myxterm_i18n::t_fmt(
                    "settings.recent.saved",
                    &[("count", &self.recent.len().to_string())],
                ))
                .into_any_element(),
            "log_sessions" => self
                .switch(
                    "set-log",
                    self.log_settings.enabled,
                    locked.is_none(),
                    cx,
                    |ws, _, cx| {
                        ws.log_settings.enabled = !ws.log_settings.enabled;
                        ws.save_settings();
                        cx.notify();
                    },
                )
                .into_any_element(),
            "log_lock_input" => self
                .switch(
                    "set-log-lock",
                    self.log_settings.lock_input,
                    locked.is_none(),
                    cx,
                    |ws, _, cx| {
                        ws.log_settings.lock_input = !ws.log_settings.lock_input;
                        ws.save_settings();
                        cx.notify();
                    },
                )
                .into_any_element(),
            "log_folder" | "log_template" => {
                let input = self.log_inputs.as_ref().map(|(f, t)| {
                    if id == "log_folder" {
                        f.clone()
                    } else {
                        t.clone()
                    }
                });
                let error = match (id, &input) {
                    ("log_template", Some(t)) => myxterm_sessionlog::validate(&t.read(cx).text())
                        .err()
                        .map(|e| e.to_string()),
                    ("log_folder", _) => self.log_settings.root().err(),
                    _ => None,
                };
                div()
                    .w(px(300.0))
                    .flex()
                    .flex_col()
                    .gap_1()
                    .children(input)
                    .when_some(error, |d, e| {
                        d.child(
                            div()
                                .text_size(px(size::UI_SECONDARY))
                                .text_color(c(color::ERROR))
                                .child(e),
                        )
                    })
                    .into_any_element()
            }
            "log_format" => self
                .segments_i18n(
                    "set-log-format",
                    &[("seg.plain", "Plain"), ("seg.raw", "Raw")],
                    usize::from(self.log_settings.format == LogFormat::Raw),
                    locked.is_none(),
                    cx,
                    |ws, i| {
                        ws.log_settings.format = if i == 1 {
                            LogFormat::Raw
                        } else {
                            LogFormat::Plain
                        };
                    },
                )
                .into_any_element(),
            "log_timestamps" => self
                .segments_i18n(
                    "set-log-time",
                    &[
                        ("seg.off", "Off"),
                        ("seg.local", "Local"),
                        ("seg.utc", "UTC"),
                    ],
                    match self.log_settings.timestamps {
                        LogStamps::Off => 0,
                        LogStamps::Local => 1,
                        LogStamps::Utc => 2,
                    },
                    locked.is_none(),
                    cx,
                    |ws, i| {
                        ws.log_settings.timestamps = match i {
                            1 => LogStamps::Local,
                            2 => LogStamps::Utc,
                            _ => LogStamps::Off,
                        };
                    },
                )
                .into_any_element(),
            "log_if_exists" => self
                .segments_i18n(
                    "set-log-exists",
                    &[
                        ("settings.log_if_exists.new", "New file"),
                        ("settings.log_if_exists.append", "Append"),
                    ],
                    usize::from(
                        self.log_settings.if_exists == myxterm_sessions::LogIfExists::Append,
                    ),
                    locked.is_none(),
                    cx,
                    |ws, i| {
                        ws.log_settings.if_exists = if i == 1 {
                            myxterm_sessions::LogIfExists::Append
                        } else {
                            myxterm_sessions::LogIfExists::New
                        };
                    },
                )
                .into_any_element(),
            "log_header" => self
                .switch(
                    "set-log-header",
                    self.log_settings.header,
                    locked.is_none(),
                    cx,
                    |ws, _, cx| {
                        ws.log_settings.header = !ws.log_settings.header;
                        ws.save_settings();
                        cx.notify();
                    },
                )
                .into_any_element(),
            "log_rotate" => self
                .segments_i18n(
                    "set-log-rotate",
                    &[
                        ("seg.never", "Never"),
                        // Sizes are units, not words: the same text in every language.
                        ("", "10 MB"),
                        ("", "100 MB"),
                        ("", "1 GB"),
                    ],
                    LOG_ROTATE_MB
                        .iter()
                        .position(|m| *m == self.log_settings.rotate_mb)
                        .unwrap_or(0),
                    locked.is_none(),
                    cx,
                    |ws, i| {
                        ws.log_settings.rotate_mb = LOG_ROTATE_MB[i.min(LOG_ROTATE_MB.len() - 1)]
                    },
                )
                .into_any_element(),
            "data_location" => div()
                .w(px(300.0))
                .flex()
                .flex_col()
                .gap_1()
                .child(
                    div()
                        .flex()
                        .gap_2()
                        .items_center()
                        .text_color(c(color::TEXT))
                        .child(crate::about::install_kind()),
                )
                .child(
                    div()
                        .font_family(theme::MONO_FONT)
                        .text_size(px(size::UI_SECONDARY))
                        .text_color(c(color::TEXT_SECONDARY))
                        .child(crate::about::data_location()),
                )
                .when_some(myxterm_paths::layout().read_only(), |d, why| {
                    d.child(
                        div()
                            .text_size(px(size::UI_SECONDARY))
                            .text_color(c(color::WARN))
                            .child(why.to_string()),
                    )
                })
                .when_some(myxterm_paths::layout().portable_note(), |d, note| {
                    d.child(
                        div()
                            .text_size(px(size::UI_SECONDARY))
                            .text_color(c(crate::about::portable_note_color()))
                            .child(note.to_string()),
                    )
                })
                .into_any_element(),
            "saved_passwords" => div()
                .w(px(300.0))
                .text_size(px(size::UI_SECONDARY))
                .when(myxterm_paths::is_portable(), |d| {
                    d.text_color(c(color::WARN))
                        .child(crate::about::PORTABLE_PASSWORDS)
                })
                .when(!myxterm_paths::is_portable(), |d| {
                    d.text_color(c(color::TEXT_SECONDARY))
                        .child(crate::credentials_view::store_name_title())
                })
                .into_any_element(),
            "updates" => div()
                .flex()
                .items_center()
                .gap_3()
                .child(div().text_color(c(color::TEXT_SECONDARY)).child(
                    match self.upd.state.consent {
                        myxterm_update::schedule::Consent::Undecided => {
                            myxterm_i18n::t("settings.updates.not_chosen").into_owned()
                        }
                        myxterm_update::schedule::Consent::Off => {
                            myxterm_i18n::t("settings.updates.off").into_owned()
                        }
                        myxterm_update::schedule::Consent::On => {
                            self.upd.state.frequency.label().to_string()
                        }
                    },
                ))
                .child(
                    Self::button_kind(
                        "set-updates",
                        "",
                        myxterm_i18n::t("settings.open_updates").into_owned(),
                        ButtonKind::Secondary,
                    )
                    .on_click(cx.listener(|ws, _, window, cx| ws.open_updates(window, cx))),
                )
                .into_any_element(),
            "environment_labels" => div()
                .text_color(c(color::TEXT_SECONDARY))
                .child(
                    match myxterm_sessions::env_labels::installed().labels().len() {
                        0 => myxterm_i18n::t("settings.env_labels.none").into_owned(),
                        1 => myxterm_i18n::t("settings.env_labels.one").into_owned(),
                        n => myxterm_i18n::t_fmt(
                            "settings.env_labels.many",
                            &[("count", &n.to_string())],
                        ),
                    },
                )
                .into_any_element(),
            "terminal_font" => div()
                .font_family(theme::MONO_FONT)
                .text_color(c(color::TEXT_SECONDARY))
                .child("JetBrains Mono")
                .into_any_element(),
            _ => div()
                .text_color(c(color::TEXT_SECONDARY))
                .child(myxterm_i18n::t("settings.font.system"))
                .into_any_element(),
        };
        let marker = match def.needs {
            Needs::Now => None,
            Needs::Reconnect => Some(myxterm_i18n::t("settings.needs.reconnect")),
            Needs::Restart => Some(myxterm_i18n::t("settings.needs.restart")),
        };
        div()
            .min_h(px(56.0))
            .px_4()
            .py_3()
            .flex()
            .items_center()
            .gap_4()
            .when(!last, |d| d.border_b_1().border_color(c(color::SEPARATOR)))
            .child(
                div()
                    .flex_1()
                    .min_w(px(220.0))
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(c(color::TEXT))
                            .child(tr_label(def))
                            .when_some(marker, |d, m| {
                                d.child(
                                    div()
                                        .text_size(px(size::UI_SECONDARY))
                                        .font_weight(FontWeight::NORMAL)
                                        .text_color(c(color::TEXT_TERTIARY))
                                        .child(m),
                                )
                            }),
                    )
                    .child(
                        div()
                            .text_size(px(size::UI_SECONDARY))
                            .text_color(c(color::TEXT_SECONDARY))
                            .child(tr_help(def)),
                    )
                    .when_some(locked, |d, why| {
                        d.child(
                            div()
                                .flex()
                                .items_center()
                                .gap_1()
                                .text_size(px(size::UI_SECONDARY))
                                .text_color(c(color::WARN))
                                .child(icon("lock", 12.0, color::WARN))
                                .child(myxterm_i18n::t_fmt(
                                    "settings.locked_by",
                                    &[("origin", policy.origin), ("reason", why)],
                                )),
                        )
                    }),
            )
            .when(changed && locked.is_none(), |d| {
                d.child(
                    Self::button_kind(
                        SETTING_RESET_IDS[SETTINGS.iter().position(|s| s.id == id).unwrap_or(0)],
                        "refresh",
                        myxterm_i18n::t(if id == "recent" {
                            "settings.clear"
                        } else {
                            "settings.reset"
                        })
                        .into_owned(),
                        ButtonKind::Ghost,
                    )
                    .on_click(
                        cx.listener(move |ws, _, window, cx| ws.reset_setting(id, window, cx)),
                    ),
                )
            })
            .child(div().flex_none().child(control))
    }

    /// The language picker (APP-111): one chip per language the build ships, each in its own language, so a
    /// user who cannot read the current one can still find theirs.
    ///
    /// The chips wrap inside a bounded box. Without the bound the row would be as wide as eight chips, and the
    /// label column beside it (flex_1 + min_w_0) would be squeezed to nothing — its text then wrapped one
    /// character per line.
    fn language_chips(&self, enabled: bool, cx: &mut Context<Self>) -> impl IntoElement {
        let mut row = div().w(px(420.0)).max_w_full().flex().flex_wrap().gap_2();
        for lang in myxterm_i18n::Lang::all() {
            let on = self.lang == *lang;
            let picked = *lang;
            let name = lang.native_name();
            let count = myxterm_i18n::translated_count(*lang);
            row = row.child(
                focusable(div().id(lang.tag()))
                    .h(px(28.0))
                    .px(px(12.0))
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .rounded(px(size::R_MD))
                    .cursor_pointer()
                    .text_size(px(size::UI_SECONDARY))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(c(if on {
                        color::TEXT
                    } else {
                        color::TEXT_SECONDARY
                    }))
                    .when(on, |d| {
                        d.bg(c(color::RAISED))
                            .border_1()
                            .border_color(c(color::BORDER))
                            .shadow(theme::elevation(1))
                    })
                    .when(enabled, |d| {
                        d.on_click(cx.listener(move |ws, _, _window, cx| {
                            ws.set_language(picked, cx);
                        }))
                    })
                    .child(name)
                    .when(count < myxterm_i18n::total_count(), |d| {
                        // A half-finished translation says so instead of pretending to be complete.
                        d.child(
                            div()
                                .text_size(px(size::UI_SECONDARY))
                                .text_color(c(color::TEXT_TERTIARY))
                                .child(format!("{count}/{}", myxterm_i18n::total_count())),
                        )
                    }),
            );
        }
        row
    }

    fn theme_segments(&self, enabled: bool, cx: &mut Context<Self>) -> impl IntoElement {
        let mut track = div()
            .flex()
            .p(px(2.0))
            .gap(px(2.0))
            .rounded(px(size::R_LG))
            .bg(c(theme::segment_track()))
            .when(!enabled, |d| d.opacity(0.45));
        for (sid, choice, ic, key, english) in [
            (
                "set-theme-system",
                ThemeChoice::System,
                "monitor",
                "settings.theme.system",
                "System",
            ),
            (
                "set-theme-dark",
                ThemeChoice::Dark,
                "moon",
                "settings.theme.dark",
                "Dark",
            ),
            (
                "set-theme-light",
                ThemeChoice::Light,
                "sun",
                "settings.theme.light",
                "Light",
            ),
            (
                "set-theme-hc",
                ThemeChoice::HighContrast,
                "contrast",
                "settings.theme.high_contrast",
                "High contrast",
            ),
        ] {
            let on = self.theme_choice == choice;
            let label = if myxterm_i18n::has(key) {
                myxterm_i18n::t(key).into_owned()
            } else {
                english.to_string()
            };
            track = track.child(
                focusable(div().id(sid))
                    .h(px(26.0))
                    .px(px(10.0))
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .rounded(px(size::R_MD))
                    .cursor_pointer()
                    .text_size(px(size::UI_SECONDARY))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(c(if on {
                        color::TEXT
                    } else {
                        color::TEXT_SECONDARY
                    }))
                    .when(on, |d| {
                        d.bg(c(color::RAISED))
                            .border_1()
                            .border_color(c(color::BORDER))
                            .shadow(theme::elevation(1))
                    })
                    .when(enabled, |d| {
                        d.on_click(cx.listener(move |ws, _, window, cx| {
                            ws.set_theme_choice(choice, window, cx)
                        }))
                    })
                    .child(icon(
                        ic,
                        14.0,
                        if on {
                            color::ACCENT
                        } else {
                            color::TEXT_TERTIARY
                        },
                    ))
                    .child(label),
            );
        }
        track
    }

    /// A segmented choice (like the theme picker); `pick` sets the setting, which is then saved.
    pub(super) fn segments(
        &self,
        group: &'static str,
        labels: &[&'static str],
        selected: usize,
        enabled: bool,
        cx: &mut Context<Self>,
        pick: fn(&mut Workspace, usize),
    ) -> impl IntoElement {
        // Wraps instead of running past its card in narrow windows (five update frequencies, owner report).
        let mut track = div()
            .flex()
            .flex_wrap()
            .p(px(2.0))
            .gap(px(2.0))
            .rounded(px(size::R_LG))
            .bg(c(theme::segment_track()))
            .when(!enabled, |d| d.opacity(0.45));
        for (i, label) in labels.iter().enumerate() {
            let on = i == selected;
            track = track.child(
                focusable(div().id((group, i)))
                    .h(px(26.0))
                    .px(px(10.0))
                    .flex()
                    .items_center()
                    .rounded(px(size::R_MD))
                    .cursor_pointer()
                    .text_size(px(size::UI_SECONDARY))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(c(if on {
                        color::TEXT
                    } else {
                        color::TEXT_SECONDARY
                    }))
                    .when(on, |d| {
                        d.bg(c(color::RAISED))
                            .border_1()
                            .border_color(c(color::BORDER))
                            .shadow(theme::elevation(1))
                    })
                    .when(enabled, |d| {
                        d.on_click(cx.listener(move |ws, _, _, cx| {
                            pick(ws, i);
                            ws.save_settings();
                            cx.notify();
                        }))
                    })
                    .child(*label),
            );
        }
        track
    }

    /// [`segments`](Self::segments) whose labels are catalogue keys (`"seg.off"`, `"seg.plain"`): each is
    /// translated, and a key the catalogue does not have falls back to the English text passed alongside it.
    ///
    /// The English text stays in the call, next to the code that owns the choice, so the source reads as it
    /// always did; only the drawn text is translated.
    pub(super) fn segments_i18n(
        &self,
        group: &'static str,
        labels: &[(&'static str, &'static str)],
        selected: usize,
        enabled: bool,
        cx: &mut Context<Self>,
        pick: fn(&mut Workspace, usize),
    ) -> impl IntoElement {
        let mut track = div()
            .flex()
            .flex_wrap()
            .p(px(2.0))
            .gap(px(2.0))
            .rounded(px(size::R_LG))
            .bg(c(theme::segment_track()))
            .when(!enabled, |d| d.opacity(0.45));
        for (i, (key, english)) in labels.iter().enumerate() {
            let on = i == selected;
            let text = if myxterm_i18n::has(key) {
                myxterm_i18n::t(key).into_owned()
            } else {
                (*english).to_string()
            };
            track = track.child(
                focusable(div().id((group, i)))
                    .h(px(26.0))
                    .px(px(10.0))
                    .flex()
                    .items_center()
                    .rounded(px(size::R_MD))
                    .cursor_pointer()
                    .text_size(px(size::UI_SECONDARY))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(c(if on {
                        color::TEXT
                    } else {
                        color::TEXT_SECONDARY
                    }))
                    .when(on, |d| {
                        d.bg(c(color::RAISED))
                            .border_1()
                            .border_color(c(color::BORDER))
                            .shadow(theme::elevation(1))
                    })
                    .when(enabled, |d| {
                        d.on_click(cx.listener(move |ws, _, _, cx| {
                            pick(ws, i);
                            ws.save_settings();
                            cx.notify();
                        }))
                    })
                    .child(text),
            );
        }
        track
    }

    /// An on/off switch: 36 × 20 track, accent fill when on (DES-007 accent discipline: checked = accent).
    pub(super) fn switch(
        &self,
        id: &'static str,
        on: bool,
        enabled: bool,
        cx: &mut Context<Self>,
        toggle: fn(&mut Workspace, &mut Window, &mut Context<Workspace>),
    ) -> impl IntoElement {
        focusable(div().id(id))
            .w(px(36.0))
            .h(px(20.0))
            .flex_none()
            .rounded_full()
            .p(px(2.0))
            .flex()
            .when(on, |d| d.justify_end().bg(c(color::ACCENT_FILL)))
            .when(!on, |d| {
                d.bg(c(color::HOVER))
                    .border_1()
                    .border_color(c(color::CONTROL_BORDER))
            })
            .when(!enabled, |d| d.opacity(0.45))
            .when(enabled, |d| {
                d.cursor_pointer()
                    .on_click(cx.listener(move |ws, _, window, cx| toggle(ws, window, cx)))
            })
            .child(
                div()
                    .size(px(if on { 16.0 } else { 14.0 }))
                    .rounded_full()
                    .bg(c(if on {
                        color::ON_ACCENT
                    } else {
                        color::TEXT_SECONDARY
                    })),
            )
    }
}

/// Element ids of the per-row Reset buttons, in [`SETTINGS`] order.
const SETTING_RESET_IDS: [&str; 32] = [
    "reset-language",
    "reset-theme",
    "reset-pin",
    "reset-labels",
    "reset-ui-font",
    "reset-term-font",
    "reset-log",
    "reset-log-folder",
    "reset-log-template",
    "reset-log-format",
    "reset-log-time",
    "reset-log-exists",
    "reset-log-header",
    "reset-log-rotate",
    "reset-log-lock",
    "reset-highlight",
    "reset-highlight-rich",
    "reset-copy-on-select",
    "reset-mouse-paste",
    "reset-option-meta",
    "reset-files",
    "reset-env-labels",
    "reset-recent",
    "reset-tree-lock",
    "reset-rdp-tab",
    "reset-rdp-clipboard",
    "reset-restore-last",
    "reset-connect-restored",
    "reset-open-cold",
    "reset-data-location",
    "reset-saved-passwords",
    "reset-updates",
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_setting_is_findable_by_its_label_and_each_synonym() {
        for d in &SETTINGS {
            assert!(matches(d, d.label), "{} by its label", d.id);
            for s in d.synonyms {
                assert!(matches(d, s), "{} by synonym {s}", d.id);
            }
        }
    }

    #[test]
    fn font_finds_both_the_interface_and_the_terminal_font() {
        let hits: Vec<&str> = SETTINGS
            .iter()
            .filter(|d| matches(d, "font"))
            .map(|d| d.id)
            .collect();
        assert!(
            hits.contains(&"ui_font") && hits.contains(&"terminal_font"),
            "{hits:?}"
        );
    }

    #[test]
    fn search_is_word_wise_and_case_insensitive() {
        let d = SETTINGS
            .iter()
            .find(|d| d.id == "files_auto_open")
            .expect("row");
        assert!(matches(d, "SFTP auto"));
        assert!(!matches(d, "sftp zzz"));
        assert!(matches(d, ""), "empty query shows everything");
    }

    #[test]
    fn ids_are_unique_and_every_section_is_listed() {
        let mut ids: Vec<&str> = SETTINGS.iter().map(|d| d.id).collect();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), SETTINGS.len());
        for d in &SETTINGS {
            assert!(
                SECTIONS.contains(&d.section),
                "{} in unknown section {}",
                d.id,
                d.section
            );
        }
        assert_eq!(SETTING_RESET_IDS.len(), SETTINGS.len());
    }

    #[test]
    fn a_policy_lock_names_its_setting_and_reason() {
        let p = Policy {
            origin: "policy test",
            locked: vec![("files_auto_open", "set by your administrator")],
        };
        assert_eq!(
            p.lock_of("files_auto_open"),
            Some("set by your administrator")
        );
        assert_eq!(p.lock_of("theme"), None);
    }

    /// TERM-014: every logging option has a row in its own section, findable by "log".
    #[test]
    fn logging_rows_are_in_the_logging_section_and_found_by_log() {
        let rows: Vec<&str> = SETTINGS
            .iter()
            .filter(|d| d.section == "Logging")
            .map(|d| d.id)
            .collect();
        assert_eq!(
            rows,
            [
                "log_sessions",
                "log_folder",
                "log_template",
                "log_format",
                "log_timestamps",
                "log_if_exists",
                "log_header",
                "log_rotate",
                "log_lock_input"
            ]
        );
        for id in rows {
            let d = SETTINGS.iter().find(|d| d.id == id).expect("row");
            assert!(matches(d, "log"), "{id}");
            assert_eq!(d.needs, Needs::Reconnect, "{id} applies to new logs");
        }
    }

    #[test]
    fn only_rows_whose_change_waits_say_so() {
        let restart: Vec<&str> = SETTINGS
            .iter()
            .filter(|d| d.needs == Needs::Restart)
            .map(|d| d.id)
            .collect();
        assert_eq!(restart, ["ui_font"]);
    }

    /// APP-101: where the data is and what happens to passwords are found by what people type.
    #[test]
    fn portable_and_password_questions_find_the_security_rows() {
        let hits = |q: &str| -> Vec<&str> {
            SETTINGS
                .iter()
                .filter(|d| matches(d, q))
                .map(|d| d.id)
                .collect()
        };
        assert_eq!(hits("portable"), ["data_location", "saved_passwords"]);
        assert!(hits("usb").contains(&"data_location"));
        assert!(hits("password").contains(&"saved_passwords"));
        assert!(hits("keychain").contains(&"saved_passwords"));
    }

    /// The scrollbar's geometry, from the scroll state alone: (thumb top, thumb height, track height).
    fn thumb_of(view_h: f32, max: f32, offset_y: f32) -> (f32, f32, f32) {
        thumb_geometry(view_h, max, offset_y)
    }

    #[test]
    fn a_page_that_fits_has_no_thumb() {
        // Nothing to scroll: no thumb, and nothing to drag.
        assert_eq!(thumb_of(600.0, 0.0, 0.0), (0.0, 0.0, 0.0));
        // The first frame, before the scroller has bounds.
        assert_eq!(thumb_of(0.0, 0.0, 0.0), (0.0, 0.0, 0.0));
    }

    #[test]
    fn the_thumb_is_as_tall_as_the_visible_share_of_the_page() {
        // Half the page is visible: the thumb is half the track.
        let (_, h, track) = thumb_of(600.0, 600.0, 0.0);
        assert!((h - 300.0).abs() < 0.01, "{h}");
        assert_eq!(track, 600.0);
        // A very long page still gets a thumb a pointer can grab.
        let (_, h, _) = thumb_of(600.0, 60_000.0, 0.0);
        assert_eq!(h, SCROLLBAR_MIN);
        // A page barely taller than the viewport gets a thumb that nearly fills the track.
        let (_, h, track) = thumb_of(600.0, 20.0, 0.0);
        assert!(h < track && h > track * 0.9, "{h} of {track}");
    }

    #[test]
    fn the_thumb_travels_from_top_to_bottom_with_the_offset() {
        let max = 600.0;
        let (top, h, track) = thumb_of(600.0, max, 0.0);
        assert_eq!(top, 0.0, "scrolled to the top: the thumb is at the top");
        let (top_end, _, _) = thumb_of(600.0, max, -max);
        assert!(
            (top_end - (track - h)).abs() < 0.01,
            "scrolled to the bottom: the thumb is at the bottom ({top_end} vs {})",
            track - h
        );
        let (mid, _, _) = thumb_of(600.0, max, -max / 2.0);
        assert!((mid - (track - h) / 2.0).abs() < 0.01, "{mid}");
    }

    #[test]
    fn an_offset_past_the_end_keeps_the_thumb_on_the_track() {
        // GPUI clamps the offset itself, but a stale handle must never put the thumb off the track.
        let (top, h, track) = thumb_of(600.0, 600.0, -9_000.0);
        assert!(top + h <= track + 0.01, "{top} + {h} > {track}");
        let (top, _, _) = thumb_of(600.0, 600.0, 9_000.0);
        assert_eq!(top, 0.0);
    }

    /// The scrollbar is a sibling of the scroller, never a child: a child would be painted at the scroller's
    /// origin plus the scroll offset, so it would move with the content instead of staying at the window's edge.
    #[test]
    fn the_scrollbar_is_drawn_beside_the_scroller_not_inside_it() {
        let src = include_str!("settings_page.rs");
        let start = src.find("fn settings_page(").expect("the page function");
        let body = &src[start..];
        let end = body
            .find("\n    fn setting_row(")
            .expect("the next function");
        let body = &body[..end];
        let thumb = body.find("\"settings-thumb\"").expect("the thumb");
        let scroller = body.find("\"settings-page\"").expect("the scroller");
        // The scroller closes before the thumb opens: siblings under one parent.
        let after_scroller = &body[scroller..thumb];
        assert!(
            after_scroller.contains(".child(page),\n            )"),
            "the scroller is closed before the thumb is added"
        );
    }

    /// A drag that wanders off the 16 px strip must still follow the pointer, so the move and release handlers
    /// are on the whole page rather than on the strip.
    #[test]
    fn a_drag_is_followed_across_the_whole_page() {
        let src = include_str!("settings_page.rs");
        let start = src.find("fn settings_page(").expect("the page function");
        let body = &src[start..];
        let end = body
            .find("\n    fn setting_row(")
            .expect("the next function");
        let body = &body[..end];
        // The outer container carries the move and release handlers; the strip carries only the press.
        let outer = body
            .find(".on_mouse_move(cx.listener(Self::settings_scroll_move))")
            .expect("the move handler on the page");
        let press = body
            .find(".on_mouse_down(MouseButton::Left, cx.listener(Self::settings_scroll_press))")
            .expect("the press handler on the strip");
        assert!(outer < press, "the move handler is on the outer page");
    }
}
