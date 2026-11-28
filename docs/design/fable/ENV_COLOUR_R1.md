# Environment colour R1: quieter lists, output colouring, Light theme, folder glyph

Reviewer: Fable (`claude-fable-5-2`), 2026-11-28. Branch `feature/v0.4-tree-polish` at `da005fb`.
Read: the four screenshots in `env-colour-r1-before/` (1440 × 900, 1x), `theme.rs` (tokens, `tint`, the contrast
test), `workspace.rs` (`plate`, `env_plate`, `env_style`, `mark_of`, host card, `section_header`),
`sidebar_tree.rs` (`folder_row`, session row), `crates/highlight/src/lib.rs`, `role_colour` / `apply_highlight`
in `terminal_view.rs`, `crates/terminal/src/palette.rs`, UI_SPEC §5 and §9, SESSION_TREE_R1 §1.7, §2.5, §3.
Nothing was built or run. Contrast figures are WCAG 2.x ratios I computed with the same formula as the test in
`theme.rs` (tints blended per channel in sRGB). I saw no high-contrast screenshot and no Light terminal screenshot;
everything said about those is from tokens, not from pixels. Proposed colours are computed, not seen: §8.

This review amends: DES-007 §2.3 ("tinted everywhere else"), SESSION_TREE_R1 §1.7 ("no folder icons") and §3.3
(cards), UI_SPEC §9 (Light palette). It does not weaken any filled PROD surface.

## 0. Verdict

The owner is right, and the cause is mostly **repetition and shape, not the token values**. Do the Proposal's
direction (colour in lists belongs to PROD), with four corrections:

1. **No folder roll-up.** It makes "no marker" mean two things (unclassified, or lab by its folder). Unclassified is
   the state an engineer must notice, because an imported host with no tag may be production. Quiet markers make
   the roll-up unnecessary.
2. **Cards: drop the coloured edge for non-PROD, keep a text marker.** The Proposal keeps the edge and drops the
   label, which leaves colour as the only per-card signal in a mixed group ("4 staging · 1 prod" does not say
   which card). That breaks a stated constraint.
3. **Output colouring: the loudness problem is the number of hues per line, not bright versus normal.** Three
   address/interface/URL hues go to an opt-in profile. Roles must not map to raw ANSI indices without a contrast
   guard; `Muted = ANSI 8` is already below 4.5:1 in both bundled palettes and invisible in Solarized-type themes.
4. **Alternative A is rejected.** Lower alpha on 18 plates leaves 18 plates. It also pushes PROD down with the
   rest, which is the opposite of the goal.

Two existing defects found on the way, both in Light and both outside the current test's planes:
PROD plate text on a hovered or selected sidebar row is 4.26:1 (needs 4.5), and `STG_MARK` on a hovered or
selected row is 2.89 / 2.87:1 (needs 3). The test checks TERMINAL, APP, SURFACE, RAISED only; rows hover.

## 1. Diagnosis (question 1)

What the screenshots show, in order of weight:

- **Density of plates.** Sidebar: 18 filled shapes in 19 rows. With the Hosts page open the same 19 hosts are on
  screen twice: 36 plates, 17 coloured card edges, 5 summary squares. Three hues at equal strength, so PROD (the
  only one that protects anything) has no rank.
- **The plates are ragged.** They sit directly after the name, so their left edges fall at 15 different x
  positions. A ragged column of filled shapes is what reads as "spray". Right-aligned, the same marks form one
  quiet column and PROD can be scanned top to bottom. This is not in the Proposal and matters as much as the fill.
- **Fill + semibold + caps + saturated text, all at once**, on a mark whose job (for LAB and STG) is reference
  information. Each of the four is a loudness device.
- **Saturation is the smaller part.** `STG 0xE9A23B` and `LAB 0x35BFAA` are fine as 6 px marks and 3 px bands. They
  are too strong as 30 × 18 px tinted boxes repeated per row. I do not change the Dark tokens.
- **Missed: the address appears on 3 of 19 sidebar rows** (`db03`, `build-07`, `nas.home`) because `show_detail`
  depends on the name length. It reads as an anomaly, and it pushes one PROD plate far right of the others.
- **Missed: the open mark is still `dot(color::OK)`**, a round green dot that will sit beside teal LAB marks
  (SESSION_TREE_R1 §4 P1 #7, not built). Not visible in these shots (nothing is open) but it lands in the same
  column this review cleans up.
- **Terminal:** 10 lines carry about 25 coloured spans in 6 hues plus the shell's own prompt colours. Every line
  has at least two hues. Nothing is ranked, so the lines that matter (3, 4, 5 and 8 of the log) do not stand out.

One limit of the whole approach, stated so nobody is surprised: an estate that is 80 % PROD will still show a red
plate on most rows. That is correct; the fix there is the user's folder structure, not a quieter PROD.

## 2. Lists: spec (questions 2, 3)

**2.1 Two forms, chosen by environment, in every list** (sidebar tree, Hosts cards, Hosts list view, tunnels
list `tunnels_view.rs:436`, "Move to…" and bulk lists). Identity strip, tab, palette rows, confirmations, auth
card and editor header stay **filled** exactly as now.

| | PROD | STG, LAB | Custom tag | None |
|---|---|---|---|---|
| Form | tinted plate, as today | **quiet marker**: 6 × 6 px square, radius 1, then the label | label only, no square | nothing |
| Label | `PROD_TEXT`, 11 px semibold | `TEXT_SECONDARY`, 11 px medium, caps | `TEXT_SECONDARY`, 11 px medium, caps | |
| Mark colour | tint of `PROD` | `STG_MARK` / `LAB_MARK` | | |
| High contrast | 2 px outline in `PROD` (see 2.6) | same marker; label `TEXT` | label `TEXT` | |

Marker geometry: height 18, square and label centred, gap 5, no left padding, right padding 5 (so its label ends
on the same x as the text inside a PROD plate). `TAG` size, so 12 px on Windows. No fill, no border, no hover
state of its own. The label is not tertiary: UI_SPEC §9 forbids 11 px in the tertiary colour.

Why a square and not a dot or coloured text: the open-session mark is a round dot; the group summary already
uses this exact square (`section_header`), so it is one vocabulary; and coloured 11 px text in a column is still a
column of amber and teal. The square is the colour, the label is the meaning.

**2.2 Right-align it.** In sidebar rows the name takes `flex_1`; the marker or plate sits at the row's right edge,
before the open mark. Same in the list view (its own column).

**2.3 Contrast** (worst case in brackets is the hovered or selected row):
- Dark: label `0xB0B4BD` 8.47 on SURFACE (6.73 on SELECTED); `STG_MARK` 8.13 (6.45); `LAB_MARK` 7.70 (6.11);
  PROD plate text on its 16 % tint 5.64 (4.57).
- Light, with the §6 tokens: label 6.91 (6.06); `STG_MARK 0xA36B00` 3.64 (3.19); `LAB_MARK 0x0C7A6C` 4.22 (3.70);
  PROD plate text `0x961E17` on its 14 % tint 5.55 (4.92).
- HC: label 16.9 (9.45); marks `0xFFC233` 12.3 (6.86), `0x6FF0F0` 14.5 (8.12).

**2.4 Tokens.** Dark: no change. Light: §6. HC: no change. Do not desaturate STG/LAB: as small marks they need
their chroma to stay apart from each other and from `OK`/`WARN`.

**2.5 No roll-up** (question 2). Reasons, in order:
1. Absence must keep one meaning. Today "no marker" = unclassified. With roll-up it also means "same as
   siblings". `build-07` (unknown, may be prod) and `lab-r1` (known lab) would look identical.
2. A row's look would depend on its siblings: add one STG host to Lab and six LAB markers appear on rows nobody
   touched. Filter results, a flat "Recent" group and a drag chip each need their own rule for putting it back.
3. It pre-empts real inheritance (SESSION_TREE_R1 §1.7), where a folder plate means "this folder sets the
   environment". A derived plate that looks the same but sets nothing is a trap for that later feature.
4. With 2.1 and 2.2, six `▪ LAB` in a right-aligned column cost almost nothing. The problem roll-up solves is gone.

Folder rows get one environment signal instead, and it is about PROD: **a collapsed folder that contains PROD
sessions shows "N prod"** in `PROD_TEXT`, 12 px, before the count (recursive; from the index, not per frame).
Collapsing must not hide production. Expanded folders show nothing. When folder inheritance ships, the folder's
own default uses the forms in 2.1 (PROD plate / quiet marker) per SESSION_TREE_R1 §1.7.

**2.6 Fix while here.** `plate()` documents a 2 px HC outline and draws `border_1()`. Make it 2 px.

**2.7 Sidebar address.** Decide per sidebar, not per row: show the address column only when the sidebar is at
least 320 px wide; below that never (tooltip, card and editor have it). Removes the 3-of-19 anomaly.

**2.8 Open mark.** Replace the green dot with a 6 px ring (1.5 px stroke) in `TEXT_SECONDARY`, as SESSION_TREE_R1
§4 P1 #7 asked. Green stays for "connected ok" in the strip.

## 3. Cards (question 4)

A card states its environment three ways today. Keep one per environment plus the group summary:

| | PROD card | STG / LAB card | Custom | None |
|---|---|---|---|---|
| 3 px left edge | **yes** (`PROD_MARK`, solid) | **no** | no | no |
| Top-right | tinted `PROD` plate | quiet marker (2.1) | label | nothing |
| Group summary | yes | yes | yes | |

- The edge becomes a PROD-only device, so a red edge means exactly one thing and a wall of cards has a few red
  edges, not 17 coloured ones. This also removes the three-colour stripe pattern that makes the Light page busy.
- Summary: keep (it is plain text and already quiet). **Order by severity, PROD first**; DC-West currently reads
  "4 staging · 1 prod". The square before "prod" may stay.
- Hosts list view (`workspace.rs:4089`): same rule, edge for PROD rows only, marker column right-aligned.
- Not environment, same cards: non-SSH cards show the kind twice (glyph before the name, and the word "rdp" /
  "vnc" / "telnet" / "mosh" on line 2), and the glyph pushes five names 24 px right so names no longer share a
  left edge. **Drop the glyph on cards, keep the word.** This amends my SESSION_TREE_R1 §3.3 row "Hosts cards".
- Name and host are both `TEXT` (host in bold-looking mono). Two bright strings per card compete. Host →
  `TEXT_SECONDARY` on cards; keep it bright in the selection line and the strip, where it is the subject.

## 4. Output colouring (question 5)

**4.1 What is wrong.** Loudness here is hue count. Moving Success/Address/Interface/Url from bright to normal
ANSI changes luminance by a quarter and leaves six hues on every line. In the bundled Dark palette bright yellow
`0xF6D58E` is also pale enough to read as body text, so the current Warning is the weakest role, not a loud one.

**4.2 Profiles.** One setting (global default, per-session override), three values:

| Profile | Roles drawn | Default |
|---|---|---|
| Off | none | |
| **Standard** | Error, Warning, Success, Muted | **yes** |
| Rich | Standard + Address, Interface, Url | opt-in |

Addresses and interface names occur on nearly every line of network output; a hue present on every line carries
no information and hides the two that do. Rich is one click away for people who want the MobaXterm look. In
Standard a URL keeps its hover underline and open action if one exists; it just has no resting colour.

**4.3 Mapping** (ANSI index of the active scheme, so user schemes carry over):

| Role | Now | Spec | Bundled Dark, contrast on `0x0E0F12` |
|---|---|---|---|
| Error | 9 | 9 (keep) | `0xFF9C91` 9.5 |
| Warning | 11 | **3** | `0xE3BE6C` 10.8 |
| Success | 10 | **2** | `0x7FCB8A` 9.9 |
| Address | 14 | **6** (Rich) | `0x55C4C8` 9.2 |
| Interface | 13 | **5** (Rich) | `0xC792E0` 7.9 |
| Url | 12 | **4** (Rich) | `0x6FA8F5` 7.8 |
| Muted | 8 | **derived, see 4.5** | `0x94989E` 6.6 |

Error stays on 9: the owner did not complain about red, and in legacy schemes normal red is the unreadable one.

**4.4 Contrast guard (required, answers the 16-colour question).** Resolve the seven role colours once when the
palette is set (not per frame, no allocation): take the mapped index; if its contrast against the palette
background is below 4.5:1 try the other member of the pair (normal ↔ bright); if that also fails use the default
foreground (the role is then not drawn). Numbers on a black background: xterm blue `0x0000EE` 2.2, its bright
`0x5C5CFF` 4.4 (both fail, Url falls back to plain text); xterm red `0xCD0000` 3.6, bright `0xFF0000` 5.3 (Error
stays red); VGA magenta `0xAA00AA` 3.3. Without the guard, Rich in a classic scheme prints URLs nobody can read.

**4.5 Muted must not be ANSI 8.** Bundled Dark `0x6E7A8C` is 4.4:1 and Light `0x6F7887` is 4.3:1: below the text
minimum, on timestamps, which engineers read to correlate events. VGA bright black is 2.6:1; Solarized's is 1.3:1
against its own background, so timestamps disappear. Spec: `muted = mix(fg, bg, 0.65)` in sRGB, raised in 0.05
steps until it is at least 5:1 or equals fg. Dark gives `0x94989E` (6.6). Light with the §6 background needs
0.70: `0x5E6267` (5.4).

**4.6 Rule quality** (not colour, but it decides how much gets coloured). Success is the noise source in normal
output: `up`, `ok`, `active`, `running`, `enabled`, `ready`, `full` match healthy `show` output on every line.
Error has false positives that will train people to ignore red: `idle` (every `show users`, `top`), `down`
inside prose, `drop`, `blocked` (normal STP), `killed`. Warning has `notice` (a benign syslog level) and
`connect`. Recommendation: in Standard, Success only from the `network` and `syslog` state phrases (`changed
state to up`, `Established`, `FULL/DR`), not the generic word list; move `idle`, `notice`, `connect` out of the
generic sets. Measure on the fixture corpus: spans per 100 lines before and after.

## 5. Other things in these screenshots (question 6)

1. **Local row geometry.** `zsh this Mac` is a 128 px pill (x 6 to 134) while every other row spans the sidebar.
   Its selection fill and focus ring therefore have a different shape from all other rows. Make it a full row.
2. **`LOCAL` three times** on the terminal screen (strip, status bar, sidebar heading) for the least risky pane
   there is. Drop it from the status bar when the focused pane is local; the strip already says it.
3. **Section labels "Local" / "Saved"** are 12 px tertiary at the same x as folder names and read as two more
   rows. Either caps 11 px secondary with 12 px above, or drop "Saved" (the folders are self-evident).
4. **Sidebar and Hosts page duplicate each other** when Home is active. Keep the layout (owner decision), but this
   is why the quiet marker matters twice.
5. **Summary vocabulary:** plates say `STG`, the summary says "staging". Fine as prose; keep it lower-case and
   never coloured.
6. Hosts page, last row: `Other hosts` cards are clipped by the status bar with no bottom padding. Add one grid
   gap of scroll padding.

## 6. Light theme (scope addition)

**6.1 Diagnosis** (`hosts-light.png`). The implementer's read is right; I would rank it differently:

1. **The largest area is the brightest.** The page is `0xFCFCFA` and the cards `0xFFFFFF`: 1.03:1 apart, so tone
   separates nothing and the work is done by lines. Each card has a border, a shadow and a coloured edge: 19 cards
   × 3 hard marks on a field at 97 % luminance. That is the "hard edges" feeling.
2. **Planes are inverted relative to attention.** Bars are the darkest plane, the content the lightest, and the
   content is where the eye rests for hours. The terminal shares the page token, so a full-screen Light terminal
   is a 97 % luminance field.
3. **Text is 16.7:1 on cards** (`0x1B1A18` on white) and the host is in near-bold mono at the same strength. On a
   glossy 500-nit panel that is glare, and the tertiary text beside it is 6.0:1, so the range inside one card is
   very wide.
4. Coloured edges in Light are the darker `*_MARK` tones on white: maximum chroma contrast. §3 removes 12 of 17.

**6.2 Approach.** Lower every plane about 5 %, widen the page-to-card step so cards separate by tone, never use
pure white, bring primary text down, and make tertiary text **darker** (it must hold 4.5:1 on the now darker hover
and selected planes; the hierarchy narrows from both ends). Cards in Light: **no border**, keep the e1 shadow;
border stays in HC. The search field and other inputs keep `CONTROL_BORDER` (they are inputs).

**6.3 Tokens** (`resolve()`, `Theme::Light`). Unlisted roles unchanged.

| Role | Now | New | | Role | Now | New |
|---|---|---|---|---|---|---|
| TERMINAL | FCFCFA | **F0EFEB** | | TEXT | 1B1A18 | **26251F** |
| APP | EDECE8 | **E1E0DA** | | TEXT_SECONDARY | 4E4B46 | **4F4C46** |
| SURFACE | F5F4F1 | **E8E7E2** | | TEXT_TERTIARY | 66635D | **5C5953** |
| RAISED | FFFFFF | **FCFBF9** | | ACCENT | 3451C7 | **2F49B8** |
| HOVER | E8E6E1 | **DBD9D2** | | OK | 146C36 | **11612F** |
| SEPARATOR | E3E1DB | **D8D6CF** | | WARN | 815400 | **744B00** |
| BORDER | D6D3CC | **CBC8C0** | | ERROR | B3261E | **A8231B** |
| SEPARATOR_STRONG | 85827B | **777469** | | PROD_TEXT | B3271E | **961E17** |
| CONTROL_BORDER | 7D7A73 | **75726B** | | STG | 855800 | **754D00** |
| SELECTED | DFE5FA | **D3DCF6** | | LAB | 0A6B5F | **096055** |
| LOCAL | 77746D | **6B6862** | | BROADCAST | A3166F | **981467** |
| PROD_MARK | D9363C | **CF2F35** | | STG_MARK | B87A00 | **A36B00** |
| LAB_MARK | 0E8A7A | **0C7A6C** | | PROD (fill) | C62F35 | unchanged |

**6.4 Contrast with the new set** (TERMINAL / APP / SURFACE / RAISED / HOVER / SELECTED):

| | T | A | S | R | H | Sel |
|---|---|---|---|---|---|---|
| TEXT | 13.4 | 11.6 | 12.4 | 14.9 | 10.9 | 11.2 |
| TEXT_SECONDARY | 7.44 | 6.47 | 6.91 | 8.27 | 6.06 | 6.25 |
| TEXT_TERTIARY | 6.07 | 5.28 | 5.64 | 6.75 | 4.94 | 5.10 |
| ACCENT | 6.60 | 5.74 | 6.13 | 7.34 | 5.38 | 5.55 |
| OK / WARN | 6.58 / 6.64 | 5.72 / 5.78 | 6.11 / 6.17 | 7.32 / 7.39 | 5.36 / 5.41 | 5.53 / 5.58 |
| ERROR | 6.25 | 5.43 | 5.81 | 6.95 | 5.09 | 5.25 |
| STG / LAB (text) | 6.48 | 5.63 | 6.02 | 7.21 | 5.28 | 5.44 |
| BROADCAST | 6.94 | 6.03 | 6.45 | 7.72 | 5.65 | 5.83 |
| PROD_MARK | 4.44 | 3.86 | 4.13 | 4.94 | 3.62 | 3.73 |
| STG_MARK | 3.92 | 3.41 | 3.64 | 4.36 | 3.19 | 3.29 |
| LAB_MARK | 4.54 | 3.95 | 4.22 | 5.06 | 3.70 | 3.82 |
| CONTROL_BORDER | 4.17 | 3.63 | 3.88 | 4.64 | 3.40 | 3.51 |
| SEPARATOR_STRONG | 4.07 | 3.54 | 3.78 | 4.53 | 3.31 | 3.42 |
| PROD_TEXT on 14 % PROD tint | 5.95 | 5.22 | 5.55 | 6.55 | 4.92 | 5.06 |
| STG / LAB on own 10 % tint | 5.6 | 4.9 | 5.2 | 6.2 | 4.6 | 4.75 |
| ERROR on own 10 % tint | 5.33 | 4.65 | 4.94 | 5.88 | **4.38** | 4.51 |

Plane steps: card on page 1.11 (was 1.03), sidebar to page 1.08, hover on sidebar 1.14, selected on sidebar 1.11
(plus hue), bars to sidebar 1.07. White on `ACCENT_FILL 0x3B5BDB` 5.67, on `PROD` 5.44; `ON_FILL` white on the new
STG / LAB / BROADCAST fills 7.4 or more. Body is over 7:1 everywhere, as UI_SPEC §9 requires. One figure is under:
an ERROR-tinted plate on a hovered row (4.38); I know of no such plate in a hoverable row today, the test should
say so explicitly rather than skip the plane.

**6.5 Light terminal scheme** (`Palette::light()`): background must follow to `0xF0EFEB`; foreground
`0x1E242D` is then 13.6:1, keep it. Bright black, red, green, yellow and magenta drop under 4.5 on the new background and bright blue and cyan
are marginal; replacements with their ratios: 8 `0x646D7B` 4.55 · 9 `0xC4343A` 4.68 · 10 `0x1A7439` 5.07 · 11 `0x8F5D00` 4.89 ·
12 `0x2F5FC0` 5.19 · 13 `0x9444B2` 4.89 · 14 `0x0F7078` 5.06. Normal 1 to 7 pass unchanged (lowest: green 4.68).
Selection `0xC9D7EE` is 1.29:1 against the new background; I did not check what `check()` requires of it.

**6.6 What I am not sure of.** `0xF0EFEB` for the terminal is a judgement: softer than now, still paper. If the
owner finds the terminal grey, split the role (page `0xF0EFEB`, terminal `0xF6F5F2`) instead of raising both;
all text figures above only improve on the lighter value.

## 7. Folder glyph in the tree (scope addition)

I wrote "no folder icons" in SESSION_TREE_R1 §1.7. The owner asks for one and the screenshot supports him: a
folder and a host differ only by a 12 px chevron and a weight. The part of §1.7 that stands is "no folder
**colours**": no per-folder colour, no user-chosen folder tint.

**7.1 Choice: a filled folder silhouette in one fixed, low-chroma slate.** Between (b) and (c).
- Not (a), saturated Finder blue: at 10k sessions it is hundreds of saturated marks; the accent blue already
  means selection, focus and the primary action; and it would be the strongest colour in a sidebar this review
  just reduced to "red means PROD". Finder itself uses plain tinted glyphs in its sidebar; the blue folders are
  in the content area.
- Not (b), outline: kind glyphs are outlines. SESSION_TREE_R1 §3.1 rule 2 is "silhouette first"; **filled versus
  stroked** is the strongest separation available at 16 px and needs no colour at all.
- So: filled, and a slate with a blue cast, which is as close to "the blue folders" as the slot rule allows. It
  is one fixed token, never an environment or status colour, never user-set.

**7.2 Spec.**
- Asset `assets/icons/tree-folder.svg`, 16 × 16 grid, **filled**, no stroke, 1 px clear margin. Starting path:
  `M2 4.5A1.5 1.5 0 0 1 3.5 3h2.6a1.5 1.5 0 0 1 1.06.44L8.2 4.5h4.3A1.5 1.5 0 0 1 14 6v5.5a1.5 1.5 0 0 1-1.5 1.5h-9A1.5 1.5 0 0 1 2 11.5z`
  (tab at top left, body below). Shown at 16 px. The existing 24-grid stroked `folder.svg` stays for menus.
- `tree-folder-open.svg`: same outline at 1.5 stroke with a filled front flap (lower two thirds, top edge slanted).
  **Used only for the drop target.** `tree-folder-empty.svg` is not needed: see "empty" below.
- New role `FOLDER`: Dark `0x8793AE` (5.71 on SURFACE, 4.66 on HOVER, 4.53 on SELECTED) · Light `0x66738F` (3.84,
  3.37, 3.47) · HC `0xEDEDED` (16.9, 12.9, 9.45). Non-text mark, minimum 3:1, met everywhere.
- **One glyph, closed, whether expanded or not.** The chevron stays and is the only expansion signal: it is the
  click target, it is what tree users expect, and two things flipping per toggle is motion without information.
- **Columns.** `x0(d) = 8 + 14·d`. Every row: a 14 px slot at `x0` (12 px chevron for folders, empty for
  sessions), then the 16 px glyph at `x0 + 14`, gap 8, name. Folders and sessions at the same depth share one
  glyph column, and a child's glyph is exactly 14 px right of its parent's. Remove the `+4` that session rows add
  at depth > 0. Cost: 14 px of name room for root sessions, 10 px for nested ones; update the `room` estimate.
- Folder name stays as now (weight carries "container"); count stays right-aligned, tertiary.
- **Selected row:** glyph unchanged (no accent tint for "the folder that holds the selection": that is a second
  selection signal and it moves when the user did not act on the folder).
- **Drop target during a drag:** the existing row highlight, plus the glyph switches to the open variant in
  `ACCENT`. A refused target (locked, read-only, into itself) shows no change and the not-allowed cursor, as now.
- **Empty folder:** same glyph at 50 % opacity and the count `0`. Not a hollow variant: hollow would be an outline
  and read as a session kind.
- **Cut** (pending move): the whole row is already at 50 % opacity; nothing extra.
- **Locked arrangement:** no per-folder change; the lock is shown once in the sidebar header. A **read-only**
  folder (`~/.ssh/config`, later dynamic inventory) gets the existing 12 px `lock` glyph after the name in
  `TEXT_TERTIARY`, as the Hosts group header already does.
- HC: same filled glyph in `TEXT_SECONDARY`; drop target uses `TEXT` plus the 2 px outline.

**7.3 Roll-up plate next to the icon: no** (§2.5). The folder row's right side is: "N prod" when collapsed and
it holds PROD, then the count. Nothing else until folder inheritance ships.

## 8. Acceptance checks

Automated:
1. Extend `every_theme_meets_contrast_on_every_plane`: text roles, env marks and plate-on-tint also on **HOVER
   and SELECTED**; add `FOLDER` (3:1); Light tint alpha for PROD 0.14. It must fail on today's Light tokens
   (PROD plate 4.26, `STG_MARK` 2.89) and pass on §6.3. Any plane/role pair that is exempt is listed by name.
2. Unit test for the marker form: `prod`/`production` → tinted plate; `staging`, `lab`, `dev`, `test` → quiet
   marker with a square; custom tag → label without square; none → no element. Same function for every list.
3. Filled call sites unchanged: a test (or grep-style assertion) that strip, tab, palette, confirmation, auth
   card and editor header still call `env_plate(_, true)`.
4. Tree index: collapsed folder with k PROD descendants reports k; expanded reports none; no roll-up field exists.
5. Card: PROD entry has an edge, non-PROD has none; summary lists PROD first.
6. Highlight: role table resolved once per palette; for xterm, VGA and Solarized-dark fixture palettes every drawn
   role is at least 4.5:1 or equals fg; Muted at least 5:1 or equals fg; Standard draws no Address/Interface/Url
   span. The counting-allocator frame test still reports zero.
7. `Palette::light()` background equals Light `TERMINAL`; `check()` passes with the §6.5 values.
8. Spans per 100 lines on the fixture corpus, before and after 4.6, recorded in the PR (no target; report it).

By eye, on the real app, Dark + Light + HC, at 1x and 2x (new screenshots beside the "before" set):
9. Sidebar: the only filled shapes in the env column are PROD plates; markers and plates share one right edge;
   no address on any row at 260 px.
10. Hosts page: count the red edges; it must equal the number of PROD cards. No card shows a kind glyph.
11. Light: no surface is `#FFFFFF`; cards are distinguishable from the page with the border removed. If they are
    not at 1x on an external non-Retina panel, restore `BORDER` on cards rather than darkening the page further.
12. Folder glyph at 16 px 1x: the tab is visible (not a rounded rectangle), and a folder is distinguishable from
    `kind-local` (the framed prompt) in greyscale.
13. `terminal-highlight` sample in Standard: log lines 3, 4, 5 and 8 are found first. Same sample in Rich for comparison.
14. HC: PROD outline is 2 px; quiet markers and folder glyphs visible on a selected row.

Not verified by me: any pixel of the proposed colours (all are computed), the SVG paths at 16 px, the HC theme
and the Light terminal as rendered, GPUI's handling of a filled path through the icon tinting code, and what
`palette::check()` asserts for selection and search colours.
