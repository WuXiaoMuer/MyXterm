# Changelog

All notable changes are documented here. Format: [Keep a Changelog](https://keepachangelog.com/en/1.1.0/); versioning: [SemVer](https://semver.org/).

## [Unreleased]
### Added
- **Native SSH engine** `crates/ssh` (`myxterm-ssh`, russh 0.65.4, ADR-0003; not wired into the app yet): `connect(config, broker)` with
  known_hosts verification for every hop (plain, hashed, `[host]:port`, wildcards; changed / `@revoked` / `@cert-authority`-only refused before
  any credential; unknown asks the broker; separate atomic `KnownHosts::add`), transport-neutral auth broker (agent → key files → password →
  keyboard-interactive, each asked once per hop, never auto-retried), ProxyJump chains, PTY shell with resize, exec with quoted argv, SFTP
  with a no-hang missing-subsystem error, loopback-only local forwards that stop on drop, keepalive, drop disconnects every hop.
  Tests: 22 unit + 17 in-process server tests; 9 Docker-fixture interop tests (`MYXTERM_SSH_FIXTURES=1`) incl. OpenSSH known_hosts interop
  both ways; opt-in lab test (`MYXTERM_LAB_SSH`).
- **v0.2 workstation layout**: Sessions sidebar (Local, Saved with nested folders and environment tags, read-only `~/.ssh/config` import), filter box with keyboard navigation,
  double-click/Enter to connect, open-state dots, ⌘B toggle, ⌘Enter in quick connect saves; `crates/sessions` (TOML store + ssh_config import, 6 tests).
- Terminal: text input through the macOS input system (correct for all layouts, dead keys, dictation; IME pre-edit drawn at the cursor), wide-character (CJK/emoji) rendering,
  session-ended bar that never hides the last output.
- **v0.1 macOS app** (`apps/desktop`, `crates/terminal`, `cargo xtask bundle-macos`): GPUI window, local shell tabs, colours, scrollback, selection and copy,
  paste guard (multi-line + hidden characters), zoom, identity strip, status bar, About tab, ⌘K quick connect via system OpenSSH. 42 tests.
- Engineering constitution (`CLAUDE.md`), task-card plan (`prompts/`), performance budget, UI/UX specification v1.1, update-system design.
- Independent Fable reviews: PERF-001, DES-001 (R1–R2), DES-002, DES-003.
- Environment audit and access status (T0.1).
- Apache-2.0 license, NOTICE, README, security policy, contribution guide (DCO), code of conduct, governance, roadmap, GitHub templates (T0.2).
- Cargo workspace with pinned toolchain (Rust 1.100.0) and `cargo xtask status [--check]`; machine-readable `docs/features.toml` (102 features) and `docs/bugs.toml` (REG-001…025); generated `docs/PROJECT_STATUS.md`; `docs/ENGINEERING_RULES.md` (T0.3).
