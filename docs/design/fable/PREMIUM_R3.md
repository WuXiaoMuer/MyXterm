Review ID: DES-007
Author: Fable (claude-fable-5-2 subagent)
Date: 2026-11-28
Round: 3

# MyXterm — "Premium" redesign review, Round 3 (terminal, palette, command bar, menus, brand mark)

## 0. Basis and limits

**Read:** my R1 and R2, `UI_SPEC.md` (§2–§6, §9, §17), and in code `terminal_view.rs` (`identity_strip`, `render`),
`workspace.rs` (`Tab::title`, `tab_env`, `tab_bar`, `status_bar`, `panes_view`, `open_palette`, `palette_items`,
`palette_box`, `hop_chain`, `plate`, `menu_item`, `context_menu`), `command_bar.rs` (`command_bar`, `bar_sep`,
`bar_icon_button`), the head of `palette.rs`, size tokens in `theme.rs`, and the three logo SVGs.

**Looked at:** `docs/screenshots/terminal-split-dark.jpg`, `palette-dark.jpg`, `hosts-dark.jpg`, `hosts-light.jpg`
(all new, about 1389 px wide, close to 1:1), plus magnified crops of the tab bar, strips, divider, palette and cards.

**Three of the seven "new" screenshots are not new.** `hosts-high-contrast.jpg`, `editor-dark.jpg` and
`about-light.jpg` are byte-identical (same MD5) to `08-hosts-hc.jpg`, `03-editor-dark.jpg` and `06-about-light.jpg`
in the R2 set. They still show the outlined toggle, "Local sh…", "Remote host *", the About mono block and the
`⌘K Connect` hint. So the R2 items for high contrast (#13), the editor (#4) and About (#17) are **not verified by
screenshot**. I checked what I could in code (§5) and say so per item. Publishing them in the README as current
is a CLAUDE.md §10 problem; retake them.

**Not seen at all, so everything I say about them is from code:** an SSH pane (any environment), multi-input on,
a 2 × 2 or rows split, any menu, the theme picker, the Windows/Linux menu titles, the quick-connect box, the
palette with a query or a highlighted PROD host, the auth card, find bar, reconnect bar, Files dock, and any
terminal surface in Light or high contrast.

**Not verifiable from static screenshots:** hover, pressed and focus-ring states; keyboard order; what Enter does
in the palette with nothing selected; whether focus ever moves on a background event; window-inactive states;
screen-reader output; scroll behaviour; 150 %/200 % text scale; Windows and Linux rendering (fonts, the 12 px
floor, client-side decorations). I built and ran nothing. I computed no contrast numbers; the one ratio quoted
below is a hand estimate and is marked as such.

Severity: **blocker** = violates a safety rule or the spec's hard rules · **major** = breaks the premium read or a
daily workflow · **minor** = polish.

## 1. Verdict

The Hosts page is now good. Dark and Light both read as designed software: one type scale, a grid that
resolves to the edge, ruled headers, the selection line. That part of the owner's complaint is answered.

The terminal is not at that level, and it is where these users spend their eight hours. In
`terminal-split-dark.jpg` the brightest structural element is a grey rule that means "nothing special", focus
between panes is one 2 px line, the tab bar is three labels floating at irregular distances, and the strip has no
controls. The palette is a plain list of twelve commands in declaration order with a boxed input, on a product
whose spec says "search first". And the code shows two safety gaps I could not see in any screenshot because no
SSH pane was captured: the pane's identity strip never draws the environment, and a split tab's PROD mark
follows the focused pane.

## 2. Terminal panes, splits, tabs

| # | Sev | What I see | Why it matters | Fix |
|---|---|---|---|---|
| T1 | **blocker** | **From code, not seen:** `terminal_view.rs` `identity_strip` draws, for `Identity::Ssh`, an `SSH` plate filled in `ACCENT` and a band in `SEPARATOR_STRONG`. No environment plate, no environment band. `Mosh` and `Serial` the same. The only `env_plate` in the file is in `reconnect_bar` (line 1289). | UI_SPEC §5: "Always on for a PROD pane: PROD text tag in strip … 3 px solid band". §3.4 and §17.1 make the strip *the* safety surface. Today a PROD pane and a lab pane have identical strips; the tab and status bar carry PROD, the pane does not. In a split that is exactly where the eye is. It also spends the accent on a plate (R1 §2.4) and makes every remote strip blue. | Give `TerminalView` the environment (extend `bind_session(session, prod)` to carry `env: Option<String>`). Strip order: `env_plate(env, true)` (filled) → hop chain → kind and confidence as plain text. Band: `workspace::band(env, false)` at `size::BAND`; unclassified remote = `SEPARATOR_STRONG`. The kind (`SSH`, `MOSH`, `SERIAL`) becomes 12 px `TEXT_TERTIARY` text, not a plate; `TELNET · unencrypted` keeps `WARN`. Add a test that a PROD-bound view's strip contains the tag. Then take the screenshot. |
| T2 | **blocker** | **From code:** `tab_env` reads `t.pane()`, which is the *focused* pane. `Tab::title` does the same. | A tab holding lab on the left and PROD on the right shows no PROD plate and no band while the lab pane has focus. The tab bar is how people pick among 10–100 tabs. Same rule broken as T1 (§5: PROD tag in the tab). | `tab_env`: the most severe environment across `t.panes` (prod > staging > lab > none). Status bar keeps the focused pane's environment (it describes where keys go). Test: two panes, PROD unfocused → tab still carries `PROD`. |
| T3 | major | `terminal-split-dark.jpg`: each strip sits on a 3 px `LOCAL` (`6E727C`) band. It runs the full width of the work area and is the brightest, heaviest line on screen. The focused-pane line above it is 2 px. | The loudest rule on the page says "local, nothing to see". It also makes PROD's red band only a hue change, not a change in weight. Premium = quiet by default, loud by exception. | Keep the 3 px height (no row shift when a pane's identity changes; UI_SPEC §2 forbids resizing). Colour for local: `BORDER` (`31343C` dark) instead of `LOCAL`. Reserve `LOCAL` at full strength for the collapsed strip of §4. Unclassified remote stays `SEPARATOR_STRONG`, so local and remote also differ. |
| T4 | major | Same screenshot: focus between the two panes is shown by a 2 px `ACCENT` line on top of the right pane and the solid cursor. Both strips have the same fill and the same `TEXT`-coloured label. The line touches the tab bar's bottom border, so it reads as part of the tab bar. | UI_SPEC risk R1 is wrong-target input. At a glance, in a 2 × 2 grid, on a 27-inch screen, a 2 px line under another line is not enough. My R1 spec (1 px line) was too weak; the build made it 2 px and it is still too weak. I am revising it. | Three cues, all static. (a) Strip plane: focused `RAISED`, unfocused `APP`. (b) Strip text: focused `TEXT`, unfocused `TEXT_TERTIARY` (R1 §5.11 asked for this; `identity_strip` hard-codes `TEXT`). (c) Keep the 2 px `ACCENT` line. Never dim the terminal content and never dim a filled environment plate. Window inactive: line becomes `TEXT_TERTIARY`. `identity_strip` needs a `focused: bool` (the view already computes it in `render`). Applies with one pane too, so the strip shows whether the terminal or the sidebar has the keyboard. |
| T5 | major | Tab bar in all three dark shots: active tab is a pill; inactive tabs have no bounds and a fixed 180 px width, so "zsh", "zsh +2" and "+" sit 130–180 px apart with nothing between them. In `hosts-dark.jpg` it looks like three unrelated labels. | This is the "tab pill spacing" problem. Fixed width is right for 10–100 tabs (stable targets), but an invisible box is not. | Keep the width rule. In `tab_bar`, draw a 1 × 14 px `SEPARATOR` divider in the 4 px gap between two neighbouring tabs when neither is active nor hovered. This reverses "no separators" from R1 §5.3. Also drop `shadow(elevation(1))` on the active tab in Dark (invisible there; keep in Light). |
| T6 | major | Tab label "zsh +1" / "zsh +2" with a four-square icon. | "+1" reads as an unread count. The title is the focused pane's, so it changes as focus moves inside the tab, and ten local tabs are all "zsh". | `Tab::title`: local pane = last component of the working directory when OSC 7 gave one (`cwd()` exists), else the shell; remote = session name. Pane count: not text in the title, a separate 16 px-high tertiary count chip (`keycap` drawing, e.g. `2`) after the title. Title of a split = first pane's, stable. Tooltip lists all panes with their environments. |
| T7 | major | Right end of each strip is empty. No close, split, or maximise on the pane. | UI_SPEC §2 puts contextual actions "at the right end of each identity strip". With the mouse there is no way to close one pane of a split; the command bar's Split is a full screen away. | In `identity_strip`, right-aligned ghost icon buttons 20 × 20, `R_SM`, icon 14 `TEXT_TERTIARY`: split right, split down, maximise pane, close pane. Visible on the focused pane, on strip hover for others. They sit inside the strip, so no terminal resizes. Tooltips carry the shortcut. Close on PROD goes through the existing confirm. |
| T8 | major | **From code:** `panes_view` lays panes out with `flex_1` and a 2 px gap. No ratio state, no drag handle. | Equal splits only. A log tail beside a shell wants 30/70. This is a functional gap, not a visual one, and it is what "the divider" means to a user. | Per-split ratio in `TermTab`; a 7 px invisible hit strip centred on the divider with a resize cursor; keyboard route (WCAG 2.2, §18) "Resize pane" ±5 %. Minimum pane 20 columns. Resizing is a user act, so SIGWINCH is expected here. Needs a task card; say "not built" until then. |
| T9 | minor | Divider: 2 px `SEPARATOR` gap plus a 1 px `SEPARATOR` border overlaid on every pane (`inset_0().border_1()`). At the outer edges this doubles the sidebar's and status bar's own lines; the overlay also paints over the grid's edge pixels. | Four pixels of divider plus doubled edges is heavier than it needs to be. | Draw the per-pane border only while multi-input is on (`BROADCAST` ring, and `SEPARATOR` for excluded panes). Otherwise no overlay; gap 1 px. |
| T10 | minor | "LOCAL" tinted plate: `LOCAL` text on a `LOCAL` tint. Hand estimate ≈ 3.1:1 on `SURFACE`; not run through the contrast test. | 11 px semibold text below 4.5:1, in the strip of every local pane. | Tinted plates in the neutral colour take `TEXT_SECONDARY` text (R1 §5.11 said so). One line in `plate`: if `col == color::LOCAL`, text = `TEXT_SECONDARY`. Add the pair to the test in `theme.rs`. |
| T11 | minor | Status bar on a local tab: `LOCAL` is a **filled** light-grey slab (`workspace.rs:2542`, `plate("LOCAL", LOCAL, true)`), heavier than DEMO beside it and than the strip's own tinted LOCAL. | The same fact is drawn two ways 800 px apart. | `false` (tinted). Filled plates in the status bar are for environments only. |
| T12 | minor | Both strips read "zsh on this Mac". Nothing tells two local panes apart. The strip says "via bastion" as prose (from code), not the hop chain of S2. | Signature item S2 stops at the pane, where it matters most. | Local: `zsh` + working directory in tertiary. Remote: `hop_chain()` from `workspace.rs`, same drawing as the cards. |
| T13 | minor | 36 + 36 + 24 + 3 = 99 px of chrome above the first terminal row. | On a 13-inch laptop that is 12 % of the height. | Not a change now. Confirm the Compact rule (§2: below 800 px the title row and tab bar merge) exists in the build; I could not tell. |

## 3. Command palette

| # | Sev | What I see (`palette-dark.jpg`) | Why it matters | Fix |
|---|---|---|---|---|
| P1 | major | Empty query shows one group, "Commands": twelve rows in declaration order. Three of the twelve are "Import from MobaXterm / PuTTY / SecureCRT". Two tabs are open and fourteen hosts exist; none appear. `PaletteItem` has no tab variant at all (code). | UI_SPEC §3.2: one box, fixed groups, open tabs first. With 100 tabs, "type three letters, jump to the tab" is the main use, and it is missing. The placeholder promises hosts and the list shows none. | `palette_items`, empty query: **Open tabs** (most recent first, max 5, not the current one) → **Recent hosts** (max 5; favourites if no history) → **Commands** (a curated 6: New session, New local terminal, Split right, Files panel, Find, Settings). Typed query: add `PaletteItem::Tab(usize)`, scored on title, host and environment; it activates the tab. An open host row focuses its tab (spec: never duplicated) and says "open" in tertiary. Imports rank only when typed. |
| P2 | major | The input is a bordered field with a full accent focus ring, inside the floating panel. Box inside a box; the ring is the brightest thing in the window. Text is 13 px. | This is the hero surface. Every palette these users know (Raycast, VS Code, Linear) has a bare input row. | R1 §5.13, not built: input row h 48, no border, no ring, `search` 16 tertiary at the left, text 15/400, bottom 1 px `SEPARATOR`; panel padding 0, list padding 6. `TextInput` needs a "bare" variant (`text_input.rs`). Panel top at 18 % of the window height, not the fixed `TAB_BAR + 24`. |
| P3 | major | Nothing is highlighted (by design), yet the footer says "↩ run". | The footer advertises a key that has no target. Either it does nothing or it does something unseen; both are bad. I could not verify which. | Keep "no preselection" for hosts (safety). When the first row is a tab or a command, preselect it. When the first row is a host, select nothing and show `↓ Choose` only; show `↩` hints only when a row is selected. |
| P4 | major | "Quick connect… ⌘K" is a command in the list; the bar's search box shows `⌘⇧P`. Code: `QuickConnect` opens a second box (`QuickConnectBox`); the palette already connects `user@host`. | UI_SPEC §6: "the box `Cmd+K`", with `⌘⇧P` as an alias. Two boxes that both connect, with the spec's chord on the lesser one, is a spec deviation and a duplicate surface. | `⌘K` / `Ctrl+Shift+K` opens the one box. Remove `QuickConnectBox`; the bar's "Connect" button opens the box with the placeholder "user@host, ssh command, or a saved name". Bar keycaps show `⌘ K`. If there is a reason for two boxes I have not seen it; record it in UI_SPEC or merge. |
| P5 | minor | Shortcuts at the right are plain mono text ("⌘N", "⇧F10"), small and faint; the footer and the command bar use keycaps. | Three drawings of a shortcut on one screen. | `keycap()` per key, 4 px apart, as in `hint()`. |
| P6 | minor | Rows that cannot act are listed as if they can: "Edit selected session…", "Duplicate selected session", "Reconnect dropped in tab". | A command that silently does nothing teaches distrust. | Hide when not applicable; or show disabled with the reason in tertiary ("no session selected"). Reword: "Reconnect this tab". "Hosts" → "Go to Hosts". |
| P7 | minor | Twelve rows, then the panel ends. `overflow_hidden`, no count, no scrollbar. | No sign that more exists. | Footer right: "12 of 34" in tertiary; or a 3 px scrollbar thumb. |
| P8 | minor | Footer hints are lower case ("choose", "run", "close"); status-bar hints are capitalised ("Sessions", "Files", "Connect to PROD"). | Two voices. | Capitalise: `↑↓ Choose` · `↩ Open` · `⇧↩ New tab` (hosts) · `esc Close`. |
| P9 | minor | The caret is drawn on top of the placeholder's first letter (palette "\|Type", Hosts "\|Search"). | Looks like a rendering fault in the two most-used inputs. | `text_input.rs`: start the placeholder 2 px after the caret, or hide the placeholder's first-glyph overlap by drawing the caret at x − 1. |

Good and to keep: the scrim is strong enough; `RAISED` + `BORDER` + e3 lifts properly; the PROD footer
("Connect to PROD") is in code. I could not see it rendered.

## 4. Command bar and menus

| # | Sev | What I see | Why it matters | Fix |
|---|---|---|---|---|
| C1 | major | One object, three nouns, on one screen (`hosts-dark.jpg`): bar "＋ Session", page button "＋ New host", sidebar title "Sessions 14" with its own "＋", status bar "14 hosts", dialog "New session". | The first thing a new user does is create one. Naming drift is the cheapest way to look unfinished. | One noun for the object: **session** (it also covers serial and local shells). Bar: "New session". Page button: "New session". Status bar: "14 sessions". The page keeps the title "Hosts" as a place name. |
| C2 | major | "Split" and "Files" sit two buttons apart with near-identical icons: a rectangle with one vertical line. | Icons that do not distinguish are noise (R1 §6). | `panel-right`: fill the right third (a solid 5 × 12 block). `split-right`: keep the centre line. Check both at 16 px in Light. |
| C3 | minor | Bar separators are `SEPARATOR` on `APP`: almost invisible in the crop. Groups are held together only by spacing, and the spacing is uniform. | The four groups do not read as groups. | Keep the 1 × 16 line but in `BORDER`; margin 8 px each side instead of the current `(SEP − 1)/2`. Re-run the `fit` tests. |
| C4 | minor | Disabled Split, Multi-input and Find at 45 % opacity on tertiary read correctly as disabled in Dark. "Files" is enabled on the Hosts tab and on a local-only tab. | R1 §7 #3 asked for Files disabled where there is no SSH pane. If Files now has a local back end, fine; I cannot tell. Light and HC disabled states not seen. | Confirm the intent. If Files needs a remote pane: disabled plus tooltip "Files needs an SSH pane". All disabled buttons need the reason in the tooltip (R1 §7 #14); from code only Split has one. |
| C5 | minor | Hosts page header: the search field is permanently focused, so a 2 px accent ring is on screen whenever the page is. With the primary button and a selected card there are three accent objects in view. | Accent discipline (R1 §2.4). My R2 #12 asked for the standard focus look; on the real page it is too loud. | Auto-focus on tab activation draws a 1 px `ACCENT` border only; the outer ring appears only when focus arrived by Tab key. |
| C6 | minor | Hosts header: Import and "New host" end at about x = 1197; the card grid and the ruled headers end at 1365. | The page's right edge is set by the grid; the primary action floats 170 px short of it. | `home_frame`: search field max-w 420, then a `flex_1` spacer, then toggle · Import · primary, flush with the grid edge. |
| M1 | minor | **Menus, from code only (no screenshot):** every item has an icon; no shortcut column; fixed 232 px; danger items use `ERROR` (R2 D21, still open); Windows/Linux menu titles are `TEXT` with a `SELECTED` (blue) fill when open. | R1 §5.8 and §6: icons only where they distinguish, shortcuts shown, danger in `PROD_TEXT`, open state `HOVER`. A menu is where a migrant from MobaXterm learns the shortcuts. | `menu_item(id, icon: Option, label, shortcut: Option, danger)`: icon column 16 px always reserved; shortcut right-aligned as keycaps; min-w 200, max-w 320. Titles 12/400 `TEXT_SECONDARY`, open = `HOVER`. I need screenshots of: session context menu, tab context menu, one menu-bar menu, the theme picker. |

## 5. Re-check of R2 items

| R2 item | Status | Evidence |
|---|---|---|
| D1/#1 one type scale on Hosts | done | `hosts-dark.jpg`, `hosts-light.jpg`: card names 13 px |
| #3 Light environment marks | done, better | `hosts-light.jpg`: clear red/amber/green edges. Contrast of the new mark roles not checked by me |
| #5 grid resolves to the edge | done | four columns flush at 1389 px. Other widths not seen |
| D6 segmented toggle | done | both Hosts shots |
| #12 real search inputs | looks done | selection, paste and caret behaviour not verifiable; see P9 and C5 |
| S1 selection line, "Connect to PROD" | done, good | `hosts-dark.jpg` status bar |
| S2 hop chain | partly | cards and status bar yes. Defects: a visible gap inside `ops@ 192.0.2.30` (the 4 px flex gap in `hop_chain`; wrap user and host in one zero-gap child); not used in the identity strip (T12) |
| S3 ruled headers | done, good | both Hosts shots |
| #11 search keycaps, pin unlit | done | top-right of all new shots |
| D17 status bar prose | done | "14 hosts" in the UI font (`palette-dark.jpg`) |
| "Recent" hidden under 8 hosts | consistent with the shot | 14 hosts and no Recent group is shown; I did not check the threshold logic beyond the constant |
| #13 HC plate 1 px | **not verified** | stale screenshot |
| #4 editor sheet | **not verified by screenshot** | stale; code has "Local" and the word "required" |
| #17 About copy block | **not verified by screenshot** | stale; code shows the block only when `copied` |
| D18 empty state at 38 % | **not verified by screenshot** | none supplied; code has `flex_grow 0.38` |
| #18 shared plate/keycap in Files | **not verified** | no screenshot. `files_panel.rs` still has 6 non-input `SEPARATOR_STRONG` uses and 13 hard-coded `r 3/5` or 11 px sizes (grep) |
| R1 §5.4 / R2 #13 sidebar address stubs | **still open, third round** | `hosts-dark.jpg`: "db03 ops@192.0.2.3" is cut mid-glyph against the PROD plate. Omit the detail when fewer than 96 px remain |
| D21 menu danger colour | open | `menu_item` uses `ERROR` |
| S4 brand mark | drafts only | §6 |
| S5 last-used | not started | fine; after the items below |

## 6. Brand mark: advice to the owner

This is my opinion for Pavel to weigh. The choice is his.

| Draft | For | Against |
|---|---|---|
| **A "Split"** | Shows the product literally. | A miniature screenshot. At 16–32 px the three file bars are under 1 px and the prompt is the generic `>_` again. The weakest of the three. |
| **B "Cross"** | The only one that survives 16 px. One gesture, strong silhouette, works in one colour. | Two hues. The teal is the app's LAB colour, and UI_SPEC §17 says "never a second brand colour". Two chevrons forming an X is a common trope; do a similarity search before use. It is tied to the letter X: if the name check changes "MyXterm", the mark dies with it. |
| **C "Hop"** | The only one that says what the product does (prompt, then a chain of hosts). Survives a rename. | Thin and left-heavy; at 16 px the dots vanish; reads as a slider or stepper. Three colours. |

**My pick: B, changed.** (1) One hue: both chevrons `#8FA6FF`; if they must differ, the right one at 55 % opacity,
never teal. (2) Do not let them touch: leave a 40–48 unit gap at the centre (on the 1024 grid) so it reads as
`› ‹`, two prompts meeting, and still closes into an X at small sizes; today the round caps make a blob at the
crossing. (3) Shrink the glyph to about 56 % of the tile. (4) Deliver a one-colour version (menu bar, Windows
tray, Linux symbolic icon) and a Light tile. (5) The tile corner (`rx 208`) is not Apple's shape; use the platform
templates at icon time, and no tile at all on Windows/Linux.

None of the drafts uses the band (solid / hatched / dotted), which is the one visual idea that is MyXterm's own
(UI_SPEC §17.1, my R2 S4). I would add it as a thin three-part rule under the glyph for sizes ≥ 128 px and on
the website, and leave it out below that.

**If the name is not settled, do not pick B yet.** Either wait for the name check, or ask for a C redrawn with
B's weight (chevron stroke ≥ 100, two nodes not three, one hue). Keep `>_` out of About until then; a plain
wordmark is better than a placeholder mark.

## 7. Prioritised fix list

1. **T1** Environment plate and band on the identity strip of every remote pane (`terminal_view.rs`
   `identity_strip`, `bind_session`); test; screenshot of a PROD pane.
2. **T2** `tab_env` = most severe environment across panes; test.
3. **T4** Focus between panes: strip plane + strip text + line; `focused` passed to `identity_strip`.
4. **T3, T10, T11** Local band `BORDER`; neutral tinted plate text `TEXT_SECONDARY`; status-bar LOCAL tinted.
5. **P1** Palette empty state and `PaletteItem::Tab`: open tabs, recent hosts, six commands.
6. **P2** Bare 48 px input row, 15 px text, panel at 18 %.
7. **P4** One box on `⌘K`; remove the second box or record why it stays.
8. **T5, T6** Tab dividers between inactive tabs; stable title; pane-count chip instead of "+1".
9. **T7** Pane actions at the right end of the strip.
10. **C1** One noun ("session") across bar, page, status bar.
11. **P3, P5–P9** Palette footer truth, keycap shortcuts, hide inapplicable commands, count, casing, caret.
12. **C2, C3, C5, C6** Files icon; bar separators; quiet auto-focus; header right edge.
13. **M1** Menu item anatomy (optional icon, shortcut keycaps, `PROD_TEXT` danger); screenshots of four menus.
14. **Carry-over:** sidebar address stubs; `user@ host` gap in `hop_chain`; `files_panel.rs` outline/radius debt;
    retake the three stale screenshots (HC, editor, About) and add the empty state.
15. **T8, T9** Resizable splits (task card) and the lighter divider.

Items 1 and 2 are safety and go before any polish. For Round 4 I need: a PROD SSH pane, a 2 × 2 split with
multi-input on and one PROD pane excluded, the palette with a query and a PROD host highlighted, four menus, the
theme picker, the auth card, and the terminal in Light and high contrast (demo data only).

## 8. Verdict

**Hosts page: premium enough to ship; terminal, palette and menus: not yet, and two safety marks are missing
from the pane and the tab (T1, T2), which outranks every visual item here.**
