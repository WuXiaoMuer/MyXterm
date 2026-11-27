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

---
---

Review: UI design gate, running app v0.3 (CLAUDE.md §6)
Author: Fable (claude-fable-5-2 subagent)
Date: 2026-11-27 (evening)
Round: 1 for this gate

> **Filing note.** This file already held DES-001 round 2 (everything above the double rule). I was told to write only
> to this path, so this review is appended and nothing above was changed. The two reviews are unrelated; move this
> section to its own file (for example `UI_GATE_V03_R1.md`) when convenient.

# MyXterm v0.3 — UI design gate: review of the running app

## 0. Basis and limits

- Twelve screenshots of the macOS build, 1180×760, dark theme, demo mode. Screenshots 05–11 reached me at about
  60 % scale, so judgements on small text in the editor, Credentials, Tunnels and the close guard come from the code
  sizes, not from the pixels.
- Code read: `theme.rs`, and in `workspace.rs` the toolbar, `close_box`, `palette_box`, `palette_items`, `panes_view`,
  `toggle_broadcast`, `menu_item` and the ☰ menu; `palette.rs`; the copy strings of the three tool tabs. I did not
  read `session_editor.rs`, `credentials_view.rs`, `tunnels_view.rs` or `nettools_view.rs` in full.
- Not seen: hover states, keyboard focus on any control, the PROD variant of the close guard and of multi-input, the
  Files panel, light or high-contrast themes, Windows, Linux. Nothing was compiled or run.
- Contrast figures are WCAG 2 ratios I computed from the hex values in `theme.rs`.

**Verdict: not passed.** Three blockers (§1, B1–B3), all on the safety side. The visual direction is right and the
v0.3 Hosts screen is a clear step up; the gate fails on multi-input and on what the keyboard can and cannot confirm.

## 1. Overall (question 1)

Structurally a MobaXterm user will recognise it: sessions tree on the left, tabs on top, a new-session dialog with
type tiles and basic/advanced pages, split and multi-exec, tool tabs. The planes, the band and the plates give it a
look of its own. What still reads as dated or generic:

- **Card grid as the home screen.** Fourteen hosts fill the window, and the same fourteen are listed in the sidebar
  beside it. Every card carries the same "server" tile, so the 40 px tile says nothing. This is the 2021 dashboard
  look, and it is the opposite of dense.
- **One amber for four meanings.** Demo banner, multi-input banner and outline, STG plates and the WARN status all
  use `WARN #F0BC69`. On screenshot 02 the multi-input banner is indistinguishable from the demo banner on 00.
- **Icon reuse.** `plus` = new session and zoom in; `close` = zoom out, clear scrollback, Cancel and "Close and
  disconnect"; `chevron-right` = next pane, previous pane and Run; the globe = Network tools, DNS and Telnet.
- **Forms.** Tool-tab forms are label-left with inputs 600–800 px wide for a port number or a name. The editor is
  label-top. Two form languages in one app.
- **Radii drift.** UI_SPEC §9 says 0 / 4 / 6. The code uses 1, 2, 3, 4, 5, 6, 8 and 10.

### Top 10 by impact

| # | Sev | Issue | Section |
|---|---|---|---|
| 1 | blocker | Multi-input: PROD panes are included after a second toggle, the warning lives in a banner any later notice overwrites, and the amber outline erases the focus mark | §4 |
| 2 | blocker | Close guard: `Enter` disconnects by default; the PROD variant cannot be confirmed from the keyboard at all | §7 |
| 3 | blocker | Tunnels and Network tools are reachable only from the macOS menu bar: not in ☰, not in the palette, so not at all on Windows and Linux | §2 |
| 4 | major | Amber is overloaded; broadcast pink `#F06FC6` and staging `#E6A700` from UI_SPEC §9 are not in `theme.rs` | §4, §9 |
| 5 | major | Tunnels "Through SSH" lists every saved host as a chip, with a PROD firewall pre-selected | §6 |
| 6 | major | No visible keyboard focus on buttons, chips, tiles, cards or menu rows | §8 |
| 7 | major | Palette: weak subsequence matches pollute results; panel stretches to 520 px regardless of content | §3 |
| 8 | major | Hosts home duplicates the sidebar at a third of its density; no list view | §1 |
| 9 | major | Session editor is 760 px wide and about 700 px tall in a 760 px window; serial page puts presets below the fields they set | §5 |
| 10 | major | Theme tokens are compile-time `const`s with dark-only assumptions; light and HC cannot be added without touching about every view | §9 |

**F1.1 (major) Hosts home density.** Add the list view I specified in VISUAL_POLISH §1.7 and make it the default
above about 60 hosts: 28 px rows, columns name · address · folder · environment plate · last used. Keep cards for
Recent and Favorites only (max two rows). Until `kind` exists in the model, drop the 40 px tile from cards and move
the name left; the card shrinks from 92 to 64 px and a screen holds 50 % more.

**F1.2 (minor) Environment-mix order.** DC-East shows `PROD 5 · STG 1`, DC-West shows `STG 2 · PROD 1`. Sorting by
count makes the eye re-read every header. Fix the order to PROD, STG, LAB, other.

**F1.3 (minor) Sidebar address truncation.** `me@192.0…` carries no information. When the row is too narrow for the
whole address, show the user only, or nothing; the plate must never be what gets pushed out.

**F1.4 (minor) Band and plate on the same card.** Red band plus red PROD plate on a 92 px card is the right
redundancy for PROD. For LAB it is noise: keep the dotted band, make the LAB plate outlined, as in the sidebar.

## 2. Toolbar and main menu (question 2)

**F2.1 (blocker) Missing commands.** `OpenTunnels` and `OpenNetTools` are bound in `main.rs` to the native menu bar
only. `palette::commands()` has neither, so ☰ and the palette do not list them, and `OpenCredentials` is the only
tool in the toolbar. Fix: add both to `commands()` under TOOLS (that fixes ☰ and the palette together) and add a
test that every action registered in `main.rs` appears in `commands()`.

**F2.2 (major) The menu scrolls with no sign that it does.** `max_h(600)` with `overflow_y_scroll`. On screenshot 03
it ends after "Import PuTTY sessions…"; "Import SecureCRT sessions…", WINDOW and HELP are below the fold with no
scrollbar, fade or arrow. Fix: two columns at 320 px each when the window is under 800 px tall (SESSIONS + SPLIT VIEW
left; VIEW + TOOLS + WINDOW + HELP right), or turn the sections into submenus. A top-level menu should not scroll.

**F2.3 (major) Icon clarity.**
- Split right and split down: clear.
- Grid for "change split layout": reads as "tile into a grid", but the action cycles columns, rows, grid. Show the
  icon of the *current* layout and name the next one in the tooltip ("Layout: columns. Click for rows").
- Multi-input: at 16 px I could not tell what the glyph is. Use one keyboard key with three lines fanning out, or
  the conventional broadcast mark. This is the one icon that must not be ambiguous.
- `panel-right` for Files: it says "toggle right panel", not "files". Use a folder, or a folder inside a panel.
- Magnifier for "find in scrollback" sits 30 px from a Hosts search field. Acceptable with the tooltip.
- Key for Credentials: clear.
- Menu icons: "Zoom out" needs a `minus` (the icon set has none; draw it). "Previous pane" uses `chevron-right`
  and needs `chevron-left`. "Clear scrollback" needs an eraser or a bin, not `close`. "Actual size" should not be
  `refresh`; use `1:1` or no icon.

**F2.4 (major) Discoverability for MobaXterm users.** Seven 28 px icons at 62 % grey in the far corner of the tab bar
is not what a ribbon user looks for, and disabled icons use `SEPARATOR_STRONG` on the chrome plane: 1.79:1, close to
invisible (screenshot 04). Do not bring the ribbon back. Do three things:
1. Labels at width: when the window is 1360 px or wider and the tab strip is not overflowing, show text labels on
   the three verbs that have no shortcut memory for newcomers: "Split", "Multi-input", "Files". Icon-only below.
2. Disabled icons in `TEXT_TERTIARY` at 45 % opacity (about 2.6:1), never the separator colour.
3. Put "New session" as a labelled button at the left of the toolbar group or keep the sidebar `+` but give it a
   tooltip with the shortcut; in MobaXterm "Session" is the first and biggest button.

**F2.5 (minor) Menu rows.** 28 px rows and section captions work. Captions are 10 px tertiary; UI_SPEC §9 sets the
floor at 11 px (12 on Windows). Use 11 px semibold `TEXT_SECONDARY`. Rows that cannot run (Split on the Hosts tab,
"Edit selected session…" with nothing selected) are drawn enabled; give `menu_item` a disabled state. `⇧F10` as the
macOS shortcut for "Session actions…" is a Windows convention; on macOS show `⌃↩` or nothing.

**F2.6 (minor) Shortcut column.** Shortcuts are plain 11 px mono text in tertiary. Glyph runs like `⌘⌥I` and `⌘⇧K`
are hard to parse at that size. Use the existing `keycap()` component, as the status bar does.

## 3. Palette (question 3)

**F3.1 (major) Ranking.** For "spl" the list is Split right, Split down, Change split layout, then Next pane,
Previous pane, Multi-input, Files panel and the demo host `nas.home`. The last five are noise:
- Next/Previous pane and Multi-input match through their section name "SPLIT VIEW" (score −6). Section matches
  should only break ties, never admit a row on their own, unless the query is three or more characters *and* a
  prefix of a section word; even then rank them under a "Split view" group header.
- "Files panel" and the host match as scattered subsequences (s…p…l). Reject a match when the query has three or
  more characters and no two matched characters are adjacent, or when the matched span is longer than three times
  the query length.
- Sort ties by recency of use, then by command order.

**F3.2 (major) Empty space.** The overlay is a flex row with `justify_center` and default cross-axis stretch, so the
panel takes its `max_h(520)` whatever it holds. Fix: `.items_start()` on the overlay. The panel should be exactly
input + rows + footer.

**F3.3 (minor) Row design.** No separation between commands and hosts; a host row looks like a command with an
address where the shortcut would be. Add group captions ("Commands", "Hosts") and give host rows the environment
plate next to the name (the code does this; none of the visible rows had one) and `↩ connect` on the selected row.
Matched characters should be drawn in `TEXT` semibold with the rest in `TEXT_SECONDARY`; fuzzy results without match
highlighting look arbitrary.

**F3.4 (minor) Contrast on the selected row.** Shortcut text is `TEXT_TERTIARY` 11 px on `SELECTED`: 4.07:1, below
4.5. Use `TEXT_SECONDARY` on the selected row (5.82:1).

**F3.5 (minor) Hints.** "↑↓ choose · ↩ run · esc close" is fine. Add "⌘↩ open in new tab" for hosts once it exists.
The input has no placeholder and no leading icon; add "Run a command or connect to a host" so a first-time user
knows it does both. Overlay radius is 8; the spec says 6.

**F3.6 (minor) Scrolling.** `skip(first).take(12)` shows a window of twelve with no indication that fifty exist.
Add a "12 of 37" count at the right of the footer.

## 4. Split and multi-input (question 4)

**B1 (blocker) PROD is not excluded.** UI_SPEC §5: PROD panes are "excluded from broadcast unless ticked".
`toggle_broadcast` instead shows a banner and enables multi-input for every pane, PROD included, on the second
toggle. Pressing the shortcut twice is not a decision; it is how people toggle things. Fix: per-pane membership.
Turning multi-input on includes all non-PROD panes. Each PROD pane stays out and shows "PROD · not receiving ·
Include" in its strip; including it is a separate action per pane, and it resets when multi-input is turned off.

**B1a (blocker, same fix) The warning is a transient.** The "Multi-input on" text lives in `self.banner`, one shared
slot. The demo notice, a "needs two panes" hint or any other notice replaces it, and on screenshot 02 it has in fact
replaced the demo banner. The state must be drawn from `t.broadcast`, not from a message. Put it in a dedicated bar
that exists while the state is on: "MULTI-INPUT · typing goes to 2 of 2 panes · Stop (⌘⌥I)", with a real Stop button.

**F4.1 (major) Colour.** Multi-input uses `WARN`, which is also staging and the demo banner. The spec reserves
`#F06FC6` for broadcast for exactly this reason. Add `color::BROADCAST` and use it for the bar, the pane outline,
the badge and the toolbar toggle. A tab that mixes STG panes and multi-input is otherwise amber on amber.

**F4.2 (major) Focus is lost when multi-input is on.** `panes_view` picks the border colour as broadcast, else
focused, else separator. With multi-input on, both panes are amber and the only cue left is hollow versus solid
cursor (screenshot 02). Which pane the echo and the completion come from still matters. Keep both signals: the
receiving outline in the broadcast colour at 1 px on every member, plus the focus mark below.

**F4.3 (major) Focus mark is too weak without multi-input.** A 1 px accent outline on a near-black pane
(screenshot 03) is easy to miss at arm's length, and outline colour is the only difference. Fix, in the identity
strip, which exists anyway: focused strip on `RAISED` with `TEXT` and a 2 px accent line on top; unfocused strips on
`APP` with `TEXT_TERTIARY`. Optionally dim unfocused pane text by 15 %, off by default for PROD.

**F4.4 (minor) Badge position.** `MULTI-INPUT` sits bottom-right, over terminal content, where a long line or a
full-screen program writes. Move it into each pane's identity strip, right-aligned, next to the environment plate.
That also answers the strip question: the strip earns its 24 px by carrying environment, receiving state and focus.

**F4.5 (minor) Strip duplication.** Keep one strip per pane; it is the non-hideable identity rule and it is right.
What is redundant is the status bar repeating "LOCAL zsh" and the tab saying "zsh +1". In a split tab the status bar
should show only what the strips do not: size, encoding and "pane 2 of 2". The tab title "zsh +1" should name the
count plainly: "zsh · 2 panes".

**F4.6 (minor) Dividers.** Panes are separated by a 2 px gap in `SEPARATOR`. I saw no resize affordance and cannot
tell from the screenshots whether dragging works. If it does, the hit area must be at least 8 px with a col/row
resize cursor; if it does not, say so in the docs.

## 5. Session editor (question 5)

**F5.1 (major) Height.** 760 px wide and roughly 700 px tall in a 760 px window. UI_SPEC makes Compact the default
below 900 px tall, and at 1366×768 this sheet covers the window edge to edge. Cuts that cost nothing:
- Type tiles: 48 px tall with a subtitle. Make them a 32 px segmented row; move the subtitles to tooltips.
  "unencrypted" for Telnet must stay visible: show it as a WARN-outlined plate inside the Telnet segment.
- "Sign in with" help text: two lines of 11 px prose under the picker. Reduce to one line and show the long form
  only when a credential is selected.
- The sheet body should scroll inside a fixed header (title, type) and footer (buttons); max height = window − 48.

**F5.2 (major) Serial page.** Presets ("Cisco console · 9600 8N1" and others) sit on the lower "Serial settings"
page and change speed, data bits, parity and stop bits in "Basic settings" above them. Cause below effect. Move
presets to the first row of Basic as one dropdown: "Preset: Custom / Cisco console 9600 8N1 / …". Then the lower
page holds only BREAK length and can go away: put BREAK next to flow control, and the serial editor loses its tab
strip entirely. Also:
- Four of five presets are the same 9600 8N1. One "9600 8N1 (Cisco, Juniper, Arista, FortiGate)" and one
  "115200 8N1 (Linux, embedded)" is honest; five chips suggest five behaviours.
- Detected ports include the Bluetooth and debug-console pseudo-ports. Hide them behind "Show all ports"; show USB
  serial adapters first with vendor and product.
- The session-name placeholder says "defaults to user@host" on a serial session. Use "defaults to the port name".
- Port field plus chips is two ways to say one thing. Use one combobox listing detected ports with free text.

**F5.3 (major) "Sign in with" picker.** Chips work for two credentials and fail at ten. Use a dropdown with a filter,
rows showing name · login name · type, and "SSH keys / agent" first. Two things I could not confirm and which must
hold: a credential whose allowed-hosts pattern does not match the Remote host field is shown disabled with the
reason ("allowed for 203.0.113.* only"), and choosing a credential on a PROD session shows its scope before saving.
Otherwise the scoping from VAULT_SESSION_EDITOR_R1 is invisible at the one place it is used.

**F5.4 (minor) Type tiles differ between screenshots.** 05 shows SSH, Telnet, Serial, Local shell; 11 shows SSH and
Local shell only. If that is build-dependent, fine; if it depends on how the editor was opened, it is a bug.

**F5.5 (minor) Environment chips.** "None" selected is an accent-filled chip next to three outlined coloured plates;
the selected state and the plate style compete. Make it a segmented control where the selected segment is filled in
its own environment colour with its pattern (PROD solid, STG hatched, LAB dotted), and None is neutral. Custom
environments need an "Other…" entry. Selecting PROD should band the sheet header at once (DES-005 says it does; the
screenshots only show None).

**F5.6 (minor) Footer.** Cancel has an `×` icon and Save a tick; three buttons with icons is busy. Icons only on the
primary. "tab next" is not worth a keycap. `esc close` in the header and Cancel in the footer are the same action
with two names: use "Cancel" for both.

**F5.7 (inspector, revisited briefly).** I accept the modal for *New session*: it is a task with a start and an end,
and it is what MobaXterm users expect. I still hold that *Edit* should not be modal: comparing two hosts, or fixing
one field on twenty, through a sheet that hides the list is the slow part of MobaXterm, not a part worth copying.
The cheap test is the one DES-005 already promised: same form component, docked right at 380 px on the Hosts tab,
`⌘E` opens it. If the form cannot fit 380 px the answer is "modal" and I drop it. One round.

## 6. Credentials, Tunnels, Network tools (question 6)

**F6.1 (major) Tunnels: "Through SSH" does not scale and defaults dangerously.** Every saved host is a chip (eleven
on screen, truncated: "lab-r1" is cut mid-name), and a PROD firewall is pre-selected. With 10 000 sessions this is
unusable, and a pre-selected PROD hop is a wrong-host bug waiting. Fix: a host picker (the palette's host search in a
popover), no default, and the chosen host drawn as one row with its plate. Save stays disabled until one is picked.
A tunnel through a PROD host gets the PROD band on the form and on its list row.

**F6.2 (major) Three tabs, three layouts.**
| | Credentials | Tunnels | Network tools |
|---|---|---|---|
| Content max width | 820 | 900 | 900 |
| Primary action | header right | (form open; not seen) | inside the form |
| Demo banner | shown | shown | absent |
| Form | card under header | card under header | card with tool selector above |
Make one `tool_page(icon, title, subtitle, primary_action)` and one `form_card`. Width 720 for all three; inputs sized
to content (name 320, port 88, host 320), not stretched to the card. The header icon hangs left of the text column
and is centred between title and subtitle; align it to the title baseline at 20 px or drop it.

**F6.3 (major) Credentials form.**
- The "Ask me to confirm before each use (… coming with the sign-in broker)" checkbox is visible and disabled. Do
  not ship a control that announces a feature. Remove it until it works.
- "Again" → "Confirm secret". "Secret" → "Password" or "Passphrase", following the Type choice.
- The Type segmented control: the selected segment is barely different from the other at this size. Selected =
  `SELECTED` fill + `TEXT`; unselected = no fill + `TEXT_SECONDARY`.
- Header says "macOS Keychain", button says "Save to system store", notice says "macOS Keychain", delete notice says
  "system store". Pick the platform name everywhere: "Save to Keychain".
- "Allowed hosts" is the most important field here and has no help text. Add: "This login is offered only to these
  hosts. Patterns: exact name, `*.example`, or a network." An empty value must not mean "any host"; I could not
  check what it means now.
- The list row shows "used by 0 sessions" but not the login name or the allowed hosts. Show
  `name · login · allowed hosts · used by N`. "Change secret" and "Delete" as two bordered buttons on every row is
  heavy at fifty rows; show them on hover, focus and selection, and keep both in the row's context menu.
- Deleting a credential used by N sessions must name N in the confirmation. Not seen; check.

**F6.4 (minor) Network tools.**
- "Done" with a green dot above three "closed" results reads as success. Status of the run and outcome of the check
  are different things. Header: "Finished · 0 of 3 open". Per row a glyph: filled circle open, hollow circle closed,
  dash filtered or timed out. No red or green fill.
- "Copy results" is enabled-looking before any run; disable it until there is output.
- Run uses `chevron-right`; draw a `play` triangle.
- Icons: Ping has a clock, Traceroute a link, DNS the same globe as the page. Ping → pulse; Traceroute → route
  with nodes; DNS → `@` or a book.
- Target is pre-filled with a loopback address. Empty with a placeholder is more honest; offer "Use selected
  session's host" (it exists) as the first affordance.

**F6.5 (minor) Copy tone.** Mostly good: direct, says what happens, no marketing. Three places over-explain or sound
defensive:
- "A reachability check with a full TCP connect, not a port scanner: no SYN scans, no host ranges." → "Checks up to
  64 ports on one host with a normal TCP connection."
- "Secrets are kept only in the macOS Keychain; MyXterm never shows them." → keep; this one earns its length.
- "Nothing is sent until you press Run." appears in the header and again in the empty result area. Once.
- Tunnel types "Local (this computer → remote service)" as segment labels are too long for a segmented control. Use
  "Local", "Remote", "Dynamic (SOCKS)" and one caption line under the control that changes with the selection and
  draws the direction: "This Mac :8080 → via fw-edge-01 → target:80".
- The status bar shows "Credentials", "Tunnels", "Network tools" in mono at the left, repeating the tab title. Leave
  it empty or show something true and useful ("3 tunnels, 1 running").

**F6.6 (minor) Empty states.** Read in code, not seen. Credentials' is good ("Create one, then pick it in a
session's Basic settings…"). Tunnels' is good. Each needs the primary action as a button inside the empty state, not
only in the header.

## 7. Close guard (question 7)

**B2 (blocker) `Enter` disconnects.** For non-PROD, `close_box` binds `Enter` to "close and disconnect" and the hint
reads "↩ close · esc cancel". A user who presses `⌘W` and then `Enter` to run a command in the pane they think is
focused has killed a session, and the dialog trained them to. For anything with a live session the default must be
the safe action: `Enter` = Cancel. Confirm with `⌘↩` (macOS) / `Ctrl+Enter`, or by tabbing to the button.
A local shell sitting at an idle prompt needs no dialog at all; skip the guard when the foreground process is the
shell itself. That removes most of the prompts and with them most of the habituation.

**B3 (blocker) The PROD variant has no keyboard path.** For PROD, `Enter` is ignored and the hint says "PROD: click
to confirm". The buttons are plain `div`s with click handlers; I found no tab stops on them. A keyboard-only or
screen-reader user cannot close a PROD tab. "Click only" is not a safety mechanism, it is an accessibility failure
that happens to be slow. Fix: both buttons focusable, focus starts on Cancel, `Tab` then `Space`/`Enter` on the
focused confirm button works, and for PROD the bare `Enter` shortcut stays off. The spec's rule is "no default
button", which is what this is.

**F7.1 (major) Copy.** UI_SPEC §5: "close confirms with host name". The title uses the tab title (`Close "zsh"?`),
which the user can rename and which for a split tab hides all but one pane. For several tabs it says "Close 3 tabs?"
and names nothing. Proposed:
- One pane: **Disconnect from core-sw-1?** / "ops@core-sw-1 · connected 2 h 14 min. Programs running in this
  session will stop."
- Several: **Disconnect 3 sessions?** followed by a list, one line each, plate + host, PROD first; scroll after six.
- Quit: **Quit MyXterm and disconnect 12 sessions?** with the same list, and "2 tunnels will stop" when true.
- "Anything still running there stops" is vague. If the foreground process is known, name it: "`vim` is running."

**F7.2 (major) Button hierarchy.** Cancel and "Close and disconnect" are the same bordered button, both with the
`close` × icon; the destructive one differs only by red text (colour-only, and `ERROR` red sits next to PROD red).
Fix: Cancel = plain secondary, no icon, focused by default. Confirm = label "Disconnect" (the verb from the title),
`ERROR` outline and text for non-PROD. For PROD: `PROD` fill with dark text, label "Disconnect from PROD", and the
3 px PROD band across the top of the dialog as on the session editor; a 1 px red border is not enough.

**F7.3 (minor) Details.** Radius 8 (spec 6). Scrim is `TERMINAL` at 45 %, which on a near-black window barely dims
(screenshot 10); use 60 %. The hint text is 11 px tertiary; with the buttons fixed it is unnecessary except for
"⌘↩ disconnect".

## 8. Accessibility (question 8)

**F8.1 (major) Focus visibility.** `track_focus` appears once or twice per view, on containers. Buttons, toolbar
icons, chips, type tiles, segmented controls, host cards and menu rows have hover styles and no focus style that I
could find, and the screenshots show a ring only on text inputs. Define one ring and apply it in the shared
builders (`button`, `menu_item`, `plate`-chips, toolbar `btn`, card): 2 px `ACCENT` outline, 1 px offset in the plane
colour. Then make each of those a tab stop. This is also what unblocks B3.

**F8.2 (major) Text size and tertiary colour.** UI_SPEC §9: nothing under 11 px; 11 px only in Compact, for tags,
badges and the status bar, never in tertiary colour; 12 px floor on Windows. The code has 46 uses of 11 px, two of
10 px, and most of the 11 px ones are `TEXT_TERTIARY` (palette shortcuts and footer, close-guard hint, menu captions,
form captions). Either the spec or the code is wrong; I think the spec is right. Captions and hints: 12 px
`TEXT_SECONDARY`. Reserve tertiary for placeholders and disabled text.

**F8.3 (minor) Tertiary contrast per plane.** `#8A96A8`: terminal 6.21, app 5.88, surface 5.58, raised 5.07, hover
4.56, selected **4.07**. So it passes AA for normal text everywhere except on selected rows, and is marginal on
hover. Rule: on `HOVER` and `SELECTED`, tertiary text steps up to secondary. None of these meet the spec's own
"secondary ≥ 4.5, body ≥ 7" if tertiary is used for content, which is another reason for F8.2.

**F8.4 (major) Non-text contrast.**
- `SEPARATOR_STRONG` is the border of every secondary button, menu, overlay and chip: 1.70:1 on surface. The spec
  made `CONTROL_BORDER #737F92` (4.13:1) for exactly this, and it is used on inputs only. Secondary buttons and
  unselected chips need `CONTROL_BORDER`, or a fill step (`RAISED` on `SURFACE` is 1.1:1, so not that alone).
- Disabled toolbar icons at 1.79:1: see F2.4.
- `LOCAL #5A6474` as band and plate: 3.11:1 on terminal, 2.94 on app. Borderline; the white-on-`LOCAL` plate text is
  4.91:1, fine at 11 px bold only just. Lighten `LOCAL` to about `#687385`.
- The focused-pane 1 px accent line passes on contrast (8.26:1) and fails on size; see F4.3.

**F8.5 (major) Target sizes.** Toolbar buttons 28×28 with a 2 px gap: meets WCAG 2.2 AA (24), and matches the
Comfortable token. Tab close, sidebar `+`, tree chevrons, the filter clear button and the editor's environment chips
look smaller than 24 px in the screenshots; I did not measure them in code. Check each against the 24/28/32 row of
UI_SPEC §9 and pad the hit area, not the glyph.

**F8.6 (major) Colour-only signals.**
- Environment: text plate + band pattern + colour. Good, and the dashed/dotted bands do read in greyscale.
  Exception: the editor's environment selector and the Tunnels hop chips rely on plate colour and outline only.
- State: the "open" dot on cards, the green "Done" dot and the green "Saved …" notice are colour-only. UI_SPEC §9:
  "every status also has a distinct glyph shape". Add the glyphs (tick, cross, hollow circle, dash) to the icon set
  and use them wherever `OK`, `WARN` or `ERROR` appears.
- Toolbar toggle state (Files open, multi-input on) is border colour + icon colour. Add `SELECTED` fill for both and
  rely on the persistent bar (B1a) for multi-input.
- Destructive buttons: red text only. See F7.2.

**F8.7 (minor) Screen readers.** Not assessable from screenshots. The buttons are styled `div`s; whether they
expose a role and a name depends on what the UI toolkit does with them, and I did not check. Record it as "not
verified" and add the three flows from DES-001 R2 §4 to the gate when the a11y tree exists.

## 9. Light and high-contrast readiness (question 9)

What will make it hard, in the order I would fix it:

**F9.1 (major, fix first) Tokens are compile-time constants.** `theme::color::*` are `pub const u32`, read through
`c(color::X)` at about 571 call sites. There is no runtime theme. The good news: no view outside `theme.rs`
contains a hex literal, so the migration is mechanical. Do it now, before another view is written:
`struct Theme { … }` stored as a global, `cx.theme().text_tertiary`, three instances (dark, light, HC). Keep the
field names semantic (below). Every view added before this is done adds to the bill.

**F9.2 (major) Tokens named by value, used by role.** The same constant serves unrelated roles, which only works in
one theme:
- `HOVER` is also the *active* background of the multi-input toggle.
- `SURFACE` is the secondary-button fill, the sidebar plane and the dialog plane.
- `WARN` is a status, the staging environment, multi-input and the banner fill.
- `SEPARATOR_STRONG` is a divider, a control border, an overlay border and the disabled icon colour.
- `ON_FILL` assumes every fill is light. On a light theme the accent fill is dark and needs light text.
- `PROD_TEXT` exists because PROD red is too dark as text on dark planes; on light planes the relation inverts.
Split into roles: `border.divider / border.control / border.overlay`, `fill.button / fill.toggle_on`,
`icon.disabled`, `env.prod.{fill,on_fill,text}`, `env.staging.*`, `env.lab.*`, `broadcast.*`, `banner.info.*`.

**F9.3 (major) Elevation by lightness.** The five planes get lighter as they rise; overlays are told apart from the
page by being lighter plus `shadow_lg`. In a light theme "higher = lighter" runs out at white, so overlays need the
border and shadow to do the work, and `SEPARATOR_STRONG` at 1.7:1 will not. In HC there are no plane steps at all:
every boundary must be a ≥ 3:1 line. Introduce `border.overlay` now and make it pass 3:1 in dark too.

**F9.4 (minor) Scrims.** Three overlays build the scrim as `TERMINAL` with alpha 0.35–0.45. In light theme that is a
white veil. Add `theme.scrim` (dark in every theme).

**F9.5 (minor) Patterns in HC.** The dashed and dotted bands are 3 px tall; in HC they need to stay distinguishable
at 200 % text scale and when colours are forced. Draw them as geometry (they are), keep ≥ 3:1 against the plane,
and add the env plate wherever a band appears alone (tab left edge).

**F9.6 (minor) Terminal.** `TERMINAL` is both the app's deepest plane and the terminal background. In light theme
the user may keep a dark terminal scheme; cards, the palette scrim and the Hosts page then must not inherit the
terminal's colour. Split `plane.base` from `terminal.background`.

**F9.7 (minor) Fonts and metrics.** `MONO_FONT = "Menlo"` and `.SystemUIFont` are macOS names. Not a theme issue,
but it lands in the same refactor: put fonts in the theme struct with per-platform values.

**Order:** F9.1 → F9.2 → `border.control`/`border.overlay` (also fixes F8.4) → scrim → light palette with a computed
contrast table → HC. Add a gallery page that renders every shared component in all three themes; that is the only
practical way to review them and it is the base for visual-regression tests.

## 10. Next 10 changes, in order

1. **Multi-input safety (B1, B1a, F4.1, F4.2).** Per-pane membership with PROD out by default; persistent bar drawn
   from state with a Stop button; `BROADCAST #F06FC6`; focus mark kept while broadcasting.
2. **Close guard (B2, B3, F7.1, F7.2).** `Enter` = Cancel; focusable buttons; host names and PROD-first list;
   "Disconnect" verb; PROD band and filled PROD button; no prompt for an idle local shell.
3. **Commands parity (F2.1, F2.2).** Tunnels and Network tools in `commands()`; test that every registered action
   is listed; menu no longer scrolls.
4. **Focus ring and tab stops in the shared builders (F8.1).** One ring, every interactive element.
5. **Runtime theme with role tokens (F9.1, F9.2), plus `border.control` on buttons and chips (F8.4).** No visual
   change intended in dark except borders.
6. **Tunnels hop picker (F6.1).** Search popover, no default, PROD band on form and row.
7. **Palette (F3.1, F3.2, F3.4).** Match threshold, section matches as tie-breakers, `.items_start()`, secondary text
   on the selected row, match highlighting.
8. **Type floor (F8.2, F2.5).** No 10 px; captions and hints at 12 px secondary; keycaps for shortcuts.
9. **Session editor (F5.1, F5.2, F5.3).** Segmented type row, scrolling body, serial presets as a dropdown in Basic,
   credential dropdown showing scope mismatches.
10. **Tool-page and icon consistency (F6.2, F6.3, F6.4, F2.3).** One `tool_page`/`form_card`; remove the disabled
    "coming" checkbox; status glyphs; draw `minus`, `chevron-left`, `play`, `eraser`, a legible multi-input icon and
    a files icon.

After those: Hosts list view (F1.1) and the docked-inspector prototype for Edit (F5.7).

## 11. What I would check next round

- The PROD variants on screen: close guard, multi-input with one PROD pane, editor with PROD selected, a tunnel
  through a PROD host.
- A keyboard-only pass recorded as a sequence of screenshots: `⌘K` → connect → split → multi-input on/off → `⌘W` →
  cancel, with the focus ring visible in every frame.
- 1366×768 and 2560×1440 at 200 % OS text scale.
- The component gallery in dark, light and HC.

End of the v0.3 UI gate review.
