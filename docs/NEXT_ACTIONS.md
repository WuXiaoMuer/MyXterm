# Next actions

Last updated: 2026-11-27 (Claude Code session, autonomy grant active).

## Done
- **M00 Bootstrap** · **M01 Research**: MobaXterm inventory (252 features), defect DB (140), competitors (30), dependency/licence audit, design research,
  **requirements frozen** (T1.5 + Fable ARCH-001): 180 features, 90 P0 with waves and acceptance criteria, 59 regression requirements.
- **M02 so far**: T2.1 `mxbench` harness; Terminal.app baseline (18–30 MB/s); SSH fixtures (`cargo xtask ssh-fixtures up`); T2.4 spike first pass
  (`docs/architecture/SSH_STACK_EVAL.md`: russh passes the matrix; SFTP 1.9× OpenSSH on LAN but 0.7× at 50 ms → own pipelined engine; shared-transport p99 doubles under bulk → REG-058).

## v0.1 macOS build (owner request, 2026-11-27): DONE, see ADR-0002
`cargo xtask bundle-macos` → `target/release/MyXterm.app`: GPUI window, local login-shell tabs, colours, scrollback, selection/copy, paste guard,
zoom, identity strip, status bar, About tab with credit, ⌘K quick connect via system OpenSSH. 12 features `partial`.
**v0.2 done (visually verified on macOS):** Sessions sidebar (saved TOML store + read-only ~/.ssh/config), IME/text-input path, wide chars, exit bar.
**Next (v0.3):** Files panel (SFTP via russh, bound to the session identity), new/edit session dialog, MobaXterm session import, scrollback search, splits,
settings (font, Option-as-Meta), then russh transport + auth broker (M06). Bake-off gates 3/7 measured on this app.

## Bake-off (continues alongside) (`prompts/tasks/M02_architecture_bakeoff.md`)
1. **Gate 2 first** (cheap, decisive): headless engine bench of `alacritty_terminal` (and libghostty-vt if the Zig toolchain is obtainable) on the
   `mxbench` corpora → parser MB/s and bytes/100k lines; try the libghostty-vt MSVC link in CI later.
2. **Gate 1**: pin a Zed revision; minimal GPUI window builds on macOS; then CI build matrix for six targets (needs T4.2 CI).
3. Fast-reference baselines: Ghostty (needs one manual first launch: owner can open Ghostty.app once), Alacritty (cask disabled; use GitHub release or build).

## Pending owner actions
See `docs/ACCESS_STATUS.md` → Pending owner actions (signing keys, repo publication, optional purchases, a Windows machine, open Ghostty once).
