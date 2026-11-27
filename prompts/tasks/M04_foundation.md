# M04 — Application foundation (cross-platform from day one)

## T4.1 Workspace layout & dev commands
**Do** Cargo workspace per the ADRs (crates: app-core, platform-{core,macos,windows,linux}, terminal-core, pty-core, ssh-core, sftp-core, transfer-engine, session-store, credential-vault, host-key-store, diagnostics… only create crates when first needed).
Cross-platform task runner (`cargo xtask` preferred — no bash-only scripts): bootstrap, build, run, test-unit, test-integration, test-ui, test-regression, test-security, test-all, bench, lint, fmt, package.
Release profile: LTO=fat, codegen-units=1, opt-level=3, strip; allocator decision from ADR (e.g. mimalloc) behind a feature flag with a benchmark.
**Gate** Clean checkout → `cargo xtask bootstrap && cargo xtask test-all` works on macOS; documented in `docs/BUILD_GUIDE.md`.

## T4.2 CI on all three OSes
**Do** Workflows (minimal set, adapt): `ci.yml` (fmt, clippy -D warnings, nextest, frontend checks) matrix macOS-arm64 / ubuntu x64 / windows x64 (+ ARM64 runners where free);
`security.yml` (cargo-deny, cargo-audit, gitleaks, dependency-review); `perf.yml` (benchmarks on fixed runner, compare to baseline, fail beyond threshold, post table to PR);
`release.yml` stub. UI PR template: problem, before/after screenshots (dark, light, small screen), platform notes, a11y checks, VR results, perf numbers, Fable notes; synthetic data only. Least-privilege `permissions:`, actions pinned by SHA, caches keyed by lockfile, no secrets to fork PRs.
**Gate** Green on all three OSes on a real PR; perf job posts numbers. No claims for runners that weren't used.

## T4.3 App shell
**Do** Native window(s), native menus (macOS menu bar; Win/Linux in-window), theme tokens + system appearance, high-DPI, status bar, command palette skeleton (fuzzy, < 5 ms filtering over all actions), settings store (SQLite WAL, migrations, typed schema, crash-safe writes — REG-013), persistent layout, first run without any account (screen: Connect · Local terminal · Import MobaXterm · Import OpenSSH config · Create workspace · Shortcuts; optional skippable tour),
**searchable settings with synonyms** ("font" finds UI and terminal type), per-setting reset, "needs reconnect/restart" markers, groups per mandate §20; a **"Where is my data?"** page (paths, keychain use, logs, what leaves the device).
**About screen** (P0; spec: Fable DES-002 §9): a **tool tab**, not a sheet (macOS menu item opens the tab). Values generated from `docs/PROJECT_INFO.md`: name, version, build commit/date, update status +
"Check for updates" (counts as an explicit action; disabled when air-gapped or under policy). Credit "Developed by **Pavel Stegnii**", `p.s.adramelech@gmail.com`, `https://myxterm.org`: visible text + Copy, opened only on click,
**not removable by policy**. Three separate channels: contact developer (mailto without prefilled system data) · report a bug (issue tracker) · report a security issue (bundled SECURITY.md).
"Copy version info" shows exactly what it copies (version, commit, OS, arch, renderer, display scale/refresh; home dir redacted to `~`; no hostname, username or locale).
Third-party licenses viewer covers crates, fonts, icons and NOTICE; **the build fails if the list can't be generated**. States: offline, update available, below min-safe, policy-managed, unsigned build, pre-release, unofficial build. Zero network calls.
**Perf** Cold start budget from PERFORMANCE_BUDGET; measure on every PR from now on.
**Gate** Same build runs on macOS (local) and Win/Linux (CI smoke test launches and exits cleanly, screenshot artifact).

## T4.4 Update checker (early, so every alpha can be updated)  · Fable gate (DES-002)
**Read** `docs/architecture/UPDATE_SYSTEM.md`, UI_SPEC update section.
**Do** `update-core` crate per the design: first-run consent (undecided = zero calls), check 10–60 s after first frame if the last success is older than 6 h, a daily OS timer, 1 h hard floor, backoff;
source order mirror → GitHub `latest.json` → myxterm.org, no silent fallback from a mirror, redirect allow-list; private GET; two-key (release + offline root) minisign verification;
signed in-metadata notes; advisory-only `min_safe_version`; expiry/clock states; build-age notice. UI per Fable DES-002 §5 (first-run choice, indicator, Updates tab, settings, policy-locked state).
Release side: `release.yml` builds artifacts, hashes and provenance and emits an unsigned `latest.json`; the owner signs it offline (or the isolated-workflow fallback). **Owner gate:** key generation and signing model.
**Gate** All tests in the design's Tests section pass with a local fake server; socket-level test proves zero network calls in offline mode; cold-start budget unchanged.
