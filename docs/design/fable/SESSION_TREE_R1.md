# Session tree R1: folder manager, drag and drop, connection-type icons

Reviewer: Fable (`claude-fable-5-2`), 2026-11-28. Branch `feature/v0.3-hosts-home` at `c281596`.
Read: `apps/desktop/src/workspace.rs` (`Row`, `DraggedSession`, `kind_icon`, `rows`, `selectable`, `filter_key`,
`sidebar`, `session_row`, `move_session`, `open_folder_all`, the `MenuTarget::Folder` menu, `rename_box`),
`crates/sessions/src/lib.rs` (whole `Store`), `apps/desktop/src/assets.rs` and seven icon SVGs, `session_editor.rs`
`type_tile`, `UI_SPEC.md` §2–§7 and §9, `PREMIUM_R1` §5.4 and §6, `PREMIUM_R2` #7/#8, `PREMIUM_R3`,
`docs/screenshots/hosts-dark.jpg`, and the drag API of the pinned GPUI revision (`46375fb`, `elements/div.rs`, `app.rs`).
Nothing was built or run. Every statement about behaviour comes from reading code; see §7.

## 0. Verdict

The owner asked for a folder manager, drag and drop and per-type icons. All three are reasonable and I give a
buildable design for each below. But the tree has four problems that come first, because every one of the three
requests sits on top of them:

| # | Sev | Finding (code) | Why it blocks |
|---|---|---|---|
| F1 | **bug** | `rows()` emits a folder header only when `last_folder.get(depth) != Some(part)`. With `A/Firewalls` followed by `B/Firewalls`, depth 0 differs and depth 1 is equal, so **the `Firewalls` row under `B` is never emitted**; B's firewalls appear two levels deep with no parent row. The demo data hides it (only DC-East has sub-folders). Every real inventory repeats `Firewalls`/`Switches` per site. | Wrong tree. Fix: once one component differs, emit all deeper ones. Add a unit test with that exact pair. |
| F2 | **major** | Folders cannot collapse. The chevron is a static `chevron-down`; there is no expanded/collapsed state anywhere in `workspace.rs`. | At 10,000 sessions the tree is one 280,000 px column. This is a bigger gap than drag and drop. |
| F3 | **major** | The tree is not virtualized (`for row in rows` into a scrolling `div`), `rows()` clones every `Entry` on every render, each folder row recounts with a full scan (`entries().iter().filter(starts_with)`), and `selectable()` dedups with `Vec::contains` (quadratic). | CLAUDE.md §4 "virtualize every list". At 10k: ~10k elements per frame and ~10⁸ comparisons per arrow key. `uniform_list` is already used elsewhere in the file (line 3937). |
| F4 | **major** | Folder rows are not keyboard-reachable: `selectable()` skips `Row::Folder`, `filter_key` handles only Up/Down/Enter/Escape, and the folder menu opens only from `on_mouse_down(Right)`. Rename, remove, "Open all" and "New session here" are mouse-only. | UI_SPEC §6 and the UI definition of done. |

Two data-integrity findings in the same code:

| # | Sev | Finding | Fix |
|---|---|---|---|
| F5 | **major** | "Remove folder" loops `store.update(e)` per session. Each `update` calls `save()`, which rewrites the whole file and copies the previous file to `.bak`. Removing a 2,000-session folder is 2,000 full writes, and after the second one **the `.bak` no longer holds the state from before the operation**. A crash mid-loop leaves a half-moved folder. | One mutation = one save. See §1.6 (`Store::apply`). |
| F6 | medium | `rename_folder` has no sibling-name check: renaming `Switching` to `Firewalls` silently merges two folders and cannot be undone. `load()` ignores `version`, and `File` has no `deny_unknown_fields` while `save()` writes only `version` + `session`: an older build would load a newer file and **drop any new top-level table on its next save**. | §1.1 and §1.2. |
| F7 | medium (safety) | `open_folder_all` opens up to 50 sessions with no confirmation and no regard for environment. "Open all (42)" on a PROD folder is one click in a context menu, next to "Rename". I did not trace whether `open_entry` itself stops on PROD. | Confirm when the set has any PROD session or more than 10 sessions: "Open 42 sessions? 17 are PROD." Default button: Cancel. |

## 1. Folder manager

### 1.1 Data model: an explicit folder table, additive

Three options:

| | Option | Verdict |
|---|---|---|
| A | Placeholder entries (a hidden `Entry` marks an empty folder) | **No.** Every consumer of `entries()` must filter them (counts, "Open all", import dedup, the palette, the Hosts page). `Kind` and `Entry` are `deny_unknown_fields`/closed enums, so an older build fails to load the file. It has nowhere to put folder defaults. |
| B | **Explicit folder records keyed by path**, in addition to the paths implied by sessions | **Recommended.** |
| C | Folder ids with `parent_id`; sessions reference a folder id | Cleanest for rename (O(1)) and right for the future SQLite store, but it breaks the file format and all four importers now, and it does not map to linked TOML directories, where the path *is* the identity. Revisit when SQLite lands (UI_SPEC §7); B converts to C mechanically. |

Design for B:

```toml
version = 2

[[folder]]
path = ["DC-East", "Firewalls"]
# all optional; absent = no default at this level (slice 4)
environment = "prod"
user = "netops"
credential = "cred-…"
jump = "bastion01"
identity_file = "~/.ssh/id_ed25519"
```

- **Invariant:** the folder set is `explicit records ∪ every prefix of every entry.folder`. A folder without a
  record is a folder with no defaults. So today's files stay valid, importers need no change, and an explicit
  record is needed only for an empty folder or a folder with defaults.
- **Maps 1:1 to linked folders** (UI_SPEC §7): directory = folder, empty directory = empty folder, the record's
  fields = `_folder.toml`. "Export all sessions to a TOML tree" becomes a straight walk.
- No entry field changes (important: `Entry` is `deny_unknown_fields`).
- **View state is not in this file.** Expanded/collapsed, scroll position and selection are per-user, per-machine;
  put them in the existing UI-state/settings file as a list of expanded paths. A shared or synced session file
  must not change because someone opened a folder.
- **Version:** write `version = 2` as soon as a `[[folder]]` record exists. `load()` must check it: a file with a
  version higher than the build knows opens **read-only** with a banner ("Saved by a newer MyXterm. Read-only
  here."), never saved over. This check is missing today and is needed regardless of folders.

### 1.2 Names, depth, order

- **Name rules** (one function in the sessions crate, used by create, rename, import and the editor's folder
  field): trimmed, 1–64 chars, no `/` `\` or control characters, not `.` or `..`, no trailing dot or space.
  The last two keep "export to a TOML tree" lossless on Windows. Siblings are unique after Unicode NFC +
  case folding (macOS and Windows file systems are case-insensitive; two folders `fw` and `FW` cannot be
  exported). A clash is refused in the field: "DC-East already has a folder named Firewalls." No silent merge.
  Merging is done by selecting the contents and moving them.
- **Depth:** no limit in the data (importers must never flatten a MobaXterm tree). In the UI, indent 14 px per
  level up to level 6; deeper levels stop indenting and the tooltip carries the full path. At 260 px a level-6
  name still has ~130 px.
- **Order: alphabetical only. No manual order in v1.** Folders first, then sessions, at every level (today
  sessions sort before sub-folders, and unfiled sessions sit above all folders; that is the reverse of every
  file tree a migrant knows). Compare case-insensitively with **natural numeric order** (`sw-2` before `sw-10`;
  plain `to_lowercase().cmp` gives `sw-10` first, which is wrong for numbered gear).
  Why not manual: (1) order has no home in one-file-per-session linked folders without a shared index file that
  conflicts on every merge; (2) it needs between-row drop targets, which makes "into" and "between" 6 px apart
  on a 28 px row, the classic mis-drop; (3) nobody hand-orders 10k rows; Favorites already covers "my top ten".
  It would also need a new `Entry` field. If asked for later: manual order for Favorites only.

### 1.3 Create

- Entry points: `folder-plus` ghost button in the sidebar header beside `plus` (icon already embedded); folder
  menu "New subfolder"; "Saved" header menu and empty-area menu "New folder"; palette "New folder";
  `Cmd+Shift+N` / `Ctrl+Shift+N` when the tree has focus.
- Parent = the selected folder, or the folder of the selected session, or the top level.
- Behaviour: an **inline edit row** appears in sorted position under the parent (parent auto-expands), text
  "New folder" selected. Enter commits and selects the folder; Escape or an empty name creates nothing; blur
  commits if valid. The same inline row serves rename. Today's `rename_box` is a centred 380 px modal over a
  full-window layer; acceptable for one slice, but inline is what F2 means everywhere else.
- The session editor's folder field and the "Move to…" picker (§2.6) can also create a folder by typing a new path.

### 1.4 Rename

F2 on every OS (Enter is "connect" here, so not the Finder convention), plus the menu. Inline. Renaming rewrites
`folder[depth]` of every descendant session and the `path` of every descendant folder record in one save, and
rekeys the expanded-paths set. Open sessions are unaffected (they hold ids). Undo toast.

### 1.5 Delete: two verbs, not one

Today there is one item, "Remove folder (keep sessions)…", armed by a second click inside the menu. A second
click in the same place is a weak confirmation, and there is no way to delete a folder with its contents.

| Verb | What it does | Confirmation | Undo |
|---|---|---|---|
| **Ungroup** | Folder disappears; children (sessions and sub-folders) move to its parent. If the folder carried defaults (slice 4), each child keeps its effective values (they are written onto the child). | None. It destroys nothing. If a child folder would clash with a sibling of the parent, refuse and name it. | Toast |
| **Delete folder…** (empty) | Removes the record. | None. | Toast |
| **Delete folder…** (non-empty) | Removes the folder, its sub-folders and all sessions inside. | Sheet, below. | Toast + `Cmd+Z` |

Confirmation sheet (default focus on Cancel; Enter does not delete):

> **Delete "Firewalls" and its 42 sessions?**
> 3 subfolders. 17 sessions are PROD. 2 are open now: their tabs stay open and become unsaved.
> Saved credentials in the keychain are not deleted.
> [Cancel] [Delete 42 sessions]

Lines appear only when true. The PROD count uses the `PROD` plate (UI_SPEC §5: PROD in every confirmation).
The danger button uses `PROD_TEXT`, not `ERROR` (R2 D21). No "type the name to confirm": undo is the safety
net and typing rituals train people to paste. Named credentials are shared between sessions and are never
deleted with a folder. `~/.ssh/config` rows and (later) dynamic folders have no folder operations at all.
A linked folder (not built yet) must offer **Unlink** as the default and say that Delete removes files on disk.

### 1.6 Undo, and one save per operation

Add to `Store` a single mutation entry point; everything in this review goes through it:

```rust
pub enum Op { CreateFolder(path), RenameFolder{path,new_name}, Move{sessions,folders,to},
              Ungroup(path), DeleteFolder(path), SetFolderDefaults{path,defaults} /* slice 4 */ }
pub fn apply(&mut self, op: Op) -> Result<Undo, Error>   // validates, mutates in memory, ONE save()
pub fn undo(&mut self, u: Undo) -> Result<(), Error>     // restores the snapshot of touched entries/records
```

`Undo` holds the previous `folder` of each touched session (or the full entries, for delete) and the touched
folder records. The workspace keeps the last 20 in memory. Toast text states what happened and carries one
action: "Moved 3 sessions to DC-East / Firewalls. **Undo**". 8 s, pauses on hover, never takes focus. `Cmd+Z` /
`Ctrl+Z` while the tree has focus does the same. Undo after the entry was changed by something else skips ids
that no longer exist and says so. The `.bak` is then written once per user action, which makes it meaningful.
P1: a "Recently deleted" list kept for 30 days in a side file.

### 1.7 Inherited defaults (SESS-002) and folder colour

- **No folder colours and no folder icons.** R1 §5.4 removed the folder icon and R1 §1 #2 was colour noise.
  Colour in this product means environment (UI_SPEC §9 slot rule). A free folder colour will be used as "red =
  important" within a week and defeat the PROD signal. A folder with an environment default shows the same
  tinted plate a session row shows, at the right, before the count. That is the only colour a folder gets.
- **Fields** (v1): `environment`, `user`, `credential`, `jump`, `identity_file`. Not port, not kind.
- **Resolution:** the session's own value, else the nearest ancestor with a value, else none. `Option::None` on
  the entry already means "not set", so no entry change. To opt out of an inherited environment the session
  stores the explicit value `"none"`.
- **Hard requirement before this ships:** today `session_env` reads `e.environment` directly, and so do the
  strip, the tab, the tree plate and the Hosts page. With inheritance, a direct read is a safety bug (folder
  says PROD, strip says nothing). Add `Store::resolved(id) -> Resolved { environment, user, credential, jump,
  identity_file, each with source: Own | Folder(path) }` and route **every** consumer through it, including
  `target_of`. Make the raw fields unreachable outside the sessions crate for reads that drive behaviour
  (accessor returning the resolved value), and add a test that a session with no own environment in a PROD
  folder gets: PROD strip, PROD tab, paste guard, close confirm, no auto-reconnect.
- **Display:** an inherited PROD plate looks exactly like an own PROD plate (the risk is the same). The source
  appears only in the editor: placeholder "PROD · from DC-East" with an Override control, and in the tooltip.
- **Editing a folder's defaults** is itself a bulk reclassification. Changing or clearing `environment`,
  `credential` or `jump` on a folder shows the count before saving: "42 sessions stop being PROD. 2 are open."
  A live pane's strip updates in the same frame.
- Alternative I considered: defaults as a **template** (copied into sessions created in the folder; "Apply to
  all 42…" as a bulk action). It is simpler and moves never change anything. I reject it as the model because
  UI_SPEC §7 already commits to `_folder.toml` defaults for linked folders, which is live inheritance, and Royal
  TS migrants expect "inherit from parent" for credentials. But the move rules in §2.5 borrow its safety.

### 1.8 Keyboard (complete; no mouse-only action)

The tree becomes its own focus target. Today focus stays in the filter field and Up/Down move a selection,
which leaves no keys for expand/collapse (Left/Right belong to the caret). Proposed: Down from the filter
enters the tree; a printable key in the tree returns to the filter and types there (search-first is kept);
`Cmd+F` / `Ctrl+Shift+F` or `/` focuses the filter. None of this applies while a terminal has focus.

| Key (tree focused) | Action |
|---|---|
| Up / Down · Home / End · PageUp / PageDown | Move the cursor over **all** rows, folders included |
| Right | Folder: expand, or go to first child if expanded. Session: nothing |
| Left | Folder: collapse, or go to parent if collapsed. Session: go to parent folder |
| Alt+Right / Alt+Left | Expand / collapse the whole subtree (Alt-click on the chevron does the same) |
| Enter · Shift+Enter | Session: open (focus if already open) · open in a new tab. Folder: toggle |
| Shift+Up/Down · Cmd/Ctrl+click · Shift+click | Extend / toggle / range selection |
| Cmd/Ctrl+A | Select all visible rows |
| F2 | Rename (session or folder), inline |
| Cmd/Ctrl+Shift+N | New folder here |
| Delete · Cmd+Backspace (mac) | Delete selection (confirmation as §1.5; sessions use their existing confirm) |
| Cmd/Ctrl+X then Cmd/Ctrl+V on a row | Move: cut rows dim to 50 %; paste moves them into the cursor's folder; Escape clears the cut |
| Shift+F10 / Menu key | Context menu at the cursor row; every item has an access key (**M**ove to…, **R**ename, **U**ngroup, **D**elete…, **N**ew subfolder) |
| Cmd/Ctrl+Z | Undo the last tree operation |
| Escape | Clear cut → clear multi-selection → clear filter → back to the active tab |

`Cmd+Shift+M` is taken (Focus mode), so "Move to…" has no chord of its own; menu + access key + cut/paste is enough.

## 2. Drag and drop

### 2.1 What is dragged

Replace `DraggedSession { id, name }` with:

```rust
struct DraggedNodes { sessions: Vec<String>, folders: Vec<Vec<String>>, label: SharedString,
                      session_count: usize, prod_count: usize }
```

- Mouse-down on an unselected row selects it and drags it alone. Mouse-down on a row inside a multi-selection
  drags the whole selection; the selection must not collapse to one row on mouse-down (collapse it on mouse-up
  without movement). Today `on_mouse_down` sets `selected` unconditionally; that has to change with multi-select.
- Normalise: if a folder and some of its descendants are both selected, drop the descendants from the payload.
- Not draggable: `~/.ssh/config` rows (already so), the Local row, group headers, rows in the Favorites group
  as a *move* source (the same session is listed twice; drag it from its folder).
- Chip: "core-sw-1" · "3 sessions" · "Firewalls (42)" · "2 folders, 5 sessions". Over a valid target a second
  line states the consequence (see §2.5): "→ DC-East / Firewalls".

### 2.2 Drop targets (alphabetical order means no insertion lines)

| Pointer over | Means | Feedback |
|---|---|---|
| Folder row | Move into that folder | Row `SELECTED` + 1 px `ACCENT` (R1 §5.4, already built) |
| Session row | Move into **that session's folder** | Highlight the parent folder row, not the session row. With no between-row targets, the whole expanded block of a folder is one big target |
| "Saved" header, top-level session rows, empty area below the last row | Move to the top level | "Saved" header highlighted the same way. Today only the header is a target; the empty area must be too |
| The payload's current parent | No-op | No highlight. Dropping there does nothing and shows no toast |
| A dragged folder itself or any descendant | Invalid | No highlight, `CursorStyle::OperationNotAllowed` (exists at the pinned rev; `set_active_drag_cursor_style`) |
| `~/.ssh/config`, Local, Favorites groups | Invalid in v1 | Same |
| Destination already has a sub-folder with a dragged folder's name | Invalid at drop | Toast: "DC-West already has a folder named Firewalls." No merge |

Use `can_drop` for validity so `drag_over` styling and `on_drop` agree; do not test validity only in `on_drop`.

- **Auto-expand:** pointer rests 700 ms on a collapsed folder → it expands. One one-shot timer armed from
  `on_drag_move`, cancelled on leave or drop. Not a polling timer.
- **Autoscroll:** `on_drag_move::<DraggedNodes>` on the list container; within 28 px of the top or bottom edge,
  scroll at a speed proportional to the distance into the zone, up to about 20 rows/s. The frame task runs
  only while a drag is active and the pointer is inside a zone, and stops otherwise (idle stays at 0 %).
- **Escape cancels:** `App::stop_active_drag(window)` exists at the pinned rev. Handle Escape at the workspace
  root while `cx.has_active_drag()`. Nothing changes on cancel. (A sidebar drag starts with a mouse-down in the
  sidebar, so the terminal does not have focus; the "Esc never leaves a terminal" rule is not touched.)
- Motion: none beyond the highlight (UI_SPEC §3.10). No row-parting animation; there is nothing to part.

### 2.3 Accidental drags

GPUI starts a drag after **2 px** of movement (`DRAG_THRESHOLD` in `div.rs`, a private constant). On 28 px rows
that 8-hour users click hundreds of times a day, a slipped click becomes a move. This is the well-known way
people lose folders in Explorer and MobaXterm. Mitigations, all cheap:
1. Drop on the current parent is a silent no-op (covers most slips, because the pointer is still in the block).
2. Every move produces the undo toast naming source count and destination.
3. **"Lock arrangement"** toggle in the tree's `…` menu and in Settings, policy-lockable (UI_SPEC §5 lock
   state): disables drag, cut/paste, rename and delete in the tree. Shared NOC consoles will want it on.
4. If slips still happen in use: carry the mouse-down position in the payload and ignore drops whose total
   travel was under 6 px.

### 2.4 Beyond the tree

| Target | Verdict |
|---|---|
| **Tab bar** (empty area, `+`, or between two tabs) | **Yes, P1.** Opens the session(s) in new tab(s) at that position. A deliberate, long-travel gesture. A multi-drop or any PROD session goes through the same confirmation as "Open all" (F7). |
| **Terminal pane, centre** | **No.** A drop on a live terminal conventionally pastes text; opening a connection or replacing a pane from a slipped drag is the wrong-host risk in R1. |
| **Pane edge → split** | P2. Needs drop-zone overlays (overlays never resize a terminal; the split itself is a user act). Not before pane ratios (R3 T8) exist. |
| **Another MyXterm window** | Do not promise. GPUI keeps the active drag app-global and this rev has platform-owned drag code I did not read. There is one `open_window` call (`main.rs`); and each `Workspace` owns its own `Store` value, so two windows would hold two in-memory copies of one file and the last save wins. Fix store ownership (one shared `Entity<Store>`) before any second window, drag or no drag. |
| Files dropped from the OS onto the tree (`ExternalPaths`: a MobaXterm `.ini`, `.reg`, CSV) | P2: opens the import wizard pre-filled. Never imports on drop. |
| Favorites group as a target | P2: sets the favorite flag; it is not a move. |

### 2.5 Safety: a move never silently reclassifies

Until inherited defaults exist (slice 4), a move changes `folder` and nothing else. Add a test that asserts
exactly that, so it stays true by construction.

Once folders carry defaults, moving a session that inherits a value changes its effective value. Rule:
**by default a move does not change what a session is or how it connects; the one exception is becoming more
protected, and that is announced before the drop.**

| Case on move | What happens | How the user sees it |
|---|---|---|
| Session has its own environment | Unchanged | Nothing to say |
| Inherited environment would be **lost or lowered** (PROD → none/STG/LAB) | The old effective environment is written onto the session (it stays PROD) | Toast: "Moved 3 sessions to Lab. 2 keep PROD (now set on the session). Undo". Lowering it afterwards is an explicit edit of the session, never a toast button |
| Environment would be **raised** (none → PROD, by the destination's default) | Session takes the folder's environment | **Before the drop**, the chip's second line: "→ DC-East · 3 become PROD", with the PROD plate. After: "Moved 3 sessions to DC-East. They are now PROD (from the folder). Undo" |
| Inherited `user`, `credential`, `jump` or `identity_file` would change | Nothing moves yet. A sheet lists before → after per field with counts. Default button **Keep current settings** (writes the old effective values onto the sessions); the other is "Use DC-West's settings" | The sheet. This is the only case where a drop asks a question, and only when inheritance is involved |
| An affected session is open | Same rules. A live pane never drops to a lower environment through a move | Strip updates in one frame if raised |

Keyboard moves (cut/paste, "Move to…") follow the same table; the picker shows the "3 become PROD" line under
the highlighted destination.

### 2.6 "Move to…" (the keyboard and accessibility equivalent)

A popover anchored to the row (opaque, e2, 320 px): a filter field, then a virtualized list of folders as full
paths ("DC-East / Firewalls", with env plate and count), first row "Top level", and when the typed text matches
nothing a last row "Create folder "…" here". Enter moves, Escape closes, focus returns to the tree row. The
same component serves the session editor's folder field and bulk edit. It is also the practical way to move
something across a 10k tree, where dragging past 400 folders is not.

### 2.7 GPUI constraints (pinned rev `46375fb`)

Verified by reading: `on_drag`, `drag_over::<T>`, `on_drop::<T>`, `can_drop`, `on_drag_move::<T>` (with element
bounds and the mouse event), `has_active_drag`, `stop_active_drag`, `set_active_drag_cursor_style`,
`CursorStyle::OperationNotAllowed` / `DragCopy`, `UniformListScrollHandle::scroll_to_item`, 2 px drag threshold.
Consequences:
- Drop targets are matched by payload **type**, so one `DraggedNodes` type; validity through `can_drop`.
- With `uniform_list`, rows off-screen do not exist, so autoscroll must be driven from the container, and the
  auto-expand timer must be keyed by folder path, not by row index (indices shift when a folder expands).
- `drag_over` restyles only the element under the pointer. Highlighting the *parent folder row* while hovering
  a child (§2.2) therefore needs state: record the hovered target path from `on_drag_move` and style from it.
- No accessibility tree that I know of at this rev (not verified). Until there is one, the keyboard routes in
  §1.8 and §2.6 are the accessibility story, and the a11y gate should say so plainly.

## 3. Connection-type icons

### 3.1 Position

`kind_icon` today: `server` for SSH and Mosh, `globe` for Telnet, `plug` for Serial, `desktop`/`monitor` for
RDP/VNC, `terminal` for Local. Two kinds share a glyph, the globe says "web", and RDP and VNC differ by five
interior pixels (R1 §6 asked to merge those two for that reason). The owner is right that these need to be a
designed set. Three rules:

1. **A separate family.** Kind glyphs are drawn on a **16 × 16 grid**, stroke 1.5, round caps and joins, no
   fills, 1 px clear margin, files `assets/icons/kind-*.svg`. The action icons stay as they are (24 grid, stroke
   2, which is 1.33 px at 16). The weights are close enough to sit together; the kind family is drawn at its
   display size so nothing is scaled except to 14.
2. **Silhouette first.** At 14 px in `TEXT_TERTIARY`, interior detail is lost. Kinds separate by outline:
   shells are an open prompt with no frame; the local shell is the framed prompt; remote desktops are screens;
   file sessions are arrows; serial is a connector.
3. **Neutral colour, always.** `TEXT_TERTIARY` at rest, `TEXT_SECONDARY` on a selected row. Never an
   environment colour, never a status colour, never the accent. **No amber on Telnet or FTP**: a network
   engineer with 500 Telnet-only switches would get a permanently amber column, the same noise failure as R1 §1
   #2, and warn-amber in a kind slot breaks the rule that status colour means status. The cleartext cue is
   **text**, where it already is: the editor ("unencrypted"), the connect message, the strip's `unencrypted`
   warning. Add it to the row tooltip ("Telnet · not encrypted") and to the type column of the list view.
   The icon is not a security indicator and must not be read as one.

### 3.2 Glyphs (viewBox `0 0 16 16`, `fill="none" stroke="#000" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"`)

| Kind | File | Picture | Paths |
|---|---|---|---|
| SSH | `kind-ssh` | Bare prompt: chevron and underscore, no frame. The commonest kind gets the quietest glyph | `M2.5 4.5 6.5 8l-4 3.5` · `M8.5 11.5h5` |
| Mosh | `kind-mosh` | Same chevron; the underscore is one period of a wave (roaming) | `M2.5 4.5 6.5 8l-4 3.5` · `M8 11.25q1.4-1.9 2.75 0t2.75 0` |
| Telnet | `kind-telnet` | Same chevron; the underscore is two dots (a line that is not solid) | `M2.5 4.5 6.5 8l-4 3.5` · `M9.5 11.5h.01` · `M13 11.5h.01` |
| Local shell | `kind-local` | Framed prompt (a window on this machine) | `<rect x="1.5" y="2.5" width="13" height="11" rx="2"/>` · `M4.5 6 7 8l-2.5 2` · `M8.5 10.5h3` |
| Serial | `kind-serial` | DB-9 face: trapezoid, wide side up, pins | `M2 4.5h12l-1.5 7h-9z` · pins `M5.5 7h.01M8 7h.01M10.5 7h.01` · `M6.75 9.5h.01M9.25 9.5h.01` |
| RDP | `kind-rdp` | Monitor on a stand; inside, two chevrons pointing at each other | `<rect x="1.5" y="2.5" width="13" height="8.5" rx="1.5"/>` · `M8 11v2.5M5.5 13.5h5` · `M5 5.25 6.75 6.75 5 8.25` · `M11 5.25 9.25 6.75 11 8.25` |
| VNC | `kind-vnc` | Two overlapping screens, no stand (one screen showing another) | back `M5 9.5H3A1.5 1.5 0 0 1 1.5 8V4A1.5 1.5 0 0 1 3 2.5h6A1.5 1.5 0 0 1 10.5 4v1.5` · front `<rect x="5.5" y="6.5" width="9" height="7" rx="1.5"/>` |
| SFTP | `kind-sftp` | Vertical pair: up arrow left, down arrow right | `M5.5 13V3M2.75 5.75 5.5 3l2.75 2.75` · `M10.5 3v10M7.75 10.25 10.5 13l2.75-2.75` |
| FTP / FTPS | `kind-ftp` | Horizontal pair: right arrow on top, left arrow below | `M3 5.5h10M10.25 2.75 13 5.5l-2.75 2.75` · `M13 10.5H3M5.75 7.75 3 10.5l2.75 2.75` |
| X11 / XDMCP (future) | `kind-x11` | The RDP monitor with an X inside | monitor + stand as RDP · `M6 4.75 10 8.75M10 4.75 6 8.75` |
| Web / HTTP (future) | `kind-web` | Globe: circle, equator, one meridian. **Reserved for web; stop using a globe for Telnet** | `<circle cx="8" cy="8" r="6"/>` · `M2 8h12` · `M8 2c2 2 2 10 0 12M8 2c-2 2-2 10 0 12` |
| Unknown / plugin kind | `kind-other` | Small ring | `<circle cx="8" cy="8" r="3"/>` |

Notes for whoever draws them:
- I wrote these paths by hand and **have not rendered them**. Treat the coordinates as a precise sketch; the
  acceptance check is the rendered sheet in §3.4, not this table.
- Known weak pairs, in order of risk: **SSH vs Telnet** (solid bar vs two dots; if they merge at 14 px on a 1×
  display, widen the dot pitch to 4 px or drop to a single dot at x = 12.5), **Serial pins** (drop the bottom
  row if five dots clog), **SFTP vs FTP** (told apart only by rotation; that pairing is arbitrary, and I accept
  it because protocol is also in the tooltip and the two open the same Commander).
- The SSH/Telnet/Mosh trio share a chevron on purpose: they are the same thing to the user (a remote shell) and
  the trailing mark is the modifier. If a rendered test shows the trio is not told apart reliably, the fallback
  is **not** colour; it is to give Telnet its own silhouette.
- FTPS shares the FTP glyph. Encrypted or not is a text fact, per rule 3.
- A new `Kind` must not fall back to `server`. `kind_icon` is an exhaustive `match` today; keep it without a
  wildcard arm so a new kind fails to compile until it has a glyph.
- After this, `desktop` is unused by sessions (delete it if nothing else references it); `monitor` stays for
  the "System" appearance item; `server`, `plug`, `globe` leave the kind mapping.

### 3.3 Where the glyph appears (this amends PREMIUM_R2 #8)

R2 #8 said: cards and list rows show the kind icon only for non-SSH kinds; the sidebar keeps its column. The
reason was that one repeated glyph distinguishes nothing. With a real set the reason holds for free-standing
objects and not for columns. One rule:

> **In a column of rows, always. On a free-standing object, only when it is not SSH.**

| Surface | Rule | Size |
|---|---|---|
| Sidebar tree rows | Always (anchor column; also where a drag starts) | 16 |
| Hosts **list** view | Always, in its own 24 px column. **Changes R2 #8** for list rows: a table column with holes reads as missing data | 16 |
| Palette / Go-to rows, Open view, "Move to…" picker, bulk-edit lists | Always | 16 |
| Hosts **cards** | Non-SSH only. **R2 #8 unchanged** | 16 |
| Tabs | As built (the focused pane's kind). No change in this review | 14 |
| Session editor type control | The same glyphs at 14 with labels. With SFTP and FTP that is nine segments; nine do not fit a 680 px sheet with labels. Use two rows (shells · desktops and files) or a menu. Decide when the FTP kinds land | 14 |
| Identity strip | No kind glyph. The strip carries text | – |

## 4. What else a 10k-session tree needs

For someone arriving from MobaXterm, SecureCRT or Royal TSX (their behaviour is from my memory, not checked
against current versions).

**P0 (before the three owner requests are worth much)**
1. **Collapse/expand with remembered state** (F2). Default on first run and after import: top level expanded
   one level only when the store has more than 200 sessions; everything expanded below that.
2. **Virtualized tree over a cached index** (F3): build the node list and per-folder recursive counts once per
   store change, not per frame; rows reference entries by index; `uniform_list`.
3. **Fix folder header emission** (F1) and **folders reachable by keyboard** (F4).
4. **Filter that respects the tree:** matching sessions shown under their ancestor folders (auto-expanded for
   the duration of the filter, state restored after); a folder-name match shows the folder with its contents;
   the folder path appears as a tertiary suffix when a row's ancestors are not visible; count becomes "37 of
   10,214". `Entry::matches` allocates a lowercased haystack per entry per keystroke: precompute it in the index.
5. **Multi-select** with bulk Open (confirmed per F7), Move to…, Delete, Edit environment/credential (SESS-002
   "bulk edit").
6. **Collapse all** (header `…` menu, palette, `Alt+Left` on a top-level folder) and **Reveal active session**
   (palette + tab context menu "Reveal in sessions": expands ancestors, scrolls, selects; does not move
   keyboard focus unless invoked from the keyboard). An optional "Follow active tab" toggle, off by default;
   it reacts only to user tab switches, never to background events.

**P1**
7. **Open state that survives collapsing:** a collapsed folder with open sessions shows "2 open" in place of
   the plain count. The per-row open mark today is a bare green dot (`dot(color::OK)`) beside a possibly teal
   LAB plate; UI_SPEC §9 says status has a shape and that green/teal do not separate. Make it a small filled
   square or ring in `TEXT_SECONDARY`, or put the state in the name weight; keep green for "connected ok".
8. **Lock arrangement** (§2.3). **Drag to tab bar** (§2.4).
9. **Recent** group (last 10, collapsible) above Favorites; last-connected and last-result in the tooltip
   (SESS-112).
10. Row menu items migrants look for: Duplicate, Copy address, Copy as `ssh` command, Open in split, Edit,
    Export folder…, New session here. Per-folder "Sort" is not needed (always sorted).
11. Hover tooltip with the full folder path, address, hop chain and the first line of notes.
12. Tags as a second, flat way to slice (UI_SPEC 2.5): a tag filter chip row under the filter field.

**P2**
13. OS file drop → import wizard. Drag out to export. Spring-loaded folders that re-collapse after a drag.
14. Per-session custom icon (Royal TS has it; it competes with the kind glyph for one slot, so only as an
    override and only from the bundled set). Manual order for Favorites.
15. Dynamic inventory folders (SESS-110): read-only, a `lock` glyph like `~/.ssh/config`, no folder operations.

## 5. Alternatives I rejected (short)

- **Manual ordering with insertion lines:** §1.2.
- **Placeholder entries for empty folders:** §1.1.
- **Folder colours / coloured kind icons** (MobaXterm style): §1.7, §3.1. The owner's memory note says
  "structure yes, look no"; a coloured icon column is the MobaXterm look.
- **Amber Telnet/FTP icons:** §3.1 rule 3.
- **Drop on a terminal to connect:** §2.4.
- **Type-the-name delete confirmation:** §1.5.
- **Template-only folder defaults:** §1.7.
- **Letter monograms instead of glyphs** ("SSH", "TEL" in a plate): the most legible option at 14 px and the
  honest fallback if the rendered sheet fails; rejected as the first choice because the plate shape is already
  the environment mark and two plate columns on one row would confuse both.

## 6. Build list

Each slice is shippable alone. Sessions-crate work has unit tests first.

**Slice 0: make the tree correct and fast (prerequisite)**

| # | Work | Files / functions | Acceptance check |
|---|---|---|---|
| 0.1 | Fix header emission | `workspace.rs` `rows` (or the new index) | Unit test: entries in `A/Firewalls` and `B/Firewalls` produce a `Firewalls` folder row under each |
| 0.2 | Tree index: nodes, natural sort, folders first, recursive counts, lowercased haystack; rebuilt only on store change | new `apps/desktop/src/session_tree.rs`; `Store` exposes a change counter | Benchmark in `benchmarks/`: 10k sessions / 800 folders, index build and filter keystroke each within the frame budget (numbers: proposed, to be measured). No `Entry` clone per row per frame |
| 0.3 | Virtualize | `sidebar` → `uniform_list` + `UniformListScrollHandle` | 10k demo store: scroll and arrow-key repeat stay within budget; element count per frame ≈ visible rows |
| 0.4 | Collapse/expand, state persisted outside `sessions.toml` | `session_tree.rs`, settings/UI-state file | Collapse, restart: same folders collapsed; `sessions.toml` byte-identical |
| 0.5 | Tree focus + full keyboard table §1.8 (navigation part), folder rows selectable, Shift+F10/Menu key | `filter_key` → `tree_key`, `selectable`, `open_menu` | Every folder menu item reachable and executable with the keyboard only; focus-invariant test still green |
| 0.6 | `load()` honours `version`; newer file opens read-only | `crates/sessions/src/lib.rs` `load`, `save` | Test: a `version = 99` file loads read-only and `save()` refuses |
| 0.7 | Confirm "Open all" for PROD or > 10 | `open_folder_all` | PROD folder: sheet names the PROD count, default Cancel; added to the §5 safety suite |

**Slice 1: folder manager**

| # | Work | Files / functions | Acceptance check |
|---|---|---|---|
| 1.1 | `[[folder]]` records, union invariant, name validation, sibling uniqueness | `sessions/lib.rs`: `File`, `Folder`, `folders()`, `validate_folder_name` | Round-trip test with an empty folder; v1 file loads unchanged; clash and bad names refused with a message |
| 1.2 | `Store::apply(Op)` / `undo`, one save per op; port rename, move, remove onto it | `sessions/lib.rs`; `move_session`, folder menu handlers | Test counts saves: ungrouping a 2,000-session folder writes once; `.bak` equals the pre-operation file |
| 1.3 | New folder / New subfolder, inline edit row; F2 rename inline | `sidebar`, header button, menus, palette action | Create empty folder by keyboard only; survives restart; Escape creates nothing |
| 1.4 | Ungroup and Delete folder… with the §1.5 sheet | folder menu, new confirm sheet | Sheet shows session, sub-folder, PROD and open counts; default focus Cancel; delete then Undo restores every entry byte-for-byte |
| 1.5 | Undo toast with action + `Cmd/Ctrl+Z` in the tree | `push_toast` gains an action; undo stack on `Workspace` | Toast never takes focus; undo works for create, rename, move, ungroup, delete |

**Slice 2: drag and drop, multi-select**

| # | Work | Files / functions | Acceptance check |
|---|---|---|---|
| 2.1 | Multi-select (click modifiers, Shift+arrows, Cmd/Ctrl+A), selection normalisation | `Workspace.selected` → set + cursor | Shift-range across a collapsed folder selects the folder, not hidden rows |
| 2.2 | `DraggedNodes`; folders draggable; targets per §2.2 with `can_drop`; parent-row highlight from drag-move state; root = header + empty area | `sidebar`, `session_row`, folder row | Folder into own descendant refused with not-allowed cursor; drop on own parent: no write, no toast |
| 2.3 | Auto-expand (700 ms one-shot), autoscroll, Escape cancels | `on_drag_move`, workspace key handler | Idle CPU 0 % with no drag; Escape leaves the file untouched |
| 2.4 | "Move to…" picker; cut/paste move | new popover component; `tree_key` | Move 3 sessions to a folder not on screen with the keyboard only |
| 2.5 | Test: a move changes only `folder` | `sessions/lib.rs` tests | Entry before/after differs in `folder` alone |
| 2.6 | Lock arrangement | settings + tree `…` menu | Locked: no drag starts, mutation items disabled with the reason |

**Slice 3: kind icons**

| # | Work | Files / functions | Acceptance check |
|---|---|---|---|
| 3.1 | Draw `kind-ssh, -mosh, -telnet, -local, -serial, -rdp, -vnc, -sftp, -ftp, -other` | `apps/desktop/assets/icons/`, `assets.rs` `icons!` | §3.4 sheet reviewed by Fable from a real screenshot |
| 3.2 | Remap `kind_icon`; no wildcard arm | `workspace.rs` `kind_icon` | Each `Kind` returns a distinct name (unit test over all variants) |
| 3.3 | Apply the §3.3 placement rule; tooltip "Telnet · not encrypted" | `session_row`, `home_list_rows`, `host_card`, `palette.rs` | List view shows the glyph on every row; cards only for non-SSH |

**3.4 Icon acceptance sheet** (a gallery page or test binary, screenshots committed): all glyphs at 16 and 14,
in `TEXT_TERTIARY` on `SURFACE`, on `SELECTED` and on `HOVER`, in Dark, Light and High contrast, at 1× and 2×.
Pass = SSH/Telnet/Mosh told apart at 14 px 1× at arm's length, and non-text contrast ≥ 3:1 in every theme.

**Slice 4: inherited defaults (own Fable gate: it is a production-safety change)**

| # | Work | Files / functions | Acceptance check |
|---|---|---|---|
| 4.1 | `Store::resolved(id)`; all consumers switched; raw reads removed | `sessions/lib.rs`; `session_env`, `tab_env`, `target_of`, strip, cards, palette | Safety-suite test: no-own-env session in a PROD folder gets every PROD behaviour in UI_SPEC §5 |
| 4.2 | Folder defaults editor with the count-before-save confirmation | folder menu "Folder settings…" | Clearing PROD on a folder with 42 inheriting sessions states "42 sessions stop being PROD" |
| 4.3 | Move rules of §2.5 (keep-on-lower, announce-on-raise, sheet for connection fields) | `Op::Move` + drag chip second line | Table-driven test for each row of §2.5; Undo restores own/inherited status exactly |

**Slice 5 (P1 polish):** filter-in-tree with path suffix and "n of N", Reveal active session, Collapse all,
"n open" on collapsed folders, drag to tab bar, Recent group.

Order: 0 → 3 (small, visible, independent; can run in parallel with 0) → 1 → 2 → 5 → 4.

## 7. What I could not verify

- **Nothing was built or run.** F1 is from reading `rows()`; I am confident in it but it needs the unit test. The
  10k performance statements (F3) are from reading the code; there is no measurement, so treat every number as
  "proposed".
- **The icon paths are unrendered.** I cannot see how they rasterise through GPUI's SVG path at 14 px or how
  the 1.5 stroke sits beside the 24-grid icons. The §3.4 sheet decides, and I expect to revise at least the
  Telnet and Serial glyphs once I see it.
- **GPUI behaviour not exercised:** whether key events reach the workspace during an active drag (Escape
  cancel), drag across windows, whether `uniform_list` rows receive `drag_over`/`on_drop` correctly while the
  list scrolls under the pointer, and whether this rev has any accessibility tree.
- **`open_entry` and PROD:** I did not trace whether opening a PROD session has its own confirmation, so F7 may
  be partly covered.
- **Store ownership across windows:** I saw one `open_window` call and a `Store` owned by `Workspace`; I did not
  check whether a second window can exist today.
- **Competitor behaviour** (MobaXterm, SecureCRT, Royal TSX ordering, inheritance, icons) is from memory.
- Light and high-contrast contrast values for tertiary icons: not computed here.
- I did not read `PREMIUM_R3` beyond the sections that mention the sidebar, tabs and icons, nor
  `FTP_COMMANDER_R1` beyond its note on adding `Kind` values (m6), which §3.2 and slice 0.6 are consistent with.
