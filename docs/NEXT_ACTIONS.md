# Next actions

Last updated: 2026-11-27 after T0.1 (Claude Code session).

## Exact next task
**T0.2 Repository & legal** (`prompts/tasks/M00_bootstrap.md`).
The repo already exists (private, `adramelech/MyXterm`) with the prompt pack, so T0.2 is reduced to:
1. Name check for "MyXterm" (GitHub/web, confusion with MobaXterm and `xterm`); report risk to owner.
2. Confirm the license with the owner (Apache-2.0 recommended) → add LICENSE + NOTICE.
3. Add README (honest pre-alpha), SECURITY, CONTRIBUTING, CODE_OF_CONDUCT, GOVERNANCE, CHANGELOG, ROADMAP (P0/P1/P2 from UI_SPEC §8), THIRD_PARTY_LICENSES, `.editorconfig`, `.github/` templates, CODEOWNERS, dependabot.yml.
4. Labels (incl. design labels) and milestones M00–M14 via `gh`.
5. `gitleaks` install + scan.

Then T0.3 (state system: PROJECT_STATUS, features.yaml/bugs.yaml, `scripts/status`) and T0.4 (review template; the log already exists).

## Blockers / owner input
See `docs/ACCESS_STATUS.md` → Open owner decisions. None blocks T0.2 except the license choice (step 2).
