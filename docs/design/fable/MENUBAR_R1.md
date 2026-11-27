Review ID: DES-006
Author: Fable (claude-fable-5-2 subagent)
Date: 2026-11-27
Round: 1

# MyXterm — Menu bar and command bar ("ribbon"), Round 1

**Basis and limits.** Read: `CLAUDE.md`, `docs/design/UI_SPEC.md` v1.2, my own DES-001 R2 §2 (toolbar and menu),
and in `apps/desktop/src`: `palette.rs`, `main.rs`, `platform.rs`, `app_settings.rs`, and in `workspace.rs` the
`toolbar`, `tab_bar`, sidebar header, `context_menu` (`MenuTarget::App`), root `render`, `refocus_active`,
`focusable`, `split`, `toggle_broadcast`. I did not build or run the app and saw no screenshot. Everything I say
about GPUI's behaviour on Windows and Wayland comes from reading our window options and from what I know of GPUI,
**not verified on either OS**. Pixel widths below are estimates, not measurements.

## Verdict

**Accept the direction, reject the proposal as written.** A top bar with named buttons is right for this owner and
these users, and I withdraw my earlier "do not bring the ribbon back" (DES-001 R2 F2.4): the seven grey icons in the
tab-bar corner were my alternative and the owner has now rejected the result twice. But the proposal has two
blockers (window chrome on Windows/Linux, and hover reveal), contradicts UI_SPEC in three places without saying so,
and has about twice the modes it needs. Build this instead:

- One **command bar** row, full width, **34 px** (the tab-bar token), labels **beside** icons, never under them.
- Two states: **Pinned** (a layout row) and **Unpinned** (0 px; shown as an overlay on explicit request only).
- Menu titles in the window on Windows and Linux only; macOS uses the native menu bar.
- One command table that generates the bar, the in-window menus, the native macOS menus, the palette and the
  key bindings.

## Findings

| # | Sev | Finding |
|---|---|---|
| 1 | blocker | Window controls and drag region on Windows/Linux are unspecified, and may be missing today |
| 2 | blocker | Hover-to-reveal at the top edge puts a broadcast toggle under a pointer aiming for a tab |
| 3 | major | The proposal contradicts UI_SPEC §2 and §6; the spec must be amended first, in writing |
| 4 | major | A 52 px label-under ribbon costs three terminal rows and, as an overlay, covers the identity strip |
| 5 | major | Twelve labelled buttons do not fit at 1280 px on Windows, nor at our 1180 px default window on macOS |
| 6 | major | Four hand-kept command lists; the bar would be the fifth |
| 7 | major | `Cmd` cannot express disabled, checked, or a target name; wrong-target commands sit in the menu unnamed |
| 8 | major | Multi-input uses the staging colour, and its state must not live only in a bar that can be hidden |
| 9 | major | No keyboard model for the bar: 17 Tab stops, no arrow keys, focus returns to the wrong place |
| 10 | major | Bare Alt as menu key: the tap rule is under-specified (AltGr, Alt+Tab, Alt+Shift layout switch) |
| 11 | minor | "Terminal" menu mixes clipboard and layout; Windows/Linux users will look for Edit |
| 12 | minor | 11 px labels break the Windows 12 px floor; `section == menu name` is string matching |
| 13 | minor | Theme does not deserve a button; Layout does not deserve its own button |
| 14 | minor | Traffic-light gap is unconditional; menu position is a fixed offset from the click |
| 15 | minor | Alt+1…9, Alt+[ and Alt+] are already taken from the terminal on Windows/Linux |

**F1 (blocker) Window chrome.** `main.rs` sets `appears_transparent: true` on every OS and nothing in
`apps/desktop/src` uses `WindowControlArea`, `window_decorations`, `start_window_move` or `show_window_menu`.
As I understand GPUI, on Windows a transparent title bar removes the system caption, so the app must draw
minimise/maximise/close and mark a drag area; on Wayland the default asks for server decorations, which GNOME does
not provide. If that is right, today's Windows and GNOME builds have no caption buttons and cannot be dragged. CI
only runs `--version`, so it would not notice. **Verify on real Windows 11 and GNOME Wayland before any bar work**;
the bar design depends on the answer. Recommendation under Q5.

**F2 (blocker) Hover reveal.** Users with 10–100 tabs move the pointer to the top edge all day. A bar that appears
there on hover lands under the pointer exactly when the user is about to click a tab, and the bar contains
Multi-input. One mis-click changes where keystrokes go. It also fights macOS full screen (the system menu bar
reveals on the same edge) and needs a delay timer. It does not break "overlays never resize" or "no background event
moves focus" (a pointer move is not a background event, and the overlay need not take focus), but it does break
§18 "overlays never cover the focused element" in spirit, since it covers the active tab. Drop it.

**F3 (major) Spec conflicts.** UI_SPEC §2 says "no toolbar row" (DES-003 C2). §6 says "bare Alt opens nothing",
"inside a terminal no function key is taken" (so F10 cannot open the menu from a terminal), and makes the
Windows/Linux menu-bar row "off by default". The owner's request is reason enough to change §2 and the default in
§6; it is not a reason to change the Alt and F-key rules. Amend the spec and record the decision before coding.
The spec's 40 px rail (Sessions, Open, Files, Tunnels, Tools) is not built; decide now that **destinations** that
appear in the bar (Files, Tunnels, Network tools, Credentials) will not also get rail slots later, or the app ends
up with two launchers.

**F4 (major) Height.** With 13 px terminal text, 52 px is three rows on every tab, all day. As an overlay over a
34 px tab bar it would also cover 18 px of the 24 px identity strip, which UI_SPEC §3.4 says is not hideable on
remote panes. At 34 px with a 16 px icon and a 12 px label to its right, buttons are still named (which is what
MobaXterm users miss) and the overlay covers the tab bar and nothing else. A second benefit: labels on or off never
changes the height, so that setting can never resize a terminal.

**F5 (major) Width.** Rough sums: a labelled button is about 70–95 px; ten to twelve of them is 850–1000 px. Add on
macOS the 78 px traffic-light gap and a search control; add on Windows five or six menu titles (about 300 px) and
caption buttons (about 140 px). That is over 1280 px on Windows and over our 1180 px default window on macOS. So
labels will be collapsed on first run for many users unless the set shrinks and the overflow is specified (Q6).

**F6 (major) One table.** Today: `palette::commands()` (labels, icons, shortcut text), `key_bindings()` (the real
keys), `menus()` (a hand-written macOS list with a 22-item "Shell" menu that groups nothing), and `toolbar()` (its
own tooltips and keycaps). They already disagree with the spec (clear scrollback is `ctrl-alt-k` in code;
§6 says no `Ctrl+Alt` chords and names `Ctrl+Shift+Delete`). `commands()` also builds a fresh `Vec` on every call;
a bar that calls it every render adds avoidable allocation to each frame. Make it a `static` table and derive all
five consumers from it.

**F7 (major) Command state and target.** "Edit selected session…" and "Duplicate selected session" act on
`ws.selected`, the sidebar selection. With the sidebar closed, filtered or scrolled, the user sees the active tab
(host A) and edits host B. Both rows are also drawn enabled with nothing selected, and the theme rows show no check
mark. `Cmd.label` is `&'static str`, so none of this can be fixed without changing the struct.

**F8 (major) Multi-input.** `toolbar()` marks the active state with `color::WARN`, which is the staging colour;
the spec reserves `#F06FC6` for broadcast and forbids environment colours outside environment slots. Separately:
once the bar can be unpinned, the bar must never be the only place that shows broadcast is on. I did not find a
`BROADCAST` plate string in the code I searched; confirm the pane strips and the status bar both show it.

**F9 (major) Keyboard.** `focusable()` gives every control `tab_index(0)`. Five titles plus twelve buttons is 17
Tab stops before the tab bar. `context_menu` has, as far as I read, no arrow-key or type-ahead handling; rows are
Tab stops only. The current ☰ button is not even wrapped in `focusable()`, so on Windows/Linux the only menu cannot
be reached by Tab. `refocus_active` returns focus to the active tab's pane, which is wrong when the user came from
the Files panel or the sidebar filter.

**F10 (major) Alt.** See Q4. As written ("pressing Alt") it would fire on Alt+Tab, AltGr and Alt+Shift.

**F11–F15** are covered in the answers below.

## Answers

### Q1. Row, merged title row, or rail?

**A dedicated row, 34 px, pinned by default on first run, on all three OSes.**

- Alternative A (merge into the tab bar) is what we have now, and it failed: at 30+ tabs the tab strip needs every
  pixel, so commands get squeezed into unlabelled icons in a corner.
- Alternative B (vertical rail) suits destinations, not verbs. Split, Multi-input and Connect are verbs; a rail of
  verbs has no precedent these users know, and it costs 40 px of width on every pane instead of 34 px of height once.
- Cost of the row: two terminal rows. Users who want them back unpin the bar (one click or one chord), and Focus
  chrome never shows it.
- On macOS the row is also the natural home for the traffic lights: the 78 px gap moves from the sidebar header and
  tab bar into this row, and those two lose their special padding.

Layout, left to right: `[mac: 78 px gap] [Win/Linux: menu titles] | button groups | flexible drag space |
[search button] [pin] [Win/Linux custom chrome: caption buttons]`.

Sizes follow the density tokens (30 / 34 / 38). Labels 12 px (`size::CAPTION`), never 11 (Windows floor).
Labels: setting `auto` (default; shown when they fit, see Q6) or `never`. No "label under icon" variant.

### Q2. Auto-hide

**Two states, no hover.**

- **Pinned**: a normal layout row. **Unpinned**: the row is 0 px and the tab bar is the top row.
- Pin and unpin are explicit user acts and are the only moments the terminals resize: one frame, no animation,
  same rule as pinned docks in §2. Nothing else (focus change, tab switch, window resize, full screen) may change
  the state.
- While unpinned, the bar appears as an **overlay** on top of the tab bar when the user: clicks the ☰ button, runs
  "Show command bar" from the palette or the macOS View menu, or presses the bar chord. It closes on Escape, on a
  click outside it, or after one command runs. The overlay never changes layout. A pin button at its right end
  turns it into the pinned row; the same button on the pinned row unpins it. That is the owner's "pin and unpin".
- **Not losing it:** while unpinned, a 28 px ☰ button stays at the right end of the tab bar on every OS, focusable,
  with a tooltip naming the chord. Also: palette entries "Pin command bar" / "Show command bar", macOS
  View → Command Bar, right-click on empty tab-bar space → "Pin command bar", and the `settings.toml` key. The first
  time a user unpins, show the existing banner once: "Command bar unpinned. ☰ or <chord> shows it."
- **Keyboard only:** see Q4 for how to get in. Once in: the whole bar is **one Tab stop** with a roving focus;
  Left/Right move across titles and buttons, Home/End jump, Down or Enter opens a menu, Up/Down move in it,
  Left/Right switch to the neighbouring menu, letters type-ahead, Enter runs. Escape closes the menu, a second
  Escape leaves the bar. Leaving restores focus to **the element that had it before** (store that handle on
  entry), not to `refocus_active`'s guess. Running a command also restores it before dispatch, as the toolbar
  does now.
- Settings: `command_bar = "pinned" | "unpinned"`, `command_bar_labels = "auto" | "never"`. Unknown values fall
  back to the default; a damaged file keeps the current behaviour (ignored, untouched).

### Q3. macOS

**No in-window menu titles on macOS.** The native menu bar is where Mac users look, VoiceOver and Ctrl+F2 already
work there, and duplicate titles would cost about 300 px that the buttons need. The button groups, their order,
icons, labels and tooltips are identical on all three OSes; only the titles differ. Generate the NSMenu from the
same table with the same groups, and split today's 22-item "Shell" menu to match (keep the standard app, Edit and
Window menus that macOS expects). No setting for this.

### Q4. Alt on Windows and Linux

Keep §6: **Alt+letter always goes to the terminal, bare F-keys always go to the terminal.**

- From a terminal, the default route to the bar is a Shift-qualified chord for a new `FocusCommandBar` action.
  I propose `Ctrl+Shift+F10` (not checked against desktop-environment defaults; check before fixing it), plus the
  palette, which already reaches every command.
- Outside a terminal (Hosts tab, tool tabs, sidebar, Files): **F10** focuses the bar, as §6 already says, and
  access-key letters work inside an open menu.
- **Alt tap** is a setting, "Alt key focuses the menu bar", **off by default**. When on, it fires only if all hold:
  left Alt went down and up with no other key, mouse button or wheel event in between; no other modifier was down
  at any point of the hold (covers AltGr, which is Ctrl+Alt on Windows, and Alt+Shift layout switching); the window
  stayed active throughout (covers Alt+Tab); it fires on release, never on press. Alt+letter mnemonics from a
  terminal are never offered, at any setting.
- F15: the app already takes Alt+1…9, Alt+[ and Alt+] from the terminal on Windows/Linux. Alt+digit is the readline
  digit argument and the window switch in common console chat and multiplexer setups. That is outside this card,
  but it weakens the "Alt belongs to the terminal" promise; put it on the list.

### Q5. Window chrome on Windows and Linux

First settle F1 by looking at real builds. Then, in two steps:

1. **Now (low risk):** off macOS, stop asking for a transparent title bar on Windows and X11; keep the OS title
   bar and put the command bar under it. Correct snap layouts, resize borders, system menu and accessibility come
   for free. Cost: about 30 px more chrome; the stack is OS title + bar 34 + tabs 34 + strip 24 + status 24. The
   unpinned state gives 34 back.
2. **Later (the M04 gate in §21 RF-5):** a custom title row. The rule is "**the top-most row hosts the window
   furniture**": caption buttons and drag region belong to the command bar when pinned and to the tab bar when
   unpinned. Requirements: a drag region that never shrinks below about 120 px at any width or tab count;
   double-click maximises; right-click opens the system menu; the top resize border stays hittable when not
   maximised; the Windows 11 snap flyout on maximise works; inactive windows dim; caption buttons are in the
   accessibility tree; tiling window managers get no drawn controls.
- **GNOME Wayland** has no server decorations, so client-side decorations (controls in the desktop's button order,
  resize edges, shadow) are needed there in step 1 already. KDE Wayland: ask for server decorations and use them.
- macOS: collapse the 78 px gap in full screen, where the traffic lights are gone (F14: the constant appears to be
  applied unconditionally today).

### Q6. Which buttons, and narrow widths

Ten buttons, four groups. Everything else is menu and palette only.

| Group | Buttons (label) | Notes |
|---|---|---|
| Session | **Session** (new session…), **Connect** (opens the box), **Local** | "Session" is first, as in MobaXterm |
| Layout | **Split** (click = right; ▾ = right / down / change layout), **Multi-input** | Layout folded into Split |
| Pane | **Files**, **Find** | Find is the first to lose its label |
| Tools | **Tunnels**, **Network**, **Credentials** | |

Not buttons: Theme (set once; View menu with a check mark), Layout (inside Split), Help/About, Import, Zoom,
Edit/Duplicate (wrong-target risk, F7), Close. Add **Settings** at the right when a settings screen exists.
The search control is a **button that opens the box** ("Search or connect… ⌘K"), not a second text field.

Menus (Windows/Linux titles, same groups in the macOS NSMenu): **Session · Edit · View · Pane · Tools · Help**,
each at most 12 rows, no scrolling, no submenus in R1 (theme is four radio rows; imports are three rows in Tools).
Edit holds Copy, Paste, Find, Clear scrollback; Pane holds splits, layout, next/previous pane, Multi-input, Send
break. Quit and Close tab go in Session; About in Help. Menus anchor to the title's bounds and clamp to the window
(today the menu opens at a fixed −300 px offset from the click).

**Overflow, in this fixed order as width shrinks.** Decide from measured text widths (cached; recomputed only on
resize, font or OS-scale change), never from fixed pixel thresholds, so 150–200 % OS text scale works.

1. Search button becomes icon-only.
2. Labels drop one whole group at a time: Tools, Pane, Layout, then Session.
3. Windows/Linux: the menu titles collapse into one ☰ button that opens the same menus as a two-level list.
4. Buttons move, right to left, into a "»" overflow menu that lists them with icon, label and shortcut.
   "Session", "»", ☰ and the pin button never leave.

Never: a second row, a clipped or ellipsised label (a label is whole or absent), a target under 24 px, a button
pushed under the caption buttons, or a drag region under 120 px. At the 480 px minimum window the bar is:
☰ · Session · » · search icon · pin · drag space · caption buttons.

### Q7. Production safety

1. **Multi-input.** On state uses the broadcast colour `#F06FC6` as a fill with a count ("3"), never WARN, and the
   button keeps a fixed width in both states. The tooltip states the scope: "Typing goes to 3 panes of this tab.
   PROD panes excluded (1)". A click on the bar can never include PROD panes; that stays with the armed in-pane
   control (`toggle_broadcast_prod`). Disabled below two panes, with the reason in the tooltip. Broadcast state is
   shown on every receiving pane strip and in the status bar regardless of the bar's state. The overlay bar closes
   after toggling so the strips are visible at once.
2. **Split.** `split()` opens a second connection to the same host, PROD included, in one click. The tooltip and
   the Split ▾ rows name the target ("Split right: new session to user@host · PROD"). If §5's "no auto-connect" is
   meant to cover this, add a confirm for PROD; decide and write it down.
3. **Pane-scoped menu commands** (Edit and Pane menus): when the tab has more than one pane, the menu's first row
   is a non-interactive header naming the pane that will receive the command, with its environment plate. Paste
   from the menu goes through the same paste guard as the keyboard.
4. **Selection-scoped commands** (Edit session, Duplicate, Session actions): the row names its target
   ("Edit 'name'…"), is disabled with nothing selected, and is never a bar button.
5. **Files.** The tooltip names the connection the panel is bound to; after a nested hop it says so. The button
   never infers a host from the prompt.
6. **Close tab / Quit** keep their existing confirms with host names.

### Q8. Wrong, missing, over-engineered

- **Over-engineered:** three visibility modes × labels × hover × Alt. Two states and one labels setting cover the
  owner's request. The 52 px variant and the hover reveal add risk and no capability.
- **Wrong:** "the tab bar then starts at the window's left edge": true only when the bar is pinned; unpinned on
  macOS with the sidebar closed it still needs the traffic-light gap (the "top-most row" rule covers it).
- **Missing in `Cmd`:** `menu` and `group` as enums (not strings), `enabled(&state)`, `checked(&state)`,
  `label(&state)` for target names, optional `bar` slot with priority, and the binding itself, so `key_bindings()`
  and the shortcut text cannot drift.
- **Missing states:** disabled contrast (use `TEXT_TERTIARY`, not the separator colour, as in DES-001 R2 F2.4),
  light and high-contrast themes, focus ring on every control, accessible names for icon-only buttons.
- **Performance:** the bar is static chrome: no timers, no hover animation, repaint only on state change; overlay
  show/hide instant or a ≤ 120 ms transform; startup must not load anything new before the first frame beyond the
  icons already in use. Measure first-frame time before and after.
- **Not verified by me:** anything about real Windows, X11 or Wayland behaviour; all widths.

## Acceptance tests

1. **Table integrity (unit):** every action in `main.rs` appears exactly once in the command table; every menu has
   ≤ 12 rows; the macOS menus, in-window menus, palette and `key_bindings()` are all derived from it; the shortcut
   text shown equals the bound key on each OS.
2. **No-resize invariant:** showing and closing the overlay bar, opening any menu, toggling labels, and tooltips
   produce zero terminal resize events (count SIGWINCH/grid resizes; expect 0). Pin and unpin produce exactly one.
3. **Focus invariant:** open and Escape the bar from (a) a terminal pane, (b) the Files panel, (c) the sidebar
   filter; focus returns to the same element each time. A mouse click on any bar button leaves keyboard focus in
   the active pane. No background event (output, disconnect, toast) opens, closes or focuses the bar.
4. **Keyboard:** the bar is one Tab stop; arrows, Home/End, Enter, Escape and type-ahead work as specified; every
   command is reachable without a mouse on each OS.
5. **Terminal keys untouched (Windows/Linux):** with a terminal focused, Alt+f, Alt+b, Alt+., F10 and a bare Alt
   tap (setting off) all reach the PTY and open nothing. With the setting on: Alt+Tab away and back, AltGr
   characters, and Alt+Shift layout switching do not open the menu.
6. **Widths:** visual-regression snapshots at 480, 800, 1024, 1180, 1280, 1440 and 1920 px, at OS text scale 100,
   150 and 200 %, in dark, light and high contrast, pinned and overlay: nothing clipped, wrapped, ellipsised or
   overlapping; the overflow order matches Q6; every target ≥ 24 px; drag region ≥ 120 px.
7. **Resize sweep:** drag the window from 1920 to 480 px and back; the bar never paints outside its row and ends
   in the same state it started.
8. **Never lost:** from the unpinned state, the bar can be shown and pinned by ☰, palette, chord, tab-bar context
   menu and (macOS) View menu; deleting or corrupting `settings.toml` yields the pinned default.
9. **Persistence:** state and labels setting survive restart; demo mode does not write them.
10. **Multi-input safety:** in a tab with one PROD and two lab panes, the bar button turns broadcast on for two
    panes, shows "2", the tooltip names the exclusion, and typed input never reaches the PROD pane; replaying
    Enter, Space and double-click on the button never includes PROD. With the bar unpinned, broadcast state is
    still visible on the strips and status bar.
11. **Wrong-target:** with host A active and host B selected in a closed sidebar, the Session menu row reads
    "Edit 'B'…"; with nothing selected it is disabled. Split's tooltip names the active pane's host and environment.
12. **Window chrome (manual, per OS, recorded as verified or not):** Windows 11: drag, double-click maximise,
    snap flyout, resize from the top edge, system menu, caption buttons, pinned and unpinned. GNOME Wayland, KDE
    Wayland, X11: move, resize, close, minimise. macOS: traffic lights never overlap a control, in windowed and
    full screen, sidebar open and closed, bar pinned and unpinned.
13. **Performance:** idle CPU with the bar pinned is unchanged (0 % target); first-frame time and steady-state
    frame allocations are within budget against a baseline taken before the change.
14. **Screen reader smoke (where the platform gate applies):** each bar button and menu row announces its name,
    state (pressed, disabled, checked) and shortcut.
