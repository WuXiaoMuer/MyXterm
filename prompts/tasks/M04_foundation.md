# M04 — Application foundation (cross-platform from day one)

## T4.1 Workspace layout & dev commands
**Do** Cargo workspace per the ADRs (crates: app-core, platform-{core,macos,windows,linux}, terminal-core, pty-core, ssh-core, sftp-core, transfer-engine, session-store, credential-vault, host-key-store, diagnostics… only create crates when first needed).
Cross-platform task runner (`cargo xtask` preferred — no bash-only scripts): bootstrap, build, run, test-unit, test-integration, test-ui, test-regression, test-security, test-all, bench, lint, fmt, package.
Release profile: LTO=fat, codegen-units=1, opt-level=3, strip; allocator decision from ADR (e.g. mimalloc) behind a feature flag with a benchmark.
**Gate** Clean checkout → `cargo xtask bootstrap && cargo xtask test-all` works on macOS; documented in `docs/BUILD_GUIDE.md`.

## T4.2 CI on all three OSes
**Do** Workflows (minimal set, adapt): `ci.yml` (fmt, clippy -D warnings, nextest, frontend checks) matrix macOS-arm64 / ubuntu x64 / windows x64 (+ ARM64 runners where free);
`security.yml` (cargo-deny, cargo-audit, gitleaks, dependency-review); `perf.yml` (benchmarks on fixed runner, compare to baseline, fail beyond threshold, post table to PR);
`release.yml` stub. Least-privilege `permissions:`, actions pinned by SHA, caches keyed by lockfile, no secrets to fork PRs.
**Gate** Green on all three OSes on a real PR; perf job posts numbers. No claims for runners that weren't used.

## T4.3 App shell
**Do** Native window(s), native menus (macOS menu bar; Win/Linux in-window), theme tokens + system appearance, high-DPI, status bar, command palette skeleton (fuzzy, < 5 ms filtering over all actions), settings store (SQLite WAL, migrations, typed schema, crash-safe writes — REG-013), persistent layout, first run without any account.
**About screen** (P0; UI spec from Fable DES-002): values generated from `docs/PROJECT_INFO.md`: app name, version, channel, build commit/date, update status + "Check for updates",
developer credit **Pavel Stegnii · p.s.adramelech@gmail.com · https://myxterm.org**, repository, license + offline third-party licenses viewer, free-forever statement, security contact,
"Copy version info" (version, commit, OS, arch, renderer; no personal data or hostnames). Zero network calls; links open in the system browser only on click.
**Perf** Cold start budget from PERFORMANCE_BUDGET; measure on every PR from now on.
**Gate** Same build runs on macOS (local) and Win/Linux (CI smoke test launches and exits cleanly, screenshot artifact).

## T4.4 Update checker (early, so every alpha can be updated)  · Fable gate (DES-002)
**Read** `docs/architecture/UPDATE_SYSTEM.md`, UI_SPEC update section.
**Do** `update-core` crate: scheduled check after first frame (network only if the last success was more than 6 h ago; 24 h ± jitter while running; manual check always),
source order mirror → GitHub `releases/latest/download/latest.json` → website; private GET (no cookies/query/version in UA);
ed25519 (minisign) signature verification with the compiled-in key; reject expired, downgrade, wrong target, unknown schema.
UI: quiet indicator → "What's new" tab; Settings → Updates (on/off, channel, mirror, last check, policy-locked state); offline mode = zero calls.
Release side: `release.yml` generates `latest.json` + SHA-256 and signs it in a protected GitHub environment (owner approval). **Owner gate:** generating the signing key.
**Gate** All tests in the design's Tests section pass with a local fake server; socket-level test proves zero network calls in offline mode; cold-start budget unchanged.
