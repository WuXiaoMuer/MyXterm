# Review of "Master Engineering Prompt V2.0" → what changed in V3

Reviewer: Claude Code (Opus 5.5), 2026-11-27. Independent input from Fable is recorded separately in
`docs/design/fable/` and `docs/reviews/performance/`.

The V2 prompt is unusually thorough on *what* to build and on honesty rules (no fake tests, no fake reviews,
no paid features). Its weaknesses are about *how an AI agent can actually execute it* and about *speed*,
which is the owner's top priority. Below: the problems, then the fix applied in V3.

## Critical problems

| # | Problem in V2 | Why it hurts | Fix in V3 |
|---|---|---|---|
| 1 | One 15,000-word monolithic prompt, 48 sections, everything at once. | No session can hold the whole prompt *plus* code. The agent skims, forgets requirements, and drifts. "START NOW" with 30 steps guarantees a shallow pass over everything. | Split into a short **constitution** (`CLAUDE.md`, auto-loaded every session) + **~45 task cards** (`prompts/tasks/`), one card per session, each with its own acceptance gate. |
| 2 | "Astra" reviewer is undefined; most of §5 is about discovering whether it exists. | Reviews would never actually happen; the agent burns time probing. | Reviewer is **Fable** (`claude-fable-5-2`), invoked from Claude Code as a subagent (`Agent` tool, `model: "fable"`). Works today, no extra accounts. Fable writes its own review files; Claude must not edit them. |
| 3 | Performance targets are soft: 2 s cold start, 50 ms p95 input latency, "≈1 % idle CPU". | These are *slow* by modern-terminal standards (Alacritty/Ghostty/Kitty are single-digit ms). They don't match "crazy optimization". | Hard **performance budget** with numeric p50/p99 targets, measured from week 1, enforced by a CI perf gate. Speed is priority #2, right after security/correctness. See `docs/performance/PERFORMANCE_BUDGET.md`. |
| 4 | Stack is pre-biased to Tauri + xterm.js. | The PTY → IPC → webview → JS parser → WebGL path is the single biggest latency/throughput risk. Choosing it before measuring is the classic mistake. | **Bake-off is mandatory** (task T2.x): native-GPU prototype vs. webview prototype on the same benchmarks, with kill criteria written *before* measuring. |
| 5 | Waterfall: three research phases (MobaXterm, forums, competitors) before any code. | Weeks of documents, zero measurements. Performance problems discovered late are architectural and expensive. | Research is **time-boxed and parallel** (subagents) and the perf harness + prototypes start in the same milestone. |
| 6 | No scope tiers — RDP, S3, browser sessions, plugins, AI, topology all at the same priority as the terminal. | Everything P0 means nothing ships. | **P0 / P1 / P2 tiers.** v1.0 = P0 (terminal, SSH, SFTP, tunnels, serial, sessions, workspaces, logging, palette, import — exact list in `docs/design/UI_SPEC.md` §8). Nothing is removed — P1/P2 are later milestones. |
| 7 | Contradictions: "work autonomously, never ask" vs "public repo needs approval"; "never stop at MVP" vs incremental delivery; "push every increment" vs "never push broken code". | The agent either stalls or makes risky choices on its own. | Explicit **ask-the-owner gates** (repo name/visibility, license, publishing, installing system software, anything that costs money, real production hosts). Everything else is autonomous. |
| 8 | No GPU-less fallback requirement. | Many target users run the tool *inside* RDP/Citrix/VMs with no GPU. A GPU-only renderer would be a black window. | Software-rendering fallback is a P0 requirement with its own budget. |

## Important gaps (missing from V2)

- **Input methods**: IME / CJK composition, dead keys, non-US layouts (Option-as-Meta on macOS, AltGr on Windows).
- **Terminal accessibility**: screen-reader mode for terminal output (VoiceOver/NVDA/Orca) — not just UI accessibility.
- **Font pipeline**: fallback chains, ligatures, Nerd Font glyphs, emoji width (Unicode 15+ width tables), consistent across OSes.
- **Crash handling**: local-only crash reports (minidumps written to disk, user chooses to attach) — consistent with "no telemetry".
- **Update security**: who holds the update-signing key, rotation, minisign/TUF-style metadata.
- **Supply chain**: `cargo-deny` + `cargo-vet`/`cargo-audit`, pinned GitHub Actions by SHA, reproducible builds, MSRV policy.
- **Licensing traps**: mosh is GPLv3 (ship as external binary, don't link); libssh is LGPL (dynamic link only); Zed the app is GPL but its UI crate GPUI is Apache-2.0; X servers for Windows each have different licenses. V3 makes the dependency/license audit a gate before adopting any dependency.
- **Name check**: "MyXterm" is close to "MobaXterm" and to the decades-old `xterm` project. Keep as working name; trademark/confusion check before public launch (T0.2).
- **Local environment reality**: this machine is macOS ARM64 only, Rust is not installed yet. Windows/Linux verification must come from GitHub Actions and Docker/VMs — the cards say so explicitly so nobody claims untested platforms.

## Things V2 does well (kept)

Free-forever / no-telemetry / no-accounts rules · honesty rules (no fabricated tests, CI, reviews) ·
state machine for SSH · SFTP failure isolation · host-identity binding of the file browser · regression list
REG-001…025 · broadcast-input safeguards · "never claim reconnect restores a shell" · security-by-default
listeners on loopback · state persistence across sessions.

## How to use V3

1. `CLAUDE.md` at the repo root is the constitution — Claude Code loads it automatically every session.
2. Run one task card per session, in order: paste `prompts/RUN_NEXT.md` (or say "run the next task").
3. Each card ends with an acceptance gate; the agent updates `docs/PROJECT_STATUS.md` and `docs/NEXT_ACTIONS.md`
   so the next session continues exactly where the last one stopped.
4. Fable reviews happen inside the cards that need them (marked **Fable gate**).
