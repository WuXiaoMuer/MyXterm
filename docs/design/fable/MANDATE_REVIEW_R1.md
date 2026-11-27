Review ID: DES-003
Author: Fable (claude-fable-5-2 subagent)
Date: 2026-11-27
Round: 1

# MyXterm — Review of the "World-class UI/UX mandate for 2027"

Scope: the twelve points where the owner's mandate and the agreed spec (DES-001 R1/R2, UI_SPEC v1.0) cannot both stand. Each has a final recommendation and a reason written to be shown to the owner. I did not re-read UI_SPEC v1.0 for this review; I worked from DES-001 R1/R2, which it was built from. Contrast and colour-separation figures in C7 were computed for this review (method stated there); everything else is design judgement and untested.

One framing point for the owner first. The products named in the mandate (Linear, Raycast, Ghostty) feel polished mainly because they respond instantly, are consistent everywhere, and ship fewer things finished. Almost none of that comes from animation length, extra colours or extra layout modes. Where I recommend against the mandate's letter below, it is to protect that quality, not to lower the bar.

## Summary table

| # | Mandate | Final recommendation |
|---|---|---|
| C1 | Palette on Cmd+K / Ctrl+K | Cmd+K on macOS, **Ctrl+Shift+K** on Windows/Linux. Never bare Ctrl+K in a terminal. One merged box with fixed result groups. |
| C2 | Context-sensitive toolbar row | No toolbar row. Contextual actions live in three defined slots that already exist. |
| C3 | Five workspace modes | Accept as layout presets on the one skeleton, independent of chrome level. Presets never rearrange splits or change behaviour. |
| C4 | Motion up to 220 ms, animated state changes | Relax in three places (overlay slide, tab reorder during a drag, drag feedback). Everything else stays instant. Cap 120 ms. |
| C5 | Add Spacious density | Accept. Also raise Compact rows and targets to 24 px for WCAG 2.2. |
| C6 | Larger type, no tiny text | Accept for Comfortable and Spacious. Compact keeps 12 px body; 11 px only for tags and status bar. |
| C7 | Proposed dark palette | Adopt most of it. Five corrections, two of them to my own R1 tokens. |
| C8 | Looser performance budgets | Keep ours as engineering budgets; quote the mandate's only as never-exceed ceilings. |
| C9 | Warp-style command blocks | Classic stream is the default everywhere. Blocks are a visual option for integrated shells only, with no separate input editor. |
| C10 | Paste-to-connect | Accept; spec below. An explicit Enter is always required. |
| C11 | Original visual identity | Five signature elements, all already functional parts of the design. |
| C12 | Three concept prototypes | One skeleton, three default configurations. C becomes a preset, not a candidate skeleton. |

---

## C1. Command palette on Cmd+K / Ctrl+K

**Recommendation.** macOS: `Cmd+K` opens the box. Windows and Linux: `Ctrl+Shift+K` opens it. Bare `Ctrl+K` is never taken while a terminal has focus, and I recommend not binding it outside terminals either, so that one habit works everywhere. Existing chords stay as aliases that open the same box in a narrowed mode: `Cmd+Shift+P / Ctrl+Shift+P` (commands), `Cmd+O / Ctrl+Shift+O` (hosts and tabs). Clear scrollback moves to `Cmd+Shift+K / Ctrl+Shift+Delete`. The iTerm-like keymap preset restores `Cmd+K` as clear.

**Reason for the owner.** The mandate contains its own answer: it says to preserve terminal Ctrl-key behaviour and to remap on conflict. `Ctrl+K` in a terminal deletes to end of line in every readline shell and most network-device CLIs, and cuts a line in nano. Taking it would break the product's core promise on two of three platforms. `Ctrl+Shift+K` keeps the Raycast-style letter and the rule users already learn ("Cmd+X on a Mac is Ctrl+Shift+X elsewhere"). I moved clear-scrollback on both platforms rather than one, because a cross-platform user who presses the palette chord on the other OS must never get an irreversible scrollback wipe instead.

**Merge palette and Go-to: yes, one box.** R1 already specified them as one overlay with modes. Rules for the merged default mode:

- Results appear in fixed groups in a fixed order: Open tabs, Saved sessions, Commands, Settings, then "Connect to `typed host`". Not one globally ranked list. In a tool where Enter can open a connection to a production device, the user must be able to predict what kind of thing is on the first row.
- Prefixes narrow to one group (`>` commands, `@` tabs, `:` snippets, `#` settings); the alias chords pre-apply them.
- The step ceilings from DES-001 R2 §3 are unchanged and remain the gate.

Risk to test: macOS terminal users have `Cmd+K` as "clear" in muscle memory. Pressing it now opens a box, which is harmless and self-explaining, but measure how many rebind it in the first week.

## C2. Context-sensitive toolbar

**Recommendation.** No toolbar row under the title bar. The intent — the right actions visible for what you are working on — is met by three slots that exist already and cost no terminal rows:

1. **Identity strip, right end**: actions for that pane. At most four icons plus an overflow menu; contents depend on pane type (terminal: files, lock, broadcast state, pane menu; remote desktop: keyboard capture, scaling, send keys).
2. **Tool-tab header**: every tool tab (Files, Run, Tunnels, Log viewer, Updates) has its own header row inside the tab with that tool's actions.
3. **Sidebar view header**: one primary action and an overflow per view.

The palette lists the same actions with shortcuts. No floating toolbars over terminal content.

**Reason for the owner.** A toolbar row takes about two lines of terminal from every pane on every screen, permanently, to show buttons that people in this job stop clicking within a week. It is also the exact mechanism by which MobaXterm became cluttered: toolbars grow by one button per feature. Actions placed on the thing they act on are easier to find than a shared strip whose contents change under the pointer, and a toolbar that changes with focus is one more thing moving at the top of the screen while the user is trying to read output.

## C3. Workspace modes

**Recommendation.** Accept the implementer's proposal with two limits. A mode is a **layout preset**: chrome level, which sidebar view is showing and whether it is pinned, what is in the right dock, what is in the bottom dock. Nothing else.

| Preset | Chrome | Sidebar | Right dock | Bottom dock |
|---|---|---|---|---|
| Focus | Focus | hidden | closed | closed |
| Workstation (default) | Full | Sessions, pinned | closed | closed |
| Operations | Full | Open (tab inventory), pinned | closed | Transfers / Problems |
| File Management | Full | Sessions, overlay | Files, pinned | Transfers |
| Investigation | Full | Incident, pinned | closed | Search results |

Limits:

1. **Presets do not rearrange splits or move panes.** The implementer's draft included "split arrangement"; I object to that part. A mode switch that moves the pane you were typing in is how commands land on the wrong device.
2. **Presets change layout only, never behaviour.** Investigation does not start logging or recording; Operations does not arm broadcast.

Rules: switching never touches connections and keeps keyboard focus on the same pane. Each terminal gets at most one resize per switch, applied in a single frame. On small windows, a preset's pinned docks become overlays under the existing 80-column rule. Users can save the current layout into a preset; presets are remembered per workspace. Switching: workspace menu in the title row and palette ("Layout: Operations"), ceiling three steps. The name "Focus" is shared by a chrome level and a preset on purpose: it is the same thing.

**Reason for the owner.** The mandate wants the screen to suit the job at hand; the spec wants nothing to change position unexpectedly. Presets on a single skeleton give both: five recognisable arrangements, and every element still lives in the one place the user learned.

## C4. Motion

**Recommendation.** Relax the "overlay fade only" rule in three places, and hold the rest.

| Mandate item | Recommendation |
|---|---|
| Hover 80–120 ms | **Instant.** Hover is feedback for a pointer in motion; a fade makes dense lists feel late. |
| Menus 100–180 ms | Opacity, optionally with a transform of up to 8 px, **≤ 100 ms**. |
| Panel transitions 150–220 ms | **Overlay** sidebar and drawers may slide by transform, ≤ 120 ms, because they do not resize the terminal. **Pinned** panels appear in one frame: an animated resize would send a stream of resize signals to the remote host. |
| Tab movement | Neighbouring tabs may slide (transform, ≤ 100 ms) **while the user is dragging**. Tabs opening, closing or being reordered by any other cause: instant. |
| Drag and drop | The dragged item follows the pointer and drop targets highlight immediately. This is direct manipulation, not timed animation, and was always allowed. |
| Connection state transitions | **No animation.** One-step change of glyph and text. Progress is shown as the diagnostic stage text. |
| Transfer completion | **No animation.** The row's glyph changes once. |

Rules that make this safe: only actions the user just took may animate; background events never do. Hard cap 120 ms. Transform and opacity only. Any keypress is accepted from the first frame and cancels the animation. Nothing animates inside a terminal surface. Reduced-motion and high-contrast settings set everything to zero. Test: no frames are presented after an animation ends.

**Reason for the owner.** Three of the mandate's items (connection state, transfer completion, panel transitions) are animations triggered by events, not by the user. With many sessions open those events are constant, so the interface would be in motion all day at the edge of vision, and the application could never be truly idle. The 150–220 ms range is also long for people who operate by keyboard for hours: it is time spent waiting for the interface to finish arriving. The reference products the mandate names are fast first and animated second.

## C5. Density: add Spacious

**Recommendation.** Accept. And because the mandate also requires WCAG 2.2 AA, Compact must grow slightly: that standard's minimum pointer-target size is 24 px, and R1's Compact used 22.

| Item (px) | Compact | Comfortable | Spacious |
|---|---|---|---|
| List / tree row | 24 | 28 | 32 |
| Control height | 24 | 28 | 32 |
| Minimum pointer target | 24 | 28 | 32 |
| Tab bar | 30 | 34 | 38 |
| Identity strip | 24 | 24 | 26 |
| Status bar | 24 | 24 | 26 |
| Rail width | 40 | 44 | 48 |
| Tree indent per level | 12 | 16 | 16 |
| Body text | 12 | 13 | 14 |

The identity strip goes from 20 to 24 so its buttons meet the target size. That costs four pixels per pane, about a quarter of a text row. Spacious is never chosen automatically; it is offered in Appearance and in Accessibility.

**Reason for the owner.** A third density is cheap if sizes are tokens, and it serves large displays, touch screens and users who need bigger targets. The cost is test surface: three densities times three themes is nine variants of every component in visual regression. Run the full matrix on the component gallery only.

## C6. Typography

**Recommendation.** Adopt the mandate's sizes in Comfortable and Spacious. Compact is the stated exception for small screens.

| Role (px) | Compact | Comfortable | Spacious |
|---|---|---|---|
| Body / standard UI | 12 | 13 | 14 |
| Secondary | 11 | 12 | 12 |
| Section heading | 13 | 14 | 16 |
| Dialog title | 16 | 18 | 20 |
| Page title (tool tabs) | 18 | 20 | 22 |
| Terminal default | 13 | 13 | 14 |

"No tiny text" becomes three rules: nothing below 11 px anywhere; 11 px exists only in Compact and only for tags, badges and the status bar; 11 px text never uses the tertiary text colour. R1's 14 px dialog titles were too small and I withdraw them.

**Reason for the owner.** Compact is the default only on displays under 900 px tall, where each pixel of chrome is taken from the terminal. On every other display the mandate's 13–14 px standard applies as written.

## C7. Dark palette

**Method.** Contrast is the WCAG 2.x ratio. Colour-vision separation was estimated by simulating protanopia, deuteranopia and tritanopia (Machado et al. 2009 matrices) and taking the CIE76 colour difference (ΔE) between the simulated colours. This is an approximation. I treat ΔE under 10 as "cannot be told apart" and 10–20 as "weak". Light and high-contrast themes were not analysed and need the same pass.

**What the numbers say about the mandate's palette.**

| Check | Result |
|---|---|
| Primary text `#E5E9F0` on all five backgrounds | 11.2–15.3 : 1. Passes. |
| Secondary text `#AAB4C3` | 6.5–8.9 : 1. Passes. |
| Tertiary text `#7D899B` | 5.25 on base, 4.97 window, 4.72 sidebar, **4.29 on panel, 3.86 on elevated**. Fails AA on the two lightest surfaces. |
| Accent `#8DAAFF` | 6.1–8.3 : 1 as text or focus ring. Passes. |
| Success, warning, error, info as text | 5.0–10.7 : 1. Pass. |
| Borders `#2B333F`, `#3A4452` | 1.1–1.9 : 1. Fine as separators. **Fail the 3 : 1 needed where a border is the only thing marking an input or checkbox.** |
| Info `#82AEF5` vs accent `#8DAAFF` | ΔE 4–9 in every condition. The same colour for practical purposes. |
| Secondary accent `#66C2BA` vs Lab environment teal `#2BB5A0` | ΔE 14 normal, 6–8 simulated. Not separable. |
| Success `#5DD3A1` vs Lab teal | ΔE 18 normal, 18 / 18 / 10 simulated. Weak but usable with the Lab pattern and tag. |
| Error `#F07878` vs PROD red `#E5484D` | ΔE 21 normal, 15 / 15 / 26 simulated. Weak. |
| Accent `#8DAAFF` vs broadcast violet `#B48CFF` (R1) | ΔE 28 normal, **5 under deuteranopia**. Not separable for the commonest colour-vision deficiency. |
| PROD red `#E5484D` as text | 3.5–4.75 : 1. Fails as small text on most surfaces. As a filled chip: dark text on it 4.75 (passes), white text 3.91 (fails). |

**Two corrections to my own R1 tokens.** R1 said its vermilion error (`#F0603C`) would be distinguishable from PROD red for most colour-vision types. The numbers do not support that: ΔE 18 normal, 15 under deuteranopia, 8 under tritanopia — no better than the mandate's error colour. And R1's success green (`#2BB58A`) against Lab teal measures ΔE 13 normal and 2 under tritanopia: effectively identical. The mandate's success colour is better than mine. R1's tertiary text also fails on its own raised surface (4.35 : 1).

**Recommended merged dark palette.**

| Role | Value | Note |
|---|---|---|
| `bg.terminal` | `#101319` | The mandate's base. The terminal is the darkest plane. |
| `bg.app` (title row, rail, tab bar, status bar) | `#151920` | |
| `bg.surface` (sidebar, docks) | `#191E26` | |
| `bg.raised` (popovers, sheets, the box) | `#202630` | |
| `bg.hover` / elevated | `#272E39` | |
| `border.subtle` / `border.default` | `#2B333F` / `#3A4452` | Separators only. |
| `border.control` (new) | `#737F92` | 3.4–4.7 : 1 on all five backgrounds. Inputs, checkboxes, any outline that carries meaning. |
| `text.primary` / `text.secondary` | `#E5E9F0` / `#AAB4C3` | As the mandate. |
| `text.tertiary` | `#8A96A8` | Replaces `#7D899B`. 4.56–6.3 : 1 on all five. |
| `accent.default` | `#8DAAFF` | Dark text on accent fills (8.3 : 1). |
| secondary accent | **none** | Dropped: collides with Lab and has no role. |
| `status.ok` | `#5DD3A1` | |
| `status.warn` | `#F0BC69` | |
| `status.error` | `#F07878` | |
| `status.info` | accent hue, own glyph | Merged with accent. |
| `env.prod` | `#E5484D` fill with dark text; `#FF6B70` where it must be plain text (4.9–6.8 : 1) | |
| `env.staging` / `env.lab` | `#E6A700` / `#2BB5A0` | Unchanged, with hatch and dotted patterns. |
| `mode.broadcast` | `#F06FC6` | Replaces violet. ΔE vs accent 54 normal, 16 / 31 / 83 simulated; 5.1–7.0 : 1 contrast. |

**The point the owner should take from this.** No choice of two reds makes "error" and "production" reliably different by colour, and the same holds for green against teal. That is why the agreed rule exists and must stay: environment colour appears only in environment slots with a text tag and a pattern; status is always a distinct glyph shape and never fills an area. The palette can be the mandate's; the rule is what carries the safety.

**Custom accent colours.** Offer a curated set of about eight accents that have been checked against every surface and against the environment, status and broadcast colours. No free colour picker: a user-chosen red or pink accent would silently defeat the production and broadcast signals.

**Subtle elevation.** The mandate's five background steps already are the elevation system. Keep one shadow style, for floating overlays only. No shadows on docked panels and no blur or translucency: on dark themes they read as smudges, and blur over a streaming terminal is a per-frame cost.

## C8. Performance budgets

**Recommendation.** Agree: keep ours. Publish both in the scorecard under different names: the mandate's numbers as "never exceed, on the slowest supported machine" ceilings, ours as the engineering budgets on reference hardware. The mandate's "input under 50 ms p95" should not appear anywhere as a target; quoted alone it would permit a terminal that feels slow.

**Reason for the owner.** The mandate's figures describe the point where users start to notice delay. The spec's figures describe where the best existing terminals already are. Matching the mandate's numbers would make MyXterm slower than the products it names.

## C9. Command blocks

**Recommendation.** The classic continuous stream with command marks (R1 2.16) is the default for every session. "Blocks" is a visual option layered on the same marks, with these limits:

- Available only where the shell reports command boundaries itself (verified shell integration). Never on network appliances, serial, telnet, or full-screen programs; there it is not offered at all, and marks inferred from a prompt pattern stay marks.
- Blocks are drawn as a thin separator and a per-command hover action area within the existing rows. They add no spacing and do not change the text grid, scrollback or copy behaviour.
- No separate input editor. Typing always goes straight to the shell's own line.
- Offered once for integrated local shells ("Show commands as blocks?"); off by default.

**Reason for the owner.** Warp's blocks depend on the terminal owning the input line and on the shell cooperating. Firewalls, switches and serial consoles do neither, and an input editor between the keyboard and a device adds delay and breaks the device's own editing and completion. Classic-by-default with blocks as an optional view gives the modern look where it is reliable and never misrepresents where a command begins on equipment that cannot say.

## C10. Paste-to-connect

- **Purpose**: turn a pasted connection string into a connection or a saved session, showing exactly how it was understood.
- **Placement**: the box (hosts mode and default mode), and a "Paste a command" field at the top of the new-session form.
- **Accepted input**: `ssh` command lines (`-p`, `-l`, `-i`, `-J`, `-L/-R/-D`, `-A`, `-X/-Y`, `-4/-6`, `-o Key=value`, `user@host`, trailing remote command); `ssh://`, `sftp://`, `telnet://`, `rdp://`, `vnc://` addresses; `telnet host port`; `mosh user@host`.
- **Anatomy**: under the input, an "Interpreted as" card: a small table of protocol, host, port, user, key file, jump hosts, forwards. Below it, an "Ignored or needs your decision" list. If the result matches a saved session, that session is offered first ("Matches saved session fw-edge-01").
- **Rules**:
  - Nothing is executed or connected by pasting. Line breaks in pasted text are removed, and only the first line is parsed, so a paste can never press Enter for the user.
  - Options that run local programs (`ProxyCommand`, `LocalCommand`, `Match exec`) are never honoured; they are shown as refused with the reason.
  - `StrictHostKeyChecking=no` and similar weakening options are always ignored, and the card says so.
  - A trailing remote command and agent forwarding (`-A`) are shown unticked; the user ticks them to include them.
  - A password embedded in an address is discarded, never stored or logged, and the card says it was dropped.
  - No name lookup or other network activity happens while typing. A key-file path is only checked for existence on the local disk.
  - The clipboard is read only when the user pastes. The app never inspects it on its own to offer a connection.
- **Actions**: Connect (`Enter`), Connect in split (`Cmd+Enter / Ctrl+Enter`), Save as session, Edit before connecting (`Alt+Enter`).
- **States**: parsed cleanly · parsed with ignored options · not recognised (falls back to ordinary search, with a one-line syntax hint) · production match (environment tag shown on the card before connecting).
- **Step count**: chord, paste, `Enter`: ceiling three. Floor: one explicit `Enter` after the paste.
- **Counterpart**: "Copy as ssh command" on any session, so the conversion works both ways.
- **Accessibility**: the card is a table read after the input; refused options are announced.
- **Pitfall avoided**: tools that run a pasted line as a shell command, or silently accept options that disable host-key checking.

## C11. Original visual identity

Identity should come from things only this product has, and all five below are functional parts of the agreed design rather than decoration.

1. **The band.** The identity strip with its environment band — solid for production, hatched for staging, dotted for lab — at the top of every pane. No other terminal has it, it is visible in any screenshot, and the three patterns can carry into the icon and the website.
2. **Hop chains as a typographic device.** `laptop › bastion01 › fw-edge-01` set in the terminal font, used identically in the strip, the box, diagnostics, tunnels and authentication cards. The product is about paths between machines; it should draw them one way everywhere.
3. **Label-plate tags.** Short uppercase tags in filled, square-cornered chips — `PROD`, `LOG`, `LOCKED`, `BROADCAST` — like the labels on rack equipment. Together with square panes and facts (hosts, ports, fingerprints) always in monospace, this gives a deliberate instrument-panel character that is neither Linear's softness nor VS Code's neutrality.
4. **Timing bars.** The static proportional bars of the connection diagnostics timeline, reused for transfers and Run-on-N results. A recurring, recognisable way of showing "where the time went".
5. **Stillness, with the terminal as the deepest plane.** Chrome steps lighter around a darker terminal; nothing moves unless the user moved it. The absence of motion is itself the signature, and it is the honest expression of the performance promise.

Not recommended as identity: gradients, glow, translucency, a mascot, or a second brand colour.

## C12. Three-concept prototype method

**Recommendation.** Do not prototype three skeletons. Prototype **three default configurations of the one agreed skeleton**, built from the same components. Concept C, the operations cockpit, becomes the Operations preset from C3; it is a way to arrange the product, not a different product.

| Concept | What it actually is |
|---|---|
| A, minimal workstation | First run opens in the Focus preset, Compact density, the quietest visual treatment. |
| B, infrastructure IDE | First run opens in the Workstation preset, Comfortable density. |
| C, operations cockpit | First run opens in the Operations preset with the tab inventory and status docks showing. |

What may vary between concepts: the default preset, the default density, and one visual-treatment variable (how strongly chrome is separated from the terminal, and tab style). What may not vary, because it is settled: the skeleton, the identity strip, the keyboard model, the safety behaviour, the status and environment colour rules.

Each prototype contains the same six scenes with the same canned data and replayed terminal output (no real connections needed): first run with a MobaXterm import; connecting through the box; twelve tabs across three environments with a four-way split; Files after a nested hop to another host; a changed host key; Run-on-N on three hosts.

Build them once, in the technology chosen by the bake-off, as one prototype with three configuration files. That makes the component gallery and the prototype the same work, and avoids judging static pictures.

Evaluation: six to eight working engineers, each using all three in rotated order, on the same tasks. Measure task success, time, wrong-target errors and the cold-glance "where do your keystrokes go" check. Ask preference last. Decide the rule beforehand: the safety measures are pass/fail gates; preference only breaks ties. Timebox: two weeks.

**Reason for the owner.** Three fully different concepts would cost three times the work, reopen decisions that were made for safety reasons, and tend to end in a blend of all three. Varying only the defaults answers the real question — how much should a new user see on day one — and every hour spent goes into components that ship.

---

## Further consequences of the mandate (not conflicts, but they change the spec)

1. **WCAG 2.2 AA has specific effects beyond contrast.** Target size 24 px (handled in C5). Every drag operation needs a non-drag alternative for pointer users: tab reorder, pane split, sidebar resize and file drag-and-drop each need a menu or button route, not only a keyboard shortcut. Overlays and toasts must never cover the element that has keyboard focus. The changed-host-key confirmation that asks for the last six fingerprint characters must accept paste. WCAG is written for web content; for a native application it is a benchmark to apply by analogy, and the terminal's own content, which the remote host colours, can only be covered by the minimum-contrast setting.
2. **Visual regression matrix.** Three themes, three densities and three platforms is 27 renderings per component state. Run the full matrix on the component gallery; run whole-window layouts on one platform and spot-check the others.
3. **Benchmarks against MobaXterm.** They can only be run on Windows. Before publishing comparative figures, check whether MobaXterm's licence terms restrict that; I have not checked.
4. **The fifteen usability tasks.** Seven exist already as the step-count flows in DES-001 R2 §3. I suggest these eight to complete the set: identify the target host and environment of a given pane at a glance; recover a dropped session; find which open tab printed a given string; upload a file to the host reached by a nested hop; paste a multi-line configuration into a production device; lock a pane and confirm it is locked; restore a workspace and connect only non-production sessions; install an update with sessions open.
5. **Polish and scope.** The mandate's quality bar and the full feature list pull against each other for a small team. The tiering agreed in DES-001 is what makes the mandate achievable; if tiers are widened, the quality bar is what will give.

## What I do not concede

1. Bare `Ctrl+K`, or any bare `Ctrl+letter`, taken from a focused terminal on Windows or Linux.
2. A permanent toolbar row.
3. Presets that rearrange splits or change behaviour.
4. Animation triggered by background events, any animated resize of a terminal, and any duration over 120 ms.
5. A free colour picker for the accent.
6. An input editor between the keyboard and the shell, and blocks on devices that do not report command boundaries.
7. Any reading of the clipboard that the user did not start, and any connection started by a paste without an explicit Enter.
8. Three separate skeleton prototypes.

End of DES-003, round 1.
