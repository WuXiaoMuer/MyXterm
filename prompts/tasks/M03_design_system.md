# M03 — Design research, concepts, design system, visual QA (with Fable)

Read first: `docs/design/UI_SPEC.md`, `prompts/UI_MANDATE_REVIEW.md`, Fable files in `docs/design/fable/` (DES-001 R1/R2, DES-002, DES-003).
T3.0 and T3.1 don't depend on the stack decision and may run in parallel with M01/M02. T3.2+ need the T2.5 decision.
Never use real hostnames, IPs, credentials or customer output in any screenshot: synthetic fixtures only (`fixtures/ui/`).

## T3.0 Design research (time-boxed)
**Do** Study, with sources and dates: Apple HIG, Fluent 2, GNOME HIG, KDE HIG, WCAG 2.2; current interfaces, docs and user complaints of Linear, Raycast,
Ghostty, Warp, Termius, VS Code, JetBrains, Obsidian, Arc, Cyberduck, ForkLift, MobaXterm. For each: the interaction pattern worth adopting, what professionals
complain about, and whether it suits 8-hour engineering work. Patterns only: no copying of branding, assets or complete layouts.
**Output** `docs/design/DESIGN_RESEARCH.md`, `COMPETITOR_UX_ANALYSIS.md`, `USER_PAIN_POINTS.md` (design-level; link M01's bug database), `DESIGN_PRINCIPLES.md`,
`REFERENCE_SOURCES.md`, `DESIGN_DECISIONS.md` (seeded from UI_SPEC + FABLE_COLLABORATION), `FABLE_DESIGN_REVIEW.md` (index of Fable files).
**Gate** Every principle cites evidence; anything that contradicts UI_SPEC is raised to Fable, not silently adopted.

## T3.1 Three concepts, prototyped  · Fable gate  (after T2.5 — built in the chosen stack)
**Do** Per DES-003 C12: **one prototype of the agreed skeleton with three configuration files**, built from the real components (so prototype and gallery are the same work):
A minimal workstation = Focus preset + Compact · B infrastructure IDE = Workstation preset + Comfortable · C operations cockpit = Operations preset with tab inventory and status docks.
Concepts may differ only in default preset, default density and one visual-treatment variable (chrome/terminal separation, tab style); the skeleton, identity strip, keyboard model,
safety behaviour and colour rules are fixed. Same six scenes with canned data and replayed terminal output: first run + MobaXterm import · connect via the box · 12 tabs in 3 environments with a 4-way split ·
Files after a nested hop · changed host key · Run-on-N on 3 hosts. Screenshots at 1280×800 and 1920×1080, dark + light. Time-box 2 weeks.
Send Fable the screenshots, tokens, flows and the step counts measured on each concept. Ask for concrete criticism (hierarchy, density, typography, contrast,
efficiency, screen space, a11y, cognitive load, consistency, scalability, originality).
**Gate** Fable review in `docs/design/fable/`; the chosen combination is recorded in DESIGN_DECISIONS.md with step-count evidence; UI_SPEC bumped.

## T3.2 Tokens, components, gallery
**Do** One token source (generated into Rust/TS): backgrounds, text, borders, focus, selection, hover, pressed, disabled, connection states, environments (+ reserved local colour),
terminal ANSI (independent from chrome; import iTerm2/Alacritty/Windows Terminal schemes), typography, spacing, component sizes, radii, elevation, motion durations + curves, z-layers.
Themes: dark (final palette UI_SPEC §9), light, system, high-contrast dark + light (both need Fable's computed contrast + colour-vision pass), curated accents (~8, no free picker). Densities and type per UI_SPEC §9.
Components (each with default / hover / focus / pressed / disabled / selected / loading / error / empty states): AppShell, NavigationRail, SessionTree(+Item), SessionTab, TabGroup,
TerminalPane, SplitPane, DockPanel, CommandPalette, GoTo, ConnectionDialog, AuthCard, HostVerificationCard, IdentityStrip, RemoteFileBrowser, FileTable, PathBreadcrumb, TransferQueue,
TunnelManager, WorkspaceManager, StatusBar, ConnectionIndicator, EnvironmentIndicator, MetricSparkline, NotificationCenter, ErrorPanel, EmptyState, SettingsSearch, ShortcutEditor,
ContextMenu, Tooltip, AccessibleDialog, AboutTab, UpdateIndicator.
**Component gallery** (internal dev view): every component × theme × density × scale (100–200 %) × state, with an accessibility inspector.
Error copy guideline: what failed, stage, reason, host/port, actions (Retry · Edit · Diagnose · Copy details); never "Something went wrong".
**Gate** Contrast script passes all token pairs (body ≥ 7:1, secondary ≥ 4.5:1, non-text ≥ 3:1, HC ≥ 10:1); no component bypasses tokens (lint rule).

## T3.3 Visual regression
**Do** Deterministic screenshot tests (fixed fonts, fixture data, animations off) for: main workspace, connection tree, palette, connection dialog, auth card, host-key card,
tabs, splits, Files, transfer queue, editor, tunnel manager, settings, About, update states, empty/error/loading states. Full theme × density × platform matrix on the component gallery; whole-window layouts each in dark/light/HC at 1024×600, 1280×800, 1440×900, 1920×1080, 2560×1440,
ultrawide, and scales 100/125/150/175/200 % (sampled matrix in CI, full matrix nightly). Per-OS baselines where rendering legitimately differs.
Baselines are reviewed by a human (owner or maintainer), never auto-accepted; approved images live in `docs/design/screenshots/`.
**Gate** VR job runs in CI on macOS, Windows and Linux; a changed pixel fails until approved.

## T3.4 Usability, UX benchmarks, scorecard
**Do** Run the 15 mandate tasks + the 8 safety tasks (UI_SPEC §19) (clean-install SSH, MobaXterm import, find 1 of 10k, two cluster members side by side, upload + verify, download + edit, tunnel via jump host,
diagnose a failed connection, recover from a network drop, switch customer workspaces, search a multi-GB log, compare two devices' output, serial console, RDP (P2), broadcast to selected sessions)
as internal walkthroughs first; measure completion, time, interactions vs the UI_SPEC §11 ceilings/floors, errors, navigation mistakes, recovery.
`docs/design/UX_BENCHMARKS.md`: same workflows in MobaXterm (needs a legally obtained install on Windows: **owner gate**): steps, time, screen space, resource use.
Scorecard (`docs/design/SCORECARD.md`): workflow efficiency 25 · visual quality 20 · responsiveness 20 · discoverability 10 · accessibility 10 · cross-platform 10 · customization 5,
each with explicit criteria. Claude assessment, Fable assessment, automated results and real-user feedback are kept in separate columns. A high score never overrides a failed security, a11y or functional gate.
Real-user sessions only with consent; never fabricate feedback or scores.
**Gate** Results recorded with method and date; every miss has a backlog item.
