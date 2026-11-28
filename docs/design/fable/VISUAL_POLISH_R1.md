Review ID: DES-004
Author: Fable (claude-fable-5-2 subagent)
Date: 2026-11-27
Round: 1

# MyXterm — Visual polish direction, Round 1

**Basis and limits.** I have not seen the running app or a screenshot; this is written from the implementer's description of v0.2 and from DES-001/003. I did not re-read UI_SPEC v1.2, so where a size here differs from it, the spec wins unless this file says "change". Colour values are the DES-003 merged dark palette; no new contrast figures were computed for this review, and the terminal colour scheme in 4.5 is an unchecked proposal. "Looks 2027" is a judgement; section 6 gives a cheap way to test it.

**Diagnosis.** From the description, v0.2 reads as a dev tool for four reasons, in order of weight: there is no place that shows the user's hosts as *things* (only a tree of text); nothing has a shape except text (no icons, text glyphs for folders); every surface sits on one plane, so nothing looks placed; and the tab bar is a row of labels with no type, environment or state. None of this needs gradients, glow or motion to fix.

Contents

1. Hosts home screen
2. Icon set
3. Sidebar, tab bar, Files dock, status bar
4. Colour and typography accents
5. Top 10 changes by payoff per hour
6. How to check it worked

---

## 1. Hosts home screen

### 1.1 What it is

A tool tab named **Hosts**, pinned as the first tab, icon-only (the `hosts` icon), 40 px wide. It is the start screen when no workspace is restored, and it is always one key away: it is tab 1 (`Cmd+1 / Alt+1`), plus "Go to Hosts" in the box. It is not a terminal pane, so plain keys work in it.

It is a showcase of the same data as the Sessions tree, not a second inventory. Rules: no reachability pings or any network activity; open-state comes from existing events; "last connected" is bucketed text computed when the tab is shown, never ticking; the "All hosts" section is virtualized; the tab is built when first shown.

### 1.2 Structure

Top to bottom inside a centred column (max width 1120, side padding 24):

1. **Header row**, 56 px: title "Hosts" (20 px, weight 600) with the total count in tertiary text; the search field; view toggle; `New host` button (the only accent-filled control on the screen).
2. **Recent**: one row of cards, as many as fit (3 or 4), no wrapping. Hidden when there is no history.
3. **Favorites**: card grid. Hidden when empty.
4. **All hosts**: grouped by top-level folder, each group under a section header (folder icon, name, count, environment mix as plates: `PROD 6` `LAB 12`). Grid or list per the toggle. Groups are collapsible; collapsed state is remembered.

Page background is the terminal plane (`#101319`); cards sit on it one step lighter. That contrast is what makes them read as objects.

### 1.3 Wireframe, 1180×760 (rail 40, sidebar 260, content 880 → three columns of 264)

```
+----+--------------------------+-------------------------------------------------------------------------------+
|    |                          | [H] | zsh        | tester@lab-r1  x |  +                                      |  34
| Se | [ search  Filter hosts /]|-------------------------------------------------------------------------------|
| Op | LOCAL                  2 |  Hosts  128              [ search  Search hosts, or type user@host ] [#][=] [+ New host]
| Fi |   >_ zsh                 |                                                                               |
| Tu |   >_ pwsh                |  RECENT                                                                       |
| .. | SAVED                 96 |  +=====PROD=============+  +::::::LAB::::::::::::::+  +------------------------+
|    | v [] DC-East             |  | [fw]  fw-edge-01   o2 |  | [sw]  lab-r1          |  | [sv]  build-07         |
|    |     fw-edge-01     PROD o|  |       admin@10.20.0.1 |  |       tester@lab-r1   |  |       ci@build-07      |
|    |     core-sw-2      STG   |  | PROD  core      2h ago|  | LAB   bgp      today  |  | ci           3d ago    |
|    | > [] DC-West             |  +-----------------------+  +-----------------------+  +------------------------+
|    | > [] Lab            LAB  |                                                                               |
|    | ~/.ssh/config         30 |  FAVORITES                                                                    |
|    |     build-07             |  +=====PROD=============+  +//////STG//////////////+  +::::::LAB::::::::::::::+
|    |     ...                  |  | [db]  db03            |  | [sw]  core-sw-2       |  | [sv]  lab-jump        |
|    |                          |  |       ops@db03        |  |       ops@core-sw-2   |  |       me@lab-jump     |
|    |                          |  | PROD  pg    yesterday |  | STG   core    5d ago  |  | LAB          1w ago   |
|    |                          |  +-----------------------+  +-----------------------+  +------------------------+
|    |                          |                                                                               |
| St | 128 hosts              + |  v [] DC-EAST  42   PROD 6  STG 4                                             |
+----+--------------------------+  +-----------------------+  +-----------------------+  +------------------------+
| local  zsh  132x41                                             [Cmd K] Go to   [Cmd D] Split   [Cmd Shift L] Files |  24
+---------------------------------------------------------------------------------------------------------------+
```

`[H]` is the pinned Hosts tab. `[#][=]` is the grid/list toggle. `o2` is the open-state dot with tab count. The card's top edge is the environment band: `=====` solid (production), `/////` hatched (staging), `:::::` dotted (lab), plain border when unclassified.

### 1.4 Wireframe, 1440×900 (content 1140 → four columns of 261)

```
+----+--------------------------+----------------------------------------------------------------------------------------------------+
|    |                          | [H] | zsh        | tester@lab-r1  x | admin@fw-edge-01 | +                                         |
| Se | [ search  Filter hosts /]|----------------------------------------------------------------------------------------------------|
| Op | LOCAL                  2 |   Hosts  128                    [ search  Search hosts, or type user@host        ] [#][=] [+ New host]
| Fi |   >_ zsh                 |                                                                                                    |
| Tu |   >_ pwsh                |   RECENT                                                                                           |
| Sn | SAVED                 96 |   +====PROD============+  +:::::LAB::::::::::::+  +--------------------+  +////STG/////////////+   |
| To | v [] DC-East             |   | [fw] fw-edge-01 o2 |  | [sw] lab-r1        |  | [sv] build-07      |  | [sw] core-sw-2     |   |
| In |     fw-edge-01     PROD o|   |      admin@10.20.. |  |      tester@lab-r1 |  |      ci@build-07   |  |      ops@core-sw-2 |   |
|    |     fw-edge-02     PROD  |   | PROD core   2h ago |  | LAB  bgp    today  |  | ci        3d ago   |  | STG  core   5d ago  |   |
|    |     core-sw-2      STG   |   +--------------------+  +--------------------+  +--------------------+  +--------------------+   |
|    | > [] DC-West             |                                                                                                    |
|    | > [] Lab            LAB  |   FAVORITES                                                                                        |
|    | ~/.ssh/config         30 |   (two rows of four cards)                                                                         |
|    |     build-07             |                                                                                                    |
|    |     ...                  |   v [] DC-EAST  42   PROD 6  STG 4                                                                 |
|    |                          |   (grid, four per row, virtualized)                                                                |
|    |                          |   > [] DC-WEST  38   PROD 9                                                                        |
|    |                          |   > [] LAB      18   LAB 18                                                                        |
| St | 128 hosts              + |                                                                                                    |
+----+--------------------------+----------------------------------------------------------------------------------------------------+
| local  zsh  146x44                                                              [Cmd K] Go to   [Cmd D] Split   [Cmd Shift L] Files  |
+------------------------------------------------------------------------------------------------------------------------------------+
```

Column rule: columns = floor((content width + 16) / (248 + 16)); card width stretches to fill, between 248 and 300. Gap 16. Section spacing 28 above a header, 12 below.

### 1.5 Card anatomy

Size: width 248–300, height **92** (Comfortable) / 80 (Compact). Radius 6. Background `#191E26`, 1 px border `#2B333F`.

```
+======================= band, 3 px, full width, pattern by environment =========+
| 12                                                                          12 |
|  +------+   fw-edge-01                                          o 2            |   name 13 px / 600, primary
|  | tile |   admin@10.20.0.1  › via bastion01                                   |   12 px mono, secondary; hop in tertiary
|  +------+                                                                      |
|  [PROD] [core] [+2]                                              2h ago        |   plates 16 px high; time 11–12 px tertiary
+--------------------------------------------------------------------------------+
```

- **Band**: 3 px strip across the top edge, inside the border radius. Solid, hatched or dotted in the environment colour. No band and an ordinary border for unclassified hosts. This is the element to make bolder (4.2).
- **Tile**: 40×40, radius 6, background `#272E39`, a 20 px **kind icon** in secondary text colour. Kind is one of: server, network device, firewall, database, container, desktop, serial, local shell. It defaults from the protocol and can be set per session or folder. I recommend kind icons over initials: with names like `fw-edge-01`…`fw-edge-40`, initials are identical on every card, and vendor or OS logos are ruled out. The kind icons are what give the grid Termius-like variety without logos.
- **Name**: one line, truncated with an ellipsis in the middle for long names so the numeric suffix stays visible (`fw-edge-…-01`).
- **Address line**: `user@host` in the terminal font. If the session has jump hosts, append `› via bastion01` (or `› via 2`) in tertiary.
- **Plates row**: environment plate first (filled), then up to two tag plates (outlined), then `+n`. Right-aligned: last connected, bucketed (`now`, `2h ago`, `yesterday`, `5d ago`, `never`).
- **Open state**: top right. A 6 px filled dot in the success colour plus the tab count when more than one. Nothing when not open. No "online/offline" indicator: the app does not know and must not pretend.

States:

| State | Treatment |
|---|---|
| Rest | as above |
| Hover | background `#202630`, border `#3A4452`; three 24 px icon buttons appear over the right end of the plates row, replacing the time: Open in split, Files, Edit |
| Keyboard focus | 2 px accent focus ring, 1 px offset; the same three buttons shown |
| Pressed | background `#272E39` |
| Open | dot and count; `Enter` focuses the existing tab instead of opening a duplicate |
| Selected (multi-select) | background `bg.selected`, accent border |
| Dragging | card at 60 % opacity follows the pointer; drop targets (folders, panes) outline in accent |
| Production | band only; no tint on the card body |

Interaction: click or `Enter` connects (or focuses the open tab). `Cmd+Enter / Ctrl+Enter` opens in a split of the last focused pane. `Space` opens the details popover. `F2` renames, `Cmd+I / Ctrl+I` edits, `S` toggles favorite. Arrow keys move through the grid; `Home`/`End` jump. Context menu has everything, including the non-drag "Move to folder…".

### 1.6 Search

- Placement: header row, centre, 360–520 px wide, 32 px high, search icon at left, a keycap plate `/` at right.
- Typing anywhere on the Hosts tab goes to the field (the tab is not a terminal). `/` and `Cmd+F / Ctrl+F` focus it explicitly.
- Same engine and tokens as the Sessions filter (`env:prod`, `tag:core`, free text). While a query is present, Recent and Favorites collapse and the page shows one flat, ranked result grid with the folder path as a third tertiary line on each card.
- `Enter` connects the first result; `Down` moves into the grid. If the text parses as `user@host` and matches nothing, the first card is a dashed-border "Connect to `user@host`" card, with the paste-to-connect interpretation shown under the field.
- `Esc` clears the query; a second `Esc` returns focus to the last terminal.

### 1.7 Grid and list

The toggle applies to **All hosts** only; Recent and Favorites are always cards. List view is a table with 28 px rows (24 Compact): kind icon 16, name, `user@host` (mono), environment plate, tags, folder path, last connected, open state; sortable headers in 11 px uppercase tertiary. The choice is remembered per workspace. Default: grid up to 200 hosts, list above that, until the user chooses.

### 1.8 First-run empty state

Shown when the store has no saved sessions. Centred column, 584 px wide, vertically at about 40 % of the height.

```
                              MyXterm
              Your hosts will live here. Nothing leaves this machine.

   +----------------------------------+   +----------------------------------+
   | [import]  Import from MobaXterm  |   | [import]  Import ~/.ssh/config   |
   |           412 sessions found     |   |           30 hosts found         |
   +----------------------------------+   +----------------------------------+
   +----------------------------------+   +----------------------------------+
   | [plus]    New SSH host           |   | [terminal] Local terminal        |
   |           Enter host and user    |   |           zsh                    |
   +----------------------------------+   +----------------------------------+

              or press  [Cmd K]  and type  user@host
```

- Four action tiles, 284×72, gap 16, radius 6, same surface as cards. 24 px icon, title 14 px / 600, one line of secondary text.
- A source that was detected locally shows its count and gets an accent border and keyboard focus (so `Enter` starts the import). Undetected sources read "Choose a file…".
- "MyXterm" is 20 px / 600 text. No illustration, no logo art.
- While this is showing, the Sessions sidebar's own empty state shrinks to one line ("Add hosts from the Hosts tab") so the same four buttons are not on screen twice.
- After an import the page fills in place and focus lands in the search field.

---

## 2. Icon set

### 2.1 Drawing rules

- 24×24 grid, 1.5 px stroke, round caps and joins, no fill except where "filled" is stated. Keep 2 px of clear margin (draw within 3…21) unless stated.
- Single colour. Default tint is secondary text; primary text on hover and selection; accent only for the selected rail item.
- **Two weights from the same paths.** At 20–24 px display, use stroke 1.5. At 16 px display, a 1.5 stroke scales to 1 px and looks thin on non-Retina screens: export a second variant with stroke 2 in the same 24 viewBox (1.33 px at 16). I am assuming the renderer honours stroke attributes when it rasterises the SVG; if it only fills paths, outline the strokes at export.
- Coordinates below are `x,y`. "Rect a..b × c..d rN" is a rounded rectangle from x=a to b and y=c to d with corner radius N.

### 2.2 Core set (needed for v0.2 polish)

| # | Name | Drawing (24 grid) | Used in |
|---|---|---|---|
| 1 | `hosts` | Four rounded squares: rects 4..10 × 4..10, 14..20 × 4..10, 4..10 × 14..20, 14..20 × 14..20, all r1.5 | Pinned Hosts tab; grid side of the view toggle |
| 2 | `server` | Rects 3..21 × 4..10 and 3..21 × 14..20, r2; filled dots r1 at 7,7 and 7,17 | Kind tile; Sessions rail item; Files binding header |
| 3 | `terminal` | Rect 3..21 × 5..19 r2; polyline 7,10 → 10,12.5 → 7,15; line 12,15 → 16,15 | Local-shell rows and tabs; SSH tabs with no kind set; "Local terminal" tile |
| 4 | `network` | Rect 3..21 × 9..17 r2; three short lines 7,12→7,14, 10.5,12→10.5,14, 14,12→14,14; filled dot r1 at 17.5,13 | Kind tile and tab icon for switches and routers |
| 5 | `firewall` | Rect 4..20 × 5..19 r1.5; horizontal lines at y=9.7 and y=14.3 from x=4 to 20; verticals 12,5→12,9.7; 8,9.7→8,14.3; 16,9.7→16,14.3; 12,14.3→12,19 | Kind tile and tab icon |
| 6 | `database` | Ellipse centre 12,6.5 rx7 ry2.5; lines 5,6.5→5,17.5 and 19,6.5→19,17.5; lower half-ellipse from 5,17.5 to 19,17.5 (ry2.5, bulging down); same half-ellipse at y=12 | Kind tile and tab icon |
| 7 | `desktop` | Rect 3..21 × 4..16 r2; line 12,16→12,20; line 8,20→16,20 | RDP/VNC sessions (kept at import) |
| 8 | `serial` | Closed path 4,8 → 20,8 → 18,16 → 6,16, corners rounded 1.5; filled dots r0.9 at 8.5,10.8; 12,10.8; 15.5,10.8; 10.25,13.4; 13.75,13.4 | Serial sessions and tabs |
| 9 | `folder` | Path: M3 18V6a1.5 1.5 0 0 1 1.5-1.5H9l2.5 2.5h8A1.5 1.5 0 0 1 21 8.5V18a1.5 1.5 0 0 1-1.5 1.5h-15A1.5 1.5 0 0 1 3 18Z | Tree folders; Files rows; Files rail item; section headers on Hosts |
| 10 | `file` | Path M6 3.5h8l4 4v13H6Z (corners r1.5 except the fold); polyline 14,3.5 → 14,7.5 → 18,7.5 | Files rows |
| 11 | `chevron-right` | Polyline 9,6 → 15,12 → 9,18 | Collapsed disclosure; breadcrumb separator; hop-chain separator in chrome |
| 12 | `chevron-down` | Polyline 6,9 → 12,15 → 18,9 | Expanded disclosure; dropdown affordance |
| 13 | `search` | Circle centre 10.5,10.5 r6; line 15,15 → 20,20 | Filter and search fields; the box |
| 14 | `plus` | Lines 12,5→12,19 and 5,12→19,12 | New tab; New host; section-header add |
| 15 | `close` | Lines 7,7→17,17 and 17,7→7,17 | Tab close; chip remove; overlay close |
| 16 | `star` | Polygon 12,3.5 14.6,9 20.5,9.8 16.2,13.9 17.3,19.8 12,17 6.7,19.8 7.8,13.9 3.5,9.8 9.4,9. Outline; a filled copy for "is favorite" | Favorites header; card and row favorite toggle |
| 17 | `clock` | Circle centre 12,12 r8.5; polyline 12,7.5 → 12,12 → 15,14 | Recent header |
| 18 | `import` | Tray: M4 14v4.5A1.5 1.5 0 0 0 5.5 20h13a1.5 1.5 0 0 0 1.5-1.5V14; line 12,4→12,14.5; polyline 8,10.5 → 12,14.5 → 16,10.5 | Import tiles and menu items |
| 19 | `disconnected` | Plug: rect 8..16 × 9..15 r1.5; prongs 10,5→10,9 and 14,5→14,9; cord 12,15→12,19; slash 4,20→20,4 | Tab and strip state |
| 20 | `lock` | Rect 5..19 × 11..20 r2; shackle M8 11V8a4 4 0 0 1 8 0v3 | Input-locked chip; read-only linked folders |
| 21 | `more` | Filled dots r1.3 at 6,12; 12,12; 18,12 | Overflow menus |
| 22 | `list` | Lines 9,7→20,7; 9,12→20,12; 9,17→20,17; filled dots r1 at 5,7; 5,12; 5,17 | List side of the view toggle |

### 2.3 Second batch (draw when the feature's UI lands)

| # | Name | Drawing | Used in |
|---|---|---|---|
| 23 | `status-ok` | Circle centre 12,12 r8.5; polyline 8,12.2 → 11,15 → 16,9.5 | Completed transfers, diagnostics steps |
| 24 | `status-warn` | Triangle 12,4 → 21,19.5 → 3,19.5, corners r1.5; line 12,10→12,14; filled dot r1 at 12,16.8 | Degraded state |
| 25 | `status-error` | Octagon 8.5,3.5 15.5,3.5 20.5,8.5 20.5,15.5 15.5,20.5 8.5,20.5 3.5,15.5 3.5,8.5; lines 9,9→15,15 and 15,9→9,15 | Errors |
| 26 | `key` | Circle centre 8,15.5 r4; line 11,12.5 → 20,3.5; teeth 16.5,7→19,9.5 and 14,9.5→16,11.5 | Sign-in needed; keys manager |
| 27 | `tunnel` | Circles centre 5,12 r2 and 19,12 r2; line 7,12→17,12; polyline 13.5,9 → 16.5,12 → 13.5,15 | Tunnels rail item; strip tunnel count |
| 28 | `broadcast` | Filled dot r1.5 at 12,12; arcs M8.5 8.5a5 5 0 0 0 0 7 and M15.5 8.5a5 5 0 0 1 0 7; outer arcs M6 6a8.5 8.5 0 0 0 0 12 and M18 6a8.5 8.5 0 0 1 0 12 | Broadcast chips |
| 29 | `arrow-up` / `arrow-down` | Line 12,19→12,5; polyline 6.5,10.5 → 12,5 → 17.5,10.5 (mirror vertically for down) | Upload, download, transfer rows |
| 30 | `split` | Rect 3..21 × 4..20 r2; line 12,4→12,20 | Open-in-split action |
| 31 | `edit` | Pencil: line 5,19 → 6,15 → 16,5 → 19,8 → 9,18 → 5,19 (closed, round joins); line 14,7→17,10 | Edit action on cards and rows |
| 32 | `settings` | Three sliders: segments 4,7→7,7 and 11,7→20,7 with circle centre 9,7 r2; 4,12→13,12 and 17,12→20,12 with circle 15,12 r2; 4,17→6,17 and 10,17→20,17 with circle 8,17 r2 | Settings rail item (sliders, because a gear is hard to draw well by hand) |
| 33 | `container` | Hexagon 12,3 20,7.5 20,16.5 12,21 4,16.5 4,7.5; lines 4,7.5→12,12→20,7.5 and 12,12→12,21 | Kind tile |
| 34 | `refresh` | Arc M19 12a7 7 0 1 1-2.1-5; polyline 17,3 → 17,7 → 13,7 | Files toolbar |

Check every icon at 16 px in greyscale next to its neighbours before using it; `server`, `network` and `firewall` must be distinguishable at that size or the kind tiles add noise instead of meaning.

---

## 3. Sidebar, tab bar, Files dock, status bar

Sizes are Comfortable; Compact values in brackets.

### 3.1 Sessions sidebar

- **Filter field**: 12 px from the top and sides. Height 28 [24], radius 4, background `#151920` (one step darker than the sidebar, so it reads as inset), 1 px border `#3A4452`, on focus 1 px accent border plus the focus ring. `search` icon 16 at 8 px from the left; placeholder "Filter hosts"; keycap plate `/` at the right, hidden while typing, replaced by a `close` button when there is text.
- **Section headers** (LOCAL, SAVED, `~/.ssh/config`): height 28, 16 px above the first one, 12 px above later ones. Text 11 px, weight 600, uppercase, letter-spacing +0.06 em, tertiary colour. Count right-aligned in tertiary, tabular numerals. On hover the count is replaced by a `plus` button (24 hit area). The linked-config section shows the `lock` icon after its name. Windows uses 12 px here per the 12 px floor.
- **Rows**: height 28 [24]. Left to right: indent 12 per level → disclosure chevron 12 (folders only; empty space otherwise) → 4 → icon 16 → 8 → name (13 [12] px, primary) → 8 → `user@host` in terminal font 12 px, tertiary, shown only if at least 80 px remain, truncated → flexible space → environment plate → 6 → open dot → 8.
  - Change from v0.2: one line per row. The two-line row doubles the tree's height and is the main reason it looks like a text dump. The address moves to the right of the name in tertiary; the full detail is in the popover on `Space`.
  - Folder rows: `chevron-right`/`chevron-down` plus `folder` icon, name in primary, child count in tertiary at the right, inherited environment plate in its muted form.
  - Session rows: kind icon (or `terminal`), no chevron.
- **Environment plate in the tree**: outlined, not filled: 16 px high, radius 2, 1 px border in the environment colour, text 10–11 px / 600 uppercase in the environment's text variant (`#FF6B70` for PROD). Filled plates are reserved for the identity strip, cards, tabs' strips and confirmations; three hundred filled red chips in a tree would be noise.
- **States**: hover → background `#272E39`. Selected → background `bg.selected` plus a 2 px accent bar at the row's left edge, name weight 600. Selected while the sidebar is unfocused → `#272E39` with no bar. Keyboard focus → 2 px inset accent ring. Open → 6 px success-colour dot at the right, with a count when over one. Disconnected-but-open → the `disconnected` icon at 14 px in place of the dot.
- **Footer**: 28 px, top border, "128 hosts" in tertiary, `plus` button at the right.
- Remove every text glyph (`▾`, `▸`, `·`).

### 3.2 Tab bar

- **Bar**: height 34 [30], background `#151920`, 1 px bottom border `#2B333F`.
- **Tab**: width 160, shrinking to 96. Anatomy: environment strip 3 px, full height, at the left edge (solid / hatched / dotted; absent when unclassified) → 8 → type icon 16 → 6 → title 13 [12] px, truncated at the end → flexible space → slot 16 → 6.
  - **Type icon**: the session's kind icon, or `terminal` for local shells. This is how tabs show type.
  - **Environment**: the strip and nothing else. No tint, no coloured text.
  - **Slot** (one 16 px position at the right): shows the state glyph by the DES-001 priority (sign-in `key`, `disconnected`, error, bell, broadcast, unread dot, none). On hover of any tab, and always on the active tab, the slot shows the `close` button instead.
  - **Title**: drop the numeric prefix ("1 zsh" → "zsh"). The session name, or `user@host`.
- **States**:

| State | Background | Text | Extra |
|---|---|---|---|
| Inactive | bar colour | secondary | 1 px separator `#2B333F` between adjacent inactive tabs, inset 8 px top and bottom |
| Hover | `#191E26` | primary | close button in slot |
| Active | `#101319` (the terminal plane) | primary, weight 600 | no bottom border, so the tab joins the pane beneath it; 2 px accent line along the top edge while the window is focused |
| Active, window unfocused | `#101319` | secondary | no accent line |
| Disconnected | as above | tertiary | `disconnected` glyph |
| Unread | as inactive | primary | 6 px accent dot |
| Dragging | follows pointer at 80 % opacity | | neighbours may slide (DES-003 C4) |

- **Close behaviour**: the close button has a 20×20 hit area inside the tab; middle-click on the tab closes; `Cmd+W / Ctrl+Shift+W` closes the active pane. After a close by pointer, the remaining tabs keep their widths until the pointer leaves the bar, then relayout in one frame, so the next close button lands under the pointer. Closing rules for production and running processes are unchanged.
- **Pinned Hosts tab**: 40 px wide, icon only, no close button, not draggable.
- **New-tab button**: `plus`, 28×28, radius 4, 4 px after the last tab; hover background `#272E39`. Right-click or the adjacent `chevron-down` (16×28) opens the profile list.

### 3.3 Files dock

- **Binding header**: height 36, background `#191E26`, bottom border. `server` icon 16 → host name in terminal font 13 px primary → environment plate (filled) → confidence text in tertiary ("verified") → flexible space → `more`. This header is the dock's identity strip and should look like one: same plate, same font.
- **Path row**: height 28. Breadcrumb segments in 12 px mono, separated by a 12 px `chevron-right` in tertiary (replacing "/" text). Each segment has a hover background (radius 3, 4 px horizontal padding); the last segment is primary and weight 600, earlier ones secondary. `Cmd+L / Ctrl+L` turns the row into a text field.
- **Toolbar**: on the same row at the right when width allows, else its own 28 px row: up (`arrow-up`), `refresh`, new folder (`folder` with `plus` in the menu label), upload, `more`. Icon 16 in a 24×24 hit area, radius 4, hover `#272E39`.
- **Column header**: height 24, 11 px uppercase tertiary (12 on Windows), 1 px bottom border. Columns: Name (flex), Size (72, right-aligned), Modified (112).
- **Rows**: height 26 [24]. 12 → icon 16 (`folder` in secondary, `file` in tertiary) → 8 → name 13 [12] px primary → Size in terminal font 12 px secondary, right-aligned, tabular (`4.2 MB`; folders show nothing) → Modified in 12 px tertiary. Hidden files: name in tertiary. Symlinks: name followed by ` → target` in tertiary.
- **States**: hover `#272E39`; selected `bg.selected`; focus ring inset; drop target = 1 px dashed accent outline inset on the folder row or the whole list; stale listing = whole list at 60 % opacity with "refreshing…" in the path row.
- **Footer**: 24 px, tertiary: "42 items · 3 selected, 18 MB".
- Remove the `▸` and `·` glyphs.

### 3.4 Status bar

- Height 24, background `#151920`, 1 px top border, text 12 px secondary. Segment padding 8 px; segments separated by spacing only, no dividers.
- **Left**: environment plate (filled, 16 px) → host in terminal font → protocol → round-trip time → grid size. For a local pane: "local", shell name, grid size.
- **Right**: application indicators as 14 px icons with counts, then at most three **key hints**.
- **Key hints as keycap plates**: each key in its own plate: height 16, min width 16, radius 3, 1 px border `#3A4452`, background `#191E26`, terminal font 11 px, secondary text; the label after it in tertiary ("Go to"). Example: `[⌘][K] Go to   [⌘][D] Split`. Use the same plate component in the first-run screen, the filter field's `/`, empty states and the box. A setting hides the hints. This one component, repeated, does a lot of the "Raycast/Linear" work.

---

## 4. Colour and typography accents

### 4.1 Use the planes

The palette already has five background steps; v0.2 by description uses one. Assign them strictly and the interface gains depth with no shadows:

| Plane | Value | Surfaces |
|---|---|---|
| Deepest | `#101319` | terminal; Hosts page background; active tab |
| Chrome | `#151920` | title row, tab bar, rail, status bar; inset fields inside the sidebar |
| Side | `#191E26` | sidebar, docks; cards and action tiles at rest |
| Raised | `#202630` | popovers, the box, sheets; card hover |
| Hover | `#272E39` | row hover; kind tile background; pressed card |

Every boundary between two planes also gets a 1 px `#2B333F` line. The one shadow style stays reserved for floating overlays.

### 4.2 The signature element: make the band bolder

The environment band is the thing no competitor has. Today it exists only on panes. Put it in four places, always with the same three patterns: the 3 px band under the identity strip (exists), the 3 px strip on the left edge of tabs, the 3 px top edge of host cards, and a 3 px left edge on the Files binding header. Draw hatch and dots as a device-pixel-aligned tile (6×3 px) so they stay crisp. With the Hosts grid showing a dozen cards, the bands become the visual identity of the product in every screenshot.

Second: one **plate** component for every tag (`PROD`, `LAB`, `LOG`, `LOCKED`, `SSH`): height 16, radius 2, 10–11 px / 600 uppercase, +0.04 em tracking; filled variant (dark text on the role colour) and outlined variant. v0.2's chips should all become this.

Third: **hop chains** in one form everywhere: terminal font, hops separated by `chevron-right` at 12 px in tertiary, all hops secondary except the last, which is primary and weight 600.

### 4.3 Accent discipline

Accent (`#8DAAFF`) appears only on: keyboard focus rings, the selection bar and selected background tint, the active tab's top line, unread dots, links, and at most one filled button per view (`New host` on Hosts, `Connect` in the session form). Icons are never accent-coloured except the selected rail item. Scarcity is what makes it read as premium.

### 4.4 Typography

- Two weights only: 400 and 600. Use 600 for the active tab, selected row, card names, the last breadcrumb, the last hop.
- Three text colours with fixed jobs: primary = names and anything actionable; secondary = facts (addresses, sizes, protocol); tertiary = metadata (counts, times, headers).
- Facts are always in the terminal font: hosts, addresses, ports, paths, sizes, fingerprints, key hints.
- Section headers are small uppercase with tracking; nothing else is uppercase except plates.
- Tabular numerals wherever numbers align or change.
- One large size on the whole Hosts page: the 20 px title. Everything else 11–14 px.

### 4.5 The terminal itself

Most of any screenshot is terminal, so its defaults matter as much as the chrome.

- Inner padding: 8 px horizontal, 6 px vertical (change from the 4 px in DES-001; costs at most one column).
- Ship a default colour scheme drawn from the UI palette so the terminal and chrome look like one product. Proposal, **not contrast-checked**: background `#101319`, foreground `#E5E9F0`, cursor `#8DAAFF`, selection `#2A3550`; normal black `#272E39`, red `#F07878`, green `#5DD3A1`, yellow `#F0BC69`, blue `#8DAAFF`, magenta `#C9A0FF`, cyan `#66C2BA`, white `#AAB4C3`; bright variants about 10 % lighter, bright black `#7D899B`. Run it through the minimum-contrast check before shipping.

### 4.6 What not to add

No card shadows, no gradient tiles, no coloured folder icons, no avatar-style initials in colour, no per-group background tints, no animated counters, no online/offline dots. Each would look modern in a mock-up and would break a rule already agreed (colour reserved for environment and status; no network calls; stillness).

---

## 5. Top 10 changes by payoff per hour

Ordered by my estimate of visible effect divided by build time. Estimates are guesses.

1. **Core icons (2.2) in sidebar rows, tabs and Files rows**, replacing every text glyph. The largest single change in first impression.
2. **Tab bar restyle (3.2)**: active tab on the terminal plane with an accent top line, type icon, environment strip, close in the slot, numbers removed.
3. **Assign the five planes (4.1)** with 1 px boundaries. Almost no code beyond tokens.
4. **One plate component and the band in four places (4.2).**
5. **Sidebar rows (3.1)**: single-line rows, uppercase section headers with counts, selection bar, inset filter field with icon.
6. **Hosts home tab with cards (1.2–1.6)**: the biggest effect overall and the most work; it is what makes the app read as a connections manager.
7. **First-run empty state (1.8)**: small, and it is the first thing a new user and every reviewer sees.
8. **Keycap plates (3.4)** in the status bar, filter field, empty state and box.
9. **Files dock (3.3)**: binding header as an identity strip, chevron breadcrumbs, aligned mono size column.
10. **Terminal defaults (4.5) and a demo-data mode.** The default scheme and padding improve every screenshot. A built-in fake inventory (invented host names, three environments, a jump chain) lets the owner take screenshots and lets visual regression run without real host names; that problem already blocked a screenshot for this review.

## 6. How to check it worked

- **Five-second test.** Show the Hosts tab with demo data for five seconds to five people who manage servers, then ask what the product is for and what the coloured bands mean. Target: all five say some form of "managing connections to servers"; at least four connect the band to environment.
- **Side-by-side.** The same demo inventory in MyXterm and in the comparison product's hosts view, shown to the owner and three engineers: which looks more current, and which would you trust on a production firewall. The second question is the one MyXterm should win.
- **Greyscale and 16 px check** of every icon and every state (section 2.3 note).
- **Regression guard.** After the polish, re-run the latency and idle measurements with the Hosts tab open and with 10,000 demo hosts: zero frames when idle, no change in input-to-present.

End of DES-004, round 1.
