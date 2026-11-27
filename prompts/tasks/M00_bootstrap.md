# M00 — Bootstrap (no product code yet)

## T0.1 Environment audit & toolchain  · Owner gate (installs)
**Goal** Know exactly what this machine and account can do.
**Do**
- Record OS, arch, CPU, RAM, disk, Xcode CLT, Node/pnpm, Docker, gh, signing identities (`security find-identity -p codesigning`), GPU.
- Propose installs: `rustup` (stable + MSRV pin), `cargo-nextest`, `cargo-deny`, `cargo-audit`, `cargo-llvm-cov`, `hyperfine`, `just`; ask the owner once, then install.
- `gh auth status` / `gh api user` (never print tokens). Note which org/account can create repos.
- Confirm Fable access works: launch a 1-line Fable subagent ("reply OK") and record the result.
**Gate** `docs/ENVIRONMENT.md` and `docs/ACCESS_STATUS.md` written from real command output; all missing prerequisites listed.

## T0.2 Repository & legal  · Owner gate (name, visibility, license)
**Goal** A private GitHub repo with clean legal footing.
**Do**
- Name check: search GitHub/web for "MyXterm" and trademark-confusion risk with "MobaXterm"/"xterm"; propose 2 alternatives if risky. Ask owner.
- `git init`, `main` branch, create **private** repo via `gh repo create` (public only after owner approval at M13).
- Files: LICENSE (Apache-2.0 unless the license audit in T1.4 says otherwise), README (honest: "pre-alpha, nothing to download yet"),
  SECURITY, CONTRIBUTING, CODE_OF_CONDUCT, GOVERNANCE, CHANGELOG, ROADMAP (P0/P1/P2), THIRD_PARTY_LICENSES (empty table),
  `.gitignore`, `.editorconfig`, `.github/` (issue + PR templates, CODEOWNERS, dependabot.yml).
- Labels (incl. design: `ui`, `ux`, `design-system`, `accessibility`, `visual-regression`, `usability`, `keyboard-navigation`, `performance-ux`) + milestones M00…M14 via `gh`.
**Gate** Repo exists, first commit pushed, no secrets (`gitleaks detect` clean).

## T0.3 Persistent state system
**Goal** Any new session resumes in < 2 minutes.
**Do**
- `docs/PROJECT_STATUS.md`, `docs/NEXT_ACTIONS.md`, `docs/ENGINEERING_RULES.md` (pointer to CLAUDE.md + coding standards).
- Machine-readable `docs/features.yaml` and `docs/bugs.yaml` (schemas from V2 §8/§9: id, name, tier P0/P1/P2, source, platforms, status, test status…).
- `scripts/status` (cross-platform: Rust xtask or Node script) that computes counts/percent from the YAML and rewrites the numbers block in PROJECT_STATUS.md.
**Gate** `scripts/status` runs on macOS; output matches YAML; documented in BUILD_GUIDE stub.

## T0.4 Fable collaboration protocol
**Goal** Reviews are real, traceable and cheap to request.
**Do**
- `docs/reviews/FABLE_COLLABORATION.md`: how to invoke (Agent tool, `model: "fable"`), what to send, what never to send, decision log table.
- `docs/reviews/TEMPLATE.md` with fields: Review ID, Date, Milestone, Topic, Claude proposal, Alternatives, Fable response (link to Fable-authored file), Claude assessment, Decision, Unresolved, Evidence, Required tests, Status.
- Folders: `docs/reviews/{architecture,design,security,performance,releases}/`.
- `docs/reviews/FABLE_COLLABORATION.md` already exists (DES-001 R1–R2, PERF-001 R1); keep its format.
**Gate** Template + folders exist; log is current.
