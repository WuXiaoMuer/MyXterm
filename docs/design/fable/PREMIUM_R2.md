Review ID: DES-007
Author: Fable (claude-fable-5-2 subagent)
Date: 2026-11-28
Round: 2

# MyXterm — "Premium" redesign review, Round 2

**Basis and limits.** Read: my R1 (`PREMIUM_R1.md`), `CLAUDE.md`, `UI_SPEC.md` (§9/§17 amended), all eight
screenshots in `docs/design/screens/2026-11-28-r2/`, `theme.rs` (tokens, tint, elevation, focus ring), and in
`workspace.rs` `sidebar`, `session_row`, `tab_bar`, `status_bar`, `plate`, `keycap`, `button_kind`, `host_card`,
`section_header`, `home`, `home_frame`, `home_list_rows`, `menu_item`; `command_bar.rs` (row, search button, icon
buttons); `session_editor.rs` (sheet shell, `type_tile`, footer); the value lines of `about.rs`, `text_input.rs`,
the Tunnels empty state, `banner_bar` and `palette_box`. **Not seen:** any terminal pane, identity strip, split,
Files dock, palette, menus, theme picker, Credentials, Network tools (no screenshots; I only skimmed their
values). I built and ran nothing. Screenshots are 0.7-scale JPEGs, so pixel sizes I quote from them are estimates;
sizes I quote from code are exact. **I computed no contrast numbers this round**; every new colour value below is
a candidate that must pass the test in `theme.rs` before use.

## 1. Verdict

**Not premium yet. It is now clean, which it was not.** The "page made of outlines" is gone, the planes separate,
the primary button reads as primary, the amber bar is gone, and the dark Hosts grid (01) would not embarrass the
product. That is the move from "horrible" to "a tidy developer tool". It stops short of premium for three
reasons. First, **finish is uneven**: the dark card grid got the care, while the list view (02), the editor
sheet (03/04) and the Light environment colours (05) are visibly a version behind, and a user meets all of them
in the first five minutes. Second, **the type scale is broken on the main page**: the Hosts body never sets a
text size, so card names, the search placeholder and list rows inherit GPUI's default (about 16 px) next to a
13 px sidebar showing the same host names. Third, **nothing on screen is MyXterm's own**: remove the name and
this is any graphite-and-indigo app of 2025. The signature items the spec already owns (hop chain, the band,
rack-label plates used with intent) barely appear on the page the owner judges first. And the surface where the
product lives, the terminal with its identity strip, I have still not seen; this verdict covers the chrome pages
only.

## 2. R1: what landed, and where the build deviates

**Landed well:** neutral graphite / warm paper planes; `ACCENT_FILL` primary; fills instead of borders on bar
buttons, keycaps and plates; one environment mark per object plus the text summary on group headers; 68 px cards
without the icon tile; pill tabs with a white/raised active tab; 36 px bars lining up with the sidebar header;
click-selects / double-click-connects on cards and rows; DEMO as a status-bar plate; empty state carrying its
action; segmented type control with one description line; hints under controls; JetBrains Mono; About page.

**Deviations and mistakes** (S = from screenshot, C = from code):

| # | Element | File / fn | Is | Spec / should be |
|---|---|---|---|---|
| D1 | Hosts body text size | `workspace.rs` `home`, `home_frame`, `host_card`, `home_list_rows` | no `text_size` anywhere; inherits the GPUI default (C; ≈16 px in S). Card name, search placeholder, count, list names, "No hosts match" | 13 px (`UI_TEXT`); card name 13/500 |
| D2 | Light card hover | `host_card` | rest `RAISED`, hover `RAISED`: **no hover feedback at all in Light** (C) | hover shadow `0 2 8 rgba(20,18,12,.08)` |
| D3 | Selected card | `host_card` | no "Connect" affordance; the only clue is a tooltip (C) | R1 §7 #1: ghost Connect on the selected card |
| D4 | List header | `home` | "NAME / ADDRESS / FOLDER / ENV" uppercase, 600, secondary, no rule (C, S 02) | sentence case, `label` style (12/500 tertiary), bottom `SEPARATOR` |
| D5 | List rows | `home_list_rows` | patterned band (dashed STG, dotted LAB) at the row start; icon is `server` for every non-local kind and `TEXT_SECONDARY`; folder col 200; no last-used; unfiled hosts sort **first** (cards put them last) | no band (the plate is the mark) or a solid one; `kind_icon(e.kind)` tertiary; folder 160; same order as cards |
| D6 | Grid/list toggle | `home_frame` | 1 px `SEPARATOR_STRONG` outline, r 5/6, segments 30 (C) | segmented: track `APP` (Light `HOVER`), r 8, no border, segment 28 r 6 |
| D7 | Hosts + sidebar filter fields | `home_frame`, `sidebar` | hand-drawn, `SEPARATOR_STRONG`, sidebar r 4, caret is a "▏" character inside the text (it also sits before the placeholder and shifts it), "Filter hosts", no `/` keycap | the `TextInput` component (§5.6): `CONTROL_BORDER`, r 6, real caret/selection/paste, focus ring; "Filter" + keycap |
| D8 | Card grid gap, header | `home`, `home_frame` | gap 16; search max 560; primary button 28 | gap 12; max 420; primary 32 in page headers |
| D9 | Editor sheet | `session_editor.rs` render | w 760, fill `SURFACE`, border `SEPARATOR_STRONG` (a light-grey outline round the sheet in 03), title 16 | w 680, `BORDER`, title 15/600; fill see §3 #6 |
| D10 | Type control | `type_tile` | seven equal `flex_1` segments: **"Local sh…" is clipped** (S 03/04) | label "Local"; or content-sized segments |
| D11 | Editor footer | `session_editor.rs` | key hints at 11 px tertiary (UI_SPEC §9 forbids 11 px tertiary); Cancel has an ✕ icon, Save a ✓ icon, plus the ✕ in the header | hints 12 px; icon only on the primary; Cancel plain ghost |
| D12 | Required mark | `field` | "Remote host *" | the word "required", tertiary, right of the label |
| D13 | Bar search | `command_bar.rs` `cb-search` | content-width, no keycaps (C, S) | w 220, keycaps right-aligned |
| D14 | Pin button | `command_bar.rs` `cb-pin` | `SELECTED` fill while pinned, and pinned is the default: **a permanently lit blue chip in the top-right corner of every screenshot** | no fill when pinned; the icon alone |
| D15 | Bar radii | `command_bar.rs` 354, 623, 771 | r 5 | `R_MD` 6 |
| D16 | Banner level | `banner_bar` | level guessed by substring ("couldn't", "error", "failed"…) (C) | typed `Banner { level, text }` (R1 §5.10). A host or folder named "error-lab" turns "Moved to error-lab." into a warning; there is no Error level |
| D17 | Status bar | `status_bar` | whole left side in mono, including prose ("14 hosts", "About", "Tunnels"); repeats the tab's name | mono for facts only; drop the page name |
| D18 | Empty state | `tunnels_view.rs` | fixed `pt 64` (sits in the top third, half the page empty below, S 07); title ends with a full stop | centred at 38 % of the remaining height; "No tunnels yet" |
| D19 | Sidebar header | `sidebar` | `.bg(APP)` immediately overridden by `.bg(SURFACE)` (dead line); plus button r 4, 24 px | one `bg`; 28 × 28, r 6 |
| D20 | Leftover outline/radius debt | `auth_card.rs`, `credentials_view.rs`, `tunnels_view.rs`, `find_bar.rs`, `terminal_view.rs`, `files_panel.rs` (own `plate`/`keycap` copies with `SEPARATOR_STRONG`, r 3) | ~40 uses of `SEPARATOR_STRONG` on non-inputs and ~45 hard-coded r 3/4/5 remain (C, grep) | R1 rule (1); `R_SM/R_MD`; one `plate`/`keycap`, delete the `files_panel.rs` copies |
| D21 | Menu danger colour | `menu_item` | `ERROR` | `PROD_TEXT` (§5.8); minor |

## 3. Remaining issues, ranked

Severity: **A** = breaks the premium read on first sight · **B** = visible to a careful eye · **C** = polish.

| # | Sev | What | Exact fix |
|---|---|---|---|
| 1 | A | **Two type scales on the main page** (D1). The card name is larger than the page's own group heading (13/600) and than the same name in the sidebar; the search placeholder is the largest text after the title. Hierarchy reads upside down. | Set `.text_size(px(size::UI_TEXT))` on the root of `home_frame` (and on the workspace root in `Workspace::render`, so no view inherits 16 again). Card name 13/500, address 12 mono. Then re-check 68 px card height: it should feel right, not tight. |
| 2 | A | **List view is unfinished** (D4, D5): shouting header, dashed/dotted bits that look like broken borders (the R1 complaint, back again), a 400 px void between Address and Folder at 1280, different order from the grid. | Header 24 px, 12/500 tertiary, sentence case, bottom `SEPARATOR`. Columns: name 240 · address 260 fixed · folder flex (min 120) · env 56 · last used 88. Cap the list at 960 px wide, left-aligned with the title. Remove the band; put the plate column last. `kind_icon`, tertiary. Sort unfiled last. Rows 13/500 name. |
| 3 | A | **Light environment colours are muddy** (05). Light has one value per environment and it is the *text* colour, so card edges, summary squares and bands come out brown (`855800`), bottle green (`0A6B5F`) and brick. Dark looks like signal colours; Light looks like stains. | Add roles `PROD_MARK`, `STG_MARK`, `LAB_MARK` for **non-text marks only** (card edge, tab/pane band, summary square, list band). Dark and HC = today's `PROD/STG/LAB`. Light candidates: `E5484D`, `C98500`, `12A08E`. Gate: ≥ 3:1 against `RAISED` and `TERMINAL` in the test; adjust until they pass. Text and filled plates keep the current roles (white text needs the dark values). |
| 4 | A | **Editor sheet: clipped label, three icon buttons, an outline, and too wide** (D9–D12). The clipped "Local sh…" in the first control of the most-used dialog is the single cheapest-looking thing left. | "Local"; w 680; border `BORDER`; title 15/600; footer hints 12 px; icons off Cancel and Save; "required" word. Also remove `min_h(200)` dead space: let the page body size to content and keep the footer attached. |
| 5 | A | **Card grid does not fit the page.** Fixed 264 px cards leave a ragged ~90 px right gutter at 1280 and a different one at every width; four of six groups end mid-row. Premium grids resolve to the edge. | In `home`, compute columns from `main_width`: `n = max(1, floor((w − 48 + 12) / (264 + 12)))`, card width `(w − 48 − 12(n−1)) / n`, clamp 240–340; pass the width to `host_card`. Layout only; no animation. |
| 6 | B | **Sheet plane.** Dark: `SURFACE` sheet over a scrimmed `TERMINAL` page with `APP` fields; the sheet barely lifts (03). Light: `SURFACE` paper with white fields actually works better than my R1 `RAISED` (white fields on a white sheet would lose their fill). I was wrong for Light. | Dark and HC: sheet `RAISED`, fields `APP`. Light: sheet `SURFACE`, fields `RAISED` (as built). Record it in UI_SPEC §9. Footer keeps its `APP` band in all themes (it reads well). |
| 7 | B | **Sidebar alignment and depth.** Four left edges in 260 px: header text 12, filter box 12, section labels 14, row icons 14. Child rows add an extra 18 px (`indent` in `session_row`), so a depth-2 host starts 54 px in and names truncate; folder rows show no child count. | One text edge at 14: header `pl 14`; filter `mx 6` (same edge as row hover); in `session_row` change `+ 18.0` to `+ 4.0` so a child's icon sits exactly under its folder's name. Folder row: child count, 12 tertiary, right. |
| 8 | B | **Icon repetition.** The same `server` glyph 14 times in the sidebar, 14 on cards, 14 in the list. It distinguishes nothing when everything is SSH. This is my R1 anatomy; I am revising it. | Cards and list rows: show the kind icon **only for non-SSH kinds** (serial, telnet, RDP, VNC, mosh, local); SSH cards start with the name at `pl 14`, line 2 aligned under it (drop `pl 24`). Sidebar keeps its icon column (a tree needs the anchor). |
| 9 | B | **Selected card has no visible next step** (D3). After D2 a click does nothing visible beyond a blue border. New users will think connect is broken. | See signature S1 (selection line). Minimum: on the selected card replace the plate/dot cluster's right end with a 24 px ghost "Connect ↵"; never auto-focus it. |
| 10 | B | **Banner severity by string matching** (D16). Severity is a safety signal; it must not depend on wording. | `Banner { level: Info \| Warn \| Error, text }`; set the level at each `self.banner = …` site; Error never auto-dismisses. |
| 11 | B | **Top-right cluster** (D13, D14, D15): lit pin chip, undersized search. | As in §2. With keycaps in the search button, remove the `⌘K Connect` hint from the status bar (one place per hint). |
| 12 | B | **Filter fields are fake inputs** (D7). No selection, a glyph caret, different border token and radius from every real field beside them. | Replace both with `TextInput` entities (h 28 sidebar, h 32 page). Keep the Hosts field focused on tab activation (type-to-filter is right) but with the standard focus look. |
| 13 | B | **High contrast: the outline page is back** (08). 23 plates with 2 px outlines plus card borders plus a 3 px edge. Outlines are correct in HC, 2 px on an 18 px plate is not: the text is cramped and the plates outweigh the names. | HC tinted plate: **1 px** outline in the role colour, text in the role colour (`plate`, `!theme::tints()` branch). 2 px stays for focus, selection and identity-strip plates (filled there anyway). I specified 2 px in R1; this corrects it. |
| 14 | B | **Light PROD is the quietest PROD.** A 10 % pink plate on a warm-white sidebar is calmer than Dark's. Production must not be the theme-dependent part. | In `tint()` callers for `PROD` only, Light alpha 0.14 (candidate); re-run the tint contrast loop. Filled PROD plates on strips, palette rows, confirmations and the status bar stay exactly as they are; **do not tint those in any commit below.** |
| 15 | C | **Hosts header rhythm.** `mt_2 py_2 min_h 56` gives ~16 px above the title but 24 px gutters at the sides; group headers then sit 28 + 12 apart. | Header `pt 24 pb 8`; group block `mt 20`, header-to-cards 10, card gap 12. Count "14" in UI font tertiary 13 (it is a count, not a fact). |
| 16 | C | **Status bar** (D17) and **empty state** (D18). | As in §2. Add the ghost link "Import from ~/.ssh/config"-style secondary action where one exists (Tunnels: none needed). |
| 17 | C | **About** (06) is the best-finished page, with three nits: the `>_` tile is the most generic mark possible (see S4); the mono block repeats Version/OS from the table above it; three stacked containers use three treatments (tint, bordered table, grey block). | Keep table + buttons; show the mono block only after "Copy version info" is pressed, or drop its border-radius/fill to a plain mono paragraph. Content column 560 is right. |
| 18 | C | **Debt outside the screenshots** (D20). The pages I was not shown still carry the old outline language; the first time the owner opens the auth card or Files he is back in R1. | Mechanical pass: non-input `SEPARATOR_STRONG` → `BORDER`; r 3/4/5 on controls → `R_MD`; `files_panel.rs` uses `workspace::plate/keycap`. |
| 19 | C | Not done from R1, still wanted, in this order: sign-in dropdown (a lone checked chip still looks like a choice), palette 48 px input at 18 %, toasts, density levels, settings tab. | Unchanged specs (R1 §5.9, §5.13, §5.10). |

**Production safety check (UI_SPEC §5).** From code: PROD tabs carry the text plate; palette rows and the status
bar use filled plates; click no longer connects. Open points: #9 (a selected PROD card should state "Connect to
PROD" exactly as the palette footer does), #10, #14. I could not verify the strip, paste guard or close dialogs.

## 4. Signature improvements

Things that would make a screenshot recognisably MyXterm. All static; no timers, no idle animation; each renders
only on the event that changes it.

**S1. The selection line.** When a host is selected (card, list row or sidebar row), the status bar's left side
becomes that host's identity, drawn exactly like an identity strip: `[PROD]` filled plate · hop chain · kind, and
on the right the keys for it: `↵ Connect` · `⇧↵ New tab` · `⌘E Edit`. For a PROD host the first hint reads
**"↵ Connect to PROD"** in `PROD_TEXT`. This solves #9, shows the target *before* the keystroke (safety, not
decoration), teaches the keyboard, and reuses `hint()`/`env_plate()`. Files: `workspace.rs` `status_bar`.

**S2. Hop chain everywhere, one drawing.** UI_SPEC §17.2 promises `laptop › bastion01 › db03`; the cards say
"via bastion01" in a second font. One helper `hop_chain(user, host, jumps) -> Div`: mono 12, `user@` tertiary,
host `TEXT_SECONDARY`, each hop separated by a `chevron-right` 10 px tertiary, the final host in `TEXT`. Use it on
cards (line 2), list rows, the selection line, tooltips, the palette detail and the identity strip. Splitting
`user@` (dim) from the host (bright) also makes a column of addresses scannable, which nobody else does.
Files: `workspace.rs` (helper), `host_card`, `home_list_rows`, `palette_box`, `terminal_view.rs`.

**S3. Ruled group headers.** `DC-East  6 ─────────────────────────  5 prod · 1 staging`: name and count left, a
1 px `SEPARATOR` rule filling the row (`flex_1 h 1`), the environment summary right-aligned at the grid's edge.
With #5 the rule ends exactly where the last card ends. It gives the page the instrument-panel structure the
spec talks about, and moves the summary out of the name's way. Files: `workspace.rs` `section_header`.

**S4. A mark built from the band.** Replace `>_` with three stacked horizontal bars in a rounded square: solid,
hatched, dotted, the environment band that already is the product's safety idea (UI_SPEC §17.1 says it may carry
into the icon). One SVG in `assets/icons/`, used in About, first run and the empty Hosts state; later the app icon.
It is the only mark in this category that means something. Owner decision (identity): list it as pending, ship
it in About first.

**S5. Last-used as a fact, and the timing bar.** Line 2 of a card, right-aligned, 12 tertiary: "2 h ago" /
"never" (computed when the page renders, refreshed on tab activation only; UI_SPEC §10 forbids a clock). When the
last connect's timings exist, a 40 × 3 px static proportional bar (DNS · TCP · auth) sits beside it, the same
drawing as the diagnostics timeline (§17.4). The page then shows something the sidebar cannot. Needs the store to
keep `last_used` and optional timings; if that is not there yet, ship the text only.

## 5. Ordered implementation list

**Commit 1 — Hosts page and tokens (most visible; `workspace.rs`, `theme.rs`).**
1. Root text size 13 on `Workspace::render` root and `home_frame`; card name 13/500 (#1). `workspace.rs`.
2. `*_MARK` roles + test loop; card edge, summary squares, bands use them (#3). `theme.rs`, `workspace.rs`
   (`host_card`, `section_header`, `band`), `terminal_view.rs` band call sites.
3. Computed card columns, gap 12, header rhythm (#5, #15); Light card hover shadow (D2). `workspace.rs` `home`,
   `home_frame`, `host_card`; `theme.rs` (a `card_hover()` shadow).
4. List view: header, columns, cap 960, no band, `kind_icon`, order (#2). `workspace.rs` `home`,
   `home_list_rows`, `home_flat`.
5. Ruled group header (S3); kind icon only for non-SSH on cards/rows (#8). `workspace.rs`.
6. Grid/list toggle as the segmented control (D6). `workspace.rs` `home_frame`.

**Commit 2 — sheet, bar, sidebar (`session_editor.rs`, `command_bar.rs`, `workspace.rs`).**
7. Editor: "Local", w 680, `BORDER`, plane per theme, title 15, footer hints 12, icons off Cancel/Save,
   "required", no `min_h` gap (#4, #6). `session_editor.rs`; UI_SPEC §9 note.
8. Bar: search w 220 + keycaps, pin without fill, r 6; re-run the `fit` tests (the search width changes its
   numbers) (#11). `command_bar.rs`. Remove the duplicate ⌘K hint in `status_bar`.
9. Sidebar: single 14 px edge, child indent `+4`, folder counts, header nits (#7, D19). `workspace.rs`.
10. Both filter fields → `TextInput` (#12). `workspace.rs`, `text_input.rs` (h 28 / 32 variants if missing).
11. HC plate 1 px; Light PROD tint 0.14 with the test (#13, #14). `workspace.rs` `plate`, `theme.rs`.

**Commit 3 — behaviour and signature (`workspace.rs`, `terminal_view.rs`, tool views).**
12. Selection line in the status bar with "Connect to PROD" (S1, #9); status bar prose in the UI font (D17).
13. `hop_chain()` helper and its call sites (S2).
14. Typed `Banner { level, text }` at every call site, Error level (#10). `workspace.rs` and the views that set
    banners.
15. Empty state at 38 % (D18); About mono block and the band mark (#17, S4). `tunnels_view.rs`,
    `credentials_view.rs`, `about.rs`, `assets/icons/`.
16. Outline/radius debt pass over the unseen views; delete the `files_panel.rs` `plate`/`keycap` copies (#18).
17. Last-used text on cards and the list column (S5), if the store has the field; otherwise a task card.

After each commit: contrast test, then the real app in Dark, Light and HC at 1280 × 800 and at 900 × 600, and new
screenshots. **For Round 3 I need terminal screenshots** (use a demo shell with a neutral prompt, e.g.
`PS1='demo$ '` under a throw-away user name): local pane, PROD pane, 2 × 2 split with multi-input on, Files dock
open, palette open, a context menu, the theme picker, and the auth card. Until then "premium" is unproven where
it matters most.

## 6. What I am least sure of

- D1's "≈16 px" is read from scaled JPEGs plus the absence of a `text_size` in the code path; confirm in the
  running app before changing card height.
- The Light `*_MARK` values are guesses for hue; `C98500` in particular may fail 3:1 on white and need to go
  darker, at which point it turns brown again. If no amber passes, give Light staging the hatch pattern on the
  card edge instead of a brighter colour (form carries it, as §5 intends).
- #8 (dropping the SSH icon) reverses my own R1 anatomy. If a mixed inventory (many serial/telnet devices) is
  the common case for the owner's users, keep the icon column and thin it to `TEXT_TERTIARY` at 14 px instead.
- S5's timing bar may be noise at card size; build the text first and judge the bar on the real page.
