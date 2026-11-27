# Changelog

All notable changes are documented here. Format: [Keep a Changelog](https://keepachangelog.com/en/1.1.0/); versioning: [SemVer](https://semver.org/).

## [Unreleased]
### Added
- **Scrollback search** (TERM-006, partial): ⌘F / Ctrl+Shift+F find bar overlaid at the top right of the terminal (never resizes it), plain or regex,
  case toggle (⌥C / Alt+C) and regex toggle (⌥R / Alt+R), "3 of 41" count capped at 1000+, Enter / ⇧Enter for older / newer match, Esc back to the terminal;
  all matches near the view highlighted, the current one emphasised and scrolled into view. `Session::search` / `find` / `find_step` in `crates/terminal`.
- **Default terminal scheme "MyXterm Night"** on the `#101319` terminal plane, plus light and high-contrast variants (`Palette::dark/light/high_contrast`),
  with a WCAG contrast test (ANSI ≥ 4.5:1, bright black ≥ 3:1, high contrast ≥ 7:1). Terminal padding 8 px × 6 px, snapped to device pixels at any scale.
- Windows/Linux: Ctrl+Shift+C / Ctrl+Insert copy and Ctrl+Shift+V / Shift+Insert paste in the terminal (plain Ctrl+letter stays with the shell).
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
