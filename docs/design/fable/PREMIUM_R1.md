Review ID: DES-007
Author: Fable (claude-fable-5-2 subagent)
Date: 2026-11-28
Round: 1

# MyXterm — "Premium" redesign spec, Round 1

**Basis and limits.** Read: `CLAUDE.md`, `UI_SPEC.md` v1.2, DES-006 and its response, my own DES-004
(`VISUAL_POLISH_R1.md` §3–5), all nine screenshots in `docs/design/screens/2026-11-28/`, `theme.rs` in full, and
in `workspace.rs` the sidebar, `session_row`, tab-bar styles, `host_card`, `button`, `plate`, `keycap`, `band`,
`focusable`, the banner block, `open_palette`/`palette_key`; in `session_editor.rs` `field`, `checkbox`, `chip`,
`save`. I skimmed, not read, `command_bar.rs`, `files_panel.rs`, `terminal_view.rs` and the three tool views.
I did not build or run anything. The screenshots are 0.7-scale JPEGs, so sub-pixel judgements (stroke weight,
hairlines) are estimates. **Contrast numbers below were computed** with the same WCAG formula as the test in
`theme.rs`, in a throw-away script; they are not yet in the repo's test. I have not seen the command palette.
Per the coordinator: brief item (a) is already fixed (nothing is selected until the user types or presses an
arrow; I confirmed that in `open_palette`), and item (b) was not an app bug. Both are dropped from the ranking.

## 1. Verdict

The owner is right, and part of this is my doing. The structure is sound (sidebar, command bar, tabs, cards,
identity strips, safety). The **finish** is what reads as cheap, and three rules I wrote in DES-004 caused a good
share of it: "outlined plates in lists", "the band in four places", and "no shadows, radius 4". Applied to a real
screen they produce a page made of thin coloured outlines. I withdraw those three (§2.5 lists the spec
amendments).

Why it looks cheap, largest first:

| # | Reason | Where to see it |
|---|---|---|
| 1 | **Everything is an outline.** Buttons, chips, type tiles, keycaps, cards, plates and fields all carry a 1 px border, most in the bright 3:1 grey (`SEPARATOR_STRONG`). The contrast rule for *inputs* was applied to every control. Premium apps separate with fill and space; a border is the exception. | 01 header (search, toggle, Local, Import all boxed); 02 seven type tiles + chips; 06 tool chips |
| 2 | **Colour noise from environment marking.** One host shows its environment three times on a card (top band + plate + group-header plate) and the sidebar adds a fourth. 14 hosts → about 40 red/amber/teal marks. When everything shouts PROD, nothing does. The dashed and dotted card tops look like broken borders. | 01, 08 |
| 3 | **The planes don't separate.** Dark steps are ~1.5 % luminance apart and all blue-slate; sidebar, page, cards and chrome merge into one navy field. Light is grey-on-grey-on-white with no temperature. No elevation anywhere except `shadow_lg` on overlays. | 01 vs 08 |
| 4 | **The primary action is a pale lavender button with black text.** It is the most visible element on every page and it looks like a disabled state. The orange banner beside it is the second most visible. | 01, 04, 05 "New …" |
| 5 | **A full-width amber (light: brown) bar for an informational sentence.** Every notice uses the `WARN` fill, whatever its severity. | all; worst in 08/09 |
| 6 | **Typography has no hierarchy and too much Menlo.** 13 px regular everywhere, one 20 px title, uppercase used for section labels, group names *and* plates; `user@host` in Menlo on every row, truncated to "me@192…", "admi…". | 01 sidebar; 02 "BASIC SETTINGS" |
| 7 | **Icon soup, thin strokes.** 24-grid 1.5 px icons drawn at 16 px give ~1 px strokes. The same "server" glyph repeats 14 times in the sidebar and again in a grey 40 px tile on every card. The icon tile is the most generic element on the page. | 01 |
| 8 | **Empty pages are top-heavy and unfinished.** A lone icon hangs left of the page title; the empty state sits right under the header with no action; the Files dock spends 380 px to say it has nothing to show. | 04, 05, 06, 09 |

## 2. Design language

**One sentence:** quiet neutral planes, fills instead of outlines, one saturated accent, environment colour in
exactly one place per object, and loud colour only where a keystroke can hurt.

### 2.1 Planes (what sits where)

| Plane | Role | Used for | Separated from neighbours by |
|---|---|---|---|
| P0 | `TERMINAL` | terminal, page background of Hosts and tool tabs | — |
| P1 | `APP` | command bar, tab bar, status bar; **inset** fill of fields and segmented tracks | 1 px `SEPARATOR` where it meets P0 |
| P2 | `SURFACE` | sidebar, Files dock, cards at rest, info banner | 1 px `SEPARATOR` (docks); 1 px `BORDER` (cards) |
| P3 | `RAISED` | menus, palette, sheets, toasts, active tab, card hover | 1 px `BORDER` + shadow |
| — | `HOVER` | row/button hover, pressed, keycap fill | fill only |
| — | `SELECTED` | selected row, checked toolbar toggle | fill only |

Rules: **(1)** a control that is not a text input or checkbox has **no border** unless it sits on its own fill
colour; then it gets `BORDER` (subtle, ~1.4:1), never the 3:1 grey. **(2)** Text inputs and checkboxes keep the
3:1 `CONTROL_BORDER` (the existing contrast test stays as is). **(3)** Shadows only on things that float (P3)
and, in Light only, a hairline shadow on cards. **(4)** No gradients, glow or translucency (UI_SPEC §17 stands).

### 2.2 Radius, spacing, elevation, density

| Scale | Values |
|---|---|
| Radius | 0 panes/strips · **4** plates, keycaps, checkbox · **6** buttons, fields, rows, tabs, menu items · **8** cards, menus, popovers, segmented track · **12** sheets, palette |
| Spacing | 4 · 8 · 12 · 16 · 24 · 32. Sidebar gutter 8 (rows inset 6). Page gutter 24. Card padding 12 × 14. Sheet padding 20. Gap between cards 12. Gap between form rows 12, between form sections 20. |
| Elevation | **e1** (Light cards only) `0 1 2 rgba(0,0,0,.05)` · **e2** menus/popovers/toasts: `0 6 20 rgba(0,0,0,.40)` Dark, `0 6 20 rgba(20,18,12,.14)` Light · **e3** sheets/palette: `0 20 56 rgba(0,0,0,.55)` Dark, `0 20 56 rgba(20,18,12,.22)` Light. HC: no shadows, 2 px `CONTROL_BORDER` instead. |
| Scrim | under sheets and the palette: black at 45 % (Dark/HC), `#1B1A18` at 22 % (Light). Today's dimming is too weak: in 02 the page behind competes with the sheet. |
| Density | Comfortable row/control 28, buttons 28 (32 for the one primary action on a page header), fields 30, tab bar and command bar **36** (was 34; one-time change, both rows equal). Targets stay ≥ 24. |

### 2.3 Environment marking: one mark per object

| Object | Mark | Not shown |
|---|---|---|
| Pane (identity strip) | **filled** plate + 3 px patterned band under the strip. Unchanged. This is the safety surface. | — |
| Tab | 3 px band, left edge, patterned; PROD also gets a tinted `PROD` plate | tint, coloured title |
| Sidebar row | **tinted** plate at the right | band, coloured icon |
| Host card | **tinted** plate on the name line + 3 px **solid** left edge in the env colour | top band, dashes, group-header plates |
| Group header | plain text summary "5 prod · 1 staging" in tertiary | plates |
| Palette row, confirmations, close/paste dialogs | **filled** plate | — |

*Tinted plate* = fill of the env colour at 16 % (Dark) / 10 % (Light) over its plane, text in the env text
colour, no border. *Filled plate* = today's. HC has no tints: tinted becomes outlined (today's look), 2 px.
Patterns (hatch, dots) stay on bands of panes and tabs, where form must carry meaning without colour; on cards
and rows the text tag already does that job.

### 2.4 Accent discipline

Saturated accent fill: one primary button per view, checkbox on, focus ring. Accent text/tint: links, selected
row tint, checked toggles. Nothing else. Hover is always neutral (`HOVER`), never accent.

### 2.5 UI_SPEC amendments this needs (write them before coding)

§9 "Radius 0 panes, 4 controls, 6 overlays" → the scale in 2.2. §9 "Elevation = the five background steps; one
shadow style" → three shadow levels. §17.3 "square-cornered label plates" → radius 4, tinted variant added.
DES-004 §3.1 outlined tree plates, §4.2 band on cards, §4.4 "two weights only" → replaced by 2.3 and §4 here.
Tab bar 34 → 36.

## 3. Colour tokens

Dark moves from blue-slate to a near-neutral graphite with a faint cool cast (blue chrome fought the blue
accent and the env colours). Light moves to a warm paper neutral with white reserved for raised surfaces, so
cards and fields lift off the page. Roles marked **new** must be added to `color`, `resolve` and the test.
Dark values are the lookup keys and are all distinct (checked).

| Role | Dark | Light | HC | Notes |
|---|---|---|---|---|
| `TERMINAL` | `0E0F12` | `FCFCFA` | `000000` | P0 |
| `APP` | `131418` | `EDECE8` | `000000` | P1 |
| `SURFACE` | `17191D` | `F5F4F1` | `0A0A0A` | P2 |
| `RAISED` | `1E2026` | `FFFFFF` | `161616` | P3 |
| `HOVER` | `272A31` | `E8E6E1` | `262626` | |
| `SEPARATOR` | `24262D` | `E3E1DB` | `5A5A5A` | plane boundaries |
| `BORDER` **new** | `31343C` | `D6D3CC` | `8A8A8A` | cards, menus, secondary buttons; deliberately < 3:1 (not an input) |
| `SEPARATOR_STRONG` | `6C717C` | `85827B` | `9A9A9A` | ≥ 3:1; use only for drag handles, focusless outlines in HC |
| `CONTROL_BORDER` | `747985` | `7D7A73` | `C8C8C8` | inputs, checkboxes only |
| `TEXT` | `ECEDF0` | `1B1A18` | `FFFFFF` | |
| `TEXT_SECONDARY` | `B0B4BD` | `4E4B46` | `EDEDED` | |
| `TEXT_TERTIARY` | `8D919C` | `66635D` | `D6D6D6` | |
| `ACCENT` | `8FA6FF` | `3451C7` | `9CC2FF` | text, rings, tints. Not for button fills any more |
| `ACCENT_FILL` **new** | `4A63E0` | `3B5BDB` | `9CC2FE` | primary button, checkbox on |
| `ON_ACCENT` **new** | `FFFFFF` | `FFFFFF` | `000000` | text on `ACCENT_FILL` |
| `SELECTED` | `232B45` | `DFE5FA` | `1F3A70` | selected row, checked toggle |
| `OK` | `4CC38A` | `146C36` | `7CF29A` | |
| `WARN` | `F0B658` | `815400` | `FFE066` | status only; no longer the staging colour |
| `ERROR` | `F2777A` | `B3261E` | `FF8A80` | |
| `LOCAL` | `6E727C` | `77746D` | `B0B0B0` | |
| `PROD` | `E5484D` | `C62F35` | `FF5A5F` | fills, bands |
| `PROD_TEXT` | `FF7377` | `B3271E` | `FF8A81` | text and tinted plates |
| `STG` **new** | `E9A23B` | `855800` | `FFC233` | staging gets its own role; `env_style` stops borrowing `WARN` |
| `LAB` | `35BFAA` | `0A6B5F` | `6FF0F0` | |
| `BROADCAST` | `F06FC6` | `A3166F` | `FF8AD8` | unchanged |
| `ON_FILL` | `0B0C0F` | `FFFFFF` | `000000` | text on env/status fills |

**Checked (computed, all pass):** every text role incl. `STG` on TERMINAL/APP/SURFACE/RAISED ≥ 4.5 (tightest:
Dark tertiary on RAISED 5.17; Light tertiary on APP 5.06), HC ≥ 7. `CONTROL_BORDER`/`SEPARATOR_STRONG` ≥ 3 on
TERMINAL/SURFACE/RAISED (tightest Dark 3.33). `ON_FILL` on ACCENT/WARN/PROD/BROADCAST/STG/LAB ≥ 4 (tightest
Dark PROD 5.00, Light PROD 5.44). `ON_ACCENT` on `ACCENT_FILL` 5.06 Dark / 5.67 Light. `TEXT` and
`TEXT_SECONDARY` on `SELECTED` and `HOVER` ≥ 4.5. **Tints:** env/status text on its own tint (16 % Dark, 10 %
Light) over each of the four planes ≥ 4.5 (Dark PROD_TEXT on PROD tint over SURFACE 5.64; Light 5.09).
**Add to the test:** `STG` in the text and fill loops, `ON_ACCENT`/`ACCENT_FILL` ≥ 4.5, the tint blend check,
and `TEXT_TERTIARY` on `HOVER`. **Not checked:** colour-vision simulation of the new set; terminal palettes.

Helper to add in `theme.rs`: `tint(role) -> Hsla` = `c(role)` at alpha 0.16 / 0.10 / 0.0 by theme; in HC the
caller draws a 2 px border in the role colour instead.

The terminal `Palette::dark()/light()` backgrounds must be set to the new `TERMINAL` values so pane and page
match; re-run its minimum-contrast check.

## 4. Typography

**Fonts.** UI: macOS `.SystemUIFont` (keep) · Windows "Segoe UI Variable Text", fallback "Segoe UI" · Linux
"Inter" if installed, else the desktop's UI font (Cantarell / Noto Sans). Do not bundle a UI font.
Mono: **bundle JetBrains Mono (OFL-1.1), Regular + Medium + Bold, ligatures off**, as the default on every OS, for
both terminal and chrome facts. Menlo is the single most dated thing on screen and differs per OS anyway; one
bundled face makes the three platforms look like one product and fixes Linux's random default. Fallback chain
when not bundled or glyph missing: macOS "SF Mono" → "Menlo"; Windows "Cascadia Mono" → "Consolas"; Linux
"DejaVu Sans Mono" → "Noto Sans Mono". **Owner decision D1** (bundling adds ~0.6 MB and needs the T-2 licence
note; OFL permits bundling but I am not a lawyer). If refused: use the per-OS chain above. I have not verified how
GPUI resolves a fallback list; `platform.rs` should own it.

**Scale** (Comfortable; px size / line height). Three weights: 400, **500**, 600 (500 is new; it is what names and
buttons need so that 600 can mean "title").

| Token | Size/LH | Weight | Tracking | Used for |
|---|---|---|---|---|
| `page-title` | 20/26 | 600 | −0.01 em | Hosts, Credentials, Tunnels, Network tools |
| `sheet-title` | 15/20 | 600 | 0 | editor, dialogs, palette input text (400) |
| `heading` | 13/18 | 600 | 0 | Hosts group names, form section names, empty-state title (14) |
| `body` | 13/18 | 400 | 0 | everything by default |
| `body-strong` | 13/18 | 500 | 0 | host names (rows, cards), buttons, active tab, selected row, menu items |
| `secondary` | 12/16 | 400 | 0 | descriptions, hints, command-bar labels (500), status bar |
| `label` | 12/16 | 500 | 0 | field labels, sidebar section labels (sentence case, tertiary) |
| `mono-fact` | 12/16 | 400 | 0 | user@host, paths, ports; mono |
| `tag` | 11/16 (12 on Windows) | 600 | +0.04 em | plates, keycaps (mono 500); the **only** uppercase text in the app |

Rules: uppercase only in plates. "LOCAL", "SAVED", "BASIC SETTINGS", "FILES", "DC-EAST" become "Local",
"Saved", "Basic", "Files", "DC-East" (folder names exactly as the user typed them). If GPUI has no letter-spacing,
skip tracking; nothing depends on it. Card names go 13/500, not 14/600: the cards are a list, not headlines.
Placeholders use the UI font in tertiary even inside mono fields (a placeholder is prose, not a fact).

## 5. Component specs

States are listed as rest → hover → active/selected → disabled. **Focus (keyboard only), every control:**
2 px ring in `ACCENT`, offset 0, same radius (today's `TEXT`-coloured 2 px border changes the box size and
reads as "selected"; draw it as an outline/shadow ring that doesn't move layout; on `ACCENT_FILL` buttons add
a 1 px `TERMINAL` gap inside the ring). HC: 2 px `TEXT`.

### 5.1 Buttons (`Workspace::button`: change the signature to take a `ButtonKind`)

| Kind | Rest | Hover | Pressed | Disabled |
|---|---|---|---|---|
| Primary | h 28 (32 in page headers), px 12, r 6, `ACCENT_FILL`, text `ON_ACCENT` 13/500, icon 16 `ON_ACCENT` | fill lightened 8 % | darkened 8 % | `HOVER` fill, `TEXT_TERTIARY` text |
| Secondary | `RAISED` fill, 1 px `BORDER`, text `TEXT` 13/500, icon `TEXT_SECONDARY` | `HOVER` fill | `SELECTED` | text tertiary, border `SEPARATOR` |
| Ghost | no fill, no border, text `TEXT_SECONDARY`, icon `TEXT_TERTIARY` | `HOVER` fill, text `TEXT` | `SELECTED` | 45 % opacity |
| Danger | Secondary with text `PROD_TEXT`; **filled** (`PROD` + `ON_FILL`) only as the confirming button of a destructive dialog | `HOVER` | — | — |

One Primary per view. Light theme Secondary sits on white `RAISED` with e1. Icon-only buttons: 28 × 28 ghost.

### 5.2 Command bar (`command_bar.rs`)

Height 36, plane `APP`, 1 px bottom `SEPARATOR`. Buttons are **ghost**: h 26, px 8, r 6, gap 6, icon 16
`TEXT_TERTIARY`, label 12/500 `TEXT_SECONDARY`; hover `HOVER` + `TEXT`. Checked toggle (Files open): `SELECTED`
fill, label and icon `ACCENT`. Disabled: 40 % opacity (unchanged idea, but today's disabled labels are too
close to enabled). Group dividers: 1 × 16 px `SEPARATOR`, 6 px margin. **Multi-input on stays loud:**
`BROADCAST` fill, `ON_FILL` text, count. Search: a ghost-on-fill button, w 220, h 26, r 6, fill `SURFACE`,
1 px `BORDER`, `search` 14 + "Search" in tertiary + keycaps `⌘ K` right-aligned. Rename "Search commands" →
"Search or connect" (it also finds hosts; the status bar calls the same box "Connect").
Menu titles (Win/Linux): 12/400 `TEXT_SECONDARY`, h 26, px 8, r 6, hover/open `HOVER`.

### 5.3 Tabs (`fn tab_bar`)

Bar 36, `APP`, bottom `SEPARATOR`. Tabs are **inset pills**: h 28, r 6, 4 px apart, 4 px from the bar's top and
bottom, w 180 → min 96, pl 10, pr 6, gap 6. No separators between tabs, no top accent line.

| State | Fill | Text | Extra |
|---|---|---|---|
| Inactive | none | `TEXT_SECONDARY` 13/400, icon tertiary | close hidden |
| Hover | `HOVER` | `TEXT` | close (18 × 18, r 4) |
| Active | `RAISED` + 1 px `BORDER` (Light: white + e1) | `TEXT` 13/500 | close visible |
| Active, window inactive | `SURFACE` | `TEXT_SECONDARY` | |
| Exited/disconnected | as above | tertiary + `disconnected` glyph | |

Environment: 3 px band, patterned, inside the pill's left edge (inset 5 px top/bottom, r 2); PROD adds a
tinted `PROD` plate before the close slot (UI_SPEC §5 requires the text tag on tabs). Multi-input: `BROADCAST`
dot in the slot. Home tab: 32 px pill, icon only. New-tab `plus`: 28 × 28 ghost.

### 5.4 Sidebar (`fn sidebar`, `session_row`)

Plane `SURFACE`, right `SEPARATOR`. Width default 260.

- **Header** 36 px (lines up with the tab bar): "Sessions" 13/600 `TEXT`, count in tertiary right after it
  ("Sessions 14"), `plus` ghost icon button at the right. Remove the footer ("14 hosts ⌘K Connect"): the count is
  now in the header, and the hint is already in the status bar. That removes three duplicates.
- **Filter field** mx 8, h 28, r 6, fill `APP`, 1 px `CONTROL_BORDER` (an input, so it keeps the 3:1 border; states as in 5.6);
  `search` 14 tertiary, placeholder "Filter" + keycap `/` right. With text: `close` button replaces the keycap.
- **Section label** h 24, mt 12 (first: 8), px 14, `label` style (12/500 tertiary, sentence case). No count on
  "Saved" (it is in the header). Lock glyph for `~/.ssh/config` stays.
- **Folder row** h 28, mx 6, r 6: chevron 12 tertiary → 6 → name 13/500 `TEXT_SECONDARY` → child count tertiary
  12 right. **Drop the folder icon** (chevron + weight is enough; removes a column of icons). Hover `HOVER`.
- **Session row** h 28, mx 6, r 6, indent 14 per level: kind icon 16 `TEXT_TERTIARY` → 8 → name 13/400 `TEXT`
  (flex, ellipsis) → detail `mono-fact` tertiary **only if ≥ 96 px remain after the name; otherwise omit it
  entirely** (no "me@192…" stubs; the address is on the card, in the tooltip and in the editor) → tinted env
  plate → open dot (6 px `OK`).
- **States:** hover `HOVER`. Selected (sidebar focused): `SELECTED` fill, name 500; **no left accent bar**.
  Selected, sidebar unfocused: `HOVER`. Drag target: `SELECTED` + 1 px `ACCENT`.
- **Plate** h 18, px 5, r 4, `tag` type. Tinted for all environments (§2.3).

### 5.5 Hosts page (`home`, `home_frame`, `host_card`, `section_header`, `home_list_rows`)

- **Header** (pt 24, px 24): "Hosts" page-title + count 13 tertiary · search field (5.6, h 32, flex, max 420) ·
  grid/list segmented (5.7) · **Import** ghost · **New host** primary 32. Remove the "Local" button here (it is in
  the command bar and the sidebar already).
- **Group header** h 28, mt 20: chevron 12 → name `heading` → count tertiary → summary text "5 prod · 1 staging"
  12 tertiary (each word preceded by a 6 px square in the env colour). No plates, no folder icon.
- **Card** 264 × 68 (was 92), r 8, fill `SURFACE`, 1 px `BORDER`, Light adds e1 and uses `RAISED` white.
  3 px solid left edge in the env colour (none when unclassified; the card clips it to its radius). Content
  pl 14, pr 12: line 1 = kind icon 16 tertiary → 8 → name 13/500 → flex → tinted plate → open dot; line 2
  (mt 4, aligned under the name) = `mono-fact` secondary `user@host`, then " via bastion01" in tertiary.
  **Delete the 40 px grey icon tile.** "SSH CONFIG" becomes a `lock` 12 glyph with tooltip.
  Hover: fill `RAISED` (Light: shadow `0 2 8 rgba(20,18,12,.08)`); the border stays `BORDER`. Selected: 1 px `ACCENT` border + `SELECTED` fill. Pressed: `HOVER`.
- **List rows** h 32, r 6, same anatomy in columns: name (240) · address mono (flex) · folder tertiary (160) ·
  plate (56) · last-used tertiary (88, when data exists). Column header 24, `label` style, bottom `SEPARATOR`.
  No zebra, hover `HOVER`.

### 5.6 Text fields (`text_input.rs` render, editor `field`)

h 30 (28 in sidebar/toolbars, 32 in page headers), r 6, px 10, fill `APP` (Light: `RAISED` white), 1 px
`CONTROL_BORDER`, text 13 (`mono-fact` 13 for hosts/ports/paths), placeholder UI font tertiary.
Hover: border `TEXT_TERTIARY`. Focus: 1 px `ACCENT` border + 2 px ring `ACCENT` at 35 % alpha. Error: border
`ERROR` + message 12 `ERROR` below with `status-error` 12. Disabled: fill `SURFACE`, text tertiary, border
`SEPARATOR`. Label above: `label` style in `TEXT_SECONDARY`, 6 px gap; required = the word "required" in
tertiary at the label's right, not an asterisk.

### 5.7 Segmented control, chips, checkbox

- **Segmented** (replaces the session-type tiles, env chips, tool chips, Direct/Tunnel, grid/list): track fill
  `APP`, r 8, padding 2, no border (Light: `HOVER` fill). Segment h 26 (24 in toolbars), px 10, r 6, 12/500
  `TEXT_SECONDARY`, optional icon 14. Hover: text `TEXT`. Selected: fill `RAISED` + 1 px `BORDER` (Light: white
  + e1), text `TEXT`. Environment segments: selected segment uses the env **tint** fill + env text colour, so
  choosing PROD visibly turns red; unselected ones are plain text.
- **Chip** (folder suggestions, filters): h 24, r 6, px 8, fill `HOVER`, no border, 12 `TEXT_SECONDARY`; hover
  text `TEXT`; on: `SELECTED` fill + `ACCENT` text.
- **Checkbox** 16, r 4, 1 px `CONTROL_BORDER`, fill `APP`; on: `ACCENT_FILL`, `check` 12 `ON_ACCENT`, no
  border; label 13 `TEXT` 8 px right; row 28. Disabled 45 %. Make it a Tab stop with the standard ring (it
  isn't wrapped in `focusable` today).

### 5.8 Menus and dropdowns (`context_menu`, `menu_item`, theme picker, command-bar menus)

Fill `RAISED`, r 8, 1 px `BORDER`, e2, padding 4, min-w 200, max-w 320. Item h 28, r 6, px 8: check/icon
column 16 → 8 → label 13/400 → flex → shortcut `tag`-sized mono tertiary. Hover and keyboard highlight: `HOVER`
(never accent). Checked: `check` 14 `ACCENT` in the left column. Disabled: tertiary. Danger: `PROD_TEXT`.
Separator 1 px `SEPARATOR`, my 4, inset 8. Group caption: `label` style tertiary, h 24.

### 5.9 Sheet: session editor (`session_editor.rs`), dialogs (`close_box`, `rename_box`, `quick_box`)

Sheet w 680, max-h 86 %, r 12, fill `RAISED`, 1 px `BORDER`, e3, scrim. Padding 20.
- Title row: `sheet-title`; `close` ghost icon button right (drop the "esc close" text; Esc is implied and the
  footer hints say it).
- **Type**: one segmented control with seven segments (icon 14 + label), full width, replacing the seven
  outlined two-line tiles. One line under it, 12 tertiary, describes the selected type ("Terminal and files over
  SSH"). Saves ~30 px and removes 7 boxes.
- **Remove the inner "BASIC SETTINGS" panel** (a darker box inside the sheet with its own border). Sections are
  a `heading` plus 12 px gap; sections separated by 20 px, no rules.
- Lower tabs (Advanced SSH · Network · Bookmark): text tabs h 32, 13/500, tertiary → `TEXT`; selected has a 2 px
  `ACCENT` underline; full-width 1 px `SEPARATOR` under the row.
- Label column rows: label 13 `TEXT_SECONDARY`, w 140; hints 12 tertiary **under** the control, not in a third
  column (the "sends a probe when idle" hint floats far right in 02).
- Footer: top `SEPARATOR`, pt 12. Left: key hints (keycaps, 5.11). Right: Cancel (ghost) · Save (secondary) ·
  Save & connect (primary). Today all three are boxed and equal.
- Small dialogs: w 420, r 12, same fill/shadow; title 15/600; body 13 secondary; buttons right-aligned, the
  safe one focused. PROD confirmations keep the filled `PROD` plate beside the host name and a Danger-filled
  confirm button; **do not soften these**.

### 5.10 Banners and toasts (`banner` in `Workspace::render`)

Replace `banner: Option<String>` with `Option<Banner { level, text }>`; default level for existing call sites
is `Warn` for "couldn't/can't" messages and `Info` for hints ("Open a terminal tab first…").

| Level | Fill | Left glyph | Text | Dismiss |
|---|---|---|---|---|
| Info | `SURFACE`, bottom `SEPARATOR` | `info` 14 tertiary | 12 `TEXT_SECONDARY` | `close` ghost; Esc |
| Warn | `WARN` tint over `TERMINAL` | `status-error`-shape warn glyph 14 `WARN` | 12 `TEXT` | yes |
| Error | `ERROR` tint | `status-error` 14 `ERROR` | 12 `TEXT` | yes; never auto |

Height 30, px 12, gap 8. **Demo mode is not a banner at all:** show a tinted neutral `DEMO` plate at the left of
the status bar with the sentence as its tooltip, plus one dismissible Info banner on first show. That removes the
orange/brown bar from every screenshot. Toasts (when built): `RAISED`, r 8, e2, 320 wide, same glyph rules,
bottom-right above the status bar, max three.

### 5.11 Identity strip, multi-input, status bar, keycaps

- **Identity strip** (`terminal_view::identity_strip`): h 24, fill `SURFACE`, text `mono-fact`; `user@host`
  `TEXT`, hops secondary. PROD/STG/LAB: **filled** plate + 3 px band beneath, unchanged. **Local** panes: the
  "LOCAL" plate becomes tinted neutral (`LOCAL` tint, `TEXT_SECONDARY` text); in 09 it is a dark slab that reads
  heavier than PROD would. Focused pane: strip text `TEXT`; unfocused: secondary. The focused-pane outline
  (blue 2 px box in 09) → 1 px `ACCENT` top line on the strip only; a full box around a terminal looks like a
  form field.
- **Multi-input strip**: keep the full-width `BROADCAST` fill, 26 px, `ON_FILL` 12/600 text, and the per-pane
  `MULTI-INPUT` filled plate bottom-right. This is correct to be loud. "Stop" = h 20 r 4 fill `ON_FILL`-inverse
  (`TERMINAL`) with `TEXT`; label it "Stop (Esc)" if that binding exists. Pane outline 1 px `BROADCAST`.
- **Status bar**: h 24, `APP`, top `SEPARATOR`, 12 `TEXT_TERTIARY` (hosts/sizes mono secondary). At most three
  hints, right-aligned, 16 px apart.
- **Keycap**: h 16, min-w 16, px 4, r 4, fill `HOVER`, **no border**, mono 11/500 `TEXT_SECONDARY`.

### 5.12 Tool pages and empty states (`credentials_view`, `tunnels_view`, `nettools_view`, `first_run`)

Content column `TOOL_PAGE` 820, centred, pt 32. Header: page-title at the column's left edge, **no icon**;
description 13 secondary, max-w 560, mt 4; primary button at the right, aligned to the title's line.
Network tools: tool picker = segmented; the form sits in a card (`SURFACE`, r 8, `BORDER`, padding 16) with Run
(primary) and Copy results (ghost).
**Empty state**: centred in the remaining height at 38 % from its top: icon 24 `TEXT_TERTIARY` in a 48 px
circle of `HOVER`; title 14/600; body 13 secondary, max-w 380, centred; then **the action itself** (primary
button "New credential" / "New tunnel") and, where it helps, one ghost link ("Import from ~/.ssh/config"). While
the list is empty the header button is hidden, so there is still one primary. Network tools needs no icon-and-
sentence empty state: show the last three targets used, or nothing.

### 5.13 Palette (`palette_box`; not seen, specified from the code)

w 640, top at 18 % of window height, r 12, `RAISED`, `BORDER`, e3, scrim. Input row h 48: `search` 16 tertiary,
text 15/400, no field border, bottom `SEPARATOR`. Rows h 34, r 6, mx 6: icon 16 tertiary → 10 → label 13/500 →
`mono-fact` tertiary detail → flex → plate (**filled** for PROD, tinted otherwise) → shortcut keycaps. Highlight
`HOVER`; no accent. Group captions ("Open tabs", "Recent", "Hosts", "Commands") in `label` style. Footer h 30,
top `SEPARATOR`: `↵ Open` · `⇧↵ New tab` · `esc Close`; when the highlighted row is a PROD host the footer's
first hint reads **"↵ Connect to PROD"** in `PROD_TEXT`. Empty query: Open tabs, then Recent, then Commands;
never the whole inventory in store order.

## 6. Iconography

- **Weight:** 24-grid icons at 1.5 px become ~1 px at 16 px and look faint next to 13 px/500 text. Set
  `stroke-width="2"` in every SVG (→ 1.33 px at 16, 1.67 at 20). Round caps and joins. One mechanical edit of
  `apps/desktop/assets/icons/*.svg`; check `status-ok/error` afterwards (filled shapes).
- **Sizes:** 12 (chevrons, inline lock), 14 (inside fields, plates, banners), 16 (rows, buttons, tabs, menus),
  24 (empty states). Nothing else. No 20 px or 32 px icons.
- **Colour:** tertiary at rest, `TEXT` on hover of their control, `ACCENT` only in a checked toggle. Never an
  env colour.
- **When:** an icon must distinguish (kind of session, kind of action). No icon on page titles, group headers,
  folder rows, or beside every menu item that has no checked state. One icon per row maximum.
- **Redraw:** `server` (the two-slab glyph reads as "list" at 16; draw one chassis with two indicator dots);
  `multi-input` (one source, three arrows fanning right); `theme` (half-filled circle is fine, align to grid);
  `pin` (currently reads as a download arrow). **New:** `sun`, `moon`, `contrast`, `more` (horizontal ellipsis),
  `warning` (triangle; warn must differ in shape from error). **Merge:** `desktop` and `monitor` are one icon.

## 7. UX issues beyond visuals, ranked

| # | Sev | Issue | Fix |
|---|---|---|---|
| 1 | major | **Single click on a Hosts card connects** (`host_card` on_click → `open_entry`), while the sidebar needs a double click. Nine of 14 demo cards are PROD; a stray click opens a production session. Inconsistent and too easy. | Click selects (card shows selected state and a ghost "Connect" button at its right edge); double-click or Enter connects; Shift for a new tab. Same in list view. |
| 2 | major | **One banner style for every severity** (errors, hints, demo notice all amber-filled). Users learn to ignore it, then miss "Couldn't save the session". | §5.10 levels. |
| 3 | major | **Files dock on a local tab** (brief e): 380 px of nothing. | A tab with no SSH pane never draws the dock; the Files button is disabled there with the tooltip "Files needs an SSH pane". The dock state is remembered and returns on SSH tabs. No terminal is resized by a tab switch, because a local tab is always laid out without the dock. Later, a local-files back end (decision D3). |
| 4 | major | **The same inventory twice side by side.** On the Hosts tab the sidebar lists the 14 hosts the page shows. The page adds nothing but size. | Keep both (owner wants the sidebar), but give the page its own job: a "Recent" row and "Favourites" above the folders, last-connected time in list view, and folders collapsed beyond 50 hosts. Out of scope for the visual commits; record it. |
| 5 | medium | **Three names for one box:** "Search commands" (bar), "Connect" (status-bar ⌘K hint), "Type a command or a host…" (placeholder). | "Search or connect" everywhere. |
| 6 | medium | **Duplicated entry points:** "Local" ×3 (bar, sidebar row, Hosts header); "Session" vs "Connect" vs "New host" on one screen; host count ×3; ⌘K hint ×2. | Hosts header loses Local; sidebar footer removed; bar keeps Session (new) and Connect (quick). Tooltip must say the difference: "New saved session" / "Connect without saving". |
| 7 | medium | **Theme picker** (brief c): lowercase labels, the same eye icon on four rows, check at the far right. | "System", "Dark", "Light", "High contrast"; icons `monitor`, `moon`, `sun`, `contrast`; check in the left column (§5.8). Caption "Appearance". |
| 8 | medium | **Tool page headers** (brief d): icon floats left of the title outside the text column. | §5.12: no icon. |
| 9 | medium | **Empty states have no action**; the user must find the button in the opposite corner. | §5.12. |
| 10 | medium | **Editor:** seven tiles before the first field; "Sign in with" shows a single chip that looks like a choice; the "Built-in SSH engine" explanation sits under a checkbox in jargon; placeholders in Menlo look like filled values. | Segmented type control; sign-in as a dropdown ("SSH keys / agent" + saved credentials + "Add credential…"); move the engine switch under Advanced with the label "Use MyXterm's SSH engine (instead of system ssh)"; UI-font placeholders. |
| 11 | minor | **Light demo banner** (brief f): brown bar. | Gone with §5.10; Light `WARN` is now only text/glyph/tint. |
| 12 | minor | Checkboxes and chips in the editor are not Tab stops with a ring (not wrapped in `focusable`); the focus ring changes border width, so focused controls shift by 1 px. | §5 focus rule; wrap them. |
| 13 | minor | Truncated addresses in the sidebar carry no information ("admi…"). | §5.4 omit rule. |
| 14 | minor | Disabled bar buttons (Split, Multi-input, Find) on non-terminal tabs give no reason. | Tooltip: "Needs a terminal tab". |

## 8. Implementation plan (four commits)

Ordered by visible effect per hour. Estimates are guesses. After each commit: run the contrast test, then look
at the real app in Dark, Light and HC at 1280 × 800 and at 560 px wide, and retake the nine screenshots.

**Commit 1 — tokens and primitives (largest effect; mostly `theme.rs` + shared helpers).**
1. `theme.rs`: new values for all three themes; add `BORDER`, `ACCENT_FILL`, `ON_ACCENT`, `STG`; `tint()`;
   size tokens (`TAB_BAR`/`COMMAND_BAR` 36, radius constants `R_SM 4 / R_MD 6 / R_LG 8 / R_XL 12`); extend the
   contrast test (§3). Terminal palette backgrounds in `myxterm_terminal::Palette` to match `TERMINAL`.
2. `workspace.rs`: `button()` → four kinds (§5.1) and fix every caller (also in the three tool views and
   `session_editor.rs`); `plate()` gains a `PlateStyle { Filled, Tinted }` (outlined only in HC);
   `env_style` uses `STG`; `keycap()` borderless; `focusable()` ring that doesn't change layout.
3. `text_input.rs`: field spec §5.6. `session_editor.rs`/`tunnels_view.rs` `chip` → §5.7; `checkbox` → §5.7.
4. Shadows: one helper `elevation(level)` replacing the eleven `shadow_lg()` calls (`workspace.rs`,
   `command_bar.rs`, `session_editor.rs`, `terminal_view.rs`, `find_bar.rs`, `auth_card.rs`); add the scrim.
5. `assets/icons/*.svg`: stroke 2.

**Commit 2 — Hosts, sidebar, tabs, banner (what every screenshot shows).**
6. `workspace.rs` `host_card`, `section_header`, `home_frame`, `home_list_rows`: §5.5; click = select (§7 #1).
7. `workspace.rs` `sidebar`, `session_row`: §5.4; remove footer; sentence-case labels.
8. `workspace.rs` `tab_bar`: pills §5.3.
9. `workspace.rs` banner → `Banner { level, text }` (§5.10); demo → status-bar plate (`status_bar`, `demo_store`).
10. `command_bar.rs`: ghost buttons, dividers, search button, rename (§5.2). Re-measure label widths in `fit`
    (12/500 text and 36 px row change the numbers; its tests must be re-run).

**Commit 3 — sheet, menus, tool pages.**
11. `session_editor.rs`: segmented type control, no inner panel, footer hierarchy, hints under controls (§5.9).
12. `workspace.rs` `context_menu`/`menu_item`, `command_bar.rs` menus and theme picker (§5.8, §7 #7); new
    icons `sun`, `moon`, `contrast`, `more`, `warning`; redraw `server`, `multi-input`, `pin`.
13. `credentials_view.rs`, `tunnels_view.rs`, `nettools_view.rs`: header and empty state (§5.12).
14. `workspace.rs` `close_box`, `rename_box`, `quick_box`, `palette_box`; `auth_card.rs`: dialog spec (§5.9, §5.13).

**Commit 4 — panes and leftovers.**
15. `terminal_view.rs` identity strip (Local plate, focus line), `workspace.rs` `panes_view` multi-input strip,
    `status_bar` (§5.11). `find_bar.rs` to the field/button specs.
16. `files_panel.rs` + `workspace.rs` `files_dock`: no dock on local-only tabs (§7 #3); rows/headers to the row
    and label specs.
17. Fonts: `platform.rs` owns UI and mono font names per OS; bundle JetBrains Mono if D1 is yes (`assets.rs`).
18. Docs: amend `UI_SPEC.md` §9/§17 (§2.5 here), update visual-regression baselines.

**Owner decisions**

| ID | Decision | My recommendation |
|---|---|---|
| D1 | Bundle JetBrains Mono (OFL-1.1) as the default terminal and chrome mono on all OSes | Yes |
| D2 | Hosts cards: single click selects, double click / Enter connects | Yes (safety over one click) |
| D3 | Files panel for local shells (a local back end) later, vs. Files is SSH-only | SSH-only now; local back end as a P1 card |
| D4 | Accent stays indigo-blue (`4A63E0` / `3B5BDB`) as the one brand colour | Yes; it must stay far from PROD red and broadcast pink |

**What I am least sure of:** pill tabs against a 24 px identity strip directly beneath (two different "tab-like"
rows stacked; if it looks busy in the real app, fall back to DES-004's joined tab with `RAISED` fill and no accent
line); the 68 px card at 13 px text may feel tight on Windows at 125 %; the neutral-graphite Dark against a
user's blue-tinted terminal scheme. All three are settled by looking at the built app, not by argument.
