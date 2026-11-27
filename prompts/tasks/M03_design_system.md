# M03 — Design system & UI spec (with Fable)

Read first: `docs/design/UI_SPEC.md` (agreed spec), `docs/design/fable/UI_REVIEW_R1.md` and later rounds.

## T3.1 Design system in code
**Do** Turn the spec's tokens into code: color roles (dark/light/high-contrast; color-blind-safe status; env colors prod/staging/lab), type scale, spacing, density modes (compact/comfortable), radii, borders, focus rings, motion rules (≤120 ms, transform/opacity, reduced-motion), icon set (original or permissively licensed — record license).
Write `docs/design/DESIGN_SYSTEM.md`, `ACCESSIBILITY.md`, `USER_FLOWS.md`, `WIREFRAMES.md` (from the spec).
**Gate** Token file is the single source; a contrast checker script passes WCAG AA (AAA for terminal text defaults).

## T3.2 Clickable shell prototype  · Fable gate
**Do** In the chosen stack: window shell, sidebar, tab bar, split panes, status bar, command palette, one dialog (New Session), one auth prompt, host-key warning, broadcast mode banner — real layout, fake data.
Screenshots at 1280×720, 1440×900, 2560×1440, dark + light. Ask Fable for round-2 critique with the screenshots.
**Gate** Fable round-2 file exists; agreed changes applied; keyboard-only walkthrough of 5 core flows succeeds.

## T3.3 Usability check
**Do** Scripted walkthroughs of the top flows (quick-connect, find a session among 10k, open SFTP for the current tab, start a tunnel, broadcast to 3 hosts safely). Count keystrokes/clicks; compare to MobaXterm flow from research.
**Gate** Each core flow ≤ the target step count in UI_SPEC; results in `docs/design/USABILITY_RESULTS.md`.
