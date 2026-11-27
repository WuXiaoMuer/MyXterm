# Changelog

All notable changes are documented here. Format: [Keep a Changelog](https://keepachangelog.com/en/1.1.0/); versioning: [SemVer](https://semver.org/).

## [Unreleased]
### Added
- SSH tunnel engine (`crates/tunnels`, TUN-001, no UI yet): local, remote and dynamic (SOCKS) tunnels with groups, autostart (never a PROD carrier) and a `tunnels.toml` store; loopback by default, a LAN bind needs explicit consent and is reported as a risk; duplicate listen addresses are flagged; a busy local port fails before start ("port 8080 on 127.0.0.1 is already in use"). Runs the system `ssh -N` with structured arguments (key/agent auth only for now), reconnects with bounded backoff (max 60 s), and stops ssh with its whole process group; leftovers from a crash are closed through a private per-tunnel control socket.
- Split view: Split Right (⌘D) / Split Down (⌘⇧D), Alt+Shift+= / Alt+Shift+- on Windows/Linux; up to 9 panes per tab in columns, rows or grid (Change Split Layout); next/previous pane (⌘] / ⌘[), click to focus, ⌘W closes the focused pane. SSH splits reuse the tab's connection: no second login.
- Multi-input (MobaXterm's MultiExec): type once into every pane of a tab (⌘⌥I / Ctrl+Shift+I); amber outline and MULTI-INPUT badge on each pane; PROD tabs need a second toggle.
- Favorites: Add to / Remove from favorites in the session menu; a FAVORITES group at the top of the sidebar and the Hosts tab.
- Drag a saved session onto a sidebar folder (or onto SAVED for the top level) to move it.
- PROD safety: editing where/how a PROD session connects (host, user, port, jump, key, remote command, credential, agent forwarding on) or lowering its environment shows the exact changes and needs a second Save (DES-005 M9).
- Windows/Linux conventions: Ctrl+Shift app shortcuts (⌘ on macOS), Alt+1…9 tabs, Shift+Insert/Ctrl+Insert clipboard, PowerShell local shell and System32 OpenSSH on Windows, platform-correct key hints and labels; a test parses every shortcut so a bad binding can't crash startup.
- File > Import PuTTY Sessions… / Import SecureCRT Sessions…, and an Import source picker on the Hosts tab.
- Session editor (⌘N, Shell > New Session…, "New host", sidebar +): SSH or Local shell; Basic settings (host, user, port, name,
  environment); Advanced SSH (key file picker, remote command, keepalive, compression, X11, agent forwarding with a warning),
  Network (jump hosts, connect timeout), Bookmark (folder with existing-folder chips, notes, favorite); live copyable `ssh` preview;
  validation; ⌘↩ save, ⇧⌘↩ save & connect.
- Session actions: right-click on a session row or host card, Shell > Session Actions… (⇧F10), Edit (⌘E), Duplicate (⌘D),
  Copy as ssh command, Delete with a second-click confirmation. Folder menu: New session here, Open all, Rename, Remove folder
  (sessions move up one level).
- Saved Local-shell sessions with a start directory.
- Reusable text field (selection, clipboard, IME) adapted from GPUI's input example.
- `cargo xtask run` and the `fast` build profile (one-file rebuild ~2 s); `MYXTERM_TRACE_STARTUP=1`.
- **Files panel restyle (DES-004 §3.3, SFTP-001)**: binding header (`user@host` in mono, environment band and plate), clickable breadcrumbs that collapse
  the middle plus an editable path field (Enter navigates, Esc reverts, `~` and relative paths), icon toolbar with tooltips (up, refresh, new folder,
  upload, download, hidden files), virtualized 24 px list with sortable Name/Size/Modified columns (folders first), middle-ellipsis names, human sizes,
  relative times under 7 days, `rwxr-xr-x` permissions; keyboard (arrows, Enter, Backspace/⌘↑ or Alt+↑, F5/⌘R or Ctrl+R, ⌘L/Ctrl+L, ⇧⌘N, ⇧⌘.);
  loading line, empty, permission-denied/error (Retry) and disconnected (Reconnect) states; Windows shows a clear "needs the built-in engine (M06)" state;
  drag-and-drop upload onto the list or a folder row; transfers strip with progress bars, cancel and a 50-entry history.
  Engine (`crates/files`): `mkdir`, `cancel` (no partial files left), `NotADirectory` / `TransferCancelled` / `OperationFailed` events, disconnect
  detection, browsing served concurrently with a bounded FIFO transfer queue; 6 new engine tests against the local `sftp-server` (no SSH needed).
- **v0.3 visual pass (Fable DES-004)**: pinned **Hosts** start tab with host cards (environment band: solid PROD / dashed STG / dotted LAB, kind tile,
  `user@host › via jump`, open state), folder sections with environment mix, search with flat results, first-run tiles; 28 original SVG icons;
  restyled tab bar (environment strip, type icons, hover close), single-line Sessions tree with outlined plates, keycap hints, demo inventory (`MYXTERM_DEMO=1`).
- **PuTTY and SecureCRT session parsers** (`crates/sessions`: `putty::parse_reg` / `parse_unix_dir`, `securecrt::parse_xml` / `parse_ini_dir`): SSH sessions, folders and SSH options, stable ids (idempotent re-import), bounded and fuzz-tested; saved SecureCRT passwords are counted, never read; proxy/firewall settings reported. Import menu not wired yet (SESS-006, SESS-008).
- **MobaXterm import** (File → Import MobaXterm Sessions…, Hosts → Import): SSH sessions and folders, idempotent, never reads passwords; summary banner.
- Files panel engine tested on a real host (opt-in `crates/files/tests/lab.rs`): 1 MiB round trip byte-exact over the session's ControlMaster.
- **v0.2 workstation layout**: Sessions sidebar (Local, Saved with nested folders and environment tags, read-only `~/.ssh/config` import), filter box with keyboard navigation,
  double-click/Enter to connect, open-state dots, ⌘B toggle, ⌘Enter in quick connect saves; `crates/sessions` (TOML store + ssh_config import, 6 tests).
- Terminal: text input through the macOS input system (correct for all layouts, dead keys, dictation; IME pre-edit drawn at the cursor), wide-character (CJK/emoji) rendering,
  session-ended bar that never hides the last output.
- **v0.1 macOS app** (`apps/desktop`, `crates/terminal`, `cargo xtask bundle-macos`): GPUI window, local shell tabs, colours, scrollback, selection and copy,
  paste guard (multi-line + hidden characters), zoom, identity strip, status bar, About tab, ⌘K quick connect via system OpenSSH. 42 tests.
- Engineering constitution (`CLAUDE.md`), task-card plan (`prompts/`), performance budget, UI/UX specification v1.1, update-system design.
- Independent Fable reviews: PERF-001, DES-001 (R1–R2), DES-002, DES-003.
- Environment audit and access status (T0.1).
- Apache-2.0 license, NOTICE, README, security policy, contribution guide (DCO), code of conduct, governance, roadmap, GitHub templates (T0.2).
- Cargo workspace with pinned toolchain (Rust 1.100.0) and `cargo xtask status [--check]`; machine-readable `docs/features.toml` (102 features) and `docs/bugs.toml` (REG-001…025); generated `docs/PROJECT_STATUS.md`; `docs/ENGINEERING_RULES.md` (T0.3).
