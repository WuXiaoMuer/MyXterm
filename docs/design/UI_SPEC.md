# MyXterm UI/UX Specification

Version 1.0 · 2026-11-27 · Status: **agreed with Fable after 2 rounds (DES-001)** · not yet user-tested
Sources (reasoning + full element specs, authored by Fable, never edited by Claude):
- R1 `docs/design/fable/UI_REVIEW_R1.md` — layouts, wireframes, 47 element specs (§2.x), tokens (§3), keyboard (§4), risks (§5)
- R2 `docs/design/fable/UI_REVIEW_R2.md` — resolutions, 9 new element specs (§2a–2i), step-count gate (§3)
This file holds the **decisions**. Tokens are proposals until the automated contrast check passes.

## 1. Product stance
MobaXterm users stay for its breadth despite the UI. MyXterm wins by fixing what causes real damage or daily friction:
the file browser showing the wrong host, duplicate prompts, frozen sessions, tab chaos at 100 tabs, weak search, no safety
model for production. It also has to be visibly faster at everything. Breadth comes in tiers; the design language is proven on P0 first.

## 2. Layout: one skeleton, a chrome dial (R1 §1.3)
Regions: **title row** (workspace switcher · Go-to box · indicators: alerts / transfers / tunnels / broadcast / offline / policy) ·
**rail** 40 px (Sessions, Open, Files, Tunnels, Snippets, Tools, Incident · Settings at the bottom) · **sidebar** (one view, 220–420 px, default 260) ·
**work area** (tab bar → split tree of panes; each pane has an identity strip) · **docks** (right: Files; bottom: Transfers/Diagnostics/Search; closed by default) ·
**status bar** 22 px.

| Chrome level | When | What changes |
|---|---|---|
| Full | default ≥ 1440×800 | everything shown, sidebar pinned |
| Compact | default below that | tabs merge into title row, rail → menu button, sidebar = overlay |
| Focus | `Cmd+Shift+M` / `Ctrl+Shift+M` | only panes + identity strips; alerts become toasts |

Hard rules: elements never move between levels. **Overlays never resize a terminal** (no SIGWINCH, no pager corruption on network gear);
pinned docks may resize, and warn once if a pane would drop below 80 columns. Docks never auto-open. Any tab, pane, dock or tool can
be detached into its own window; workspaces remember monitor placement and never restore off-screen.
Core implication: all terminal state lives in the Rust core; renderers are stateless views.
Wireframes at 1440×900 and 1280×720: R1 §1.4–1.5.

## 3. The decisions everything else follows
1. **Chrome is a dial, not a layout.**
2. **Search first.** One Go-to box covers open tabs, 10k saved sessions and ad-hoc `user@host`. An already-open session is focused, never duplicated. The tree is for organizing and bulk edits.
3. **Open view** (vertical, filterable tab inventory) is the tab manager above ~20 tabs; no multi-row tab bars.
4. **Identity strip** (20 px) on every remote pane: `user@host`, hop chain, environment tag, confidence **verified / reported / unknown**. Not hideable on remote panes. Local panes: §4.
5. **Files is bound to a connection identity**, never to "the current tab"; after a nested hop it says so and does not follow silently.
6. **One auth broker per connection.** Shell, SFTP, tunnels and monitoring share one authenticated transport. Prompts appear once, in-pane, never as floating modals, never stealing focus. Security-key "touch your key" is an auth-card state. A changed host key has no "accept once".
7. **Tools are tabs.** Only navigation and status are permanent chrome.
8. **Production is treated by form, not only colour** (§5).
9. **Run on N hosts before live broadcast**: live broadcast never ships before Run-on-N. The canary step can't be disabled by a user setting for production or destructive commands.
10. **Almost no motion**: overlay/popover/toast opacity fades of 80 ms (max 120). Nothing else animates. Reduced motion or high contrast: 0 ms.

## 4. Local-pane identity strip collapse (R2 §1.2)
Opt-in per pane (profile setting "start collapsed" for local shells only); never a default. Collapsed = 3 px band in a **reserved neutral
"local" colour** no environment may use. It re-expands on: foreground process matching `ssh, telnet, mosh, plink, sudo, su, doas, docker, podman,
kubectl, oc, aws, gcloud, az, nc, ncat, socat, screen, tmux, cu, minicom, picocom, wsl, vagrant, machinectl, nsenter, chroot` (user-extensible),
OSC 7 with a non-local host, euid 0, or a prompt-regex match. Detection is event-driven (Enter, OSC, process-group change), never a timer.
No automatic re-collapse. tmux/screen show "local · tmux (contents not tracked)". WSL panes keep their strip. Expansion is the one sanctioned
terminal resize (one row, single frame). **If detection misses a listed case on a platform, collapse is disabled there** (test in risk R1).

## 5. Production safety (R1 §2.47; cross-cutting, release-gating test suite)
Always on for a PROD pane: `PROD` text tag in strip, tab, tree, status bar, Go-to rows and every confirmation; 3 px solid band
(staging hatch, lab dotted: environments differ without colour). Defaults, each configurable and lockable:
multi-line paste always confirmed · right-click paste off · excluded from broadcast unless ticked · no auto-reconnect · no auto-connect on restore ·
close confirms with host name · save/delete/overwrite/chmod confirms host+path · snippets go through preview · monitoring/AI off unless opted in per folder ·
host-key first use has no default button. Optional **input lock / observe mode** (`Cmd+Shift+R` / `Ctrl+Shift+R`). No pattern-matching "dangerous command"
interceptor by default (false confidence).
**Settings lock state ships in v1.0**: a top "Policy" scope exists and every setting row can render "locked by policy" (padlock, origin, reason).
A loaded policy is always visible (path, hash, load time, locked list); a policy may tighten or disable, never silently enable. Policy *file* = P1.
Until then, docs state that safety defaults are per-user.

## 6. Keyboard model (R1 §4, R2 §1.4)
- When a terminal has focus it owns the keyboard: on Win/Linux the app never takes `Ctrl+letter`, `Alt+letter`, bare F-keys or `Esc`; on macOS never `Ctrl+key` (or `Opt+key` with Option-as-Meta). Only Shift-qualified chords are taken.
- App modifier: `Cmd` on macOS, `Ctrl+Shift` on Windows/Linux. No `Ctrl+Alt+key` (AltGr). Avoid `Ctrl+Shift+U/E` (IBus).
- **Leader** `Cmd+;` / `Ctrl+Shift+Space`: tmux-like layer, which-key panel, no timeout, unmapped keys discarded.
- Final core bindings: Palette `Cmd+Shift+P` / `Ctrl+Shift+P` · **Go-to `Cmd+O` / `Ctrl+Shift+O`** (`Cmd+P` alias on macOS) ·
  Find in scrollback `Cmd+F` / `Ctrl+Shift+F` · **Unified search `Cmd+Shift+F` / `Ctrl+Shift+G`** · Files dock `Cmd+Shift+L` / `Ctrl+Shift+L` ·
  rest per R1 §4.2.
- No background event ever moves keyboard focus (automated invariant test). `Esc` never leaves a terminal. Presets: Default, tmux, MobaXterm, PuTTY, iTerm.

## 7. Sessions: storage and sharing (R2 §1.3, §2f)
SQLite is the store for unlinked sessions. A folder can be **linked** to a directory of TOML files (one session per file, `_folder.toml` for defaults):
for linked subtrees the **files are the truth** and SQLite is only cache/index — no two-way merge. Each file carries a UUID (rename/move keeps favorites,
workspaces, tunnels, known-host links). Writes preserve comments, key order and unknown keys; atomic temp+rename. **No secrets in files**
(keychain references only; inline secrets load with a warning and are ignored). **Local override layer**: per-user username/key etc. on shared sessions stays in SQLite,
shown as "local override", never written to the shared file. OS file events, no polling; network shares show "changes detected on refresh only".
Read-only linked `~/.ssh/config`. v1.0 ships "Export all sessions to a TOML tree" and "Convert folder to linked folder".

## 8. Element inventory and tiers
| Tier | Elements (R1 §2.x / R2 §2x) |
|---|---|
| **P0 — v1.0** | window/menus 2.1 · rail 2.2 · sidebar 2.3 · session tree 2.4 · search/favorites/recent/tags 2.5 · environments 2.6 · Go-to 2.7 · tab bar 2.8 · Open view 2.9 · splits 2.10 · terminal surface 2.11 · scrollback search 2.12 · hyperlinks 2.13 · paste guard 2.14 · bell 2.15 · command marks 2.16 · identity strip 2.17 · reconnect banner 2.18 · Files 2.19 · transfers 2.20 · session dialog 2.23 · auth 2.24 · host keys 2.25 · diagnostics 2.26 · tunnel manager 2.27 · **serial setup 2.31** · palette 2.35 · import wizard 2.39 · settings 2.40 (+ lock state) · workspaces (basic) 2.43 · status/toasts 2.44 · first run 2.45 · empty/error 2.46 · prod safety 2.47 · **session logging 2a** · **keys/agent/known-hosts manager 2b** · **keyword highlighting 2c** (built-in rule sets + text file) · **special keys/emulation 2d** · linked folders 2f · cold tabs 2g · **offline/air-gapped indicator 2h** · **MobaXterm import hero flow 2i** · external-editor open with safe save (incl. remote-change detection) |
| **P0 (added)** | About screen as tool tab with developer credit (DES-002 §9) · first-run update choice · update indicator, What's new tab, Settings → Updates, restart-with-sessions sheet (DES-002) |
| **P1** | built-in remote editor 2.21 · diff 2.22 · **Run-on-N 2e** then broadcast 2.33 · snippets/macros 2.34 · telnet · network toolbox 2.32 · unified search 2.36 · log viewer 2.38 · tunnel topology 2.28 · highlighting rules editor (GUI) · policy file · mosh |
| **P2** | RDP/VNC 2.29 · X11 status 2.30 (system X server, none bundled) · built-in servers 2.41 (TFTP/HTTP; FTP server only if justified) · monitoring 2.42 · incident workspace 2.37 (MVP: bookmarks + auto timeline + export) · session recording · FTP/FTPS/S3 as Files back ends · optional AI (no affordances at all when off) · OS-native policy deployment |

Hard conditions carried with the tiers:
- **External-editor safe save** = private 0700 temp dir per session; OS file watch; before upload compare remote mtime/size/hash with values at download; on mismatch show Overwrite / Keep mine as `name.local` / Open both; temp+rename upload; temp files deleted on close and after crash. Without this logic it doesn't ship.
- **A logging failure is loud** (identity-strip state + toast) with an option to lock input until resolved; never a silent gap. Policy can force logging for PROD.

## 9. Design tokens (R1 §3)
Near-black dark theme (not pure black), light, high-contrast. Okabe–Ito status hues and **every status also has a distinct glyph shape**.
Environment colours only in environment slots; status colours never fill areas; the neutral "local" colour is reserved.
UI font = platform font; terminal font = bundled monospace (**licence check vs Apache-2.0 before freeze**, same for icons); **ligatures off by default**;
procedural box-drawing. UI 11–16 px, terminal 13 default. Spacing 2/4/6/8/12/16/24/32. Compact (default < 900 px tall) / comfortable densities.
Radius 0 panes, 4 controls, 6 overlays. No blur/translucency/vibrancy. Contrast: body ≥ 7:1, secondary ≥ 4.5:1, indicators ≥ 3:1, HC ≥ 10:1 (CI-checked).

## 10. Performance rules for UI (with `docs/performance/PERFORMANCE_BUDGET.md`)
- The UI thread's own idle wakeups target is **zero**; the "≤ 2 wakeups/s" allowance is only for keepalives and OS housekeeping. No frames when nothing visible changes. Cursor blink off by default; relative times refresh on events; no status-bar clock; monitoring samples only while visible.
- Every list virtualized; sort/filter off-thread with generation-checked results; Go-to results within one frame of the keystroke for the first screen.
- Workspace restore uses **cold tabs** (layout and titles instantly; connect on focus or "connect all", never auto for PROD).
- Keyword highlighting is a renderer decoration with its own budget, off in alternate-screen apps.
- Every element gets a regression budget in the perf suite (risk R9).

## 11. Usability gate (T3.3, R2 §3)
A step = one chord, key, click or continuous text entry; auth input excluded. A **ceiling** is the maximum for the default path; a **floor** is a minimum deliberate-act count that must not be bypassable.

| Flow | Ceiling | Floor / other |
|---|---|---|
| Quick-connect new host | 3 | first-use host key +1 deliberate key; no dialog before connecting |
| Find & open 1 of 10k sessions | 3 | median ≤ 6 chars to rank first; ≤ 3 s; open session focused not duplicated |
| Open Files for current pane | 1 | 0 extra auth prompts; bound host named before listing; first listing ≤ 500 ms LAN |
| Start saved tunnel | 3 (palette) / 4 (view) | cold carrier session connects in the same action |
| Run-on-N, 3 hosts, canary | 6 | **floor 3 advances** (preview, canary, continue); +1 tick per PROD host; plain Enter never executes |
| Changed host key | 1 (Disconnect, default) | **replace path floor 3** incl. typing last 6 fingerprint chars; impossible in < 5 s; unavailable for pinned hosts |
| Import MobaXterm sessions | 2 | ≤ 60 s first launch → connected imported session; importing passwords +1 explicit choice; undo = 1 step |

RC fails if a ceiling is exceeded, a floor can be bypassed (automated test replays Enter/primary chord against each safety flow), or a time target misses by > 25 %.
Risks to test with protocols (R1 §5): R1 wrong-target input · R2 identity confidence · R3 prompt fatigue · R4 broadcast state · R5 100-tab chaos ·
R6 migrant discoverability · R7 shortcut collisions · R8 auth confusion · R9 perf erosion · R10 accessibility & fatigue.

## 12. Accessibility gate (R2 §4)
Pass/fail, not a smoke test: with a real screen reader per platform (VoiceOver, NVDA, Orca), (1) read the last command's output,
(2) answer an in-pane password card, (3) respond to a changed-host-key card. Part of the M02 bake-off gate and of every release gate.
Scope for v1.0 per platform = owner decision O-1.

## 13. Open items
| # | Item | Owner |
|---|---|---|
| O-1 | Screen-reader support scope in v1.0 (both Fable reviews flag it as the criterion that could flip the stack choice) | Owner |
| T-1 | Two-stack spike results (terminal pane + strip + overlay; 10k tree + filter; session form with inheritance — report build effort too) | M02 |
| T-2 | Font + icon licence verification | T1.4 |
