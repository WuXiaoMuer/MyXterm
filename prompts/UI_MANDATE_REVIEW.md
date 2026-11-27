# Review of the "Additional Master Engineering Mandate: World-class UI/UX for 2027"

Reviewer: Claude Code (Opus 5.5), 2026-11-27. Conflict resolutions: Fable DES-003 (`docs/design/fable/MANDATE_REVIEW_R1.md`).
"Astra" in the mandate = **Fable** (same substitution as the main prompt).

## Verdict
About 75 % of the mandate is already in UI_SPEC v1.0 (agreed with Fable over two rounds). It adds real value in four areas:
1. **Design research and three prototyped concepts** before the look is frozen (we decided the layout on paper only).
2. **Design-system engineering**: component gallery, state matrix per component, visual regression tests, screenshot-based PR reviews.
3. **Measurement**: 15 usability tasks, UX benchmarks vs MobaXterm, a scorecard with evidence rules.
4. **New features**: paste-to-connect (`ssh -p 2222 root@host`), Warp-style command blocks with a classic mode, a Spacious density, workspace modes, searchable settings with synonyms, a component catalogue.

It also conflicts with eight agreed decisions (§3). There, the mandate is usually the *aesthetic* default and our spec the *safety/performance* default.
Fable resolves each one in DES-003; the owner has the final word.

## 1. Coverage map
| Mandate § | Topic | Status | Where it lands |
|---|---|---|---|
| 1 | Design philosophy, references (Linear, Raycast, Ghostty, Warp, Termius, VS Code, JetBrains, Obsidian, Arc, Cyberduck/ForkLift) | New research input | T3.0 |
| 2 | Design research (Apple HIG, Fluent 2, GNOME/KDE HIG, WCAG 2.2) + 5 docs | **New** | T3.0 |
| 3 | Three concepts A/B/C, interactive prototypes, critical review | **New** (we chose on paper) | T3.1 |
| 4 | Visual identity, avoid-list | Mostly covered (UI_SPEC §9: no blur, no glow, radius rules); identity signature is new | T3.1, DES-003 C11 |
| 5 | Semantic tokens, themes, custom accent, terminal schemes import | Covered + additions (custom accent, scheme import, z-index, motion curves, pressed state) | T3.2 |
| 6 | Typography | **Conflict C6** (sizes) | DES-003 |
| 7 | Density Compact/Comfortable/Spacious | **Conflict C5** (we have 2) | DES-003 |
| 8 | Layout incl. context toolbar, rail, sidebar, inspector, bottom panel | Covered except **conflict C2** (toolbar) | DES-003 |
| 9 | Workspace modes (Focus/Workstation/Operations/Files/Investigation) | **Conflict C3** (vs chrome dial) | DES-003 |
| 10 | Tab management (pin, group, move windows, vertical tabs, ≥ 30 tabs) | Covered (tab bar + Open view) + pinning, "close disconnected" | T5.3 |
| 11 | Command palette Cmd/Ctrl+K, universal search | **Conflict C1** (Ctrl+K) | DES-003 |
| 12 | Quick connect, paste-to-connect, progressive dialog, stage progress | Covered except paste-to-connect parsing (**C10**) | T6.1, T7.1 |
| 13 | Environment awareness | Covered (identity strip, PROD by form) | — |
| 14 | SFTP first-class, dual-pane, honest progress | Covered + **dual-pane mode**, favorites/recent dirs | T8.3 |
| 15 | Terminal quality, command blocks + classic mode | Covered + **command blocks (C9)** | T5.4 |
| 16 | Network-ops experience, vendor highlighting | Covered (P0 highlighting, appliance profiles P1) | — |
| 17 | Monitoring design (sparklines, "unavailable" ≠ 0) | Covered in spirit (P2) + explicit rules added | T11.2 |
| 18 | Error handling (stage, reason, actions; no generic errors) | Covered (diagnostics timeline, R1 §2.46) + **error copy guidelines** | T3.2 |
| 19 | First-run screen | Covered (R1 §2.45 + update consent + MobaXterm hero flow) + "Import OpenSSH config", "View shortcuts", skippable onboarding | T4.3 |
| 20 | Searchable settings with synonyms, restart/reconnect markers | **New detail** | T4.3 |
| 21 | Keyboard-first, export/import shortcut profiles | Covered + **profile export/import** | T5.3 |
| 22 | WCAG 2.2 AA, terminal a11y tested separately | Covered (ours stricter: 7:1 body) | — |
| 23 | Native behavior per OS (Snap layouts, Spaces, fractional scaling) | Covered in spirit; checklist added | T4.3 |
| 24 | Responsive: 1024×600 … ultrawide, 100–200 % scaling | **New test matrix** (we had 1280/1440/2560) | T3.4 |
| 25 | Motion durations | **Conflict C4** | DES-003 |
| 26 | Perf budgets (palette < 100 ms, …) | **Looser than ours: ours stay** (C8) | — |
| 27 | Privacy UX (where data lives, redaction preview) | Covered + **"Where is my data?" page** | T4.3 |
| 28 | Optional AI | Covered (stricter: no affordances when off) | — |
| 29 | Component library (~30 components) + gallery with themes/density/scale/a11y | **New** | T3.2 |
| 30 | Visual regression (screenshots, all themes, sizes, scales, platforms) | **New** | T3.3 |
| 31 | 15 usability tasks, honest measurement | Partly (7 flows + step ceilings); **15 tasks adopted** | T3.4 |
| 32 | UX benchmarks vs MobaXterm (`UX_BENCHMARKS.md`) | **New** (needs a legal MobaXterm install on Windows: owner gate) | T3.4, T13.2 |
| 33 | UI/UX scorecard with weights and evidence | **New** | T3.4 |
| 34 | GitHub design workflow (labels, PR screenshots, synthetic fixtures) | **New** | T0.2, T4.2 |
| 35 | Design review loop (20 steps) | Folded into the per-card Gate | CLAUDE.md §7 |
| 36 | UI definition of done | **New**, adopted verbatim in spirit | CLAUDE.md, T3.2 |
| 37 | Final design audit before stable | **New** | T13.5 |
| 38 | Build and iterate | Matches M03 → M04 order | — |

## 2. What I changed in the pack
- New/expanded cards: **T3.0** design research · **T3.1** three prototyped concepts · **T3.2** tokens + component library + gallery · **T3.3** visual regression · **T3.4** usability, UX benchmarks, scorecard · **T13.5** final design audit.
- T0.2 gets the design labels; T4.2 gets the UI PR template (before/after, light/dark, small screen, a11y, VR results, perf, Fable notes).
- CLAUDE.md gets the UI definition of done.
- Doc names: the mandate's `ASTRA_DESIGN_REVIEW.md` becomes `docs/design/FABLE_DESIGN_REVIEW.md` (an index of the Fable files); `DESIGN_DECISIONS.md` is created in T3.0 from UI_SPEC + FABLE_COLLABORATION.

## 3. Conflicts sent to Fable (DES-003)
C1 Ctrl+K palette on Win/Linux vs "never take Ctrl+letter" · C2 context toolbar vs no top toolbar · C3 five workspace modes vs chrome dial ·
C4 panel/tab animations vs "overlay fades only" · C5 Spacious density · C6 type sizes · C7 proposed palette vs Fable tokens (contrast, colour-blind separation) ·
C8 mandate perf budgets looser than ours · C9 command blocks default · C10 paste-to-connect spec · C11 signature visual identity · C12 fair prototype method.
Outcome recorded in UI_SPEC v1.1 §14.
