# Next actions

Last updated: 2026-11-27 after T0.2 (Claude Code session).

## Done
- T0.1 environment audit + Rust toolchain (`docs/ENVIRONMENT.md`, `docs/ACCESS_STATUS.md`).
- T0.2 repository & legal: Apache-2.0 LICENSE + NOTICE, README, SECURITY, CONTRIBUTING (DCO), CODE_OF_CONDUCT, GOVERNANCE, CHANGELOG, ROADMAP,
  THIRD_PARTY_LICENSES, `.editorconfig`, `.github/` (issue forms, PR template, CODEOWNERS, dependabot), 28 labels, 15 milestones, gitleaks clean, name check.

## Exact next task
**T0.3 Persistent state system** (`prompts/tasks/M00_bootstrap.md`):
1. `docs/PROJECT_STATUS.md` with a generated numbers block.
2. `docs/features.yaml` and `docs/bugs.yaml` (schemas from the V2 prompt §8/§9 + tier P0/P1/P2), seeded from UI_SPEC §8 and REG-001…025.
3. `scripts/status`: cross-platform (Rust `xtask` or Node), recomputes counts/percentages from the YAML into PROJECT_STATUS.md.
4. `docs/ENGINEERING_RULES.md` (pointer to CLAUDE.md + coding standards).
Then T0.4 (review TEMPLATE.md + folders; the log exists), then M01 research cards in parallel.

## Owner input pending
See `docs/ACCESS_STATUS.md` → Open owner decisions. Nothing blocks T0.3.
