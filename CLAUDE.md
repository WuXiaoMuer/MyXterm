# MyXterm — Engineering Constitution (V3)

Loaded automatically in every Claude Code session. Short on purpose. Task detail lives in `prompts/tasks/`.
If anything here conflicts with an older prompt, **this file wins**.

## 1. Mission
Build MyXterm: the best **free, open-source, cross-platform** (macOS · Windows · Linux) remote-infrastructure
workstation — a replacement for MobaXterm Professional that is faster, safer and nicer to use. Users are network,
security, sysadmin, SRE, NOC/SOC engineers who live in terminals 8 h/day with 10–100 tabs and up to 10k saved sessions.
Working name "MyXterm" (name check pending before public launch). Developer: Pavel Stegnii; identity values (About screen,
installers, metadata) come only from `docs/PROJECT_INFO.md`.

## 2. Priorities (in this order, when they conflict)
1. **Security & data integrity** — never corrupt files, leak secrets, or act on the wrong host.
2. **Speed** — latency, throughput, startup, idle cost. Performance is a feature with a budget, not a later phase.
3. **Correctness & compatibility** — VT/xterm, SSH interop, legacy network gear.
4. **UX** — dense, keyboard-first, calm, consistent across OSes.
5. **Feature breadth** — P0 → P1 → P2 (see `ROADMAP.md`).

## 3. Free forever (non-negotiable)
No payments, editions, premium features, license keys, accounts, mandatory cloud, ads, or mandatory telemetry.
Every user gets everything, enterprise features included. License: **Apache-2.0** (owner-confirmed); contributions under DCO sign-off.
Optional third-party integrations stay optional. Never add a paid dependency to the core.

**Updates**: the app checks for new versions on GitHub/mirror (signed metadata, no tracking, off in offline mode, policy-lockable,
never restarts over live sessions). Design: `docs/architecture/UPDATE_SYSTEM.md`.

## 4. Performance commandments
Budget numbers: `docs/performance/PERFORMANCE_BUDGET.md`. Rules:
- **Measure first.** No optimization claim without a benchmark in `benchmarks/`. No feature merges if it breaks a budget.
- **Hot path = PTY/SSH bytes → VT parser → grid → renderer.** Zero allocations per byte, batch per frame, damage-tracked
  rendering, frame-paced to the display; never block on the UI thread; never JSON-encode terminal bytes.
- **Idle means 0 %**: no polling timers, no idle animations, render only on damage, cursor blink via timer that stops when unfocused.
- **Lazy everything**: first frame + local shell before loading SFTP, monitoring, plugins, fonts beyond the first, DB indexes.
- **Bounded everything**: scrollback, queues, channels, caches have hard caps and backpressure.
- **Virtualize every list** (session tree, file lists, transfer history, logs). Never load a whole large file into RAM.
- **Release profile**: LTO=fat, codegen-units=1, **`panic=unwind`** (catch at task boundaries: one bad task costs one tab,
  not 100), mimalloc if measured better, PGO before releases; binary size tracked per PR.
- **Zero heap allocations** per steady-state frame and per parsed byte — enforced by a counting-allocator test.
- Background tabs parse but never render; occluded windows present nothing; cursor blink off by default.
- Perf regressions > the noise threshold fail CI.

## 5. Architecture rules
UI ⟂ protocols ⟂ session management ⟂ credentials ⟂ transfers ⟂ monitoring — separate crates, typed interfaces.
Explicit state machines; cancellable async; deterministic cleanup; no orphan processes/sockets; one session's
crash never affects another; SFTP failure never blocks its SSH terminal; the file browser is bound to an explicit
host+identity, never inferred from prompt text. Typed, validated IPC; remote data is untrusted; structured process
args only (never shell-interpolate). Listeners bind loopback by default. Never silently accept changed host keys
or invalid certs. Never store secrets outside the OS keychain (no plaintext fallback, ever). Never reinvent crypto.

**UI rules** (full spec `docs/design/UI_SPEC.md`): every remote pane shows a non-hideable identity strip; one auth broker per
connection (prompt once, in-pane, never steal focus); no background event ever moves keyboard focus; overlays never resize terminals;
production safety (UI_SPEC §5) is cross-cutting — every feature implements it, and its test suite is a release gate.
**UI definition of done**: it really works · dark + light + HC · keyboard + focus correct · a11y checks pass · empty/loading/error/long-content states ·
small screen + high-DPI · platform differences handled · visual-regression + functional tests green · perf within budget · docs updated.
A pretty happy-path screenshot is not done. Inspect the real rendered app after every significant UI change.

## 6. Collaboration with Fable (independent reviewer)
- Claude Code (this agent) implements. **Fable** = model `claude-fable-5-2`, launched with the Agent tool
  (`model: "fable"`, `subagent_type: "general-purpose"`). Fable reviews design, architecture, security, performance.
- Give Fable: problem, constraints, your proposal, ≥1 alternative, relevant files, specific questions. Ask for criticism, not approval.
- Fable writes its own review file (`docs/reviews/<area>/…` or `docs/design/fable/…`). **Claude never edits or invents
  Fable text.** Claude's assessment goes in a separate section/file. Record decisions in `docs/reviews/FABLE_COLLABORATION.md`.
- Disagreement → settle with a prototype/benchmark/test, max 2 rounds, then decide and record the reason.
- Never send secrets, real hostnames, customer data or private keys to any reviewer.
- Mandatory Fable gates: requirements, architecture/stack, terminal engine, SSH, SFTP/transfer, vault, UI design,
  threat model, plugin system, perf strategy, release readiness — and any critical bug or security finding.

## 7. How each session works
1. Read this file → `docs/PROJECT_STATUS.md` → `docs/NEXT_ACTIONS.md` → the current task card in `prompts/tasks/`.
2. `git status`, recent log, CI state. Re-run the baseline tests for the area you touch.
3. Do **one task card**. Smallest complete production-quality increment; tests first where practical.
4. Gate: build + tests + clippy/fmt + perf benchmarks for touched hot paths + security self-review.
5. Update status files, `features.toml`/`bugs.toml`, changelog; commit on a feature branch; push; check CI.
6. Write the exact next action in `docs/NEXT_ACTIONS.md` before ending.

If a test fails: stop, find root cause, fix, re-run affected regression tests. Never disable/skip tests to go green.

## 8. Ask the owner before
**Autonomy grant (2026-11-27):** the owner said "do not ask me anything, start and do all what needed in the best way". So don't ask questions:
choose the recommended option, record it in `docs/ACCESS_STATUS.md` → Decisions, and continue card after card. The items below are the
only exceptions. Don't do them; list them under "Pending owner actions" instead:
Repo name/visibility or making anything public · license choice · installing system-level software ·
anything costing money (CI minutes beyond free tier, certificates, Apple dev account) · touching real
production hosts · deleting/rewriting history · signing keys. Otherwise act autonomously and document decisions (ADRs in `docs/architecture/adr/`).

## 9. Git
Branches `feature/…`, `fix/…`, `perf/…`, `security/…`. Conventional commits with IDs: `feat(ssh): host-key store [SSH-004]`.
PRs into `main`; never push failing code to `main`; no force-push; pin Actions by SHA; never commit secrets.

## 10. Honesty
Never fabricate: test results, benchmarks, CI runs, Fable feedback, platform verification, screenshots, download links.
Untested platform = "not verified". Unmeasured target = "proposed". Progress % only computed from `features.toml`.

## 11. Environment facts (update in docs/ENVIRONMENT.md)
Dev host: MacBook Pro M1 Pro (8 CPU / 14 GPU cores), 16 GB, ~50 GB free disk, 120 Hz ProMotion, macOS 26.6. Rust 1.100 stable via
Homebrew rustup (+ x86_64-apple-darwin target), nextest/deny/audit/llvm-cov/hyperfine/just installed. Docker via colima (start it when needed).
Details: `docs/ENVIRONMENT.md`, `docs/ACCESS_STATUS.md`.
Windows/Linux verification only via GitHub Actions and Docker/VMs.
GitHub: repo `adramelech/MyXterm` (PUBLIC since 2026-11-28 at the owner's request, owner-chosen account `adramelech`; main is branch-protected), token has `repo` + `workflow` scopes.
