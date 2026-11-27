# Next actions

Last updated: 2026-11-27, M00 complete (Claude Code session, autonomy grant active).

## Done
- **M00 Bootstrap**: T0.1 environment + Rust toolchain · T0.2 repo, Apache-2.0, docs, labels, milestones · T0.3 `cargo xtask status`, features/bugs TOML · T0.4 review template, folders, how-to.

## Now: M01 Research (parallel subagents) + T3.0 design research
| Card | Output | Data fragment (merged by the main session) |
|---|---|---|
| T1.1 MobaXterm feature inventory | `docs/research/MOBAXTERM_FEATURE_MATRIX.md` | `docs/research/data/mobaxterm_features.toml` |
| T1.2 Known bugs & pain points | `docs/research/MOBAXTERM_BUG_DATABASE.md`, `USER_PAIN_POINTS.md` | `docs/research/data/mobaxterm_bugs.toml` |
| T1.3 Competitive analysis | `docs/research/COMPETITIVE_ANALYSIS.md` | — |
| T1.4 Dependency & license evaluation | `docs/research/DEPENDENCY_EVALUATION.md`, `PLATFORM_GAPS.md`, `deny.toml` draft | — |
| T3.0 Design research | `docs/design/DESIGN_RESEARCH.md` + companion docs | — |
Subagents write fragment files, never `docs/features.toml`/`docs/bugs.toml` directly (avoids concurrent edits); the main session merges them and runs `cargo xtask status`.

## Then
T1.5 requirements freeze (Fable gate) → M02 bake-off (start `colima` before T2.4).
