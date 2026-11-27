# Changelog

All notable changes are documented here. Format: [Keep a Changelog](https://keepachangelog.com/en/1.1.0/); versioning: [SemVer](https://semver.org/).

## [Unreleased]
### Fixed
- Files transfers (Fable review PTY_TAP_AND_FILES_R1): every transfer now uses its own random hidden temporary file and never deletes an existing one, so two tabs downloading the same name can't commit each other's bytes; verification goes through the open file; SHA-256 is on by default. Overwrite replaces only the version the card showed (it asks again if the file changed), new names can't clobber (hard link), a failed replace says where both files are, and replaced files keep their permissions and symlinks.
- Conflict, delete and new chmod confirmations work from the keyboard (Tab/arrows, Enter/Space, Esc = safe choice); on PROD they show the PROD plate, have no Enter default and need a second press for Overwrite/Delete/chmod. A pending question no longer stalls the rest of the transfer queue.
- Open terminal here sends the folder as data (base64) to a constant script, safe under every login shell (tested with sh, bash, zsh, dash, tcsh).
- OSC 7: exact host matching only (no short-name or first-octet matches), invisible Unicode format characters refused, reports coalesced (no allocation, no queue growth under a flood). The PTY tap moved to its own crate; the terminal crate forbids `unsafe` again.
- Recursive delete refuses a folder that turned into a link while deleting and keeps its 10,000-item cap while deleting; chmod refuses symlinks.

### Added
- Themes (Fable UI R2 #2): Dark, Light, High contrast and Follow system (View menu, palette); the choice is saved in settings.toml; the terminal scheme switches with it (Night / Day / High contrast). Colour constants are roles mapped per theme in one place, with a test that every theme meets 4.5:1 text (7:1 in high contrast) and 3:1 control borders on every plane. Control borders and the LOCAL band were raised to >= 3:1 in dark too.
- Hosts list view: Cards / List switch on the Hosts tab; the list is virtualized (name, address, folder, environment, open dot, band) and is the default above 200 hosts.
- Type floor (UI_SPEC §9, Fable UI R2 #4): `size::CAPTION` 12 px for hints and captions, `size::TAG` 11 px (12 px on Windows) for tags and keycaps; no 10 px text left in the workspace, Tunnels and Network tools (Credentials, Files, editor follow after their open work merges).
- Tunnels: the SSH server is chosen with a search over saved sessions (environment shown) or an explicit user@host; nothing is preselected, so a tunnel never silently rides a PROD host (Fable UI R2 #3).
- Keyboard: Tab / Shift-Tab move between buttons, toolbar, tabs, host cards, tiles, menu rows and tool chips (not inside terminals or text fields); a visible ring shows the keyboard focus; Enter / Space press the focused control (Fable UI R2 #1).
- Multi-input safety (Fable UI R2 B1): PROD panes excluded by default (badge), include them only via a second click in the persistent MULTI-INPUT strip (N of M panes, Stop); focus ring separate from the participation ring.
- Close guard keyboard path (B2/B3): Cancel selected by default, Tab/arrows switch, Enter/Space press, Esc cancels; closing one live pane of a split asks too.
- Tunnels and Network tools in the ☰ menu and palette (reachable on Windows/Linux); test guards it.
- **RDP and VNC sessions in the system client (SESS-111, partial)**: new RDP and VNC tiles in the session editor (host, port, RDP user name, full screen, FreeRDP trust-on-first-use) with their own icons on cards, rows and the palette. Opening one starts the platform client and opens no tab: macOS Windows App through a temporary `.rdp` file (FreeRDP from Homebrew when no Microsoft app is installed) and Screen Sharing for `vnc://`; Windows `mstsc.exe`, or TigerVNC / RealVNC / TightVNC / UltraVNC; Linux Remmina, FreeRDP or `vncviewer`. The banner says "Opened … in <client>" or exactly why not (with what to install). No password is ever written or passed: the `.rdp` file holds address, user and screen mode, sits in a private folder (0600) and is deleted after launch. PROD sessions need a second open. Optional "via SSH": a local forward through a saved SSH session (tunnel engine, keys/agent), then the client connects to 127.0.0.1.
- **Mosh sessions (PROTO-002, partial)**: runs the system `mosh` in a tab (`mosh --ssh="ssh -p N" -- user@host`, the `--ssh` value built only from validated fields), MOSH identity strip; when mosh is missing the banner gives the install command for the OS (WSL on Windows). Finds Homebrew/MacPorts mosh even when the app starts with a minimal PATH.
- **Local shell profiles (TERM-111, partial)**: the Local shell type has a Shell picker: the default, every shell in `/etc/shells` and on PATH (zsh, bash, fish, nushell, pwsh), and on Windows PowerShell 7/5, cmd, Git Bash, MSYS2, Cygwin and WSL distributions (`wsl.exe -d <name>`). Detected on demand, off the UI thread; saved per session and re-checked when it opens (a missing shell falls back to the default with a notice). Splits and duplicated tabs keep the session's shell.
- **Password managers as credential sources (VAULT-102, partial)**: a named credential's secret can live in 1Password (`op://` reference, unlocked by the 1Password app), Bitwarden (item id, needs an existing `bw unlock` session) or KeePassXC (.kdbx + entry; the database password is asked once and goes only to keepassxc-cli's stdin). The secret is fetched through the vendor CLI only when it is released, after the host-scope check, and never cached; failures never fall back to another secret. Credentials tab: "Secret comes from" chips, reference fields and a Test button that shows the CLI's path and version and the secret's length, never the value. Not yet verified against the real CLIs or on Windows/Linux.
- Files transfer integrity (XFER-002, partial): every upload and download writes `<name>.myxterm-part` first (created exclusively; a symlink there is never followed), keeps the modification time, checks size and date, then moves the file into place: posix-rename when replacing (or a rename-aside fallback that puts the old file back on failure, reported as such), a no-clobber hard link for new local files. Success is shown only after verification ("size verified" or, with the new SHA-256 toggle in the Files toolbar, "SHA-256 verified" by running `sha256sum`/`shasum` through the same connection); partial files are removed on failure and cancel.
- Files conflict policy (XFER-102, partial): an existing target is never overwritten silently. An inline card in the transfers strip names the host and full path with size and date on both sides and offers Skip, Rename ("name (1).ext"), Newer only and Overwrite, with "apply to the other N in this batch" (one drop or one upload dialog is one batch).
- Follow terminal folder (SFTP-003, TERM-011, partial): the terminal now reads OSC 7 working-directory reports (strictly validated). The Files panel can follow them (toggle, off by default) or jump once ("Go to terminal folder"), only when the report names the bound host; after a nested ssh it shows "The terminal is on a different host" and stays put. Shell snippets: `docs/user/OSC7.md`.
- Files operations (SFTP-004, partial): F2 rename (never replaces), delete with a confirmation naming host and path (folders are counted first: "Delete, including N items"; Enter never confirms; at most 10,000 items; symlinks removed, not followed), permissions (⌘I / Ctrl+I: octal or checkboxes), copy path; "Open a terminal here" (SFTP-105) opens a pane on the same connection that starts in the selected or current folder (the path is quoted, never interpreted).
- Tunnels tab (Shell > Tunnels, palette): saved local / remote / SOCKS forwards through a saved session or user@host; Start/Stop, live state (Up, reconnecting, failed with reason), conflict warnings, Open in browser for web targets, autostart (never for PROD). Tunnels keep running when the tab is closed. Verified against a lab VM: banner read through the forward, no ssh left after Stop.
- Command palette (⌘⇧P / Ctrl+Shift+P, Shell > Command Palette…): one fuzzy list of every command and every saved or ~/.ssh/config host; typing user@host offers "Connect to …"; ↑↓ ↩ esc. The main menu and the palette share one command list (unit-tested: unique ids, no ⌘ shortcuts off macOS). Quit asks first when sessions are live.
- Close guard: closing tabs that still hold live sessions asks first ("N live sessions will be disconnected"); PROD needs a click, Enter never confirms there. Tab right-click: Duplicate tab (SSH reuses the connection), Split right, Close, Close other tabs, Close tabs to the right.
- SSH engine, Fable review R1 fixes (`docs/reviews/ssh/SSH_ENGINE_R1_response.md`):
  - **Flow control:** per-channel byte-capped pump, so one unread channel closes only itself and never stalls the shell, keepalives or disconnect.
  - **known_hosts:** unreadable entries still pin their host, and a BOM is stripped. `KnownHosts::add` appends like OpenSSH (follows symlinks, takes a file lock) and only for unknown hosts.
  - **Cleanup:** works without an ambient runtime, and a cancelled connect closes its socket.
  - **Broker:** outcome and notice callbacks, verified host key in prompts, `SkipKey`, and the stored-secret release rule.
  - **Keyboard-interactive:** fixed attempt ledger, sanitised server text, prompt cap.
  - **Auth:** agent timeouts and touch pause, one public-key offer budget and fingerprint pick, SHA-1 RSA signatures only with a per-hop legacy flag.
  - **Connection state:** `Connection::closed()`, and negotiated algorithms in `HopInfo`.
  - **Tests:** 14 in-process regression tests and 1 new Docker fixture test.
- Network tools tab (Tools > Network tools, TOOL-001): ping with per-reply RTT bars, summary and sparkline; TCP port check (up to 64 ports, 16 at a time: open, closed or filtered; a reachability check, not a scanner); DNS A/AAAA lookup through the system resolver with timing; traceroute (30 hops); Wake-on-LAN (`:`/`-`/Cisco MAC formats). Every run is explicit, cancellable and time-limited on its own thread; system `ping`/`traceroute`/`tracert` get structured arguments, never a shell. Copy results; the target is prefilled from the active SSH tab or selected session. Windows/Linux parsers are tested on sample output only.
- Command toolbar in the tab bar (MobaXterm's ribbon, compact): Split right, Split down, Change layout, Multi-input (highlighted while on), Find, Files panel, Credentials, each with a tooltip showing its shortcut; and a main menu (☰) listing every command by section with shortcuts. It is the menu on Windows/Linux, where GPUI has no native menu bar.
- **Serial and Telnet sessions (SER-001, PROTO-001, partial)**: new session types in the editor. Serial: port chips from on-demand discovery (USB VID:PID and product name, Refresh; macOS lists `/dev/cu.*` only), baud chips 9600–115200 plus custom, data bits, parity, stop bits, flow control (none, RTS/CTS, XON/XOFF), vendor presets (Cisco, Juniper, Arista, FortiGate: 9600 8N1, with their doc links), BREAK length; Send BREAK in the identity strip (⌘⌥B / Ctrl+Shift+Alt+B); busy, permission (Linux `dialout` hint) and unplug errors end in a clear DISCONNECTED state. Telnet: host and port (23), option negotiation (SGA, ECHO, TTYPE, NAWS, BINARY) without loops, and a TELNET · unencrypted identity strip. Terminal sessions can now run on any byte stream (`Session::spawn_stream`), with bounded input and connecting off the UI thread.
- Credentials tab (Shell > Credentials): named logins stored only in the macOS Keychain / Windows Credential Manager / Linux Secret Service; add, change secret, delete (confirm), usage count per credential; secrets typed into masked fields that are cleared right after use and never shown again. Demo mode uses a throw-away memory store.
- Session editor: "Sign in with" picker (SSH keys / agent or a named credential); the credential's login name is used when Username is empty. Automatic password entry waits for the sign-in broker (DES-005 B4).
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
- **CI builds the desktop app on Linux, macOS and Windows** (`fast` profile) and uploads unsigned 7-day preview artifacts (Linux binary,
  zipped `MyXterm.app`, `myxterm.exe`); `myxterm --version` launch smoke check; Linux enables GPUI's Wayland + X11 backends;
  `release-build.yml` (fat LTO, manual or on tags); `.gitattributes` keeps LF on Windows checkouts.
- **v0.3 visual pass (Fable DES-004)**: pinned **Hosts** start tab with host cards (environment band: solid PROD / dashed STG / dotted LAB, kind tile,
  `user@host › via jump`, open state), folder sections with environment mix, search with flat results, first-run tiles; 28 original SVG icons;
  restyled tab bar (environment strip, type icons, hover close), single-line Sessions tree with outlined plates, keycap hints, demo inventory (`MYXTERM_DEMO=1`).
- **PuTTY and SecureCRT session parsers** (`crates/sessions`: `putty::parse_reg` / `parse_unix_dir`, `securecrt::parse_xml` / `parse_ini_dir`): SSH sessions, folders and SSH options, stable ids (idempotent re-import), bounded and fuzz-tested; saved SecureCRT passwords are counted, never read; proxy/firewall settings reported. Import menu not wired yet (SESS-006, SESS-008).
- **MobaXterm import** (File → Import MobaXterm Sessions…, Hosts → Import): SSH sessions and folders, idempotent, never reads passwords; summary banner.
- Files panel engine tested on a real host (opt-in `crates/files/tests/lab.rs`): 1 MiB round trip byte-exact over the session's ControlMaster.
- **Scrollback search** (TERM-006, partial): ⌘F / Ctrl+Shift+F find bar overlaid at the top right of the terminal (never resizes it), plain or regex,
  case toggle (⌥C / Alt+C) and regex toggle (⌥R / Alt+R), "3 of 41" count capped at 1000+, Enter / ⇧Enter for older / newer match, Esc back to the terminal;
  all matches near the view highlighted, the current one emphasised and scrolled into view. `Session::search` / `find` / `find_step` in `crates/terminal`.
- **Default terminal scheme "MyXterm Night"** on the `#101319` terminal plane, plus light and high-contrast variants (`Palette::dark/light/high_contrast`),
  with a WCAG contrast test (ANSI ≥ 4.5:1, bright black ≥ 3:1, high contrast ≥ 7:1). Terminal padding 8 px × 6 px, snapped to device pixels at any scale.
- Windows/Linux: Ctrl+Shift+C / Ctrl+Insert copy and Ctrl+Shift+V / Shift+Insert paste in the terminal (plain Ctrl+letter stays with the shell).
- **Native SSH engine** `crates/ssh` (`myxterm-ssh`, russh 0.65.4, ADR-0004; not wired into the app yet): `connect(config, broker)` with
  known_hosts verification for every hop (plain, hashed, `[host]:port`, wildcards; changed / `@revoked` / `@cert-authority`-only refused before
  any credential; unknown asks the broker; separate atomic `KnownHosts::add`), transport-neutral auth broker (agent → key files → password →
  keyboard-interactive, each asked once per hop, never auto-retried), ProxyJump chains, PTY shell with resize, exec with quoted argv, SFTP
  with a no-hang missing-subsystem error, loopback-only local forwards that stop on drop, keepalive, drop disconnects every hop.
  Tests: 22 unit + 17 in-process server tests; 9 Docker-fixture interop tests (`MYXTERM_SSH_FIXTURES=1`) incl. OpenSSH known_hosts interop
  both ways; opt-in lab test (`MYXTERM_LAB_SSH`).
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
