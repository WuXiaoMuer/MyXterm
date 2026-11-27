# MyXterm UI/UX Specification

Version 0.1 · 2026-11-27 · Status: **agreed with Fable round 1; round 2 pending** (see §9)
Sources: Fable DES-001 R1 `docs/design/fable/UI_REVIEW_R1.md` (element detail: §-numbers below refer to it),
R2 `docs/design/fable/UI_REVIEW_R2.md`. This file holds the *decisions*; the Fable files hold the reasoning and full element specs.
Nothing here is user-tested. Tokens are proposals until the automated contrast check passes.

## 1. Product stance
MobaXterm users stay for its breadth despite the UI. MyXterm wins by fixing what causes real damage or daily friction:
the file browser showing the wrong host, duplicate prompts, frozen sessions, tab chaos at 100 tabs, weak search, no safety
model for production. It also has to be visibly faster at everything. Breadth comes in tiers; the design language is proven on P0 first.

## 2. Layout — one skeleton, a chrome dial (DES-001 §1.3)
Regions: **title row** (workspace switcher · Go-to box · global indicators: alerts / transfers / tunnels / broadcast) ·
**rail** 40 px (Sessions, Open, Files, Tunnels, Snippets, Tools, Incident · Settings at the bottom) · **sidebar** (one view, 220–420 px, default 260) ·
**work area** (tab bar → split tree of panes; each pane has an identity strip) · **docks** (right: Files; bottom: Transfers/Diagnostics/Search; closed by default) ·
**status bar** 22 px.

| Chrome level | When | What changes |
|---|---|---|
| Full | default ≥ 1440×800 | everything shown, sidebar pinned |
| Compact | default below that | tabs merge into title row, rail → menu button, sidebar = overlay |
| Focus | user toggle `Cmd/Ctrl+Shift+M` | only panes + identity strips; alerts become toasts |

Hard rules: elements never move between levels, only appear/disappear. **Overlays never resize a terminal** (no SIGWINCH,
no pager corruption on network gear); pinned docks may, and warn once if a pane would drop below 80 columns. Docks never auto-open.
Any tab, pane, dock or tool can be detached into its own window; workspaces remember monitor placement and never restore off-screen.
Core implication: all terminal state lives in the Rust core; renderers are stateless views (cheap detach, cheap tab moves).

Wireframes at 1440×900 and 1280×720: DES-001 §1.4–1.5.

## 3. The ten decisions everything else follows
1. **Chrome is a dial, not a layout** (above).
2. **Search first.** One Go-to box (`Cmd+P` / `Ctrl+Shift+O`) covers open tabs, 10k saved sessions and ad-hoc `user@host` quick connect. The tree is for organizing and bulk edits.
3. **Open view** (vertical, filterable tab inventory) is the tab manager above ~20 tabs; no multi-row tab bars.
4. **Identity strip** (20 px) on every remote pane: `user@host`, hop chain, environment tag, confidence **verified / reported / unknown**. Cannot be hidden on remote panes (local-pane collapse rule: R2 point 2).
5. **Files is bound to a connection identity**, never to "the current tab". After a nested `ssh` it says so and refuses to follow silently.
6. **One auth broker per connection.** Shell, SFTP, tunnels and monitoring share one authenticated transport. Prompts appear once, in the pane that needs them, never as a floating modal, never stealing focus. A changed host key has no "accept once".
7. **Tools are tabs** (toolbox, log viewer, diff, diagnostics, topology, incident). Only navigation and status are permanent chrome.
8. **Production is treated by form, not only colour** (§5).
9. **Run on N hosts** (preview, canary host, per-host results with diff) comes before live keystroke broadcast; broadcast excludes production unless ticked individually.
10. **Almost no motion.** Overlay/popover/toast opacity fade 80 ms (max 120). Nothing else animates. Reduced-motion/high-contrast: 0 ms.

## 4. Element inventory (spec detail in DES-001 §2.x)
| Area | Elements (DES-001 §) | Tier |
|---|---|---|
| Shell | window/title/native menus 2.1 · rail 2.2 · sidebar container 2.3 · status bar & toasts 2.44 · first run 2.45 · empty/error rules 2.46 | P0 |
| Navigation | session tree 2.4 · search/favorites/recent/tags 2.5 · environment assignment 2.6 · Go-to 2.7 · tab bar 2.8 · Open view 2.9 · splits 2.10 · palette 2.35 | P0 |
| Terminal | surface/cursor/selection 2.11 · scrollback search 2.12 · hyperlinks & smart tokens 2.13 · paste guard 2.14 · bell 2.15 · command marks 2.16 · identity strip 2.17 · disconnect/reconnect banner 2.18 | P0 |
| Connections | new/edit session dialog with folder inheritance 2.23 · auth prompts 2.24 · host-key prompts 2.25 · diagnostics timeline 2.26 · import wizard 2.39 · settings 2.40 · workspace switcher 2.43 | P0 |
| Files | Files panel 2.19 · transfer queue 2.20 | P0 |
| Tunnels | tunnel manager 2.27 | P0 · topology view 2.28 P1 |
| Safety | production treatment 2.47 (cross-cutting) | P0 |
| Added by R1 §7 | session logging · keys/agent/known-hosts manager · keyword highlighting · special keys & emulation settings · offline/air-gapped mode | P0 (specs in R2) |
| Ops | remote editor 2.21 · diff 2.22 · snippets/macros 2.34 · Run-on-N + broadcast 2.33 · serial 2.31 · network toolbox 2.32 · unified search 2.36 · log viewer 2.38 · policy file | P1 |
| Later | RDP/VNC tab 2.29 · X11 status 2.30 · built-in servers 2.41 · monitoring 2.42 · incident workspace 2.37 · session recording · optional AI | P2 |

Tier placement of workspaces, external-editor safe save, keyword highlighting, serial and snippets is under discussion in R2 (point 1).

## 5. Production safety (DES-001 §2.47, cross-cutting policy)
Always on for a PROD pane: `PROD` text tag in strip, tab, tree, status bar, Go-to rows and every confirmation; 3 px solid band
(staging = hatch, lab = dotted, so environments differ without colour). Behaviour defaults (each configurable, lockable by policy file):
multi-line paste always confirmed (no "don't ask again") · right-click paste off · excluded from broadcast unless ticked · no auto-reconnect ·
no auto-connect on workspace restore · closing confirms and names the host · editor save/delete/overwrite/chmod confirms host+path ·
snippet Run goes through preview · monitoring/AI off unless opted in per folder · host-key first use has no default button.
Optional **input lock / observe mode** (`Cmd/Ctrl+Shift+R`). No "dangerous command" pattern interceptor by default (false confidence).
Every one of these behaviours has an automated test; the suite is a release gate.

## 6. Keyboard model (DES-001 §4)
- When a terminal has focus, the terminal owns the keyboard: on Win/Linux the app never takes `Ctrl+letter`, `Alt+letter`, bare F-keys or `Esc`;
  on macOS never `Ctrl+key` (or `Opt+key` with Option-as-Meta).
- One app modifier: `Cmd` on macOS, `Ctrl+Shift` on Windows/Linux. No `Ctrl+Alt+key` (AltGr). Avoid `Ctrl+Shift+U/E` (IBus).
- **Leader** (`Cmd+;` / `Ctrl+Shift+Space`) gives a tmux-like second layer with a which-key panel. No timeout; unmapped keys are discarded.
- Non-terminal panes use normal desktop shortcuts. Everything is rebindable via a text keymap; the settings UI flags bindings that would shadow terminal sequences.
- No background event ever moves keyboard focus (automated invariant test). `Esc` never leaves a terminal.
- Presets: Default, tmux-like, MobaXterm-like, PuTTY-like, iTerm-like.
Full binding table: DES-001 §4.2 (unified-search binding under review, R2 point 4).

## 7. Design tokens (DES-001 §3)
Near-black dark theme (not pure black; halation), light, high-contrast. Okabe–Ito status hues, **every status also has a distinct glyph shape**
(circle, triangle, octagon, slashed plug, key, antenna, padlock). Environment colours only in environment slots; status colours never fill areas.
UI font = platform font; terminal font = bundled monospace (JetBrains Mono proposed), **ligatures off by default** (configs and ACLs must show what was typed),
procedural box-drawing. Sizes 11–16 px UI, terminal 13 default. Spacing 2/4/6/8/12/16/24/32. Compact (default < 900 px tall) / comfortable densities.
Radius 0 on panes/terminal, 4 controls, 6 overlays. No blur, translucency or vibrancy (per-frame GPU cost over a live terminal).
Contrast targets: body ≥ 7:1, secondary ≥ 4.5:1, indicators ≥ 3:1, high contrast ≥ 10:1. Verified by a CI script before tokens freeze.

## 8. Performance rules for UI (joint with `docs/performance/PERFORMANCE_BUDGET.md`)
- Idle: when nothing visible changes, the UI thread doesn't wake and no frames are presented. Periodic work runs only while a visible element shows it or a user-started operation runs (keepalives exempt). Cursor blink off by default; relative times refresh on events; no clock in the status bar; monitoring samples only while visible.
- Every list is virtualized; sort/filter off-thread with generation-checked results; Go-to results update in the same frame as the keystroke.
- Workspace restore uses **cold tabs**: layout and titles appear instantly, and connections start on focus or on explicit "connect all" (never for PROD).
- Keyword highlighting is a renderer decoration with its own budget, disabled in alternate-screen apps.
- Every element in §4 gets a regression budget in the perf suite (DES-001 risk R9).

## 9. Open items
| # | Item | Owner |
|---|---|---|
| R2-1 | Tiering of workspaces / external-editor safe save / logging / key manager / special keys / keyword highlighting (P0?) vs serial, snippets, broadcast, Run-on-N (P1) | Fable R2 |
| R2-2 | Identity strip collapse for local panes (auto re-expand on ssh/telnet/mosh or non-local OSC 7) | Fable R2 |
| R2-3 | Session store: SQLite source of truth + linked TOML folders + read-only linked `~/.ssh/config` | Fable R2 |
| R2-4 | Win/Linux binding for unified search vs scrollback find | Fable R2 |
| R2-5 | Policy file P1, OS-native deployment P2 | Fable R2 |
| R2-6 | New element specs: logging, key manager, highlighting, special keys, Run-on-N, linked folders, cold tabs, offline mode, MobaXterm-import hero flow | Fable R2 |
| R2-7 | Target step counts for the 7 core flows (usability gate T3.3) | Fable R2 |
| O-1 | Screen-reader support v1.0 scope (both reviews flag it as the criterion that could flip the stack choice) | Owner |
| T-1 | Two-stack spike: terminal pane + identity strip + overlay; 10k tree + filter; session form with inheritance | M02 bake-off |

## 10. Usability gate (T3.3) — risks to test (DES-001 §5)
R1 wrong-target input · R2 identity confidence misread · R3 safety prompts become noise · R4 broadcast armed-state confusion ·
R5 tab chaos at 100 tabs · R6 migrant discoverability without a toolbar · R7 shortcut collisions across layouts · R8 auth-flow confusion & duplicate prompts ·
R9 perf erosion with real chrome · R10 accessibility & night-shift fatigue. Each has a protocol and numeric targets in DES-001 §5.
