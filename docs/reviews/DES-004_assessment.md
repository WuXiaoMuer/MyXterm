# DES-004 visual polish: Claude assessment

Fable's review: `docs/design/fable/VISUAL_POLISH_R1.md` (round 1, written without seeing the app). This file is Claude's assessment; Fable's text is not edited.

## Adopted in v0.3 (2026-11-27)
| Fable item | What shipped | Deviation |
|---|---|---|
| 1 Core icons | 28 original 24-grid stroke SVGs (`apps/desktop/assets/icons/`), embedded via `AssetSource`; every text glyph in tabs, sidebar and Hosts replaced | Files dock rows still use text glyphs (item 9) |
| 2 Tab bar | Terminal-plane active tab, 2 px accent top line, type icon, environment strip on the left edge, close in the slot (always on active, on hover otherwise), no numeric prefix, pinned 40 px icon-only Hosts tab | Separators on every tab, not only between inactive ones; widths relayout immediately after a pointer close |
| 3 Planes | Chrome rows on `#151920`, sidebar `#191E26`, cards on the terminal plane, 1 px boundaries | — |
| 4 Plate + band | One `plate()` component (filled / outlined); band on cards (top), tabs (left), pane strip | Hatched staging band is drawn as dashes (6 on / 3 off), not diagonal hatching; greyscale-distinguishable, revisit with the Files header band |
| 5 Sidebar rows | 28 px single-line rows, uppercase section headers with counts, selection bar, inset filter with search icon and clear button, outlined plates, footer with count | No `/` keycap (no `/` binding yet: a hint for a key that doesn't work would lie) |
| 6 Hosts home | Header (title + count, search, Local / Import / New host), folder sections with environment mix plates, 264×92 cards with kind tile, band, address, `› via` hop, open dot; flat ranked results while searching with folder path | No Recent / Favorites yet (no history or favourite flag stored); no grid/list toggle; no hover action buttons; no virtualization (fine at demo scale, required before 10k) |
| 7 First run | Four 284×72 tiles (Import MobaXterm, ~/.ssh/config, New SSH host, Local terminal) and the ⌘K hint | No auto-detection count for MobaXterm files |
| 8 Keycaps | `keycap()`/`hint()` in status bar, sidebar footer, Hosts search, first run | — |
| 10 Demo mode | `MYXTERM_DEMO=1`: 14 invented hosts on RFC 5737 networks in a temp store; test enforces reserved addresses | Terminal default scheme and 8/6 px padding **not** adopted yet: Fable flagged the scheme as not contrast-checked |

## Not adopted / open
- Kind per session (firewall, database, …): all SSH hosts show `server` until the session model has a `kind` field (M07).
- Files dock restyle (item 9) and terminal scheme (4.5): next pass.
- Card keyboard grid navigation uses the tree's up/down order (shared selection), not 2-D arrows.

## Verification
Rendered release build inspected in demo mode on macOS (dark theme only). Light / high-contrast themes, hover states and keyboard focus on cards were not
inspected this round (the screen locked during the session). Not verified on Windows or Linux.
