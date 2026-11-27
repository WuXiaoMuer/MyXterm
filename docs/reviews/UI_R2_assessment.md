# UI review R2 assessment (Claude)

Fable's review is appended to [`../design/fable/UI_REVIEW_R2.md`](../design/fable/UI_REVIEW_R2.md), after the double rule (not edited here).
The verdict was **not passed** (3 blockers). This file records what was done.

## Blockers: fixed and verified in the running app (2026-11-27)
| Finding | Fix |
|---|---|
| B1 Multi-input: PROD panes were included after a second toggle; the warning lived in the shared banner; the amber ring replaced the focus ring | PROD panes are **excluded by default** and get a "NOT RECEIVING · PROD" badge. Including them is a separate control in the strip that needs a second click. A **persistent strip** inside the tab shows "typing goes to N of M panes" with a Stop button (the banner is no longer used). Focus is a separate inner accent ring. Panes added while multi-input is on follow the same rules. |
| B2/B3 Close guard: Enter disconnected by default; the PROD variant had no keyboard path | **Cancel is selected** first. Tab or arrows move between the two buttons, Enter or Space presses the selected one, Esc cancels. This is the same for PROD. Closing a single live pane in a split now asks too (that was a gap). |
| F2.1 Tunnels and Network tools were missing from the command list (unreachable on Windows/Linux) | Added. A test asserts every tool tab is in the shared list. Root cause: an unchecked text patch silently matched nothing; patches now assert. |

## Quick wins done
- The palette no longer stretches to its maximum height.
- Previous pane uses ‹; Zoom out uses −; Clear scrollback uses ↻.

## Next (Fable's ordered list, adopted)
1. Focus ring and tab stops for buttons, chips, tiles, cards and menu rows.
2. Runtime `Theme` with role tokens (light / high contrast), and control borders ≥ 3:1.
3. Tunnel carrier picker (searchable, no PROD preselection).
4. Type floor (no 10–11 px for meaningful text).
5. Session editor height, and serial presets above the fields they set.
6. Tool-page consistency (width, header, action placement).
7. Broadcast colour token (#F06FC6), separate from WARN and staging.
8. Labelled toolbar at ≥ 1360 px.
9. Hosts list view.

## Deviation
- Docked inspector for Edit: deferred. A prototype round is scheduled after the theme work.
