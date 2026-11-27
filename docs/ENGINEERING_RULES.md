# Engineering rules

The binding rules are in [`CLAUDE.md`](../CLAUDE.md) (constitution). This page adds coding standards and day-to-day mechanics.

## Commands (cross-platform, no shell scripts)
| Command | What it does |
|---|---|
| `cargo xtask status` | validate `docs/features.toml` + `docs/bugs.toml`, regenerate numbers in `docs/PROJECT_STATUS.md` |
| `cargo xtask status --check` | same, but fail if the page is stale (CI) |
| `cargo test --workspace` / `cargo nextest run` | tests |
| `cargo clippy --workspace --all-targets -- -D warnings` | lints (must be clean) |
| `cargo fmt --all --check` | formatting |
| `gitleaks git . && gitleaks dir .` | secret scan |

**Commit gate:** chain checks with `&&`, never `;`: `cargo xtask status --check && cargo clippy … && cargo nextest run && gitleaks dir . && git commit …`.
A failing check must stop the commit. (Lesson from `174c603`, where build output got committed because a scan warning didn't block.)
More `xtask` commands (bootstrap, build, run, test-*, bench, lint, package) arrive in T4.1.

## Toolchain
Pinned in `rust-toolchain.toml` (Rust 1.100.0). Bump it deliberately, in its own PR, after running the full test and benchmark suite.
Workspace edition 2024, resolver 3. Release profile per PERFORMANCE_BUDGET rule 10 (`panic = "unwind"`).

## Rust standards
- `#![forbid(unsafe_code)]` in every crate except the few that need FFI (PTY, GPU, platform). Each `unsafe` block gets a `// SAFETY:` comment and a test.
- No `unwrap()`/`expect()` on untrusted or remote data; `expect` only for true invariants, with a message saying why it holds.
- Errors are typed (`thiserror`-style) in libraries; human-readable, actionable messages at the UI edge (UI_SPEC error copy rules).
- No blocking calls on UI or runtime threads (PERFORMANCE_BUDGET rule 7); no allocation in hot loops (counting-allocator tests).
- Remote data is untrusted: bounded parsing, explicit limits, no shell interpolation, structured process arguments only.
- Secrets never reach logs, `Debug` output, panics, crash dumps or files: wrap them in a redacting type.
- Public items documented; modules small and independently testable; dependencies injected through traits at crate boundaries.

## Data files
- `docs/features.toml`: every feature, ID `AREA-NNN`. Status moves `planned → in_progress → partial/implemented → verified`; `implemented` and beyond need acceptance criteria; `verified` needs passing tests on every applicable platform.
- `docs/bugs.toml`: regression requirements `REG-NNN`, competitor defects `MOBA-NNN`, our bugs `BUG-NNN`.
- `docs/PROJECT_INFO.md`: product identity (name, author, license, URLs). Code and installers generate from it; never hand-copy.

## Commits and branches
Conventional commits with IDs, DCO sign-off (`git commit -s`), the attribution trailer for AI-authored commits. Branch names `feature/`, `fix/`, `perf/`, `security/`, `docs/`, `chore/`.
During M00 (no CI yet) documentation and tooling commits go to `main`; from T4.2 everything goes through PRs with green CI.
