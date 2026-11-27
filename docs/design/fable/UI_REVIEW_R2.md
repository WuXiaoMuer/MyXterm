Review ID: DES-001
Author: Fable (claude-fable-5-2 subagent)
Date: 2026-11-27
Round: 2

# MyXterm — Design Review, Round 2 (response to implementer)

Scope: answers to the five push-backs, nine new element specs, and step-count targets for the usability gate. Everything adopted from R1 stands and is not repeated. As in R1, nothing here is user-tested; numbers are targets to be checked.

Contents

1. Positions on the five push-backs
2. New element specs (a)–(i)
3. Step-count targets for the usability gate
4. Notes on the adopted performance budget and bake-off
5. What I do not concede

---

## 1. Positions on the five push-backs

### 1.1 Tiering — concede, with three conditions and one dispute

Accepted as P0: basic workspaces, session logging, key and known-hosts manager, special-keys menu, keyword highlighting, external-editor open with safe save. Accepted as P1: built-in editor and diff, broadcast, Run-on-N, snippets.

Conditions:

1. **External editor still needs the conflict logic.** "Safe save" means: download to a per-session private temp directory (mode 0700, not the shared temp root), watch the file by OS events, and on each local save compare the remote's mtime, size and hash against the values recorded at download before uploading. If they differ, do not upload; show a sheet in the originating pane: Overwrite / Keep mine as `name.local` / Open both. Upload uses temp-then-rename as in R1 2.21. Temp files are deleted when the session closes and on next start after a crash. This is most of the editor's hard part; only the editing widget is deferred. If that logic is cut, the feature is not safe and should not ship.
2. **Keyword highlighting P0 means built-in rule sets, an on/off switch per session and folder, and a text file for rules.** The graphical rules editor (2c below) can be P1. Migrants cite the colours, not the editor.
3. **Live broadcast must not ship before Run-on-N.** Same release or later. If P1 slips and only one fits, it is Run-on-N.

Dispute: **serial at P1.** For the network-engineer persona, the console cable is day-one work: a new or bricked device has no IP address. A release that markets itself to people who configure Check Point, Cisco and Juniper hardware without serial will be dismissed by exactly the users whose word-of-mouth matters, and they will keep MobaXterm or PuTTY installed, which defeats "replace". Serial is also small next to anything else on the list: a port picker, line settings, and Break. I would trade workspaces down to P1 for it (cold tabs and "reopen last session set" cover the v1.0 need). If it stays P1, it must be the first P1 item delivered and the v1.0 positioning must not claim network-device coverage. I will not block on this, but I record it as the tiering decision most likely to be regretted.

### 1.2 Collapsible identity strip for local panes — accept, with constraints

A row of chrome per local pane in a 4-way split is a fair objection. Accepted under these rules:

1. **Collapse is a user choice, never a default.** Local panes start expanded. Collapse is per pane, with a per-profile setting "start collapsed" for local shell profiles only. Focus chrome level may apply it to local panes automatically if the user enables that.
2. **Collapsed form is not just the band.** A tab label identifies the tab, not one of four panes. Collapsed = 3 px band in a reserved neutral "local" colour that no environment may use, plus the pane's hollow/solid cursor and focus border as before. The rule the user learns: grey band means this machine; any other band, or any strip, means somewhere else.
3. **Re-expansion triggers must be broader than ssh/telnet/mosh.** Trigger on any of: foreground process of the PTY (via `tcgetpgrp` and process name; ConPTY equivalent on Windows) matching a list that includes `ssh, telnet, mosh, plink, sudo, su, doas, docker, podman, kubectl, oc, aws, gcloud, az, nc, ncat, socat, screen, tmux, cu, minicom, picocom, wsl, vagrant, machinectl, nsenter, chroot`, user-extensible; OSC 7 reporting a non-local host; effective uid 0; a session prompt-regex match. The check runs on events (Enter keypress, OSC, process-group change notification where the OS offers one), never on a timer, so the idle budget holds.
4. **No automatic re-collapse.** Once expanded by a trigger it stays expanded until the user collapses it again. Flapping strips are worse than a spent row.
5. **Multiplexers are declared opaque.** With `tmux` or `screen` in the foreground the strip expands and reads "local · tmux (contents not tracked)". The app cannot know that one tmux pane inside is on a production firewall, and must say so rather than show a comforting grey band.
6. **Expansion costs one terminal row and therefore one SIGWINCH.** This is the one sanctioned exception to "chrome never resizes a terminal". It happens at process start, when a resize is least harmful. It must be a single-frame change with no animation.
7. **WSL panes are not "local" for this purpose.** Process trees inside WSL are not visible from Windows; a WSL pane keeps its strip.

Test added to R1 risk R1: in a 4-way split with two collapsed local panes, participants run `ssh`, `kubectl exec`, `sudo -i` and attach to tmux; measure whether the strip reappeared in every case and whether the cold-glance "where do keystrokes go" answer stays ≥ 95% correct. If detection misses any listed case on any platform, collapse is disabled on that platform.

### 1.3 SQLite plus linked TOML folders — satisfies the concern, with six rules

The design answers the sharing and sync concern provided there is never ambiguity about which copy is true.

1. **Per subtree, one source of truth.** For a linked folder, the files are the truth and SQLite is a cache and index of them. For everything else, SQLite is the truth. No two-way merge, ever.
2. **Stable identity in the file.** Each TOML file carries a UUID. Renaming or moving a file must not break favorites, workspaces, tunnels or known-host associations.
3. **Round-trip fidelity.** Writing a file preserves comments, key order and unknown keys (a newer version's fields survive an older version's edit). Writes are atomic (temp plus rename). One session per file; folder defaults in `_folder.toml`; inheritance continues across the link boundary from the database parents above.
4. **No secrets in files.** Passwords, passphrases and tokens are references to keychain or vault entries, never values. A file containing something that looks like an inline secret loads with a warning and the field ignored.
5. **Local overlay for shared sessions.** A team shares host, port, jump chain and environment; each person has a different username and key. Per-user overrides on a linked session are stored locally (in SQLite), shown as "local override" in the session form, and never written to the shared file. Without this, a shared read-only folder is useless and people will fork it.
6. **No lock-in for unlinked sessions.** v1.0 ships "Export all sessions to a TOML tree" and "Convert folder to linked folder". SQLite as an opaque sole store was the thing I objected to in R1 §7.4; export is what removes the objection.

File watching uses OS change events, not polling. On file systems where events are unreliable (network shares), the folder shows "changes detected on refresh only" and rescans on window focus and on demand. The UI is specified in 2(f).

### 1.4 Ctrl+Shift+G for unified search — concede

"Press twice" was a weak default and I withdraw it. Checked against the R1 §4 rules:

- `Ctrl+Shift+G` is not on the IBus list (`Ctrl+Shift+U`, `Ctrl+Shift+E`), is not AltGr, and has no layout dependence.
- In legacy encoding it is indistinguishable from `Ctrl+G` (BEL), so the app must take the Shift-qualified chord only and leave bare `Ctrl+G` to the terminal. Same rule as every other `Ctrl+Shift` binding.
- One soft collision: GNOME Terminal binds `Ctrl+Shift+G` to "find previous", and `Ctrl+G` / `Ctrl+Shift+G` are find-next/previous in many desktop applications. A GNOME migrant pressing it gets the unified search tab instead of the previous match. Harmless, and inside the scrollback overlay `Shift+Enter` already means previous. Add it to the R7 collision matrix and watch rebinding rates.

Final: find in scrollback `Cmd+F / Ctrl+Shift+F`; unified search `Cmd+Shift+F / Ctrl+Shift+G`. The scope chip in the find overlay stays (click, or `Tab` to it); its "Everything" value still hands off to unified search. Leader `/` unchanged.

On the Go-to asymmetry, which the question also raised: make `Cmd+O / Ctrl+Shift+O` the documented pair so the "Cmd+X is Ctrl+Shift+X" rule holds, and keep `Cmd+P` on macOS as an alias. The palette already occupies the P slot on both.

### 1.5 Policy file at P1 — fine, with two conditions

1. **The lock mechanism ships in v1.0 even if no policy file does.** The settings scope chain must have a top "Policy" scope and every setting row must be able to render "locked by policy" (padlock, origin text, disabled control, reason). Retrofitting a lock state into every control later is the expensive part.
2. **A loaded policy is always visible.** Settings shows the policy file path, its hash, its load time and the list of settings it locks. A policy can tighten the 2.47 defaults and disable features; it cannot silently enable anything (logging, AI, storing passwords) without the user seeing it listed.

Until P1 ships, product material should say that production safety defaults are per-user and can be changed by the user. OS-native deployment at P2 is fine.

---

## 2. New element specs

Format as R1 §2: **Purpose · Placement · Anatomy · States · Interaction and keys · Performance · Accessibility · Pitfall avoided.** Shortcuts `macOS / Windows-Linux`.

### 2(a) Session logging: indicator and settings

- **Purpose**: an automatic, trustworthy text record of what a session displayed; the change record for network and security work.
- **Placement**: a `LOG` chip in the identity strip (right-hand indicators) and a segment in the status bar. Settings under Logging, overridable per folder and session through the normal inheritance form.
- **Anatomy of chip**: document glyph plus `LOG`; popover shows file path (click reveals in file manager), size, start time, format, and actions: Pause, Stop, Open in log viewer, Start new file.
- **Settings**: on/off by scope (global, environment, folder, session) · directory · filename template (`{folder}/{host}_{user}_{date}_{time}.log`, with a live example) · content: output only (default) or output plus input · format: plain text with escape sequences removed (default), raw bytes, or both · timestamp per line (off, local, UTC; ISO 8601) · header and footer lines (host, user, hop chain, app version, start and end, reason for end) · rotation by size · retention by age or total size · behaviour on reconnect (append with a divider, or new file) · **on failure**: warn (default) or lock pane input until resolved (for environments where an unlogged command is a compliance breach).
- **Input logging rule**: when input is logged, anything typed while the remote has echo off is replaced by `[hidden input]`. This is stated on the settings row. Logs still contain every secret a device prints on screen (`show running-config`); the Logging page says so in one sentence and offers the redaction rule set used by incident export as an optional write-time filter.
- **States**: off (no chip) · on · paused (chip hollow, `LOG paused`) · required by policy (padlock on chip, no Stop) · **failed** (disk full, path not writable, volume gone: chip takes the error role with the octagon glyph, a sheet in the pane states the gap start time, and input locks if configured) · catching up (very fast output: writer is behind, shown only in the popover).
- **Interaction**: click chip or palette "Logging: …". Leader `Shift+L` toggles pause for the focused pane. No single key stops a policy-required log.
- **Performance**: append-only buffered writes on a writer thread, flushed when 64 KB accumulates or one second after the last output, so an idle session causes no wakeups. Escape stripping happens on the writer thread. A slow disk must never apply back-pressure to the terminal: the buffer grows to a cap, then the log records a gap marker and the chip goes to failed.
- **Accessibility**: chip has a full text name ("Logging to file, 2.1 megabytes"); failure is announced assertively.
- **Pitfall avoided**: MobaXterm and PuTTY logs that fail silently, capture typed passwords, or are full of raw escape codes.

### 2(b) Keys and secrets manager, including the security-key touch state

- **Purpose**: one place to see and control every credential the app can use, and every host key it trusts.
- **Placement**: tool tab "Keys and secrets", opened from Settings → Security, the palette, and links in auth cards and the identity popover.
- **Anatomy**: five sections in a left list.
  - **Saved credentials**: rows of (label, user, scope: host/folder/pattern, store: OS keychain / app vault / memory until quit, last used, used by N sessions). Values are never displayed; "Copy" and "Reveal" require OS authentication where the platform offers it.
  - **SSH keys**: file-based keys found in `~/.ssh` and added by the user, with type, bits, SHA-256 fingerprint, comment, encrypted or not, in agent or not. Actions: generate (Ed25519 default; FIDO `-sk` types when a security key is present), change passphrase, copy public key, "Install public key on host…" (runs against a chosen session, shows the exact line appended to `authorized_keys`), remove from list (never deletes the file without a second explicit action).
  - **Certificates**: SSH user certificates with principals, validity window and days remaining; expiry within 7 days shows the warning role.
  - **Agents**: detected agents in priority order (system `ssh-agent`, Pageant or the Windows OpenSSH agent, password-manager agents, GPG agent, the app's own in-memory agent), each with socket or pipe path, reachable or not, and keys held. Per session the form chooses which agent; agent forwarding state is shown here per open connection with a "stop forwarding" action.
  - **Known hosts**: virtualized table (host or pattern, port, key type, fingerprint, first seen, last seen, source: app store / `~/.ssh/known_hosts` read-only / policy-pinned). Search, filter by key type or age, remove, pin (a pinned host can never be replaced from the changed-key card), import, export, "show weak" (RSA under 2048, DSA).
- **Security-key touch state (auth card, extends R1 2.24)**: when the selected key is a FIDO-backed key or an agent signals user-presence is needed, the card shows "**Touch your security key** to sign in to bastion01 (hop 1 of 3)", the key's label, and elapsed seconds as text. A PIN field precedes it when the key requires one. States: waiting · PIN required · PIN wrong (attempts left, as reported by the device) · timed out (Retry / Use another method) · key not present (lists what is connected) · wrong key touched. The card never auto-advances to password after a touch timeout: falling through to a weaker method is offered, not taken. With 12 cold tabs connecting, touch requests are serialised in one queue and each names its host, so the user is never touching for an unknown connection.
- **States (manager)**: vault locked (sections that need it show Unlock) · keychain unavailable (headless Linux without a secret service: explains, offers the app vault or memory-only) · agent unreachable · empty sections with one action each.
- **Interaction**: ordinary list keys (not a terminal). `Delete` removes with a confirmation naming sessions that will be affected.
- **Performance**: sections load when first shown; `known_hosts` with hashed entries is parsed off the UI thread; no agent is queried until the Agents section or a connection needs it.
- **Accessibility**: fingerprints are read in grouped chunks; the touch state is announced when it begins and when it times out.
- **Pitfall avoided**: MobaXterm's opaque stored passwords; nobody knowing which key or agent a connection actually used; a blinking hardware key with no on-screen explanation.

### 2(c) Keyword highlighting: rules, editor, rendering

- **Purpose**: make state words, addresses and errors stand out in device output, as MobaXterm users expect, without touching the latency budget.
- **Placement**: rule sets chosen per session or folder in the session form (Terminal section). The rules editor is a tool tab (P1). A strip indicator is not needed; a pane menu item toggles highlighting for that pane.
- **Model**: a rule set is an ordered list of rules: pattern (literal word list or regex), style (foreground role, optional background, bold or underline), scope (whole match or capture group), case sensitivity, enabled. Built-in sets: Generic (up/down, ok/fail, error/warning, IPv4, IPv6, MAC, interface names), Cisco-like, Junos-like, FortiOS, PAN-OS, Check Point, Linux syslog. Styles reference colour **roles** (`hl.good`, `hl.bad`, `hl.warn`, `hl.addr`, `hl.id`, `hl.dim`) mapped per theme, so sets work in dark, light and high contrast. `hl.good` and `hl.bad` use the colour-blind-safe status hues and, because colour is the only carrier inside a terminal grid, `hl.bad` is also underlined by default.
- **Editor anatomy (P1)**: left: sets and rules with enable toggles and drag ordering. Right: rule form, and a test area where pasted sample output is highlighted live, with per-rule match count and measured cost. Import and export as text; a MobaXterm syntax import is offered in the import flow.
- **Rendering within budget**:
  1. All enabled rules of a pane compile into one automaton (multi-pattern literal matcher plus a linear-time regex set). No backtracking, no look-around, no back-references; a pattern that needs them is rejected in the editor with the reason.
  2. Matching is **viewport-lazy**: a line is matched only when it is about to be presented, and the result is cached with the line until the line or the rule set changes. Output that scrolls past between two frames is never matched, so a flood costs nothing extra. Scrollback is matched as it is scrolled into view.
  3. Results are style overrides applied in the existing per-cell attribute pass. No extra layer, no extra draw call, no reflow.
  4. Limits: lines longer than 1,024 cells are matched on the first 1,024 only; at most 256 rules per pane. Budget: a full re-match of a 200×60 viewport ≤ 0.5 ms on the reference machine; each rule's cost is sampled, and a rule that blows the budget is disabled automatically with a notice naming it.
  5. Matching runs on the already-parsed line and never delays presenting typed echo: if the match for a dirty line is not ready within the frame, the line is presented unstyled and restyled next frame.
- **Rules of behaviour**: highlighting applies only to cells in the default foreground colour, so it never fights an application's own colours. Off in the alternate screen. Never alters copied text, logs or search. Off by default for local shells, on by default for sessions imported from MobaXterm with highlighting enabled.
- **States**: off · on · degraded (a rule auto-disabled) · invalid rule (editor only).
- **Accessibility**: highlighting is decoration and is not exposed to screen readers; the minimum-contrast setting applies to highlight colours too.
- **Pitfall avoided**: regex highlighters that stall the terminal on long lines; colours that become unreadable when the theme changes.

### 2(d) Special keys and terminal emulation settings

- **Purpose**: make old and odd devices usable: send keys the laptop lacks, and match what the remote expects.
- **Placement**: "Send special key" in the pane menu and at Leader `k`. Emulation settings in the session form, Terminal section, inherited like everything else.
- **Send menu anatomy**: a filterable list, most recent first: Break (serial: duration; SSH: break request; telnet: IAC BRK) · Ctrl+Alt+Del (RDP/VNC) · Ctrl+] and telnet escape commands · Ctrl+^ x (Cisco escape) · Ctrl+Shift+6 · literal Esc, Tab, NUL, DEL, BS · F13–F24 · keypad keys in application mode · Sys Rq · "Send hex bytes…" · "Type clipboard as keystrokes" (for consoles with no paste, with per-character delay; goes through the paste guard). Each entry shows the bytes it will send.
- **Emulation settings**: terminal type string (`xterm-256color` default; `vt100`, `vt220`, `linux`, `ansi`, custom) · answerback · Backspace sends DEL or BS · Delete sends `ESC[3~` or DEL · Home/End variant · function-key set (xterm, VT, Linux console, SCO) · keypad mode and "force numeric keypad" · character set (UTF-8 default; ISO 8859-x, CP437, CP1252, others) and ambiguous-width handling · line ending on Enter (CR, LF, CRLF) · local echo and local line editing (telnet, serial) · scrollback size · bracketed paste allowed · mouse reporting allowed · enhanced keyboard protocol allowed · resize behaviour (send window change: always / never / only when idle). **Device presets** bundle these: "Cisco IOS console", "Junos", "legacy VT100 device", "Linux server".
- **States**: setting differs from inherited (override marker) · setting not applicable to protocol (hidden, not disabled) · mismatch hint (once per session, e.g. repeated `^H` or `^?` appearing in output suggests the Backspace mapping is wrong, with a one-click fix that also offers to save it to the session).
- **Interaction**: Leader `k`, type-ahead, `Enter` sends to the focused pane only. The menu never targets a broadcast set.
- **Performance**: none of note; presets are static data.
- **Accessibility**: each menu entry names the key and reads the byte sequence on request.
- **Pitfall avoided**: no Break key on a laptop; backspace printing `^H` on a switch at 03:00 with the setting buried in a dialog.

### 2(e) Run-on-N-hosts flow

- **Purpose**: run one command or snippet on several hosts with a preview, a canary, and per-host results. The primary multi-host feature.
- **Placement**: tool tab "Run". Opened from the palette ("Run on hosts…"), Leader `a`, a multi-selection in the session tree or Open view ("Run on 3 selected…"), or a snippet's "Run on…".
- **Anatomy (one page, three bands; no wizard screens)**:
  1. **Command**: monospace editor (multi-line allowed), or a chosen snippet with its variable fields. Options: timeout per host, concurrency (default 4), stop on first failure (default on), "require identical output to continue" (off).
  2. **Targets**: a token field using the Go-to engine (`tag:core env:lab`, names, folders) plus the incoming selection. Result is a virtualized checklist: env tag, name, host, **mode**, state. Production hosts are listed but unticked until ticked individually; the run button's label counts them ("Run on 3 hosts, 1 PRODUCTION"). A **canary** selector defaults to the lowest-risk ticked host (lab before staging before production; within that, the first) and can be changed.
  3. **Results** (empty until run).
- **Execution mode, shown per target**: **exec** for hosts that support an SSH exec channel: clean output, real exit code, no interference with open panes. **Interactive** for devices that do not (most network gear): the command is typed into a dedicated new shell channel and output is captured until the session's prompt regex reappears or the timeout expires; no exit code; labelled "interactive (prompt-detected)", with a warning if no prompt regex is defined. Pagers are handled by the session's "disable paging" preamble (`terminal length 0`, `set cli screen-length 0`), shown in the preview. Run-on-N never types into the user's existing panes.
- **Sequence**: **Preview** (the resolved text per host after variable substitution, with differences between hosts marked) → **Run canary** → canary result shown in full, flow halts → **Continue to remaining N** or Stop → remaining hosts run with the configured concurrency → summary.
- **Results anatomy**: summary line ("3 of 3 completed, 2 identical, 1 differs") · table per host: state glyph, host, env, mode, exit code or "n/a", duration, lines · **grouping by identical output**: hosts whose normalised output matches are one group; selecting a group shows the output once; selecting two groups, or "diff against canary", opens the comparison with the vendor ignore presets from R1 2.22 · per-host raw output always available · actions: re-run failed only, export (text, JSON), attach to incident, save outputs to files.
- **States**: no targets · connecting (per host, reusing existing connections and the auth broker; hosts needing sign-in queue their cards in this tab) · canary failed (flow stops; remaining hosts are not run without an explicit "Run anyway") · running · partially failed · cancelled (in-flight commands are not killed silently: the row says "cancel requested; command may still be running on host") · timeout · host unreachable.
- **Guards**: commands flagged destructive in a snippet, and any run that includes production, require the canary step; it cannot be skipped by a setting, only by policy. Every run is recorded (who, when, command, targets, results hash) in a local run history and in the session logs of the hosts involved.
- **Interaction**: `Cmd+Enter / Ctrl+Enter` advances the primary action (Preview → Run canary → Continue); a plain `Enter` never runs anything. `Esc` requests cancel.
- **Performance**: results streaming is coalesced to 4 updates per second per visible row; output buffers live in the core; grouping hashes are computed as outputs complete.
- **Accessibility**: the page is a form followed by a table; state changes ("canary completed, exit code 0, awaiting confirmation") are announced.
- **Pitfall avoided**: MobaXterm MultiExec's blind keystroke mirroring: no preview, no record, no way to stop after the first host goes wrong.

### 2(f) Linked-folder UI

- **Purpose**: show which part of the session tree is backed by files, whose they are, and whether they can be edited.
- **Placement**: in the session tree; management under Settings → Sessions and defaults → Linked folders; creation by "Link folder to directory…", "Convert folder to linked folder", or dropping a directory on the tree.
- **Anatomy in the tree**: a linked root shows a link glyph after the name; a read-only one adds a padlock. Children look like normal sessions. The folder's details popover (`Space`) shows the directory path, mode (read-write / read-only / managed by policy), file count, last change seen, watch state, and, when the directory is inside a git work tree, the branch name and whether there are uncommitted changes (read from the files in `.git`; the app runs no git commands and never commits or pulls).
- **States and badges**:
  - **In sync**: no badge.
  - **Read-only**: padlock; the session form opens with shared fields disabled and a banner "Defined in `fw-edge-01.toml` (read-only). You can add local overrides." Overridden fields carry the "local override" marker and a reset action.
  - **Changed on disk**: the tree updates in place. If the changed session is open in the session form with unsaved edits, the form shows a banner: Reload theirs / Keep mine and overwrite / Compare.
  - **Parse error**: the file's row stays in the tree with the error glyph and the last good definition (if any) marked stale; details give the file, line and message, and "Open file". Git conflict markers are recognised and described as such ("unresolved merge conflict in this file").
  - **Duplicate ID** (a copied file): both rows flagged; "Give this copy a new ID" on each.
  - **Missing directory** (unmounted share, deleted checkout): the root is greyed with the offline glyph; cached sessions remain visible and connectable, labelled "cached, source unavailable since 14:02"; Relink / Unlink (keep a copy) / Remove.
  - **Watch degraded** (events unreliable): info glyph, "refreshes on window focus", and a Refresh action.
  - **Write failed** (permissions, disk): the edit is kept as a pending local change with Retry / Save as local override / Discard.
  - **Unknown fields** (file written by a newer version): info glyph; fields preserved on write.
  - **Linked `~/.ssh/config`**: a read-only linked root named after the file; `Host` patterns with wildcards appear as a "patterns" group that cannot be opened directly but shows which concrete hosts they apply to; `Include` files are followed and listed; `Match exec` blocks are shown as "not evaluated".
- **Interaction**: tree keys as usual. Moving a session out of a linked folder asks Copy or Move (move deletes the file). Dragging into a read-only folder is refused with the reason. "Reveal file" and "Copy file path" in the context menu.
- **Performance**: the initial scan and all re-parses run off the UI thread and update the SQLite cache in one transaction; the tree reads only the cache. Change events are debounced 200 ms so a `git checkout` touching 2,000 files causes one tree update.
- **Accessibility**: link, read-only and error states are part of each row's accessible name.
- **Pitfall avoided**: shared session files that drift silently, get overwritten by the last writer, or force every engineer to use the same username.

### 2(g) Cold tabs and workspace restore

- **Purpose**: restore a 40-session layout instantly without opening 40 connections or sending 40 MFA pushes.
- **Cold tab anatomy**: the tab has a hollow protocol glyph and a muted title; its status glyph slot shows nothing (cold is not an error). The pane shows its identity strip and environment band exactly as when connected, with the state text "not connected". The surface shows, top-left in terminal font: the target and hop chain, last connected time, and the key hints "Enter connect · Cmd+Enter / Ctrl+Enter connect all in tab · D diagnostics". If scrollback restore is enabled for the workspace, the previous scrollback is shown above, greyed, under a divider "— restored from 26 Nov 23:41, not live —".
- **Rules**: a cold pane discards typed text other than its hint keys and flashes the hint; it never buffers input. Focusing a cold tab does **not** connect it by default (setting: "connect on focus", off; for production it stays off unless separately enabled). Local shells are the exception: they are cheap and private, so they start on first focus.
- **Restore bar**: after a workspace opens, a one-line bar under the tab bar: "NOC-night restored: 14 sessions, none connected. [Connect all non-production (8)] [Connect all (14)…] [Dismiss]". "Connect all" opens a small sheet listing sessions grouped by credential, so the user sees that it means, say, two password prompts and one security-key touch. Connections run with a concurrency limit (default 4) through the single auth queue; one failure does not stop the others.
- **States**: cold · connecting (stage text in strip, as R1 2.17) · waiting for sign-in (queued behind another card: "waiting for sign-in to bastion01 in tab 3") · failed (reconnect sheet) · session definition missing (placeholder: "Session was deleted. [Remove tab] [Choose another session]") · tunnels marked auto-start (listed in the restore bar, started only with their carrier).
- **Interaction**: `Enter` in a cold pane connects it. Open view shows cold sessions with the hollow glyph and offers "Connect selected". Workspace switcher: Leader `w`.
- **Performance**: restoring lays out panes and draws strips only; no PTY, no socket, no DNS. Target: a 40-tab workspace reaches first frame within the cold-start budget plus 50 ms. The restore bar is static.
- **Accessibility**: a cold pane's accessible name ends with "not connected, press Enter to connect"; the restore bar is announced once.
- **Pitfall avoided**: MobaXterm-style restore that reconnects everything, floods MFA, trips account lockout and steals focus forty times.

### 2(h) Offline / air-gapped mode indicator

- **Purpose**: let a user on a restricted network prove to themselves and to an auditor that the app makes no network connection the user did not start.
- **Definition**: by default the app already makes no background calls (no telemetry; update checks are opt-in). Air-gapped mode is a hard switch that additionally disables update checks, any online help or link fetching, font or resource downloads, AI model downloads, and cloud back ends (S3), and refuses to start them even if asked. User-initiated sessions, tools and tunnels still work: those are the point of the product.
- **Placement**: Settings → General → Network, lockable by policy. When on, a status-bar segment `AIR-GAPPED` with a shield glyph (right side, neutral colour: it is a mode, not a warning). When off, no indicator; the Network page lists every background network activity the app can perform, each with its own switch and its current state, all off after first run.
- **Popover anatomy**: "No background network activity. Blocked since start: 0 attempts." · list of what is disabled · **Connections now**: a live list of every socket the app holds, each attributed to a user action (session, tunnel, tool run, built-in server) · "Export network activity log".
- **States**: off · on · on by policy (padlock) · attempted and blocked (count increments, entry names the feature that tried; for example the user clicked an update link).
- **Interaction**: palette "Network: Toggle air-gapped mode". Turning it off asks for confirmation; turning it on is immediate.
- **Performance**: the connection list is populated only while the popover is open.
- **Accessibility**: mode changes announced; popover is a plain list.
- **Pitfall avoided**: tools that phone home for updates, licences or analytics from a management network, which in this audience's environments is a reportable incident. It also needs an automated test: with the mode on, a full UI exercise must produce zero unattributed sockets.

### 2(i) First-run import of MobaXterm sessions — the migrant's first 60 seconds

- **Purpose**: a MobaXterm user is connected to one of their own hosts, with their folders and colours intact, inside a minute, having given up nothing.
- **Detection (local file checks only, after the first frame, off the UI thread)**: `MobaXterm.ini` in the user's Documents and AppData locations and beside a portable executable; the registry key used by the installed edition; on macOS and Linux, nothing is found automatically, so the entry is "Import from a MobaXterm.ini or .mxtsessions file…" and drag-and-drop of such a file onto the window is accepted anywhere.
- **Second 0–5: the offer.** The local shell is already usable. The empty Sessions view's primary action reads "**Import 412 sessions from MobaXterm**" with the path beneath it, focused by default so `Enter` starts it. PuTTY and OpenSSH sources, if found, are secondary rows. Nothing is imported without that one action.
- **Second 5–20: the review (one page, R1 2.39, with defaults already chosen)**:
  - Tree preview of folders and sessions as they will appear, with protocol glyphs.
  - Summary line: "398 ready · 11 with changes · 3 not supported yet" and the issues list, filterable. Typical "changes": a proxy type mapped to the nearest equivalent; a per-session font ignored. Typical "not supported yet": protocols outside v1.0 (shown honestly, kept as disabled placeholder sessions so nothing is lost, and enabled automatically when the protocol ships).
  - **What carries over**, as a checklist with counts: folder structure, names, hosts, ports, users, jump hosts / SSH gateway chains, private-key paths, tunnels, per-session colours (offered as tab colours), syntax-highlighting choice (mapped to the nearest built-in rule set), macros (as snippets, when snippets exist; otherwise stored for later), startup commands.
  - **Environment suggestion**: "37 sessions look like production (names matching `prod`, `prd`, `-p-`). Mark as Production?" with the list one click away. Default: yes for the suggestion, because an unclassified production host has none of the safety treatment.
  - **Passwords**: never imported implicitly. A single row: "214 sessions have saved passwords in MobaXterm. [Leave them behind (you will be asked on first connect, then can save)] [Import into the system keychain…]". Importing requires the MobaXterm master password where one is set, and states that the passwords will be stored in the OS keychain. Default: leave behind.
  - Primary button: "Import 409 sessions".
- **Second 20–30: import.** Progress is a determinate bar; the tree fills as rows land. The source files are never modified. Result line: "Imported 409 sessions into 'MobaXterm import'. [Undo import]".
- **Second 30–60: first connection.** Focus lands in the Sessions filter with the imported folder expanded and the user's most recently used MobaXterm sessions (where the source records them) listed under Recent. A single dismissible line offers "Use MobaXterm-like keys and right-click paste?" (the keymap preset; production panes keep paste confirmation regardless). The user types a few letters and presses `Enter`; the first-use host-key card offers "Import known host keys from MobaXterm/PuTTY (86 hosts)" once, so migrants are not asked to trust again every host they have used for years. Imported keys are marked with their source in the known-hosts manager.
- **States**: nothing detected · file unreadable or of an unrecognised version (shows what was parsed and the first failing line) · master password wrong · partial import (report kept in the notification centre) · re-import later (matches by imported ID; offers update, skip or duplicate).
- **Performance**: detection is a handful of file and registry reads after first paint; parsing 10,000 sessions streams into the preview; nothing here may delay the first shell prompt.
- **Accessibility**: the whole flow is one page with headings and a single primary button; counts are text.
- **Pitfall avoided**: importers that drop gateways, colours and folders and leave the migrant re-entering every password on day one, or that slurp saved passwords without asking.

---

## 3. Step-count targets for the usability gate

Counting rule: one **step** is one chord, one single key, one click, or one continuous text entry (the typed characters are counted separately). Authentication input is excluded, since it depends on the host. A "ceiling" is the most the default path may take. A "floor" is a minimum the design must *not* go below, because the flow is meant to contain deliberate acts. Time targets are medians for a practised user and must be measured.

| Flow | Default path | Steps | Other targets |
|---|---|---|---|
| Quick-connect a new host | Go-to chord → type `user@host` → `Enter` | ceiling 3 | First-use host key adds exactly 1 deliberate key (no default button: floor 1). No dialog before connection starts. |
| Find and open 1 of 10,000 saved sessions | Go-to chord → type query → `Enter` | ceiling 3 | Median ≤ 6 typed characters to rank the target first; ≤ 3 s total; results for each keystroke within one frame for the first screen. An already-open session is focused, not duplicated. |
| Open Files for the current pane | Files-dock chord | ceiling 1 | 0 additional auth prompts on a server that allows a second channel; panel header names the bound host before any listing appears; first listing ≤ 500 ms on a LAN. |
| Start a saved tunnel | Palette chord → type name → `Enter`; or Leader `t` → type-ahead → `Space` | ceiling 3 (palette), 4 (view) | If the carrier session is cold, the same action connects it; sign-in excluded. |
| Run-on-N on 3 hosts with canary | Open Run → type command → enter targets (one tag query, or arrive with 3 selected: 0–1) → advance to preview → run canary → continue | ceiling 6; **floor 3 separate advances** (preview, canary, continue) | No path runs on any host with fewer than two confirmations after the command was typed. Each production host adds 1 explicit tick (floor). Plain `Enter` never executes. |
| Respond to a changed host key | Safe path: `Enter` (Disconnect, focused by default) | ceiling 1 | **Replace path floor 3**: open "Replace stored key…" → type last 6 fingerprint characters → confirm. Must be impossible with `Enter` alone or in under 5 s; unavailable for pinned hosts. |
| Import MobaXterm sessions (auto-detected) | `Enter` on the offer → "Import N sessions" | ceiling 2 | ≤ 60 s from first launch to a connected imported session, typing only a session filter and credentials. Importing passwords adds 1 explicit choice plus the master password (floor 1). Undo is 1 step. |

Gate proposal: a release candidate fails if any ceiling is exceeded on the default path, if any floor can be bypassed (verified by an automated test that replays `Enter` and the primary chord repeatedly against each safety flow), or if the time targets are missed by more than 25% in the usability round.

---

## 4. Notes on the adopted performance budget and bake-off

- The adopted budget (app-side p50 ≤ 4 ms and p99 ≤ 10 ms; photon within +2 ms p50 of the fastest reference terminal; first frame ≤ 250 ms; idle 0 frames, ≤ 2 wakeups/s) is consistent with R1 6.1, 6.2 and 6.4. My R1 figure of p99 ≤ 4 ms was tighter than necessary; I accept p99 ≤ 10 ms.
- "≤ 2 wakeups/s" at idle should be stated as attributable to keepalives and OS housekeeping; the UI thread's own target remains zero. Otherwise that allowance will be spent on a cursor blink.
- The bake-off's accessibility gate should not be a "smoke test". Make it pass/fail on three defined flows with a real screen reader per platform: read the last command's output, answer an in-pane password card, and respond to a changed-host-key card. A terminal that cannot be read aloud and a security warning that cannot be heard are both disqualifying, and a smoke test will pass a stack that merely exposes window titles.
- With native first in the ranking, the spike's third item (session form with inheritance) and the P1 built-in editor are where that choice will hurt. The spike should report build effort for the form, not only whether it works.
- Under an Apache-2.0 intent, check the licences of the bundled terminal font and icon set before the tokens are frozen; I proposed the font in R1 without verifying its terms against that intent.

---

## 5. What I do not concede

1. **Serial at P1** is, in my judgement, the wrong call for the stated audience. Not blocking; recorded.
2. **Strip collapse is opt-in, never default, never auto-re-collapsing**, and is switched off on any platform where foreground-process detection misses a listed case. The neutral "local" band colour is reserved.
3. **Live broadcast does not ship before Run-on-N.**
4. **Run-on-N's canary step cannot be disabled by a user setting** for production or destructive commands, and interactive (prompt-detected) mode is always labelled as less reliable than exec.
5. **External-editor "safe save" includes remote-change detection**, or it is not safe and should not be called that.
6. **SQLite must never be the only readable form of a user's sessions**: export to a TOML tree ships in v1.0, and linked folders need the local-override layer to be usable by teams.
7. **A logging failure is loud**, with the option to lock input; a silent gap in a change record is worse than no logging feature.
8. **The settings lock state ships in v1.0** even though the policy file is P1.
9. **The accessibility gate is pass/fail on defined flows**, not a smoke test.

End of DES-001, round 2.
