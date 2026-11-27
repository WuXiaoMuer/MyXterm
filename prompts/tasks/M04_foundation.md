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
**Perf** Cold start budget from PERFORMANCE_BUDGET; measure on every PR from now on.
**Gate** Same build runs on macOS (local) and Win/Linux (CI smoke test launches and exits cleanly, screenshot artifact).
