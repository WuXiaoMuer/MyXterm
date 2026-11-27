Review ID: DES-001
Author: Fable (claude-fable-5-2 subagent) — independent design reviewer
Date: 2026-11-27
Round: 1

# MyXterm — Product Design and UX Review, Round 1

Status: proposal for challenge. Nothing here has been user-tested. Every hex value, pixel size and shortcut is a starting position that must survive the tests in section 5. Contrast ratios are targets, not measurements; they must be checked by tooling before tokens are frozen.

Contents

0. Verdict in one page
1. Layout comparison, recommendation, wireframes
2. Element specifications (47 elements)
3. Design tokens
4. Global keyboard model
5. Top 10 UX risks and how to test them
6. Disagreements with the brief and the performance constraints
7. Things the brief forgot
8. Open questions for the implementer

---

## 0. Verdict in one page

**Recommended layout: a hybrid.** The IDE skeleton (b) is the structure, the compact layout (c) is a first-class chrome level of the same skeleton rather than a separate product mode, and from the classic layout (a) I keep exactly one thing: the session tree visible by default on first run. The top toolbar from (a) is rejected outright.

The ten positions I will defend hardest:

1. **Chrome is a dial, not a layout.** Three chrome levels (Full, Compact, Focus) over one skeleton. Switching level never changes where a thing lives, only whether it is drawn.
2. **Search first, tree second.** With 10,000 sessions the tree is an organising tool, not a navigation tool. One "Go to" box covers open tabs, saved sessions and ad-hoc `user@host` quick connect.
3. **Vertical open-session list is the real tab manager above about 20 tabs.** The horizontal tab bar is a recency strip, not an inventory.
4. **Every pane carries a host-identity strip at a fixed position.** It says where keystrokes go, through which hops, in which environment, and whether that claim is verified or inferred. This is the single most important safety element in the product.
5. **The file panel is bound to an identity, never to "the current tab".** If the terminal has moved to another host by a nested `ssh`, the panel says so and refuses to pretend.
6. **One authentication broker per connection.** Terminal, SFTP, tunnels and monitoring share one authenticated transport; a prompt appears once, inside the pane that needs it, never as a floating modal, never stealing focus.
7. **Tools are tabs, not chrome.** Network toolbox, log viewer, diff, diagnostics, tunnel topology and incident notes open as document tabs. Nothing but navigation and status is permanently on screen.
8. **Production is treated by form, not only by colour.** Text label, band, pattern, default exclusions from broadcast, mandatory paste confirmation, optional input lock.
9. **Broadcast is opt-in per pane, visibly armed on every target, and excludes production by default.** I would go further and make "run on N hosts with preview and per-host results" the primary multi-host feature (see 6.8).
10. **Almost no motion.** The motion budget in the brief is too generous for this product. Overlays fade; nothing else moves.

My main disagreements (section 6): the 10 ms keystroke-to-photon target is mis-specified; "idle = 0% CPU with no timers" contradicts cursor blink, monitoring and elapsed-time displays unless redefined; "never animate while a terminal is streaming" is unenforceable with 100 tabs; the 400 ms cold start is measured against something the app does not control; the feature list repeats MobaXterm's kitchen-sink mistake unless tiered; and the brief omits session logging, credential/key management and keyword highlighting, which this audience uses daily.

---

## 1. Layouts

### 1.1 The three candidates, critically

**(a) Classic workstation (MobaXterm-like).** Its real strength is that a newcomer sees their sessions and a row of labelled buttons and can start working without learning anything. Its real weaknesses are structural, not cosmetic: a top toolbar spends 40–70 px of vertical space, the scarcest resource on a 13" laptop, on buttons that experts never click; the toolbar scales by adding buttons, which is how MobaXterm became cluttered; the session tree and the SFTP browser fight for the same left column (MobaXterm stacks them as sidebar tabs, which is why the SFTP pane feels bolted on); and nothing in the layout is keyboard-addressable by design. It is the best layout for the first ten minutes and the worst for hour eight.

**(b) IDE-inspired.** The activity rail plus one sidebar slot is the only one of the three structures that scales to 35 feature areas without a toolbar, because each area gets one icon and one palette verb. Panels are lazy by nature (a view not shown costs nothing), which matches the cold-start constraint. Weaknesses: IDE layouts assume the centre is a document you read; here the centre is a live device you type into, so the IDE habit of opening panels freely (bottom panel, right panel, sidebar) can shrink the terminal below 80 columns without the user noticing; the activity rail is icon-only and network engineers are not VS Code natives, so icon guessing is a real cost; and the "panel area" concept invites dumping everything at the bottom.

**(c) Compact network-engineer layout.** The correct end state for an expert at 02:00 on a 13" screen. Wrong as a default: a product with this breadth and a palette-only interface has near-zero discoverability, and it removes the persistent environment and identity cues that prevent wrong-tab accidents. Minimal chrome is fine; minimal *safety* chrome is not. It also gives multi-monitor users nothing to put on the second screen.

### 1.2 Scores

Scale 1 (poor) to 5 (excellent). Scores are my judgement, not measurements. An unweighted sum is misleading here, because a 1 in discoverability is disqualifying for a product that has to convert MobaXterm users, so I do not total them.

| Criterion | (a) Classic | (b) IDE | (c) Compact | Hybrid (recommended) |
|---|---|---|---|---|
| Efficiency (expert, steady state) | 3 | 4 | 5 | 5 |
| Screen space for terminal | 2 | 3 | 5 | 4 (5 in Focus) |
| Discoverability | 5 | 4 | 1 | 4 |
| Keyboard access | 2 | 4 | 5 | 5 |
| Information density | 4 | 3 | 3 | 4 |
| Small laptop (1280×720) | 2 | 3 | 5 | 4 |
| Multi-monitor / 4K | 3 | 4 | 3 | 4 |
| Long-session fatigue | 2 | 4 | 4 | 5 |
| Wrong-host safety cues | 3 | 3 | 1 | 5 |

I added the last row. The brief's eight criteria omit the one that causes outages.

### 1.3 The recommended hybrid

One skeleton, five regions, three chrome levels.

Regions:

- **Title row**: workspace switcher, Go-to box, global indicators (alerts, transfers, tunnels, broadcast).
- **Rail** (left, 40 px): one icon per view. Sessions, Open, Files, Tunnels, Snippets, Tools, Incident. Settings at the bottom.
- **Sidebar** (left, 220–420 px, default 260): exactly one view at a time.
- **Work area**: tab bar, then a split tree of panes. Each pane has a 20 px identity strip. A pane hosts a terminal, a remote desktop, or a tool document.
- **Docks**: a right dock (Files by default) and a bottom dock (Transfers, Diagnostics, Problems, Search results). Both closed by default.
- **Status bar** (22 px): focused-pane facts on the left, application facts on the right.

Chrome levels:

| Level | Title row | Rail | Sidebar | Tab bar | Identity strip | Status bar |
|---|---|---|---|---|---|---|
| Full (default ≥ 1440 wide and ≥ 800 high) | shown | shown | pinned | own row | 20 px | shown |
| Compact (default below that) | merged with tab bar | folded into a title-row menu button | overlay, auto-hides | in title row | 20 px | shown |
| Focus (user toggles) | hidden | hidden | overlay on demand | hidden; tab position shown in strip | 20 px, cannot be hidden | hidden; alerts surface as toasts |

Rules that keep this honest:

- The identity strip survives every level. It is the price of one terminal row and it is not negotiable.
- The window never auto-opens a dock. Docks open on user action only, and the app remembers per workspace.
- A terminal pane warns once (a quiet strip notice, not a dialog) when a dock would take it below 80 columns, and offers the overlay form of that dock.
- Sidebars and docks are siblings of the terminal surface in layout terms, but opening one as an **overlay** must not resize the terminal. Resizing a terminal sends SIGWINCH to the remote, reflows scrollback and, on network gear, can corrupt a pager mid-output. Pinned docks resize; overlays do not. This is a correctness rule and a performance rule at once.

### 1.4 Wireframe, 1440×900, Full chrome

Assumptions: 13 px terminal font, cell about 7.8×17 px, macOS menu bar outside the window. Sidebar pinned, Files dock closed, one vertical split.

```
+--------------------------------------------------------------------------------------------------+
| o o o  [NOC-night v]      [ Go to host, tab, command...            Cmd+P ]      !1  ^v2  <>3  B0 |  36
+----+---------------------+-----------------------------------------------------------------------+
| Se | SESSIONS      + ... | |fw-edge-01 *| |core-sw-2  | |db03     x| |lab-r1   | local ~  | + [37 v]|  30
| Op | [ filter...       ] +-----------------------------------+-----------------------------------+
| Fi | * Favorites         |#PROD# admin@fw-edge-01 via bastion |=STG= ops@core-sw-2        [lock]  |  20
| Tu |   fw-edge-01    PRD |####################################|===================================|   3
| Sn |   core-sw-2     STG | fw-edge-01> show route             | core-sw-2# show int status        |
| To | v Recent            | Codes: C - Connected, S - Static   | Port   Name     Status   Vlan     |
| In |   db03          PRD | S   0.0.0.0/0 via 203.0.113.1      | Gi1/1  uplink   connected trunk   |
|    |   lab-r1        LAB | C   10.20.0.0/16 is directly conn  | Gi1/2  srv-a    connected 120     |
|    | v DC-East           | C   10.21.4.0/24 is directly conn  | Gi1/3           notconnect 1      |
|    |   v Firewalls   PRD | fw-edge-01> _                      | core-sw-2# _                      |
|    |       fw-edge-01    |                                    |                                   |
|    |       fw-edge-02    |                                    |                                   |
|    |   > Core            |                                    |                                   |
|    |   > Servers         |                                    |                                   |
|    | > DC-West           |                                    |                                   |
|    | > Lab           LAB |                                    |                                   |
|    |                     |                                    |                                   |
| -- |                     |                                    |                                   |
| St | 9,412 sessions      |                                    |                                   |
+----+---------------------+------------------------------------+-----------------------------------+
| PROD fw-edge-01  ssh  aes256-gcm  12ms  132x41  UTF-8   |   tunnels 3   transfers 2   NOC-night  |  22
+--------------------------------------------------------------------------------------------------+
  40        260                                     1140 (two panes of about 72 columns each)
```

Legend: `Se Op Fi Tu Sn To In St` are rail icons (Sessions, Open, Files, Tunnels, Snippets, Tools, Incident, Settings). `#PROD#` and the `####` band are the production identity strip and band (solid). `=STG=` is the staging band (hatched). `*` on a tab is unread activity; `x` on a tab is disconnected. `[37 v]` is the all-tabs button showing the open count. Title-row indicators: `!1` one alert, `^v2` two transfers, `<>3` three tunnels, `B0` broadcast off.

Budget: vertical 36 + 30 + 20 + 3 + terminal + 22. In an 860 px high window that leaves about 749 px, 44 rows. A single unsplit pane gets about 145 columns. With the Files dock pinned at 320 px a single pane still has about 104 columns.

### 1.5 Wireframe, 1280×720, Compact chrome

Sidebar is an overlay (not shown), rail folded into the `[=]` menu button, tabs share the title row, Files opens as an overlay drawer from the right and does not resize the terminal.

```
+----------------------------------------------------------------------------------------+
| o o o [=] |fw-edge-01 *| |core-sw-2 | |db03 x| |lab-r1 | + [37 v]   [Go to  Cmd+P] !1 ^v2 |  34
+----------------------------------------------------------------------------------------+
|#PROD# admin@fw-edge-01 via bastion > fw-edge-01            follow:off   [lock] [files]   |  20
|##########################################################################################|   3
| fw-edge-01> show route                                                                   |
| Codes: C - Connected, S - Static, O - OSPF                                               |
| S   0.0.0.0/0 via 203.0.113.1, eth0                                                      |
| C   10.20.0.0/16 is directly connected, eth1                                             |
| C   10.21.4.0/24 is directly connected, eth2                                             |
| O   10.30.0.0/16 via 10.20.0.2, eth1                                                     |
| fw-edge-01> _                                                                            |
|                                                                                          |
|                                                                                          |
|                                                                                          |
|                                                                                          |
+----------------------------------------------------------------------------------------+
| PROD fw-edge-01  ssh  12ms  163x36  UTF-8          |   tunnels 3   transfers 2   NOC-night |  22
+----------------------------------------------------------------------------------------+
```

Budget: with a 25 px macOS menu bar, 695 px of window; 34 + 20 + 3 + 22 of chrome leaves about 616 px, 36 rows, about 163 columns. Focus level removes the title row and status bar and yields about 39 rows.

Same window with the sidebar overlay summoned (Cmd+B / Ctrl+Shift+B); the terminal underneath keeps its size and keeps rendering:

```
+----------------------------------------------------------------------------------------+
| o o o [=] |fw-edge-01 *| |core-sw-2 | |db03 x| |lab-r1 | + [37 v]   [Go to  Cmd+P] !1 ^v2 |
+--------------------------+-------------------------------------------------------------+
| Se Op Fi Tu Sn To In     |ROD# admin@fw-edge-01 via bastion > fw-edge-01                 |
| SESSIONS           + ... |###############################################################|
| [ filter...            ] | show route                                                    |
| * Favorites              | - Connected, S - Static, O - OSPF                             |
|   fw-edge-01         PRD | 0.0/0 via 203.0.113.1, eth0                                   |
|   core-sw-2          STG | 0.0.0/16 is directly connected, eth1                          |
| v Recent                 | 1.4.0/24 is directly connected, eth2                          |
|   db03               PRD | 0.0.0/16 via 10.20.0.2, eth1                                  |
| v DC-East                | _                                                             |
|   > Firewalls        PRD |                                                               |
| Esc closes               |                                                               |
+--------------------------+-------------------------------------------------------------+
| PROD fw-edge-01  ssh  12ms  163x36  UTF-8          |   tunnels 3   transfers 2   NOC-night |
+----------------------------------------------------------------------------------------+
```

In the overlay form the rail becomes a row of view buttons at the top of the sidebar. Keyboard focus is inside the overlay while it is open; the terminal does not receive keys. That must be unmistakable (see 2.3 and risk R1).

### 1.6 Multi-monitor

- Any tab or pane can be detached to its own window (drag out, or palette "Move pane to new window"). A detached window is a full peer with its own chrome level, typically Focus.
- Docks and tool tabs can be detached too, so a second monitor can hold Files + Transfers + Tunnel topology while the first is all terminals.
- A workspace stores window count, monitor assignment by relative position, and falls back to one window when the monitor is absent. It must never restore a window off-screen.
- Technology note: detached windows are cheap in a native GPU UI and expensive in a webview shell (one webview process per window, tens of megabytes each, and a live terminal cannot move between webviews unless all terminal state lives in the Rust core and renderers are stateless views). Whatever the technology, design the core that way.

---

## 2. Element specifications

Format per element: **Purpose · Placement · Anatomy · States · Interaction and keys · Performance · Accessibility · Pitfall avoided.** Shortcuts are written `macOS / Windows-Linux`. "Leader" refers to the prefix key in section 4. Sections are terse on purpose.

### 2.1 Window shell, title bar, native menus

- **Purpose**: frame, window management, global entry points, and a complete menu listing of every command for discoverability and screen readers.
- **Placement**: top. On macOS the menu bar is the system one. On Windows and Linux a `[=]` button in the title row opens the same menu tree; pressing and releasing Alt alone does *not* open it (Alt is Meta in terminals).
- **Anatomy**: window controls · workspace switcher · Go-to box · global indicators (alerts, transfers, tunnels, broadcast). In Compact, tabs move into this row.
- **States**: normal; unfocused window (indicators dim, env bands stay at full strength); broadcast armed (title row gains the broadcast stripe, see 2.33); fullscreen.
- **Interaction**: drag region is every non-interactive pixel. Double-click maximises. New window `Cmd+N / Ctrl+Shift+N`. Fullscreen `Ctrl+Cmd+F / F11`.
- **Performance**: title row content changes only on events. No clocks, no counters ticking.
- **Accessibility**: every command reachable from the menu tree with its shortcut shown; menus are the canonical place a screen reader user learns the app.
- **Pitfall avoided**: MobaXterm's toolbar-as-menu. Also the Linux trap: custom title bars fight window managers and Wayland decorations. Provide a setting "Use native title bar" (then the title row becomes an ordinary first row inside the window), and make it the default on tiling window managers.
- **Technology note**: custom-drawn title bars with correct snap layouts (Windows 11), traffic-light inset (macOS) and CSD (Linux) are fiddly in both stacks; budget for it.

### 2.2 Activity rail

- **Purpose**: switch the sidebar view; show per-area badges.
- **Placement**: far left, 40 px (44 comfortable). Folded into the `[=]` menu or the top of the overlay sidebar in Compact; hidden in Focus.
- **Anatomy**: seven view icons, spacer, Settings. Optional text labels under icons (setting "Rail labels", on for the first two weeks of use, then the app asks once whether to keep them).
- **States**: active view (accent bar left, filled icon); badge (count for Transfers-in-error, Tunnels down, Incident recording dot); view loading (the view area shows a skeleton, the rail never spins).
- **Interaction**: click toggles the view, clicking the active view collapses the sidebar. `Cmd+1…7` is *not* used for this (those are tabs). Rail views are reached with Leader then a letter, or `Cmd+Shift+E` style direct keys listed in section 4.
- **Performance**: static. Badges update on events, coalesced to at most one repaint per 250 ms.
- **Accessibility**: toolbar role, arrow-key navigation, each icon has a name and its shortcut in the tooltip; tooltip appears on keyboard focus too.
- **Pitfall avoided**: VS Code's unlabeled icon guessing; MobaXterm's vertical sidebar tabs with rotated text.

### 2.3 Sidebar container

- **Purpose**: host one view. Pinned (resizes work area) or overlay (floats above it).
- **Anatomy**: view header (title, primary action, overflow menu), filter field, virtualized body, optional footer count.
- **States**: pinned, overlay, collapsed. Overlay shows a 1 px strong border and a scrim-free shadow; while it has keyboard focus the focused pane's cursor becomes hollow and the identity strip shows "keyboard: sidebar".
- **Interaction**: toggle `Cmd+B / Ctrl+Shift+B`. `Esc` in an overlay returns focus to the last focused pane. Drag the edge to resize; double-click the edge resets to 260. Width snaps to whole terminal cells of the focused pane so a resize never produces a half-column gutter.
- **Performance**: resize of a pinned sidebar debounces the PTY resize to drag-end (the terminal surface stretches by clipping, not by reflow, during the drag). Overlay never resizes terminals.
- **Accessibility**: landmark region; focus is trapped only in overlay form.
- **Pitfall avoided**: typing into a tree filter while believing you are typing into a router, and the reverse.

### 2.4 Session tree view

- **Purpose**: organise and launch saved sessions; show inherited environment.
- **Anatomy**: sections Favorites, Recent (last 15), then folders. Row: disclosure, protocol icon, name, right-aligned environment tag (`PRD`, `STG`, `LAB` as text in the env colour) and a connected dot if a tab is open to it. Folder rows show the env tag only where it is *set*; children show it inherited in a muted style.
- **States**: empty ("No sessions yet. Import… / New session / or just type a host in Go to"); loading (first 30 rows of skeleton, never a spinner over the tree); filter active (flat result list with breadcrumb path per row, tree hidden); error loading store (inline banner with the file path and "Open backup"); read-only store (lock icon in header when the session file is managed or not writable).
- **Interaction**: `Enter` opens in a new tab, `Cmd+Enter / Ctrl+Enter` opens in a split of the focused pane, `Shift+Enter` opens in the background, `Space` previews details in a popover, `F2` renames, `Cmd+I / Ctrl+I` edits (sidebar-focused only, so no terminal collision). Type-ahead moves the selection. Multi-select with Shift/Cmd; `Enter` on a multi-selection asks "Open 12 sessions?" above 5. Drag to reorder or move; drag onto a pane to open there.
- **Performance**: virtualized, fixed row height (22 compact / 28 comfortable), flat array with depth field so expand/collapse is a splice, not a re-layout of a nested DOM. Filtering 10,000 items runs off the UI thread and returns the first screen in one frame; results stream in. The store loads lazily after first paint; Favorites and Recent come from a small sidecar index so they appear immediately.
- **Accessibility**: tree role with level/setsize/posinset; env tag is text, not colour; connected state has a name ("connected, 2 tabs").
- **Pitfall avoided**: MobaXterm's tree with weak search, no multi-open safety, and icons-only state.

### 2.5 Session search, favorites, recent, tags

- **Purpose**: find one of 10,000 in under two seconds.
- **Anatomy**: filter field at the top of the Sessions view, same engine as Go-to. Tokens: free text (fuzzy over name, host, folder path, tags, notes), `tag:core`, `env:prod`, `proto:ssh`, `user:admin`, `in:DC-East`. Tag chips row appears under the field when tags exist (top 8 by use, then "more").
- **States**: no results ("No session matches. Press Enter to connect to `text` as a new host" when the text parses as a host); many results (count shown, list virtualized).
- **Interaction**: focus filter `Cmd+Shift+O`-equivalent is Go-to; inside the sidebar `/` focuses the filter. `Down` moves into results without leaving the field's text.
- **Performance**: prebuilt in-memory index (lowercased haystack plus trigram or fzf-style scorer); budget 8 ms for first results on 10k entries.
- **Accessibility**: results announced as a count via a polite live region, debounced 400 ms.
- **Pitfall avoided**: search that only matches the visible name and only expanded folders.

### 2.6 Environment assignment and colour

- **Purpose**: make environment a first-class property so safety behaviour can key off it.
- **Model**: `environment` is set on a folder or session and inherited downward. Built-ins: Production, Staging, Lab, None. Users can add environments with a label (max 5 characters for the tag), a colour and a pattern. A session can also be classified by rule (hostname glob or CIDR, e.g. `*-prd-*`), shown as "PRD (rule)".
- **Where it shows**: tree tag, tab left strip, pane band and identity strip, status bar left segment, Go-to results, broadcast target list, paste and close confirmations.
- **States**: unclassified sessions show nothing. A session whose rule and folder disagree shows the stricter one and an info glyph.
- **Pitfall avoided**: colour-only "red tab means prod" conventions that fail for colour-blind users and vanish in a 100-tab overflow.

### 2.7 Go-to box (quick connect + switcher)

- **Purpose**: one box for "take me to a host". Merges tab switching, saved-session open and ad-hoc quick connect.
- **Placement**: centre of the title row; opens as a centred overlay 640 px wide when invoked by key or in Focus level.
- **Anatomy**: input; result groups in fixed order: Open tabs, Saved sessions, Recent ad-hoc, then "Connect to `user@host[:port]`" as the last row when the text parses. Each row: env tag, name, host, path, right-aligned hint (`tab 14`, `open`, `connect`).
- **Syntax**: `admin@10.1.2.3`, `host:2222`, `ssh://`, `telnet://`, `serial:/dev/ttyUSB0@9600`, `rdp://host`, `host via bastion` (uses a saved session named bastion as jump host). Prefix `>` hands off to the command palette.
- **States**: empty query shows the 9 most recent tabs; no match with unparseable text shows help for the syntax; offline DNS failure is *not* checked here (no network calls while typing).
- **Interaction**: `Cmd+P / Ctrl+Shift+O`. `Enter` go/open, `Cmd+Enter / Ctrl+Enter` open in split, `Alt+Enter` open the session editor prefilled. `Tab` completes to the highlighted host.
- **Performance**: same index as 2.5; overlay is one compositor layer above the terminal, opening it must not relayout panes. Input latency of this field is held to the same standard as the terminal.
- **Accessibility**: combobox with listbox popup; group names are announced.
- **Pitfall avoided**: MobaXterm's separate "Quick connect" field, session tree and tab list that do not know about each other; opening a duplicate tab when one is already open (open tabs rank first and are labelled).

### 2.8 Tab bar

- **Purpose**: show and switch the most relevant open panes; carry per-tab state.
- **Placement**: own row in Full, title row in Compact, hidden in Focus.
- **Anatomy of a tab**: 3 px env strip on the left edge (colour plus pattern) · protocol glyph · title · one status glyph · close button on hover or when active. Fixed width 160 px, shrinking to 96 px minimum, never smaller. After the last tab: `+` (new local shell; long-press or right-click for a profile list) and the all-tabs button showing the open count.
- **Title rule**: user-set name, else session name, else `user@host`. The remote's OSC title is shown in the identity strip, not the tab, because it changes constantly and makes tabs unreadable and unstable.
- **Status glyph, one at a time, by priority**: needs-auth (key), disconnected (slashed plug), error exit (octagon), bell (bell), broadcast target (antenna), unread output (dot), running long command finished (check), none.
- **Groups**: a group is a named, optionally coloured, collapsible run of tabs. Collapsed, it is a chip with name and count and the worst status of its members. Workspaces may define groups. Auto-group by folder is offered, not imposed.
- **Overflow**: when tabs hit minimum width the bar scrolls horizontally (wheel and trackpad), the active tab is always scrolled into view, and edge fades show there is more. No multi-row tab bars, ever. The all-tabs button opens a filterable virtualized list (same rows as the Open view, 2.9).
- **States**: active; active in unfocused window; hover; dragging; pinned (icon-width, left side); disconnected (title in muted colour, glyph); prod (strip); broadcast target (antenna glyph plus stripe under the tab).
- **Interaction**: `Cmd+1…8 / Alt+1…8` tab N, `Cmd+9 / Alt+9` last tab; next/previous `Cmd+Shift+] [ / Ctrl+PageDown PageUp` and `Ctrl+Tab / Ctrl+Shift+Tab` on all platforms in most-recently-used order with a held-key switcher list. Move tab `Cmd+Shift+PageUp/Down / Ctrl+Shift+PageUp/Down`. Middle-click closes. Double-click renames. Drag out to detach, drag onto a pane edge to split.
- **Performance**: activity glyphs are set by events from the core, coalesced; a tab streaming output flips its "unread" glyph once and then costs nothing. No pulsing. Tab bar repaint is isolated from terminal surfaces.
- **Accessibility**: tablist; each tab's accessible name includes env, state and position ("Production, fw-edge-01, disconnected, tab 3 of 37").
- **Pitfall avoided**: MobaXterm's shrinking unlabeled tabs and tab chaos; Chrome-style tabs shrinking to favicons.

### 2.9 Open view (vertical tab list)

- **Purpose**: the inventory of everything open. This is the tab manager for 20–100 tabs.
- **Placement**: sidebar view "Open"; also the content of the all-tabs popup.
- **Anatomy**: grouped by window, then group. Row: env tag, title, host, status glyph, idle time bucket ("active", "5m", "1h", updated on events and on view open, never by a ticking timer). Header actions: sort (manual, recent, name, env), "Close disconnected", "Reconnect all disconnected".
- **Interaction**: filter field; `Enter` focus tab; `Delete` close (with confirmation rules of 2.46); multi-select to group, move to window, add to broadcast set, close.
- **Performance**: virtualized; data is a snapshot refreshed on events while visible, never while hidden.
- **Pitfall avoided**: having to scrub a horizontal strip to find one of 60 sessions; no bulk actions on tabs.

### 2.10 Split panes

- **Purpose**: several live surfaces in one tab.
- **Anatomy**: binary split tree; dividers are 1 px lines with a 7 px invisible hit area; each pane has its identity strip. The focused pane has a 1 px accent inner border and full-brightness text; unfocused panes are dimmed by a configurable amount (default 12%, 0 to disable).
- **States**: focused; unfocused; zoomed (one pane temporarily fills the tab, a "zoomed 1/4" chip appears in its strip); drop target while dragging (half-pane highlight); too small (below 20×5 the pane shows "pane too small" and does not send a resize to the remote).
- **Interaction**: split right `Cmd+D / Ctrl+Shift+D`, split down `Cmd+Shift+D / Alt+Shift+D`. Focus by direction `Cmd+Alt+Arrows / Ctrl+Shift+Arrows`. Zoom `Cmd+Shift+Enter / Ctrl+Shift+Enter`. Resize `Ctrl+Cmd+Arrows /` Leader `r` then arrows (modal, `Esc` ends). Swap, rotate, equalise via palette and Leader. A new split opens a *local shell* by default; "Duplicate session into split" is a separate, explicit command, because silently opening a second login to a firewall can trip session limits and audit alarms.
- **Performance**: divider drag clips surfaces and sends PTY resize at drag end only. Dimming is a uniform in the terminal shader (native) or compositor opacity (webview), never a re-render.
- **Accessibility**: each pane is a named group; a "pane list" command gives a linear way to reach any pane without spatial navigation.
- **Pitfall avoided**: MobaXterm's fixed 2/4-way split modes; iTerm-style subtle focus indication that makes "which pane am I in" a guess.

### 2.11 Terminal surface: rendering, cursor, selection

- **Purpose**: the product.
- **Anatomy**: cell grid, 4 px inner padding, scrollbar overlay (appears on scroll, 8 px, with marks for search hits, command marks and bookmarks), cursor.
- **Cursor**: block by default, bar and underline selectable; hollow when the pane does not have keyboard focus. Blink is **off by default** (see 6.2); if enabled it stops after 5 s without input so idle stays idle.
- **Selection**: character, word (double-click, with network-aware word boundaries so `10.20.30.40/24`, `Gi1/0/1`, MAC addresses, IPv6 and paths select whole), line (triple), block (`Alt`-drag), and keyboard selection mode (`Cmd+Shift+Space / Ctrl+Shift+Space` is the Leader, so selection mode is Leader `v`: vi-style motion, `y` copies). Copy-on-select is a setting, default off on macOS and Windows, on for Linux (primary selection only).
- **Copy/paste**: `Cmd+C, Cmd+V / Ctrl+Shift+C, Ctrl+Shift+V`, plus `Ctrl+Insert, Shift+Insert`. On Windows only, "Ctrl+C copies when a selection exists, then clears it" is on by default; the clear matters, so the next Ctrl+C always interrupts. Trailing whitespace is trimmed; soft-wrapped lines are joined; "Copy as: plain / with ANSI / as HTML" in the context menu.
- **States**: live; scrolled back (a "↓ live" chip bottom-right with new-line count, `End`-equivalent `Cmd+End / Ctrl+Shift+End`); alternate screen; input locked (2.47); disconnected (2.18); mouse-reporting captured by the application (a small mouse glyph in the strip, `Shift` bypasses).
- **Performance**: GPU glyph atlas; damage-tracked redraw; output parsing off the UI thread with a frame-paced present, so `cat` of a huge file costs frames, not input latency. Overlays are separate layers. No chrome element may be a layout ancestor whose change reflows the surface.
- **Accessibility**: this is the hard part in both stacks. Required: a screen-reader mode exposing the visible buffer and new output as a text region with a live-region digest (line-buffered, rate-limited), plus "read last command output". xterm.js has a working accessibility tree mode; GPUI's assistive-technology support is immature and this alone may decide the technology question (see 6.10).
- **Pitfall avoided**: selection that breaks on wrapped lines; Ctrl+C ambiguity; MobaXterm's right-click-pastes surprise (right-click opens a context menu by default; "right-click pastes" is an opt-in for PuTTY migrants and is forced off for production panes).

### 2.12 Scrollback search overlay

- **Purpose**: find text in one pane's scrollback without leaving it.
- **Placement**: top-right of the pane, floating, 360 px.
- **Anatomy**: input · match count "12 of 340" · previous/next · toggles: case, whole word, regex · scope chip: Pane → Tab → All open → Everything (the last hands off to unified search, 2.36) · "Filter" toggle that collapses the view to matching lines with context, for log-like output.
- **States**: no match (count reads "0", field outline in warning colour plus text, no shake); invalid regex (inline message); searching a very large scrollback (count shows "1,200+" and keeps counting in the background; first hit is immediate because search starts from the viewport outward).
- **Interaction**: `Cmd+F / Ctrl+Shift+F`. `Enter` next, `Shift+Enter` previous, `Esc` closes and returns to live position unless the user has moved, `Cmd+Enter / Ctrl+Enter` keeps the overlay and puts focus back in the terminal. Pressing the open shortcut again cycles scope.
- **Performance**: incremental, off the UI thread, cancellable per keystroke; highlights are drawn by the terminal renderer as a decoration layer.
- **Accessibility**: match count in a polite live region.
- **Pitfall avoided**: MobaXterm's weak find; search that jumps you out of live output with no way back.

### 2.13 Hyperlinks and smart tokens

- **Purpose**: act on things in output.
- **Behaviour**: OSC 8 links and detected URLs underline on `Cmd / Ctrl` hover and open on `Cmd / Ctrl`+click. The destination is always shown in the status bar before the click; OSC 8 links whose text looks like a different URL than the target show a warning. File paths open in the remote editor when the pane has a bound file session. IPs, hostnames and CIDRs get a context menu: ping, traceroute, port test, DNS, whois, "open SSH to", "copy". No detection work happens until a modifier is held or a context menu is requested.
- **Pitfall avoided**: plain click opening links (accidental clicks during selection); link spoofing through OSC 8.

### 2.14 Paste guard

- **Purpose**: stop the classic "pasted 40 lines into the production firewall" outage.
- **Trigger**: paste containing a newline, or longer than a threshold (default 1,000 characters), or containing control characters, or any paste into a pane whose environment has "always confirm paste" (Production: on by default).
- **Placement and anatomy**: a sheet anchored to the bottom of the target pane, not a window-modal dialog. Shows target identity (env tag, `user@host`), line count, a scrollable monospace preview with control characters made visible, and warnings ("ends with newline: last line will execute", "contains ESC", "3 targets: broadcast is on").
- **Actions**: Paste (`Enter`), Paste as one line (joins with `; ` or spaces, user's choice), Paste line-by-line with delay (for slow serial consoles and network gear: configurable ms per line and per character), Edit first (opens a small editor), Cancel (`Esc`).
- **Rules**: bracketed paste is used when the remote enables it, and the sheet says so ("remote will receive this as one block"). "Do not ask again" exists for non-production only and is per environment, not global. In production the default button is still Paste, but the sheet waits 300 ms before accepting `Enter` so a held key or double-tap cannot blow through it. That is a fixed delay, not an animation.
- **Accessibility**: dialog role, preview is readable text, warnings are in the accessible description.
- **Pitfall avoided**: MobaXterm's and PuTTY's unguarded right-click paste.

### 2.15 Bell

- **Behaviour**: default is a tab glyph plus a 100 ms inverse flash of the identity strip only (not the whole surface). Audio off by default. System notification only if the window is unfocused and the user enabled it per session. Bells are rate-limited to one per second per pane; a bell storm shows "bell ×240 muted" in the strip.
- **Pitfall avoided**: full-screen visual bell at 02:00; a `cat` of a binary producing 500 beeps.

### 2.16 Command marks and shell integration

- **Purpose**: structure in scrollback: where each command started, its exit status, its duration, its cwd.
- **Anatomy**: a 3 px gutter mark per prompt (neutral, check, or error glyph shape, not colour alone); hover or keyboard focus shows command, exit code, duration, start time. Sticky header: when scrolled, the command that produced the visible output is pinned as one line at the top of the pane (toggleable).
- **Sources**: OSC 133 / OSC 7 / OSC 1337 from integrated shells. For devices with no integration (most network gear) the user may define a prompt regex per session or folder (`^[\w.-]+[>#] ?$`), which yields marks without exit codes. This is declared as "inferred" in the UI.
- **Interaction**: jump to previous/next mark `Cmd+Up, Cmd+Down / Ctrl+Shift+Z, Ctrl+Shift+X`. Select output of command `Cmd+Shift+A / Ctrl+Shift+A`. Context menu on a mark: copy command, copy output, re-run (inserts, does not execute), bookmark to incident, save output to file, diff output with another mark.
- **States**: integration absent (no gutter; a one-time unobtrusive hint in the strip "Enable shell integration", never an injected command); integration degraded (marks present, cwd missing).
- **Performance**: marks are an index kept by the core; the gutter is drawn by the terminal renderer.
- **Pitfall avoided**: MobaXterm injecting commands into the session to learn cwd; scrolling through 5,000 lines to find where `show tech` began.

### 2.17 Identity strip and host-identity badge

- **Purpose**: answer, at a fixed place, at a glance: where do my keystrokes go, as whom, through what, in which environment, and how sure is the app.
- **Placement**: top 20 px of every pane, plus a 3 px environment band directly under it. Cannot be hidden.
- **Anatomy, left to right**: env tag (filled chip with text: `PROD`) · identity `user@host` · hop chain, collapsed to "via N" with a popover listing each hop · confidence marker · remote OSC title (muted, truncated) · right side: indicators for follow mode, input lock, broadcast, recording, X11, tunnel count; then pane menu.
- **Confidence**: **verified** when identity is what the app itself authenticated to (session target, known host key). **Reported** when it comes from shell integration (OSC 7 host differs from session host: the user ran `ssh`/`su`/`sudo -i` inside the terminal). **Unknown** when a prompt heuristic suggests a change but nothing confirms it. Shown as: verified = solid chip; reported = chip with "→ db03 (reported by shell)"; unknown = "? may have changed host". The badge never silently rewrites the verified identity; it appends.
- **States**: connecting (text "connecting… step 3/8 host key"); connected; degraded (latency or packet-loss glyph when keepalive RTT crosses a threshold); disconnected (strip turns neutral grey with the slashed-plug glyph and "disconnected 02:14", the env band *stays*); prod; broadcast source or target; input locked; root/enable privilege (a `#` glyph when the shell reports uid 0 or the prompt regex's privileged form matches).
- **Interaction**: click or Leader `i` opens the identity popover: full hop chain with per-hop host-key fingerprint and auth method, cipher, uptime, bytes, channel list (shell, sftp, forwards), actions (Diagnostics, Duplicate, Reconnect, Copy `ssh` command line, Edit session).
- **Performance**: text changes on events only. Drawn as chrome above the surface; a change never touches the grid.
- **Accessibility**: the strip is the pane's accessible name; changes of identity or confidence are announced assertively.
- **Pitfall avoided**: MobaXterm's file browser and title showing the original host after a nested ssh; every terminal's reliance on the remote-controlled title string, which any `cat` of a hostile file can rewrite.

### 2.18 Disconnect and reconnect banner

- **Purpose**: tell the truth about a dead session and make recovery one key.
- **Placement**: sheet at the bottom of the pane; scrollback stays readable and selectable above it.
- **Anatomy**: cause in plain words plus the raw error ("Connection reset by peer after 4h 12m. Last keepalive answered 38 s before."), time, buttons: Reconnect (`Enter` or `R`), Reconnect and restore cwd (when known), Diagnostics (`D`), Close (`Esc` dismisses the sheet only).
- **States**: auto-reconnecting ("attempt 3, next in 8 s", countdown text updates once per second, which is work in progress, so permitted; Cancel available); network offline (waits for the OS reachability event rather than hammering); auth required on reconnect (falls into the normal auth flow in-pane); reconnected (a divider line is inserted into scrollback: "— reconnected 02:31:07, new session —").
- **Rules**: auto-reconnect is off for production by default and never replays input. Keystrokes typed into a disconnected pane are discarded with a visible "not connected" flash on the sheet, never buffered and sent later.
- **Pitfall avoided**: frozen terminals that look alive; buffered keystrokes replayed into a fresh root shell.

### 2.19 Files panel (SFTP/SCP/FTP/S3 browser)

- **Purpose**: browse and transfer files on the host the user is working on, without ever blocking or misrepresenting the terminal.
- **Placement**: right dock (default), or bottom dock, or its own tab for dual-pane local↔remote work, or the sidebar "Files" view. In Compact it is an overlay drawer.
- **Anatomy**: **binding header** (which identity this panel is attached to, with env tag and the same confidence language as 2.17) · breadcrumb path bar (click a segment, or `Cmd+L / Ctrl+L` when the panel is focused to type a path with completion) · toolbar (up, refresh, new folder, upload, download, follow-mode selector, show hidden, filter) · virtualized table (name, size, modified, mode, owner; sortable; columns configurable) · footer (item count, selection size, free space if known).
- **Binding rule**: a panel is bound to a *connection identity*, displayed in its header, and pinned there. Three binding modes: **Follows focused pane** (rebinds when focus moves to another pane, header animates nothing, just changes, with a 1-line notice), **Pinned to this session**, **Independent** (own connection).
- **Follow-terminal modes** (directory, separate from binding): **Off**; **Follow terminal** (panel changes directory when the shell reports cwd via OSC 7); **Linked** (also offers "cd terminal here", which *inserts* `cd 'path'` at the prompt and never presses Enter). When the host reports no cwd the selector shows "Follow unavailable: host does not report its directory" with a link to shell-integration help.
- **Nested-host rule**: if the terminal's reported host differs from the panel's bound host, the header turns into a notice: "Files shows **bastion01**. Terminal is now on **db03** (reported). [Open files on db03 via bastion01] [Keep]". Follow is suspended. The panel never follows a cwd from a different host.
- **States**: not connected (explains why and offers Connect); loading directory (rows skeleton; previous listing stays visible and marked stale until replaced); large directory (streams in, count increments, sorting applies when complete with a note); permission denied (inline row message, offers "retry with sudo" only when a sudo-capable method is configured); server has no SFTP subsystem (offers SCP mode with reduced features, stated); second channel refused (`MaxSessions 1`: offers a separate connection reusing in-memory credentials with consent); symlink loops; connection lost (panel greys with reconnect, terminal unaffected); prod (env band on the binding header; delete, overwrite and chmod confirmations name the host).
- **Interaction**: toggle `Cmd+L`-family is taken inside the panel, so the dock toggle is `Cmd+Shift+L / Ctrl+Shift+L`. Inside: arrows, type-ahead, `Enter` opens (directory) or downloads-and-opens (file, in remote editor), `Space` previews, `F2` renames, `Delete` deletes with confirmation, `Cmd+C/V / Ctrl+C/V` copy/paste files between panels (the panel is not a terminal, so plain Ctrl works when it has focus). Drag and drop to and from the OS and between panels.
- **Performance**: SFTP runs on its own channel and its own task; a directory of 100,000 entries streams and never blocks input. Listing requests are cancellable when the user navigates away. No directory is listed until the panel is visible. No polling for changes; refresh is manual, on focus regain (optional), or after the panel's own operations.
- **Accessibility**: grid role with sortable column headers; binding header changes are announced.
- **Pitfall avoided**: MobaXterm's three sins here: the SFTP pane freezing the session, showing the wrong host after nested ssh, and prompting for the password again.

### 2.20 Transfer queue and activity

- **Purpose**: see, control and trust file transfers.
- **Placement**: bottom dock tab "Transfers"; title-row indicator with count; a per-transfer toast only on failure or on completion of transfers longer than 10 s.
- **Anatomy**: virtualized rows: direction, file, source → destination (with host names and env tags), size, progress bar, rate, ETA, state. Group rows for folder transfers with expandable children. Header: concurrency setting, pause all, clear completed, filter (active, failed, done).
- **States**: queued, running, paused, verifying (checksum when enabled), done, failed (reason plus Retry / Resume), conflict (exists at destination: Overwrite / Skip / Rename / Resume / Compare, with "apply to all" scoped to this batch), cancelled. History persists per workspace with a retention setting.
- **Interaction**: `Cmd+J / Ctrl+Shift+J` toggles the bottom dock. `Space` pause/resume, `Delete` cancel, `Enter` reveal destination.
- **Performance**: progress updates are coalesced to 4 per second per visible row; hidden queue costs no UI work. The title-row indicator shows a count and an aggregate bar, not a spinner.
- **Accessibility**: progress has a text value; completion and failure are announced once per batch.
- **Pitfall avoided**: invisible background transfers; modal progress dialogs; overwrite without asking on production.

### 2.21 Remote editor

- **Purpose**: edit a remote file quickly and safely without leaving the app.
- **Placement**: opens as a tab (or split) in the work area. Its identity strip shows `host:path`, env tag, encoding, line endings, and save state.
- **Anatomy**: text editor with syntax highlighting, find/replace, go to line, soft wrap toggle, minimap off by default.
- **States**: loading (progress for large files; above a size limit, default 20 MB, offers the log viewer or download instead); clean; modified (dot in tab); saving; save failed (banner with reason; the buffer is kept and also journaled locally so a crash loses nothing); **conflict** (remote mtime, size or hash changed since load: banner "Changed on server at 02:14 by another writer" with Compare, Overwrite, Reload, Save as); read-only (no write permission: banner offering "Save with sudo" when configured, or Save as); connection lost (editing continues, Save queues nothing and says "not connected"); prod (env band, and save asks for confirmation naming host and path, unless disabled per environment).
- **Save semantics**: write to a temp file in the same directory, then rename, preserving mode and owner where possible; if that is not permitted, fall back to in-place write and say so. Optional `.bak`. The user is told which happened.
- **Interaction**: standard editor keys work with plain modifiers because this pane is not a terminal (`Cmd+S / Ctrl+S`, `Cmd+F / Ctrl+F`, `Cmd+Z / Ctrl+Z`). The identity strip makes the pane type explicit.
- **Technology note**: free in a webview (CodeMirror 6 or Monaco); a large build item in a native GPU UI, where a usable editor widget with IME, bidi and accessibility is months of work unless one can be reused.
- **Pitfall avoided**: MobaXterm's editor silently overwriting remote changes; temp files left behind; lost edits on disconnect.

### 2.22 Diff and compare

- **Purpose**: compare two files, two command outputs, two device configs, or editor buffer versus server.
- **Placement**: tab. Side-by-side at ≥ 1100 px pane width, unified below.
- **Anatomy**: two headers each stating source (host, path or "output of `show run` at 02:10 on fw-edge-01"), diff body with change gutter, navigation (next/previous change `F7 / Shift+F7` inside the diff tab, which is not a terminal), options: ignore whitespace, ignore lines matching a regex (timestamps, uptime, counters: presets for common vendors), word-level highlighting.
- **States**: identical ("No differences" with the ignored-line count); binary; huge (falls back to line-level, streamed).
- **Entry points**: select two command marks → Diff; two files in Files → Compare; editor conflict → Compare; palette "Compare with clipboard".
- **Colour**: added/removed never by red/green alone: `+`/`-` gutter symbols and blue/orange defaults.
- **Pitfall avoided**: copying configs into an external diff tool; red/green-only diffs.

### 2.23 New / edit session dialog

- **Purpose**: define a session without a wall of tabs, and make inheritance visible.
- **Placement**: opens as a tab-sized sheet in the work area (not a small modal: it has many fields, and a modal blocks reference to a terminal). `Cmd+Enter / Ctrl+Enter` saves, `Esc` asks to discard when dirty.
- **Anatomy**: left: section list (General, Authentication, Network path, Terminal, Files, Tunnels, Environment and safety, Advanced, Notes). Right: the form. Top: name, protocol selector, "Test connection" (runs diagnostics, 2.26, without saving). A search field filters settings across sections.
- **General**: host, port, user, folder, tags, environment.
- **Authentication**: ordered method list (agent, key, certificate, password, keyboard-interactive) with drag ordering; key picker (from agent, file, or vault); "ask every time / store in OS keychain / store in app vault"; MFA hint text.
- **Network path**: jump-host chain as an ordered list of rows, each referencing a saved session or inline host; proxy (SOCKS/HTTP) with its own auth; a one-line summary rendered live: `laptop → bastion01 → fw-mgmt → fw-edge-01`. Address family, keepalive, connect timeout.
- **SSH advanced**: ciphers, KEX, MACs, host-key algorithms as ordered lists with a "legacy device" preset (old Cisco/Juniper gear needs deprecated algorithms: enabling them is per session, flagged with a warning glyph that then shows in the identity popover), agent forwarding (off, with a warning on enable), X11 forwarding, compression, remote command, environment variables, `ssh_config` snippet import.
- **Inheritance**: every field has three visual states: **inherited** (value shown in muted text with "from DC-East / Firewalls" and nothing else), **overridden** (normal text plus a reset-to-inherited button), **unset**. A toggle "Show only overridden" collapses the form to what this session actually changes. Editing a *folder* uses the same form titled "Defaults for folder".
- **States**: validation inline (unreachable is not validation; only syntax is); duplicate name warning; read-only store; test running / passed / failed with a link to the timeline.
- **Accessibility**: plain form semantics; inheritance state is in each field's description text, not just colour.
- **Technology note**: forms this dense are cheap in a webview and laborious in a native GPU UI kit with few stock controls.
- **Pitfall avoided**: MobaXterm's per-protocol dialog with icon tabs and no inheritance; SecureCRT's deep option tree; having to change 400 sessions when a bastion is renamed.

### 2.24 Authentication prompts

- **Purpose**: collect secrets once, in context, without focus theft.
- **Placement**: inside the pane that is connecting, as a card over the (empty or scrollback) surface. For connections with no pane (a tunnel at startup, a Files panel with independent binding) the card appears in that panel; if nothing is visible, a title-row indicator "1 sign-in waiting" and the tab's needs-auth glyph. Never a floating window. Never takes keyboard focus from another pane.
- **Common anatomy**: header with env tag and *exactly who is asking*: "bastion01 (hop 1 of 3) asks for: Password for admin". Body: field(s). Footer: remember choice (not at all / this app session, memory only / OS keychain), Cancel. The server-supplied prompt text is shown verbatim in a quoted block and visually separated from app-authored text, so a server cannot impersonate the app.
- **Password**: masked field, reveal-while-held button, Caps Lock notice.
- **Key passphrase**: names the key file and fingerprint; "add to agent for this session".
- **MFA / OTP**: single numeric field with paste support, no auto-submit on length unless the user opts in. Push-style MFA shows "Waiting for approval on your device… 14 s" (text counter, 1 Hz, only while waiting) with Cancel.
- **Keyboard-interactive**: renders each server prompt as a field, echo on or off as the server instructs; multiple rounds stay in the same card with a round counter.
- **Broker rule**: all channels on a connection (shell, SFTP, forwards, monitoring) share one authenticated transport, so there is one prompt. If a server forces a second connection, the cached-in-memory credential is reused only with the user's remembered consent, and an OTP is never reused: the card says "db03 needs a second sign-in for file access (server allows one session per connection)".
- **Queue rule**: opening 12 sessions that need the same password asks once ("Use for the other 11 sessions to hosts in DC-East asking for admin's password?"), opt-in each time. Different prompts queue per pane and do not stack on screen.
- **States**: wrong password (field cleared, "Rejected by server, attempt 2 of 3", no shake animation); locked out or too many failures (stops and says so rather than retrying into an account lockout); timeout (server closed during prompt).
- **Accessibility**: dialog semantics scoped to the pane; announced when it appears in the focused pane, and as a notification otherwise.
- **Pitfall avoided**: MobaXterm's duplicate password and MFA prompts for the SFTP side-channel; prompts that pop up over the tab you are typing in and eat your keystrokes, including a password typed into the wrong field.

### 2.25 Host-key prompts

**First use (unknown key)**

- **Anatomy**: in-pane card. "First connection to **fw-edge-01** (10.20.0.1:22). The server presented this key." Key type, SHA-256 fingerprint in grouped monospace, optional randomart, where it will be stored. A field "Paste the expected fingerprint to compare" that turns into a match / mismatch result. If DNS SSHFP or a known-hosts certificate authority vouches for the key, say so.
- **Actions**: Trust and save, Trust once, Cancel. No default button: `Enter` does nothing until a choice has keyboard focus, to prevent reflexive acceptance. For production environments a policy setting "require fingerprint comparison" disables Trust until a match is pasted.

**Changed key**

- **Anatomy**: the whole pane becomes the warning, in the danger role, with an octagon glyph and the heading "Host key CHANGED for fw-edge-01". Old fingerprint (first seen, last seen dates) against new fingerprint, side by side. Plain-language causes: device was reinstalled or replaced; address now belongs to a different device; someone is intercepting the connection. If the hop chain is involved, which hop.
- **Actions**: Disconnect is the default and has focus. "Details" shows raw data. "Replace stored key…" is a second step that requires typing the last six characters of the *new* fingerprint (forcing the user to at least read it), and on production can be disabled by policy so the only route is editing known hosts deliberately. There is no "accept once" for a changed key.
- **States**: also covers "key type changed" (e.g. RSA → Ed25519, old key still valid) with a calmer wording, and "host has multiple known keys".
- **Pitfall avoided**: PuTTY-style dialogs users click through; OpenSSH's wall of capitals with no guidance; prompts that look identical for first-use and changed.

### 2.26 Connection diagnostics timeline

- **Purpose**: turn "it doesn't connect" into a located fault.
- **Placement**: compact form inline in the pane while connecting or failed; full form as a tool tab; reachable from the identity popover, the reconnect sheet and "Test connection".
- **Anatomy**: vertical list of stages per hop: DNS → TCP → proxy → SSH banner/version → key exchange → host key → authentication (one row per method tried) → channel → PTY → shell → SFTP subsystem. Each row: state glyph, stage, result summary, duration. A proportional horizontal timing bar per row (static, drawn once). Expand a row for detail: resolved addresses, negotiated algorithms, offered versus accepted auth methods, server banner, raw error.
- **States**: running (current row shows elapsed text; only that row updates); passed; failed (failed row expanded automatically with a "likely cause" line and concrete next steps: "Server offers only ssh-rsa/SHA-1 host keys. Enable legacy algorithms for this session? [Enable for this session]"); slow (row flagged when over a threshold, e.g. DNS 4.8 s, with the hint "reverse DNS / GSSAPI delay is likely"); skipped.
- **Actions**: Copy as text, Export JSON, Re-run, Re-run verbose, Attach to incident.
- **Performance**: this is recorded for every connection at negligible cost and only rendered on demand.
- **Accessibility**: an ordered list; state is text.
- **Pitfall avoided**: "Network error: Connection timed out" with no stage; needing `ssh -vvv` in another window.

### 2.27 Tunnel manager

- **Purpose**: define, start, stop and trust port forwards.
- **Placement**: sidebar view "Tunnels" for the list; a tool tab for the detail and topology.
- **Anatomy of list**: virtualized rows grouped by carrier session: state glyph, name, type (`L`, `R`, `D` spelled out in tooltip and accessible name), `listen → destination` in monospace (`127.0.0.1:5432 → db03:5432 via bastion01`), connections count, bytes, on/off switch. Header: New tunnel, Start all in group, filter.
- **Editor**: type, bind address (default loopback; binding to all interfaces shows a persistent warning glyph and requires confirmation), listen port (with "find free port"), destination, carrier session, auto-start with workspace, auto-restart, description.
- **States**: stopped; starting; active; active-idle; error (port in use, naming the owning process when the OS allows; carrier down; refused by server: `AllowTcpForwarding no`); degraded (carrier reconnecting); exposed (bound non-loopback).
- **Interaction**: Leader `t` opens the view. `Space` toggles, `Enter` edits, `Cmd+C / Ctrl+C` copies the local endpoint.
- **Performance**: counters update only while the view is visible, at most 1 Hz.
- **Pitfall avoided**: MobaXterm's tunnel window with tiny graphical glyphs, a separate auth, and tunnels dying silently.

### 2.28 Tunnel topology view

- **Purpose**: see what is reachable through what.
- **Anatomy**: left-to-right columns: this machine → hops → destinations. Nodes are labelled boxes, edges are labelled with ports and tunnel type, state by line style (solid active, dashed stopped, error with a glyph). Selecting a node or edge selects the matching row in the list, and vice versa.
- **Rules**: this is a *layered list drawn as a diagram*, with a deterministic layout, not a force-directed graph. No animation, no drag-to-arrange. An equivalent table view is one toggle away and is what assistive technology reads.
- **Scale**: above about 40 edges it collapses by carrier with expand-on-demand.
- **Pitfall avoided**: pretty topology toys that jiggle, burn CPU and are unusable by keyboard.

### 2.29 RDP / VNC tab

- **Purpose**: a remote desktop as a tab among terminals.
- **Anatomy**: identity strip (env tag, host, protocol, resolution, security level, latency) and the framebuffer. A slim connection bar revealed from the strip: send Ctrl+Alt+Del, clipboard direction, scaling mode (fit, 1:1, dynamic resize), fullscreen, quality, screenshot to incident.
- **Keyboard capture**: explicit and visible. **Captured**: all keys including app shortcuts go to the remote; the strip shows "keyboard captured — press Ctrl+Alt+Home to release" (same release chord as `mstsc`, on macOS `Ctrl+Opt+Home` or `Ctrl+Opt+Fn+Left`). **Not captured**: app shortcuts work. Capture begins on click inside the framebuffer and ends on the release chord or when focus leaves the pane. Default for system chords (Alt+Tab, Win key) is "only in fullscreen".
- **States**: connecting (stage text, reuses diagnostics); NLA/credential prompt (auth card, 2.24); certificate warning (same language as host keys); disconnected (last frame greyed with the reconnect sheet); degraded (bandwidth: quality auto-lowered, stated); not visible (frame decoding pauses when the tab is hidden).
- **Performance**: frame decode and blit are off the UI thread; a hidden desktop costs nothing. Resize is debounced to drag end.
- **Technology note**: efficient framebuffer display is straightforward natively and awkward in a webview (frames must cross IPC into a canvas or WebGL texture; expect extra latency and copies). This is one of the strongest arguments on the native side.
- **Accessibility**: the remote surface is opaque to assistive technology; say so in its accessible description and keep all controls outside it reachable.
- **Pitfall avoided**: getting trapped inside an embedded RDP tab; app shortcuts silently swallowed.

### 2.30 X11 status

- **Purpose**: tell the user whether X11 forwarding can work before they launch `xclock` and wait.
- **Placement**: an `X` indicator in the identity strip of sessions with forwarding requested; details in a popover; a row in the status bar popover.
- **Content**: X server found or not (and which: XQuartz, VcXsrv, WSLg, native X/Xwayland), `DISPLAY` offered, trusted or untrusted forwarding, number of open X clients for this session, last error.
- **States**: off; ready; active (count); unavailable (no local X server: explains and links to install or to settings); refused by server (`X11Forwarding no`); auth error.
- **Pitfall avoided**: silent X11 failure. See 6.5 for why I advise against bundling an X server on every platform.

### 2.31 Serial session setup

- **Purpose**: console access to devices, the bread and butter of network engineers.
- **Anatomy**: port picker listing detected ports with adapter description, USB VID:PID and serial number (so "the FTDI cable" is recognisable and stable across re-plugs); baud with common presets and free entry; data bits, parity, stop bits, flow control collapsed behind "8N1, no flow control" as one summary control; line ending on Enter (CR, LF, CRLF); local echo; per-character and per-line transmit delay; "Auto-detect baud" (tries common rates and looks for printable output, stated as a heuristic).
- **In-session controls** (pane menu and Leader `k`): Send Break (with duration), toggle DTR/RTS, send special sequences, show control-line states (CTS/DSR/DCD) as text indicators.
- **States**: no ports (explains permissions: `dialout` group on Linux, driver on Windows, with the exact command to copy, not run); port busy (names the owning process where possible); device unplugged (disconnected sheet; auto-reopens when the same adapter serial number reappears); garbage output (hint "wrong baud rate?" after sustained non-printable input, once).
- **Pitfall avoided**: guessing between COM7 and COM9; no way to send Break from a laptop keyboard without a Break key.

### 2.32 Network toolbox

- **Purpose**: the everyday checks without leaving the app or opening six terminals.
- **Placement**: sidebar view "Tools" lists tools; each run opens as a tool tab. Also invoked from context menus on IPs and hostnames in terminal output (2.13) and from the palette (`ping 10.0.0.1`).
- **Common anatomy**: one input row (target, options collapsed), a **vantage selector** — "Run from: this machine / fw-edge-01 (via session)" — a results table or text, Copy, Export, Re-run, Attach to incident. The vantage selector matters more than any chart: the question is almost always "is it reachable *from there*".
- **Tools**: ping (table of replies plus loss, min/avg/max/jitter, a sparkline that draws only on new data); traceroute and MTR (per-hop table; MTR runs until stopped and stops when its tab is closed, and pauses rendering when hidden); DNS (record types, chosen resolver, compare resolvers); TLS certificate (chain, SANs, validity with days remaining, protocol and cipher, mismatches flagged); port test (TCP connect, banner grab optional; a port *range* asks for confirmation and is rate-limited by default, because scanning from a corporate laptop triggers IDS alerts and HR conversations); subnet calculator (pure local, instant, IPv4 and IPv6, splits and supernets, copyable).
- **States**: needs privilege (raw sockets for ICMP on some systems: falls back to the system `ping` binary or UDP, stated); remote vantage lacks the tool; timeout; partial.
- **Performance**: nothing runs unless asked; continuous tools stop on tab close and throttle to 2 Hz redraw.
- **Pitfall avoided**: MobaXterm's tools as separate modal windows detached from sessions; tools that only run from the laptop.

### 2.33 Broadcast input

- **Purpose**: type once, send to several panes. The most dangerous feature in the product.
- **Model**: a **broadcast set** is an explicit list of panes plus one **source** pane. Only keystrokes typed into the source are mirrored. There is at most one set per window. Nothing is ever a target implicitly.
- **Arming**: `Cmd+Shift+I / Ctrl+Shift+I` opens the target picker: a checklist of panes in this tab (preselected), with other tabs listed and unchecked. Each row shows env tag, identity, state. **Production panes are unchecked by default and must be ticked individually**; ticking one adds a line "includes 2 PRODUCTION hosts" to the confirm button's label. Disconnected, locked, alternate-screen and password-prompt panes are flagged and excluded by default. Confirm arms the set. There is no one-key "broadcast to all tabs".
- **While armed, simultaneously**: every target pane's identity strip shows a filled antenna chip "BROADCAST target (1 of 6)" and its env band becomes the broadcast stripe pattern; the source pane shows "BROADCAST source → 6 panes"; the title row carries the stripe and a count; target tabs carry the antenna glyph; the status bar shows "BROADCAST 6" as a button that disarms. The broadcast colour is its own role (violet in the proposal), used nowhere else.
- **Automatic disarm**: when the source pane loses focus to a pane outside the set (configurable: disarm or pause, default pause with a visible "paused" state), when the window loses focus for more than a set time (default 5 minutes), when any target disconnects (pauses and asks), when a workspace is switched. `Esc Esc` in the source, or the status button, disarms immediately.
- **Guards**: paste while armed always goes through the paste guard with the target count. When a target shows a password or MFA prompt (detected by echo-off) broadcast pauses for that target and says so. Typing in a *target* pane goes only to that pane and flashes "not broadcast" in its strip.
- **Echo divergence**: if targets' output after a command differs materially (line count or text), a quiet "outputs differ" chip appears on the source with "Compare" (opens a multi-way diff, 2.22). Inferred, best-effort, labelled as such.
- **Accessibility**: arming and disarming are announced assertively with the count and whether production is included.
- **Pitfall avoided**: MobaXterm's MultiExec, where one toolbar click mirrors typing to every open terminal with weak indication; iTerm's "broadcast to all panes in all tabs".

### 2.34 Snippets and macros

- **Purpose**: reusable commands with parameters; recorded sequences.
- **Placement**: sidebar view "Snippets"; palette prefix `:`; Go-to does not include them (different intent).
- **Anatomy**: folders and tags; row: name, first line preview, scope chips (vendor, environment restrictions). Editor: name, body in monospace, variables `{{interface}}` with defaults, choices and validation, description, "send Enter at end" (off by default), allowed environments, per-line delay, expected-prompt wait (send next line when the prompt regex reappears, with timeout).
- **Running**: choosing a snippet opens a compact run sheet anchored to the target pane: resolved text preview with variables filled, target identity, then Insert (default: puts text at the prompt, user presses Enter) or Run. With variables, the fields come first. Multi-target run is "Run on…" (see 6.8), with per-host results.
- **Macros**: record keystrokes with timing discarded by default; a recorded macro is just a snippet whose body is editable text with visible control characters. No opaque binary macros.
- **States**: empty (three starter examples that are obviously examples and deletable in one action); snippet not allowed in this environment (run disabled with the reason); variable invalid.
- **Safety**: a snippet marked "destructive" always requires confirmation naming the host; on production every multi-line snippet goes through the paste guard preview.
- **Pitfall avoided**: macros that fire blindly with Enter into whatever pane has focus.

### 2.35 Command palette

- **Purpose**: every command, by name, from the keyboard; the discoverability backbone that lets the chrome stay small.
- **Placement**: centred overlay near the top of the window, 640 px, max 12 visible rows.
- **Anatomy**: input with a mode prefix chip; rows: icon, command title (verb first, grouped by area: "Tunnels: Start all"), shortcut hint right-aligned, a muted "why disabled" note on unavailable commands rather than hiding them.
- **Modes**: `>` commands (default), no prefix after `Cmd+P` = Go-to, `:` snippets, `@` panes and tabs, `#` settings, `?` help. One overlay, one muscle memory.
- **Ranking**: fuzzy match, then recency and frequency, with context boosts (pane type, selection present). Commands that act on a target name the target in the row ("Close tab fw-edge-01 (PROD)").
- **States**: empty query shows recent commands; no results suggests the nearest setting or help topic.
- **Interaction**: `Cmd+Shift+P / Ctrl+Shift+P`. `Enter` run, `Cmd+Enter / Ctrl+Enter` run and keep open, `Tab` into argument when a command takes one, `Esc` close and restore focus exactly.
- **Performance**: prebuilt command index; opening is a single layer fade ≤ 80 ms or instant; no layout of the work area.
- **Accessibility**: combobox; shortcut hints are part of the accessible description.
- **Pitfall avoided**: features that exist only as toolbar icons; palettes that hide disabled commands so users think the feature is missing.

### 2.36 Unified search

- **Purpose**: search across everything the app holds.
- **Placement**: tool tab "Search", plus the bottom dock for results when launched from a scrollback search scope change.
- **Scopes (checkboxes)**: saved sessions (all fields), open panes' scrollback, session logs on disk, snippets, incident notes and bookmarks, transfer history, settings, known hosts. Filters: environment, host, time range, tag.
- **Anatomy**: query row (text, regex, case) · scope and filter row · results grouped by source with counts, virtualized, each hit shows one line of context with the match highlighted, the host and env tag, and a timestamp where known · preview pane on the right at wide widths.
- **States**: searching (per-source progress text, results stream in, cancellable); partial (a source failed or was skipped, stated per source); too many (first N per source with "show all"); nothing found (lists what was searched so the user knows the coverage).
- **Interaction**: `Cmd+Shift+F / Ctrl+Shift+F` twice (or once when no terminal is focused). `Enter` on a hit jumps to it: scrollback hits focus the pane and scroll with a transient highlight; log hits open the log viewer at the line.
- **Performance**: scrollback and log search run in the core on worker threads with a memory cap; no index is built for logs unless the user enables indexing for a folder.
- **Pitfall avoided**: MobaXterm's inability to answer "which of my 40 tabs printed that MAC address".

### 2.37 Incident investigation workspace

- **Purpose**: capture what happened, in order, with evidence that stands up later.
- **Placement**: sidebar view "Incident" (list and quick actions) plus a tool tab (timeline and notes). A recording indicator in the title row and in each included pane's strip while an incident is open.
- **Anatomy**: incident header (title, opened time, participants as free text, severity as free text) · **timeline**, the spine: automatic entries (connects, disconnects, commands with marks, transfers, diagnostics runs, tool runs) interleaved with manual ones (notes, bookmarks) · notes editor (plain Markdown, no rich editor) · bookmarks list.
- **Bookmark**: select output (or a command mark) and press `Cmd+Shift+B`-equivalent… that chord is the sidebar on Win/Linux, so: Leader `m` on all platforms, or context menu "Bookmark to incident". A bookmark stores the text, host identity, env, pane, wall-clock time and scrollback position, plus an optional comment. It stays valid after the pane closes.
- **Scope control**: the user chooses which panes are included; a production pane's inclusion is explicit. A "secret redaction" pass (regexes for passwords, keys, tokens, SNMP communities; user-extensible) is applied at export with a review screen showing what will be redacted.
- **Export**: a folder or archive containing a Markdown or HTML report, raw captured text per bookmark, the timeline as JSON, and a manifest with SHA-256 of each file and the export time. Timestamps carry the time zone and note the clock source (local machine).
- **States**: no incident open (view offers Start, and shows past incidents); recording; paused; closed (read-only, exportable); storage low.
- **Performance**: capture is append-only writes off the UI thread; the timeline is virtualized.
- **Pitfall avoided**: screenshots pasted into a chat as "evidence"; reconstructing a timeline from memory at 05:00. See 6.11 on keeping this small.

### 2.38 Log viewer

- **Purpose**: open multi-gigabyte logs, local or remote, and find things fast.
- **Placement**: tool tab.
- **Anatomy**: virtualized line view with line numbers and optional parsed-timestamp column · filter bar (include, exclude, regex, level chips, time range) · minimap-style density strip on the scrollbar showing match and error distribution (computed progressively) · tail/follow toggle · highlight rules (shared with terminal keyword highlighting) · bookmarks.
- **States**: indexing (progress as "indexed 3.1 of 12.4 GB", the view is usable immediately from the start or the end of the file); following (new-line count chip when scrolled away, like the terminal); file rotated or truncated (notice, offers to reopen); remote file (reads by range over SFTP; states that searching the whole file will transfer it or offers to run `grep` on the host instead); encoding guess wrong (selector); line longer than a limit (truncated with expand).
- **Interaction**: plain-modifier keys (not a terminal): `Cmd+F / Ctrl+F` find, `Cmd+G / Ctrl+G` go to line or time, `F` toggle follow, `Cmd+L / Ctrl+L` filter.
- **Performance**: memory-mapped or ranged reads, sparse line-offset index, never loads the file; filter results are a line-number list computed on workers. Follow mode is driven by file-change events locally and by a tail channel remotely, not by polling at UI level.
- **Pitfall avoided**: opening a 4 GB log in an editor; `less` over a laggy SSH link.

### 2.39 Import wizard

- **Purpose**: move in from MobaXterm, PuTTY, OpenSSH config, SecureCRT or CSV in minutes, with no surprises.
- **Placement**: tool tab, also offered on first run and in the empty Sessions view.
- **Steps (all on one scrolling page with a sticky summary, not a five-screen wizard)**: (1) Source: auto-detected sources listed with counts ("MobaXterm.ini — 412 sessions found"; PuTTY registry or `~/.putty`; `~/.ssh/config`; SecureCRT XML or folder), or choose a file. (2) Preview: a virtualized tree of what will be created, each row flagged imported / imported with changes / skipped, and a filterable issues list ("17 sessions use stored passwords that cannot be decrypted", "3 use a proxy type not yet supported"). (3) Mapping: target folder; duplicate handling (skip, replace, keep both); CSV column mapping with live sample; environment rules ("names matching `*prod*` → Production"). (4) Secrets: explicit choice. Passwords are never imported silently; where the source format can be decrypted with a user-provided master password, the user chooses per import whether to bring them into the OS keychain or leave them out. (5) Import, then a report with counts and a link to the created folder. One-step undo of the whole import.
- **States**: nothing detected; parse error at line N (shows the line); partial; huge (10,000 rows stream into the preview).
- **Rule**: `~/.ssh/config` can be **linked** (read live, read-only, shown as a managed folder) rather than copied, since many engineers treat that file as the source of truth.
- **Pitfall avoided**: importers that silently drop jump hosts, colours and folder structure, and leave the user to discover it in production.

### 2.40 Settings

- **Purpose**: change behaviour without hunting.
- **Placement**: tool tab. `Cmd+, / Ctrl+,`.
- **Anatomy**: search field (searches names, descriptions and current values) · section list (General, Appearance, Terminal, Keyboard, Sessions and defaults, Security and secrets, Environments and safety, Files and transfers, Tunnels, Tools and servers, Logging, Workspaces, Accessibility, Advanced, AI) · settings as rows with name, one-sentence description, control, "modified" dot and reset. A toggle "Show modified only". "Open settings file" for the text-minded: settings are a documented, diff-able, human-edited file and the UI is a view of it.
- **Scopes**: Default → User → Workspace → Folder → Session. Each row can show where the effective value comes from.
- **Apply**: immediately, no Apply button. Settings that need a restart or reconnect say so on the row.
- **Keyboard section**: searchable table of commands, bindings, conflicts and "when" context; record-a-key capture; a conflict checker that warns when a binding shadows a terminal control sequence; presets (Default, MobaXterm-like, PuTTY-like, iTerm-like, tmux-like Leader).
- **Accessibility section**: reduced motion, high contrast, minimum contrast for terminal colours, screen-reader mode, cursor style, focus-ring thickness, colour-vision presets for status and environment colours.
- **Pitfall avoided**: MobaXterm's nested modal settings; settings in opaque binary or registry storage that cannot be reviewed or synced.

### 2.41 Built-in servers panel

- **Purpose**: throw up a TFTP/HTTP/FTP server to move a firmware image to a device, then take it down.
- **Placement**: Tools view → Servers; one tool tab listing all servers.
- **Anatomy per server**: type, root directory (required, no default to home), bind interface and address (explicit list of interfaces with their IPs; default is none selected, the user must choose), port, read-only switch (default on; TFTP write requires a deliberate toggle), allowed client CIDR, auto-stop timer (default 30 minutes, visible countdown as text updated per minute), Start/Stop. Below: live log of requests (virtualized) and a copyable hint for the device side (`copy tftp://10.20.0.50/image.bin flash:`), generated from the chosen interface.
- **States**: stopped (default, always after app start: servers never auto-start); starting; running (a persistent indicator in the status bar and title row, "TFTP on 10.20.0.50:69 — 24 min left"); port in use or needs privilege (ports below 1024: explains and offers a high port); firewall blocked (hint where the OS can tell); stopped by timer (toast).
- **Safety**: starting a server bound to a non-loopback address shows a one-time-per-start confirmation stating exactly what is exposed to which network. Quitting or sleeping stops all servers.
- **Pitfall avoided**: MobaXterm's servers that can be left running and forgotten, serving the home directory to the office LAN.

### 2.42 Monitoring panel

- **Purpose**: a glance at the remote host's health while working on it.
- **Placement**: a collapsible strip at the bottom of a pane (one line: CPU, memory, load, disk, network as text with tiny bars) or a right-dock panel with history charts. Off by default; enabled per session or folder.
- **Anatomy (panel)**: CPU (total and per core), memory and swap, load, disks (mount, used, inodes), network rate per interface, top processes table, uptime, logged-in users.
- **Collection**: over a separate channel on the existing connection, running read-only commands or reading `/proc`; the exact commands are listed in an "About this data" popover. Sampling interval default 5 s. **It samples only while the strip or panel is visible** and stops otherwise. Never enabled automatically, and disabled by default for network devices and for production unless the user opts in per folder, because extra exec channels show up in audit logs and some appliances rate-limit them.
- **States**: unsupported OS (says which data is unavailable); permission denied for some metrics (partial display, marked); stale (last sample age shown when the channel stalls); paused (hidden); host under pressure (a threshold breach colours the value and adds a glyph, no flashing).
- **Performance**: charts are fixed-size ring buffers drawn on new samples only.
- **Pitfall avoided**: MobaXterm's always-on monitoring bar that injects commands into sessions and cannot be explained to an auditor.

### 2.43 Workspace manager and switcher

- **Purpose**: named, restorable arrangements: which sessions, in which tabs, groups, splits and windows, with which docks, tunnels and broadcast-free state.
- **Placement**: switcher in the title row (name plus menu); manager as a tool tab.
- **Switcher**: `Cmd+Shift+W`-equivalent is close-window on some platforms, so Leader `w`, or the palette. List of workspaces with session counts and env mix ("NOC-night — 14 sessions, 6 PROD"), fuzzy filter, actions: Open here, Open in new window, Save current as, Update.
- **Restore behaviour**: opening a workspace lays out all tabs immediately as **cold tabs** (not connected; the tab shows a "not connected" placeholder with a Connect key hint). Connections are made on first focus, or by an explicit "Connect all (14)" with a concurrency limit and a single auth queue. Auto-connect-on-restore is a per-workspace option, off by default, and never applies to production sessions without a second opt-in.
- **Manager**: list, rename, duplicate, delete, export/import as a file, choose what a workspace captures (layout, sessions, tunnels to auto-start, working directories, scrollback: off by default for privacy).
- **States**: unsaved changes (dot on the name; no nagging); missing sessions (a referenced session was deleted: placeholder tab says so); monitors changed (falls back to one window).
- **Pitfall avoided**: restoring 40 sessions that all connect at once, trigger 40 MFA pushes and lock the account.

### 2.44 Notifications, toasts, status bar

**Toasts**

- **Placement**: bottom-right, above the status bar, max three stacked, newest at the bottom. Never over the terminal's last lines of the focused pane if avoidable: in a single-pane window they sit over the right dock area or shrink to a status-bar message.
- **Policy**: toasts are for things that happened *elsewhere* (another tab disconnected, a transfer failed, a server auto-stopped). Things about the focused pane are shown *in* the pane. Success toasts only for operations longer than 10 s. Every toast has an action or it should not be a toast. Auto-dismiss 6 s for info, never for errors. A notification centre (title-row alert indicator) keeps history.
- **No focus theft**: toasts never take keyboard focus. Leader `n` focuses the latest.
- **Accessibility**: polite live region for info, assertive for errors, rate-limited.

**Status bar**

- **Left (focused pane)**: env tag · host · protocol · cipher or security summary · keepalive RTT (updated when a keepalive returns, not by a timer) · grid size · encoding · input mode indicators (LOCKED, LEADER, BROADCAST, SELECT, key capture).
- **Right (application)**: running servers · tunnels count and worst state · transfers · incident recording · workspace · notifications.
- **Rules**: every segment is a button with a popover or command; segments have fixed widths so nothing jitters; text changes only on events; no clock by default.
- **Pitfall avoided**: decorative status bars; toasts covering the prompt.

### 2.45 First run

- **Purpose**: a working shell prompt within a second of first launch, no account, no wizard.
- **Behaviour**: the app opens straight into a local shell tab in Full chrome, with the Sessions view showing its empty state: three actions (Import sessions — with detected sources named and counted, New session, "or type a host in Go to: Cmd+P"). A dismissible one-line strip under the title row: "Telemetry is off. No account needed. [Keyboard cheat sheet] [Choose a keymap preset]". That is the whole onboarding.
- **Asked exactly once, lazily**: keymap preset (on first palette open, a single row at the top); whether to keep rail labels (after two weeks); macOS Option-as-Meta choice (first time an Option-key combination is pressed in a terminal). Nothing is asked before the first prompt is usable.
- **States**: default shell not found (falls back and says which); WSL present (offered as a profile, not auto-chosen); migrant detected (MobaXterm/PuTTY data found: the import action is first and highlighted).
- **Pitfall avoided**: sign-in walls, tours, "what's new" modals, theme pickers before the user has typed a character.

### 2.46 Empty and error states (global rules)

- **Empty**: one sentence on what goes here, one primary action with its shortcut, optionally one secondary. No illustrations, no mascots.
- **Loading**: skeleton rows for lists; stage text for connections; a determinate bar when size is known. A spinner only when there is truly nothing better, and only while work runs.
- **Error**: what happened in plain words, the raw error verbatim and copyable, what the user can do, and a link to diagnostics when a connection is involved. Errors are placed where the failed thing lives. Never a modal alert for a background failure.
- **Stale**: when data may be out of date (file listing, monitoring, counters) show its age rather than hiding it.
- **Destructive confirmations**: name the object and the host; the default button is the safe one; no "Are you sure?" without specifics. Closing: a pane with a running foreground process, or any production pane, or more than one tab at once, asks; a single idle non-production local shell does not.
- **Crash recovery**: on restart after a crash, offer to restore the workspace as cold tabs and show where session logs and editor journals were saved.

### 2.47 Production-environment safety treatment (consolidated)

Always-on signals for a production pane:

1. Env tag `PROD` as text in the identity strip, tab, tree, status bar, Go-to rows and every confirmation.
2. 3 px solid band under the strip; tab strip in the same colour. Staging uses a hatch, lab a dotted pattern, so the three differ without colour.
3. Optional (setting, default off): a faint tint of the terminal background for production. Off by default because tinting changes the contrast of the user's colour scheme; the band and tag carry the signal.

Behavioural defaults for production (each individually configurable, and lockable by an administrator-provided policy file):

| Behaviour | Production default |
|---|---|
| Multi-line paste confirmation | always, cannot be "don't ask again" |
| Right-click paste, copy-on-select-paste | off |
| Broadcast target | excluded unless individually ticked |
| Auto-reconnect | off |
| Auto-connect on workspace restore | off |
| Close tab/pane | confirms, naming host |
| Remote editor save, file delete/overwrite/chmod | confirms, naming host and path |
| Snippet "Run" | goes through preview |
| Monitoring, optional AI context | off unless opted in per folder |
| Host-key first use | no default button; optional forced fingerprint comparison |
| Input lock on open | optional, off by default |

**Input lock ("observe mode")**: `Cmd+Shift+R / Ctrl+Shift+R` toggles. A locked pane discards keystrokes and paste, shows `LOCKED` in the strip and status bar and a hollow cursor, and flashes the chip on a discarded key. Scrolling, selection, search and copy still work. Useful for watching `tail` on production next to a pane you are typing into.

**What I deliberately do not propose as a default**: a "dangerous command" interceptor that pattern-matches what you type (`reload`, `write erase`, `rm -rf /`). Without shell integration the app does not reliably know the command line (history recall, tab completion, device-side editing), so the guard would miss real cases while training users to trust it. If it is built, it must be opt-in, described as best-effort, and tested for false confidence (risk R3).

---

## 3. Design tokens

Naming: `category.role.variant`. Values are proposals. Contrast targets: body text ≥ 7:1 on its surface in dark and light, secondary text ≥ 4.5:1, non-text indicators ≥ 3:1; high contrast targets ≥ 10:1 for text. These must be verified by an automated check in CI before the tokens are frozen; I have not measured them.

### 3.1 Neutral and accent colour roles

| Token | Dark | Light | High contrast (dark) |
|---|---|---|---|
| `bg.app` (rail, title, status) | `#0E1116` | `#EEF0F3` | `#000000` |
| `bg.surface` (sidebar, docks) | `#151A21` | `#F7F8FA` | `#000000` |
| `bg.raised` (popovers, sheets) | `#1C222B` | `#FFFFFF` | `#0A0A0A` |
| `bg.terminal` (default theme) | `#0B0E13` | `#FDFDFC` | `#000000` |
| `bg.hover` | `#222935` | `#E6E9EE` | `#1A1A1A` |
| `bg.selected` | `#243347` | `#D6E4FA` | `#003A8C` |
| `border.subtle` | `#262D38` | `#DADEE5` | `#8C8C8C` |
| `border.strong` | `#3A4352` | `#B4BBC7` | `#FFFFFF` |
| `text.primary` | `#E6EAF0` | `#161A20` | `#FFFFFF` |
| `text.secondary` | `#A7B0BD` | `#4A5361` | `#E0E0E0` |
| `text.muted` | `#7C8696` | `#6B7483` | `#BDBDBD` |
| `text.disabled` | `#566070` | `#9AA2AE` | `#8C8C8C` |
| `accent.default` (focus, selection, links) | `#4C9AFF` | `#0B5FD9` | `#6CB6FF` |
| `accent.on` (text on accent) | `#06121F` | `#FFFFFF` | `#000000` |

Dark backgrounds are near-black but not pure black, to limit halation around bright text during long night sessions; pure black is reserved for high contrast and for OLED users via a theme. The terminal's own ANSI palette is a separate theme object and is never derived from chrome tokens; a "minimum contrast" setting (default 4.5:1) adjusts foreground colours that an application sets too close to the background.

### 3.2 Status colours (colour-blind safe)

Hues are taken from the Okabe–Ito family and adjusted per theme. Every status also has a **distinct glyph shape** and, wherever space allows, a word. Colour is never the only carrier.

| Role | Glyph shape | Dark | Light |
|---|---|---|---|
| `status.ok` / connected | check in circle | `#2BB58A` | `#00785A` |
| `status.info` | i in circle | `#56B4E9` | `#0B6FA8` |
| `status.warn` / degraded | triangle with ! | `#E6A700` | `#8F6400` |
| `status.error` | octagon with × | `#F0603C` | `#B83A12` |
| `status.offline` / disconnected | slashed plug, hollow | `#8A93A2` | `#6B7483` |
| `status.activity` / unread | small filled dot | accent | accent |
| `status.auth` / needs sign-in | key | `#E6A700` | `#8F6400` |
| `mode.broadcast` | antenna; stripe pattern | `#B48CFF` | `#6A3FD0` |
| `mode.locked` | padlock | `text.secondary` | `text.secondary` |
| `mode.recording` | filled square in ring | `#F0603C` | `#B83A12` |

Error uses vermilion-orange rather than pure red so that it is distinguishable from the production red below for most colour-vision types; the glyph and placement do the rest. Diff uses blue for added and orange for removed with `+` and `-` gutters.

### 3.3 Environment colours

| Environment | Tag | Dark | Light | Band pattern |
|---|---|---|---|---|
| Production | `PROD` | `#E5484D` | `#C62A2F` | solid |
| Staging | `STG` | `#E6A700` | `#8F6400` | diagonal hatch |
| Lab / dev | `LAB` | `#2BB5A0` | `#0A7D6C` | dotted |
| None | — | none | none | none |
| Custom | ≤ 5 chars | user | user | user picks from 4 patterns |

Rules: environment colours appear **only** in environment slots (tag chip, band, tab strip, tree tag) and never as a status. Status colours never fill areas larger than a glyph. Those two rules are what keep "red" unambiguous: a red *band with the word PROD* is an environment; an orange-red *octagon* is an error. Tag chips use a filled background with `accent.on`-style dark text in dark themes for contrast. A colour-vision preset in Accessibility remaps Production to magenta `#D6409F` and Lab to blue for users who prefer hue separation as well.

### 3.4 Typography

- **UI font**: the platform UI font (SF Pro on macOS, Segoe UI Variable on Windows; on Linux the desktop's UI font, with bundled Inter as fallback). No webfont loading on the startup path.
- **Terminal font**: one bundled monospace so the product looks the same everywhere and never falls back to something with broken box-drawing (proposal: JetBrains Mono; Cascadia Mono as alternative), user-replaceable. Built-in rendering of box-drawing and block elements so lines join regardless of font. Bundled fallback for powerline symbols. **Ligatures off by default**: in configs and ACLs, `!=`, `->`, `<=` and `==` must look like what was typed.
- **Sizes (px)**: UI `11` (minimum; tags, badges, status bar in compact), `12` (compact body), `13` (comfortable body), `14` (dialog titles), `16` (page titles in tool tabs). Terminal default `13`, range 8–32, per-pane zoom.
- **Line height**: UI 1.35; terminal 1.2 default (configurable 1.0–1.6), cell width from the font's advance.
- **Weights**: 400 body, 500 for selected and tags, 600 for headings. No light weights.
- **Numerals**: tabular figures everywhere numbers update or align (timings, sizes, counters).
- **Monospace in chrome**: hosts, ports, paths, fingerprints and command previews are always shown in the terminal font.

### 3.5 Spacing, density, sizes

Scale (px): `2, 4, 6, 8, 12, 16, 24, 32`.

| Item | Compact | Comfortable |
|---|---|---|
| List/tree row height | 22 | 28 |
| Tab bar height | 30 | 34 |
| Identity strip | 20 | 22 |
| Env band | 3 | 3 |
| Status bar | 22 | 24 |
| Rail width | 40 | 44 |
| Title row | 34–36 | 38 |
| Control height (inputs, buttons) | 24 | 28 |
| Tree indent per level | 12 | 16 |
| Minimum pointer target | 22×22 | 28×28 |
| Sidebar width | 220–420, default 260 | same |

Compact is the default on displays under 900 px tall, comfortable otherwise; the user's choice is remembered per display class. Density changes row heights and padding only, never font size below 12 for body.

### 3.6 Radii, borders, elevation

- Radii: `0` for panes, docks and the terminal surface (rounded corners waste cells and cost nothing but still look wrong on a grid); `4` for controls, chips and tabs' top corners; `6` for popovers, sheets and overlays.
- Borders: 1 device-independent px, `border.subtle` between regions, `border.strong` around overlays. Regions are separated by borders, not by shadows.
- Elevation: one shadow style, for overlays only. No blur, no translucency, no vibrancy: backdrop blur over a streaming terminal is a per-frame GPU cost in both technology options and violates the idle and latency constraints.

### 3.7 Focus

- **Control focus ring**: 2 px `accent.default`, 1 px offset, shown for keyboard focus always (and for pointer focus on text inputs). In high contrast, 3 px.
- **Pane focus**: 1 px accent inner border plus full-strength identity strip plus solid cursor; unfocused panes get a hollow cursor and dimming. Pane focus and control focus must look different, because both can be visible at once (overlay sidebar focused, pane "last focused").
- **Keyboard location is always stated in the status bar** when it is not in a terminal: "keyboard: Sessions filter".

### 3.8 Icons

- 16 px grid, 1.5 px stroke, single colour (`currentColor`), no fills except state glyphs, no gradients, no emoji.
- One metaphor per concept across the whole app; protocol glyphs are letterforms or simple marks (`SSH`, `RDP`, `VNC`, `TTY`) rather than cute pictures.
- Every icon-only control has a name, a tooltip with its shortcut, and appears with text in menus and the palette.
- State glyphs differ in **shape** (circle, triangle, octagon, slashed plug, key, antenna, padlock), verified at 12 px and in greyscale.
- Vendor logos (Cisco, Fortinet, and so on) are not shipped: trademark exposure and visual noise. Users may assign a text badge or colour to a folder.

### 3.9 Motion

| Token | Value | Use |
|---|---|---|
| `motion.none` | 0 ms | default for everything not listed |
| `motion.fast` | 80 ms, ease-out | overlay, popover, toast opacity in/out |
| `motion.max` | 120 ms | upper bound for anything |

- Opacity and transform only. No layout animation: sidebars, docks, splits and tabs appear at their final size in one frame.
- No looping animation except a progress indicator for real, in-progress work.
- No animation at all in a window whose visible terminal produced output in the last 250 ms; in practice this means overlays over a streaming terminal appear instantly. See 6.3 for why I would simplify this to "overlays may fade, nothing else moves".
- Reduced motion: everything 0 ms. High contrast: everything 0 ms.
- Flashes (bell, discarded key) are single-step state changes of ≤ 100 ms, not tweens, and are limited to one per second.

---

## 4. Global keyboard model

### 4.1 Principles

1. **When a terminal has focus, the terminal owns the keyboard.** On Windows and Linux, no `Ctrl+<letter>`, no `Alt+<letter>`, no bare function key and no bare `Esc` is ever taken by the app. On macOS, no `Ctrl+<key>` and (with Option-as-Meta on) no `Opt+<key>` is taken.
2. **One app modifier per platform**: `Cmd` on macOS; `Ctrl+Shift` on Windows and Linux. The rule of thumb for users: "what is `Cmd+X` on a Mac is `Ctrl+Shift+X` elsewhere." Exceptions are listed below and kept few.
3. **Non-terminal panes use ordinary shortcuts.** When focus is in the Files panel, an editor, the log viewer, a form or a list, plain `Ctrl+C`, `Ctrl+F`, `Ctrl+S`, `F2`, `Delete` behave as in any desktop application. The pane type is always visible in the identity strip so the user knows which rule applies.
4. **Everything is rebindable, every binding has a "when" context, and the keymap is a text file.** The Keyboard settings page flags any binding that would shadow a terminal control sequence.
5. **A Leader key provides a second, tmux-like layer** that costs no chord space and works identically on all platforms.
6. **Avoid `Ctrl+Alt+<key>` on Windows and Linux**: it is AltGr on many European layouts and produces characters like `{`, `[`, `@`, `\`. Avoid bare `Alt+Shift` reliance where the OS uses it to switch layouts. Avoid `Ctrl+Shift+U` and `Ctrl+Shift+E` (IBus Unicode and emoji entry on Linux).
7. **Kitty keyboard protocol and similar**: when a terminal application requests enhanced key reporting, app-level bindings still win, and a per-pane "pass all keys" toggle (Leader `Esc`) hands everything except the Leader to the application. This is the nested-tmux and Emacs escape hatch.

### 4.2 Default bindings

| Action | macOS | Windows / Linux |
|---|---|---|
| Command palette | `Cmd+Shift+P` | `Ctrl+Shift+P` |
| Go to (tabs, sessions, quick connect) | `Cmd+P` | `Ctrl+Shift+O` |
| New local tab | `Cmd+T` | `Ctrl+Shift+T` |
| New window | `Cmd+N` | `Ctrl+Shift+N` |
| Close pane (then tab) | `Cmd+W` | `Ctrl+Shift+W` |
| Reopen closed tab | `Cmd+Shift+T` | Leader `u` |
| Tab 1–8 / last tab | `Cmd+1…8` / `Cmd+9` | `Alt+1…8` / `Alt+9` |
| Next / previous tab (bar order) | `Cmd+Shift+]` / `Cmd+Shift+[` | `Ctrl+PageDown` / `Ctrl+PageUp` |
| Next / previous tab (recent order) | `Ctrl+Tab` / `Ctrl+Shift+Tab` | same |
| Move tab left / right | `Cmd+Shift+PageUp/Down` | `Ctrl+Shift+PageUp/Down` |
| Split right / down | `Cmd+D` / `Cmd+Shift+D` | `Ctrl+Shift+D` / `Alt+Shift+D` |
| Focus pane by direction | `Cmd+Opt+Arrows` | `Ctrl+Shift+Arrows` |
| Zoom pane | `Cmd+Shift+Enter` | `Ctrl+Shift+Enter` |
| Resize pane | `Ctrl+Cmd+Arrows` | Leader `r`, then arrows |
| Copy / paste | `Cmd+C` / `Cmd+V` | `Ctrl+Shift+C` / `Ctrl+Shift+V`; `Ctrl+Insert` / `Shift+Insert` |
| Find in scrollback | `Cmd+F` | `Ctrl+Shift+F` |
| Unified search | `Cmd+Shift+F` | `Ctrl+Shift+F` twice |
| Previous / next command mark | `Cmd+Up` / `Cmd+Down` | `Ctrl+Shift+Z` / `Ctrl+Shift+X` |
| Select last command output | `Cmd+Shift+A` | `Ctrl+Shift+A` |
| Scroll page / to top / to live | `Shift+PageUp/Down`, `Cmd+Home`, `Cmd+End` | `Shift+PageUp/Down`, `Ctrl+Shift+Home`, `Ctrl+Shift+End` |
| Clear scrollback | `Cmd+K` | `Ctrl+Shift+K` |
| Toggle sidebar | `Cmd+B` | `Ctrl+Shift+B` |
| Toggle bottom dock | `Cmd+J` | `Ctrl+Shift+J` |
| Toggle Files dock | `Cmd+Shift+L` | `Ctrl+Shift+L` |
| Focus level (hide chrome) | `Cmd+Shift+M` | `Ctrl+Shift+M` |
| Broadcast: choose targets / disarm | `Cmd+Shift+I` | `Ctrl+Shift+I` |
| Lock / unlock pane input | `Cmd+Shift+R` | `Ctrl+Shift+R` |
| Font size + / − / reset | `Cmd+=` / `Cmd+-` / `Cmd+0` | `Ctrl+=` / `Ctrl+-` / `Ctrl+0` |
| Settings | `Cmd+,` | `Ctrl+,` |
| Fullscreen | `Ctrl+Cmd+F` | `F11` |
| Release keyboard from RDP/VNC | `Ctrl+Opt+Home` | `Ctrl+Alt+Home` |
| Leader | `Cmd+;` (also `Ctrl+Shift+Space`) | `Ctrl+Shift+Space` |

Known compromises, stated so they can be tested rather than discovered:

- `Alt+1…9` collides with readline's digit-argument and with irssi/weechat window switching. It is the GNOME Terminal convention and the least bad option given the AltGr problem with `Ctrl+Alt+digit`. A per-profile switch moves tab numbers to Leader-only.
- `Ctrl+=`, `Ctrl+-`, `Ctrl+0`, `Ctrl+,`, `Ctrl+Tab`, `Ctrl+PageUp/Down` have no legacy control-sequence meaning but can be reported under enhanced keyboard protocols; the app keeps them unless "pass all keys" is on.
- `Ctrl+Shift+Arrows` is used by a few TUIs for selection. Rare in this audience; flagged.
- `F11` reaches the terminal in Focus level only via "pass all keys".
- `Ctrl+Shift+Space` can collide with some input-method switchers; the Leader is the first binding the keymap preset screen lets the user change.
- macOS Option key: left Option acts as Meta, right Option types characters (so `Opt+L` → `@` on a German layout still works with the right key). Asked once, on first Option use in a terminal.
- Windows only: `Ctrl+C` copies when a selection exists and then clears the selection; `Ctrl+V` pastes. Both can be turned off; both are off on Linux by default.

### 4.3 Leader layer

Press the Leader, release, then one key. While the Leader is pending the status bar shows `LEADER` and a static which-key panel listing the available keys appears above the status bar (immediately, no delay, no animation). There is **no timeout**: the layer waits until a key or `Esc`. An unmapped key cancels and is discarded (never forwarded to the terminal). Leader twice sends the Leader chord itself to the terminal.

| Key | Action | Key | Action |
|---|---|---|---|
| `1…9`, `0` | tab N (0 = list all) | `g` | Go to |
| `h j k l` / arrows | focus pane | `p` | command palette |
| `s` / `v` | split down / right | `/` | unified search |
| `z` | zoom pane | `f` | Files dock |
| `x` | close pane | `t` | Tunnels view |
| `r` | resize mode (arrows, `Esc`) | `e` | Sessions view |
| `o` | Open view (tab inventory) | `d` | diagnostics for this pane |
| `c` | new local tab | `i` | identity popover |
| `n` | focus latest notification | `b` | broadcast targets |
| `w` | workspace switcher | `m` | bookmark selection to incident |
| `y` | keyboard selection mode (`v` inside selects) | `k` | send special key (Break, Ctrl+Alt+Del, …) |
| `u` | reopen closed tab | `:` | snippets |
| `Esc` | toggle "pass all keys" for this pane | `?` | full cheat sheet |

Presets shipped: Default (above), tmux-like (Leader = `Ctrl+B`, tmux letters), MobaXterm-like, PuTTY-like (right-click paste, copy on select; with the production exceptions of 2.47), iTerm-like.

### 4.4 Focus rules

- `Esc` never moves focus when a terminal has it (it belongs to vi). It closes overlays and returns focus to the previously focused pane from anywhere else.
- Opening any overlay records the focused pane; closing restores it exactly, including after a workspace switch is cancelled.
- No background event (toast, reconnect, auth request from another tab, finished transfer) may move keyboard focus. Ever. This rule is worth an automated test.
- A single command, "Focus terminal" (`Ctrl+\`` on macOS and Leader `Enter` everywhere), returns to the last terminal from any depth.

---

## 5. Top 10 UX risks and how to test each

Participants for all studies: working network, security and systems engineers, a mix of MobaXterm, SecureCRT, PuTTY, iTerm/tmux and Windows Terminal users; include at least two colour-blind participants and two keyboard-only users in every round. Rounds of 6–8 participants are enough to find the big problems; the quantitative thresholds below need the instrumented prototype and at least 20 participants or internal dogfooding telemetry (local, opt-in, exportable).

**R1. Wrong-target input: the user types into a pane, tab, overlay or host they did not intend.**
Test: scripted tasks across 12 tabs in three environments with deliberate interruptions (a toast, an auth card in another tab, a sidebar overlay left open). Measure wrong-pane keystroke events (instrumented lab build that logs focus target per keystroke against the task's intended target), time to answer "where will your next keystroke go?" from a cold glance (target < 1 s, ≥ 95% correct, including in Focus level and with eight splits), and an automated invariant test that no background event changes focus. Repeat with colour filters simulating deuteranopia and in greyscale.

**R2. Host-identity confidence is misread: "reported" and "unknown" look as trustworthy as "verified", or users ignore the strip.**
Test: scenarios with nested `ssh`, `sudo -i`, a hostile file that rewrites the title, and a device with no shell integration. Ask participants which host they are on and how they know. Then the Files task: "upload this file to the host you are working on" after a nested hop; success means nobody uploads to the bastion by mistake. Target: zero wrong-host uploads in 20 sessions; ≥ 90% can explain the difference between verified and reported after one exposure.

**R3. Safety prompts become noise: paste guard, production confirmations and host-key cards are dismissed reflexively.**
Test: a two-week diary and dogfood study logging confirmation events, time-to-dismiss and outcome. A median dismissal under 600 ms with a near-100% accept rate means the prompt has stopped working. Seed catch trials in lab sessions (a paste with a hidden trailing `reload` line; a changed host key in the middle of routine work) and measure detection rate. Target: ≥ 80% catch the seeded paste; 100% do not accept the changed key within 5 s. Tune thresholds until prompts are rare enough to be read (aim for fewer than 5 confirmations per user per day).

**R4. Broadcast sends to an unintended pane, or users cannot tell that it is still armed.**
Test: tasks requiring broadcast to 4 of 9 panes with production panes present, then a distraction, then a single-host command. Measure target-set errors, armed-state recall after the distraction ("is broadcast on right now?" with the screen briefly hidden), and time to disarm in a panic (target < 1.5 s, ≥ 95% success by keyboard). Verify that no participant ever includes a production pane without stating that they meant to.

**R5. Tab management collapses at scale: users cannot find a session among 60–100 tabs.**
Test: timed retrieval of a named session, of "the disconnected one in DC-West", and of "the tab that printed this MAC address", at 10, 40 and 100 tabs. Compare horizontal bar only, Open view, and Go-to. Target: median < 3 s at 100 tabs by any route; fewer than 5% of retrievals open a duplicate connection. Log which route people actually use; if nobody finds the Open view unaided, its discoverability has failed.

**R6. Discoverability of features behind the palette and rail: MobaXterm migrants cannot find tunnels, the file browser, or import without a toolbar.**
Test: first-click and unaided first-use tests with migrants, no instruction: "set up a local port forward", "download a file from the server you are on", "bring your MobaXterm sessions in", "run a traceroute from the firewall". Target: ≥ 80% success within 60 s per task, ≥ 90% correct first click for the top five features. Follow with a one-week retention check: which features were used at least once.

**R7. Keyboard scheme collisions and learnability: shortcuts shadow terminal applications, break on non-US layouts, or are not learnable.**
Test: an automated matrix sending every default binding through vim, emacs, tmux, readline, mc, htop, nano and a vendor CLI on US, UK, German, French, Nordic, Polish and Japanese layouts on all three platforms, recording any binding the app swallows that the application needs. A human study: after 30 minutes of use, recall test for ten core shortcuts (target ≥ 7 of 10), and Leader discoverability via the which-key panel. Track "rebinding within first week" as a signal of a bad default.

**R8. Authentication flow confusion: users cannot tell which hop is asking, type a password into the wrong card, or get locked out by retries; duplicate prompts creep back.**
Test: three-hop chains with a different credential per hop, MFA push and OTP, plus a 12-session workspace restore. Measure prompts shown per connection against the theoretical minimum (target: equal), wrong-credential-for-hop errors, account lockouts (target: zero), and whether any prompt appeared outside its pane or took focus (automated). Include a server that impersonates app wording in its keyboard-interactive prompt and check that participants notice the quoted-block distinction.

**R9. Chrome and features degrade the performance promise in real use: the constraints hold in benchmarks but not with 100 tabs, a transfer queue, monitoring and overlays.**
Test: a standing performance suite on reference hardware for each platform: key-event-to-present latency histograms (p50, p99, p99.9) idle, during `cat` of a large file in the same pane, in another pane, with an overlay open, with the Files dock listing 100k entries, and with 100 tabs; process wakeups per second when idle with typical panels open (target: zero wakeups attributable to UI); frames presented while idle (target: zero); cold start to first frame and to first prompt. End-to-end photon latency with a high-speed camera or photodiode rig against Windows Terminal, iTerm2, Alacritty, WezTerm and MobaXterm on the same machine. Every UI element spec in section 2 gets a regression budget in this suite.

**R10. Accessibility and long-session fatigue: screen-reader users cannot use the terminal; dense dark chrome tires eyes; state encoded in colour is missed.**
Test: an accessibility audit with NVDA, JAWS, VoiceOver and Orca on the core flows (connect, read output, authenticate, transfer a file, respond to a host-key warning) on whichever technology is chosen, *before* the choice is final. Automated contrast checks on all token pairs in all three themes. A greyscale and simulated colour-vision review of every state glyph at 12 px. A four-hour night-shift diary study with subjective fatigue ratings and measured error rates in the last hour against the first, comparing default dimming, band and tint options.

---

## 6. Disagreements with the brief and the constraints

**6.1 "Keystroke-to-photon p99 < 10 ms at 120 Hz" is mis-specified.** At 120 Hz a frame is 8.3 ms. A key press passes through keyboard scan and USB or Bluetooth polling, the OS input stack, the application, the system compositor (which commonly adds a frame) and panel response. The application controls only one of those. As I understand published end-to-end measurements, the fastest terminals land in the low tens of milliseconds on real hardware, not under ten; I have not measured this myself and it should be checked on the reference machines. A target the application cannot meet will either be ignored or gamed. Replace it with two things: (a) an application-controlled budget, "key event received to frame submitted: p99 ≤ 4 ms, and always within the next vsync", and (b) a comparative end-to-end goal, "photon latency no worse than the best competitor on the same machine, measured by camera". Also say out loud what this target implies: a webview stack (input → JS → IPC → Rust → IPC → WebGL → browser compositor) will struggle with (a) on Windows and Linux, so the latency target has in effect already made the technology decision, and the brief pretends it is open. And note that for this audience, most keystrokes go to a remote host, where network round-trip dominates; nobody should conclude from a 4 ms local budget that SSH typing will feel instant. Predictive local echo could help, but it is dangerous on network gear and password prompts and I would not ship it without a separate design.

**6.2 "Idle = 0% CPU, no polling timers for UI" contradicts other requirements unless redefined.** A blinking cursor is a timer. Monitoring panels sample. Auto-reconnect counts down. Server auto-stop shows minutes left. MTR runs continuously. SSH keepalives fire. Proposed wording: "when nothing visible is changing, the UI thread does not wake and no frames are presented; periodic work exists only while a visible element displays it or a user-started operation runs; network keepalives are exempt." Consequences I have designed in: cursor blink off by default and self-stopping; relative times bucketed and refreshed on events; monitoring samples only while visible; no clock in the status bar.

**6.3 "Never animate while a terminal is streaming output" is unenforceable as written.** With 100 tabs, something is always streaming. Scope it to the visible terminals of the same window, or, better, drop the conditional rule entirely: allow opacity fades on overlays and nothing else, anywhere. A rule with no condition is testable and cannot regress. The 120 ms ceiling is also generous; 80 ms is the most I would use.

**6.4 "Cold start to interactive shell prompt < 400 ms" measures the user's shell, not the product.** A zsh with a plugin framework or a PowerShell profile can take longer than that alone. Split it: "launch to first frame with a live PTY ≤ 250 ms" (ours) and report "shell ready" separately. With a webview shell, runtime start-up on Windows may consume much of that budget before any application code runs; measure before committing. Also add the case that matters more to these users than a single local shell: restoring a workspace of 40 sessions. My answer is cold tabs (2.43); the brief should set a target for it.

**6.5 The feature list repeats MobaXterm's central mistake.** "All must eventually have UI" across some 35 areas is how a product becomes dated and cluttered. I recommend an explicit tiering in the product docs, with the design language proven on tier 1 before tier 3 gets pixels:

- Tier 1 (the product): terminal, local shells, SSH with jump hosts and the auth broker, session store and import, tabs/splits/windows, identity strip and production safety, Files with transfer queue, tunnels, palette and Go-to, diagnostics, session logging, settings.
- Tier 2: serial, telnet, remote editor and diff, snippets, broadcast, workspaces, unified search, network toolbox, log viewer, mosh.
- Tier 3: RDP/VNC, X11, FTP/FTPS, S3, built-in servers, monitoring, incident workspace, AI.

Specific cuts I would argue for: do not bundle an X server on every platform; detect and use the system one (XQuartz, WSLg, VcXsrv, native) and show clear status (2.30). Embedding and maintaining an X server is a product in itself. S3 and FTP are file-panel back ends, not features with their own UI. Built-in FTP server: the audience needs TFTP and HTTP for device images; FTP is rarely worth its security surface.

**6.6 The three-layout question is a false choice.** They are chrome levels of one structure. Asking to pick one invites building three, or building one and bolting on "compact mode" later with different element positions. Decide the skeleton once; make chrome a dial (1.3).

**6.7 A 10,000-item nested tree is not the primary navigation.** The brief lists "session sidebar (tree, search, …)" with tree first. At that scale search is primary and the tree is for organisation and bulk editing. Performance budgets and usability tests should be written for Go-to, not for tree scrolling.

**6.8 Live keystroke broadcast should be the secondary multi-host feature.** The safer primary is "Run on N hosts": pick a snippet or type a command, pick targets, see a preview, optionally run on one host first, then get per-host output side by side with differences highlighted and a record for the incident log. It is auditable and cancellable; keystroke mirroring is neither. Keep broadcast for interactive cases, with the restrictions in 2.33. The brief treats broadcast as a feature needing "safety!"; I think it needs demotion.

**6.9 "Production-environment safety treatment" is listed as one UI element among fifty.** It is a cross-cutting policy that every other element must implement, and it needs an owner, a policy file format for teams, and its own test suite. Colour alone, which is what most products ship, is not a treatment.

**6.10 Deferring the rendering technology while demanding this design is risky, and accessibility is the forgotten criterion.** The brief frames the choice as performance against convenience. The decisive factors as I see them: (a) latency and RDP/VNC framebuffers favour native; (b) dense forms, the remote editor, diff and the log viewer are far cheaper in a webview; (c) screen-reader support exists in xterm.js and browsers and, to my knowledge, is immature in GPUI, particularly off macOS, which also has less mature Windows and Linux back ends. I am not certain of the current state of (c) and it must be verified by a spike, not assumed. Recommendation: a two-week spike building the same three things in both stacks (terminal pane with identity strip and overlay; 10k-row virtualized tree with filter; session form with inheritance), measured against R9 and R10. Do not let the 10 ms number decide alone.

**6.11 The incident workspace is at risk of becoming a notes application.** What gives it value is automatic, trustworthy capture: timestamps, host identity, hashes, redaction. The MVP is bookmarks, the automatic timeline and export. A rich notes editor, attachments and collaboration should wait until people use the basics.

**6.12 "Optional local AI (off by default)" needs stronger wording.** Off by default is not enough for this audience. When off there must be no AI affordances in the chrome at all (no sparkle buttons, no upsell). When on, terminal content from production sessions is excluded unless enabled per folder, the user can see exactly what text would be sent to the model before it is, and nothing leaves the machine. Security engineers will audit this first.

**6.13 A caution on "replace and surpass MobaXterm Professional".** MobaXterm's users stay for its breadth on Windows despite the interface. The winning position is not more features with a nicer skin; it is the handful of things MobaXterm gets wrong that cause real damage or daily friction: wrong-host file browser, duplicate prompts, frozen sessions, tab chaos, weak search, no safety model. If the first release nails those on three platforms it has surpassed it where it matters.

---

## 7. Things the brief forgot

These have no element in the brief and are used daily by the stated audience. Each needs a spec in round 2.

1. **Session logging to disk.** Automatic, per session, with timestamps per line, file naming templates (`{host}_{date}_{time}.log`), rotation, an indicator in the identity strip, and a policy option to force it for production. For network and security engineers this is non-optional: it is the change record and often a compliance requirement. Unified search (2.36) and the incident workspace (2.37) both depend on it.
2. **Secrets and key management UI.** Where passwords live (OS keychain by default, optional app vault with master password, or never stored), an SSH key and certificate manager, agent status (system agent, 1Password/Bitwarden agents, hardware keys with touch prompts: "Touch your security key" must be an auth-card state), and a known-hosts manager (list, search, remove, pin, import).
3. **Keyword and syntax highlighting of terminal output.** MobaXterm's coloured `up`/`down`/`error`/IP addresses is one of the features its users mention first. Rule sets per vendor, user-editable, applied in the renderer as decorations with a strict performance budget, and off for alternate-screen applications.
4. **Session store format, sharing and sync.** Human-readable, diff-able files so teams can keep shared session folders in git; read-only managed folders; conflict behaviour. This also determines what "import" and "inheritance" mean.
5. **Session recording and replay** (asciicast-style) as distinct from logging, for incident evidence and training.
6. **Updates and trust**: update notifications that never interrupt, signed releases, an offline/air-gapped mode with no network calls of any kind unless a session makes them. Many of these users work on networks where a phone-home is a reportable event.
7. **Send special keys and terminal emulation settings**: Break, Ctrl+Alt+Del, function-key and keypad modes, backspace/delete mapping, terminal type string and answerback, character set per session. Old network gear depends on these.
8. **Printing and exporting scrollback** (text, HTML with colours), and "save output of last command to file".
9. **Policy file for teams**: an administrator-provided file that locks safety defaults (2.47), disables features (built-in servers, AI, password storage) and sets environment rules.
10. **Localisation and input methods**: IME composition in the terminal and in every text field, right-to-left text in chrome, and which languages ship.

---

## 8. Open questions for the implementer

1. Can the core guarantee one authenticated transport shared by shell, SFTP, forwards and monitoring channels across the chosen SSH library, including through jump hosts? The auth broker (2.24) and the Files panel (2.19) assume it.
2. Can overlays be composited above a terminal surface without resizing or re-rendering it in both technology candidates? The overlay-does-not-resize rule (1.3) depends on it.
3. What is the measured key-event-to-present latency of each candidate stack on the three platforms today, empty window, one terminal?
4. What does each candidate expose to screen readers for the terminal grid and for custom-drawn lists?
5. Is a per-pane 20 px strip acceptable to the team as a permanent cost? If there is pressure to make it hideable, I want that argument made against risk R1 data, not against taste.
6. Does the session store design support folder-level inheritance with per-field override markers, and linked (read-only) `~/.ssh/config`?
7. Is there appetite for "Run on N hosts" (6.8) as a tier-2 feature ahead of live broadcast?

End of DES-001, round 1.
