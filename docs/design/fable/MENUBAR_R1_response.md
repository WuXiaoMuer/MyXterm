# DES-006 / MENUBAR_R1 — Claude's response (not Fable text)

Fable's review: `docs/design/fable/MENUBAR_R1.md`. This file records what was built and why; Fable's file is untouched.

## Adopted
- **One 34 px command bar row, pinned by default on every OS** (Q1). Labels sit beside icons, so the labels toggle
  never changes the row height or any terminal size.
- **Two states only** (Q2, F "over-engineered"): pinned = layout row; unpinned = 0 px, shown as an overlay only on an
  explicit act (☰ in the tab bar, palette command, View menu). No hover reveal. ☰ stays in the tab bar while unpinned,
  so the bar can't be lost. Pin/unpin is the only resize, and it's the user's own click.
- **macOS: no in-window menu titles** (Q3); the native menu bar is now generated from `palette::commands()`, the same
  table as the bar, the in-window menus and the palette. Buttons are identical on all OSes.
- **Menus Session · Edit · View · Pane · Tools · Help**, ≤ 12 rows each, contiguous, labels ≤ 28 chars (test
  `menus_are_short_contiguous_and_cover_every_command`). Toggles show a check mark. The Pane menu names its target pane.
  Arrow keys move inside every menu, Esc closes and returns focus to the pane.
- **Ten buttons in four groups** (Q6): Session, Connect, Local | Split, Multi-input | Files, Find | Tunnels, Network,
  Credentials. Theme and Layout are menu-only.
- **Overflow** (Q6): `command_bar::fit` uses measured label widths (UI font, measured once) and drops, in order: search
  text → labels group by group from the right → menu titles into ☰ → buttons into "»". Never wraps, clips or
  ellipsises; ≥ 48 px of drag space is always kept. Tested across 300–4000 px.
- **Multi-input** (Q7) uses its own colour token `BROADCAST` (#F06FC6 dark; light/HC variants pass the contrast test),
  not the staging amber, in the bar, the pane outline, the badge and the strip. The bar shows a fill and the receiving
  pane count; the tooltip names scope and the PROD exclusion. A bar click can never include PROD (that stays in the strip).
- **Split tooltip names the target** (Q7): "Split right: a new connection to <pane> (PROD)".
- **Window chrome (B1)**: `appears_transparent` is now macOS-only, so Windows and X11 keep the OS title bar with its
  caption buttons and drag region. Linux asks for server-side decorations; when the compositor falls back to
  client-side (GNOME Wayland), the top row draws minimize / maximize / close and the window edges get resize handles.
  The bar's empty space drags the window on every OS (double-click: macOS title-bar action / Linux maximize).
- **Alt / F-keys (Q4)**: nothing new is bound. Alt+letter and bare F-keys stay with the terminal.

## Found while doing this (safety)
- The window's own close button (red button / title-bar X) closed the app **without** the live-session guard. It now
  goes through the same guard as Quit (`on_window_should_close` → `request_quit`), as does the drawn Linux close button.
  Closing the last window quits the app on every OS.

## Decided differently / deferred
- **Split on PROD has no confirm**: opening a new connection is not destructive and the new pane carries the PROD
  plate; the tooltip names the target. Revisit if usability testing shows mis-splits.
- **Step 2 custom title row on Windows** (caption buttons inside our row): deferred to the M04 gate as Fable suggested.
- **Alt-tap setting**, F10 outside terminals, `Cmd` enabled/checked fields in the table itself (checks are computed
  per id for now), the 17-stop Tab order inside the bar (Tab still walks every control) and `refocus_active` returning
  to Files/sidebar instead of the pane: open items.
- **Adjacent issue Fable raised** (Alt+1…9, Alt+[ ] and Ctrl+Alt+K taken from terminals on Windows/Linux): tracked as
  a separate keyboard-model fix, not done in this change.

## Verification
- Unit tests: fit order and monotonicity, labels-off, minimum width, button ids ↔ command table, menu shape, settings
  defaults and round trip, contrast for BROADCAST in all three themes. Gate green.
- Looked at in the running app on macOS (demo mode): dark, light and high contrast at 1180 px; unpinned (no space taken,
  ☰ overlay appears without moving content, outside click dismisses); 560 px (icons only, search as icon, no clipping);
  two split panes with multi-input on (bar fill + count, pink strip, outlines, badges). Fixes from that pass: disabled
  bar buttons are dimmed (HC tertiary is near white), the sidebar narrows to 200 px in small windows, the Hosts header
  wraps instead of running off, status-bar hints hide when they wouldn't fit.
- **Not verified:** keyboard walk through the in-window menus (Windows/Linux only), Windows and Linux at runtime (CI
  builds only), GNOME Wayland client-side decorations.
