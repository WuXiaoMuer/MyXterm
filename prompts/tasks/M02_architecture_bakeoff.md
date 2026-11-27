# M02 — Perf harness first, then the architecture bake-off

Read first: `docs/reviews/performance/FABLE_PERF_REVIEW_R1.md`, `docs/performance/PERFORMANCE_BUDGET.md`.
Principle: **write the benchmarks and the kill criteria before the prototypes.** Prototypes live in `prototypes/` and are thrown away.

## T2.1 Benchmark harness
**Do** In `benchmarks/` build reusable, scriptable tools:
- Throughput: replay fixed corpora (ASCII flood, 256-color/truecolor flood, Unicode/CJK/emoji, `vtebench`-style scrolling, 1 GB `cat`) through the PTY; report MB/s and frame times.
- Latency: keystroke-to-photon probe (OS-level input timestamp → screen-capture pixel change; document method; optional camera/Typometer cross-check).
- Startup: process launch → first frame → shell prompt visible (hyperfine + in-app trace marks).
- Resources: RSS/CPU sampler for idle 1/25/100 tabs over 10 min; GPU memory where available.
- Output JSON → `benchmarks/results/<date>-<commit>-<os>.json`; comparator script with noise threshold.
- Baseline competitors on this Mac: Alacritty, Ghostty, Kitty/WezTerm, iTerm2, Terminal.app (same workload, same display).
**Gate** Harness runs from one command, numbers reproducible within the noise threshold over 5 runs.

## T2.2 Prototype N (native GPU)
**Do** Minimal window: native GPU UI (GPUI first; fallback wgpu + winit) + alacritty_terminal (or libghostty-vt if its embed API is stable) + portable-pty; one local shell, tabs ×2, resize, selection, scroll. Software-render fallback check.
**Gate** Runs zsh, vim, htop, tmux correctly; full harness numbers recorded.

## T2.3 Prototype W (webview)
**Do** Tauri 2 + Solid/Svelte + xterm.js WebGL addon; PTY bytes over a binary Tauri channel (no JSON), batched per frame; same features as T2.2.
**Gate** Same correctness checklist; full harness numbers recorded.

## T2.4 SSH stack spike
**Do** Docker fixtures: modern OpenSSH, legacy (CBC/ssh-rsa/DH-group1, explicitly opt-in), keyboard-interactive/MFA (PAM google-authenticator), certs, jump host, SFTP-disabled, slow SFTP (tc netem).
Test russh vs libssh vs system OpenSSH (ControlMaster) on: compat matrix, auth methods, agent, FIDO/sk keys, GSSAPI, forwarding, SFTP throughput on 50 ms RTT, connection setup time.
**Gate** Matrix in `docs/architecture/SSH_STACK_EVAL.md` with real results; recommendation (likely: embedded lib for core + system OpenSSH fallback behind a common transport trait).

## T2.5 Decision  · Fable gate
**Do** Compare against the pre-written kill criteria. Write ADRs: UI stack, terminal engine, SSH stack, storage, vault, async runtime, IPC, plugin isolation direction.
Ask Fable to attack the decision with the raw numbers (not your conclusion). Max 2 rounds; disagreements settled with an extra benchmark.
**Gate** ADRs merged; Fable file in `docs/reviews/architecture/`; budget file updated with measured baselines; prototypes archived.
