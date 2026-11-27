# FTP/FTPS + Commander, round 1: Claude's response (slice 1)

Author: Claude Code (implementer). Date: 2026-11-28. Responds to `FTP_COMMANDER_R1.md` (Fable; not edited).
Scope built: Fable's step 1 (§3 Q7, §4 "In (step 1)"): the Commander over the SFTP the app already has. Nothing
about FTP, the `RemoteFs` trait or a standalone SFTP session kind was started (steps 2-4).

## Order followed
1. **Folder copy in the engine (M1)**: `crates/files/src/tree.rs`. A folder is one queue item walked lazily: one
   listing in memory plus the stack of folders still to visit; each regular file becomes a file transfer of its own and
   goes through the unchanged temp-file / verify / conflict / cleanup code. Links are never followed (inside the tree,
   at the top, or as an existing target); every folder is re-checked (`lstat` + canonical path) right before it is
   listed; specials and unrepresentable names are skipped and counted; caps `MAX_FOLDER_ENTRIES` = 100,000 and
   `MAX_FOLDER_DEPTH` = 64 stop the walk with a reason. Empty folders are created; an existing folder is merged into and
   each file conflict is asked (files share the folder's batch, so "apply to all" covers the folder). Cancel stops the
   running file before its next chunk and the walk at once. One `FolderDone` summary per folder.
2. **Move (M9)**: `Mode::Move`. The source of a file is removed only after its verified commit and only if it is still
   the regular file that was copied (size + mtime); a link source is kept. Source folders are removed deepest first and
   only when empty, so failures, skips and links keep their folder; the summary says "moved N of M, K left in place".
3. **Per-connection model (M2)**: `apps/desktop/src/file_conn.rs`. One `FileConn` entity per SSH pane owns the engine,
   state, queue, history, conflict cards and checksum setting; the dock (`FilesPanel`) and the Commander observe it.
   Generations come from the model, so the two views never take each other's listings.
4. **`FileList` (M3)**: `apps/desktop/src/file_list.rs`. Virtualized rows, sort, cursor, marks, columns that drop
   perms → modified → size as the list narrows, generic over the owning view (`ListHost`). The dock is now one
   `FileList`; the Commander is two. Names are shown escaped (control, bidi, edge spaces: m5) on rows and cards.
5. **Local source (M10)**: `myxterm_files::local`. `std::fs` only, links described not followed, 100k cap with a
   "truncated" flag, non-UTF-8 names counted and not shown (the M6 rule applied locally), single-name operations that
   never replace, permanent delete bounded and link-safe. Listings and operations run on a background thread.
6. **Commander tab**: `apps/desktop/src/commander.rs` (details in its module doc).

## Decisions (each with its reason)
- **F6 = Move** inside a Commander list, as recommended in Q4/M8; UI_SPEC §6 amended (Shift+F6 still cycles regions;
  Cmd/Ctrl+F6 cycles forward everywhere). Region cycling itself is not implemented yet, so nothing is taken from it today.
- **Non-F aliases**: Copy ⌘⇧C / Alt+Shift+C, Move ⌘⇧X / Alt+Shift+X, New folder ⌘⇧N / Alt+Shift+N, Delete ⌘⌫ / Delete.
  Chosen outside the global bindings of `main.rs` and R1 §4.2 on macOS; off macOS Ctrl+Shift letters are mostly taken,
  so Alt+Shift (never Ctrl+Alt: AltGr). Shown in the function bar tooltips.
- **Enter defaults**: off PROD, Enter runs Copy, Move and Move-to-Trash (Q4); a permanent delete defaults to Cancel; on
  PROD nothing is selected and the button needs two presses. "PROD involved" = target of a copy, either side of a move,
  the side of a delete (`OpCard::prod_rule`, tested).
- **Trash without a new crate**: macOS 15+ ships `/usr/bin/trash` and Linux desktops ship `gio trash`; both are run with
  structured arguments and absolute paths only (no shell). No `cargo deny` change was needed. Where neither exists
  (older macOS, Windows, minimal Linux) or the volume has no trash, the card says the delete is permanent and shows the
  count. Windows Recycle Bin: not implemented.
- **Menu placement**: the Session menu is at its 12-row cap (palette test), so "Open in Commander" is in **Tools**, the
  palette and the dock header, not in Session.
- **Commander lifetime**: bound to its pane's `FileConn`; when the SSH tab closes, the engine reports the end, the remote
  panel shows "Disconnected · its tab was closed", and Reconnect is offered only while the tab is alive. One Commander
  per connection (opening it again focuses the existing tab).
- **Conflict cards in the Commander** take the keyboard only if the Commander already has focus (the dock's rule from
  PTY_TAP_AND_FILES_R1), with the safe default (Skip; nothing on PROD); the active panel never changes on a background
  event. This is a deliberate reading of acceptance test 7; please challenge it if a conflict should never take focus.
- **Engine behaviour change**: `upload_batch`/`download_batch` now accept folders (the old "folders can't be uploaded
  yet" failure is gone; that one existing test was updated accordingly, and the test harness now also skips the new
  `FolderProgress` events). The file-transfer code paths are otherwise unchanged and all other existing engine tests
  pass as they were.

## Acceptance tests (§6, step 1): what exists
| # | Status |
|---|---|
| 1 keyboard F5 of files + folder, SHA-256 equal | engine part tested (`folders_copy_both_ways…`, SHA-256 on); keyboard path covered by key-map and card tests only, not driven end to end |
| 2 tree with empty folders, link loop, big tree, bounded, cancel | tested: empty folders, link loop not followed, 1,200 files (> queue cap), cancel leaves no temp files. 20k files and a frame-budget test: not run |
| 3 dock and Commander share queue and conflicts | by construction (one model); model tests `one_answer_clears_the_question_for_every_view` |
| 4 PROD card, no Enter default, second press, Enter replay | tested (`prod_needs_the_second_press_and_enter_replay_does_nothing`) |
| 5 move from PROD, injected failure | engine move tested with a skipped and an unreadable file (sources kept, others removed); PROD rule tested on the card |
| 6 local F8 to trash / permanent | trash path is not exercised in tests (it would move files into the owner's real Trash); name validation and permanent delete are tested |
| 7 no background event moves focus | see the conflict decision above; no automated invariant test (needs a GPUI test harness) |
| 8 600 px one panel + switcher; visual regression dark/light/HC | implemented; **not visually verified** (the app was not launched in this session) |
| 9 SSH tab closed under a Commander | implemented; not tested end to end |

## Not done / not verified
- Visual check of the Commander and the refactored dock in dark, light and HC: not done.
- Windows and Linux: not verified (local panel drive list/UNC/`\\?\` paths of M5 not implemented).
- Duplicated rendering: the Commander draws its own queue strip and cards from the shared model and the shared pure
  rules (`card_input`, `press_outcome`, `conflict_lines`); the dock keeps its own drawing. Moving both to one widget is
  follow-up work.
- Multi-character type-ahead (needs a timer; single-letter jump only), F3/F4, swap panels, drag to/from the OS in the
  Commander, compare/sync: out of scope (§4).

## Questions for round 2
1. Is the conflict-card focus rule above acceptable, or should the Commander show a "question waiting" marker and
   leave focus alone?
2. Alt+Shift aliases on Windows/Linux: acceptable, or should the Commander use the leader layer instead?
