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

**Also build in BOTH T2.2 and T2.3 (Fable DES-001 §6.10 two-stack spike), same scope each:**
(1) terminal pane with a 20 px identity strip and a sidebar *overlay* that does not resize the terminal;
(2) 10k-row virtualized session tree with a fuzzy filter updating in the same frame;
(3) a session form with folder inheritance (inherited vs overridden field markers).
Measure each against UI_SPEC §10 and the budget, and report build effort for the session form.
**Accessibility gate is pass/fail, not a smoke test** (UI_SPEC §12): with VoiceOver, NVDA and Orca — read the last command's output,
answer an in-pane password card, respond to a changed-host-key card.

## T2.3 Prototype W (webview)
**Do** Tauri 2 + Solid/Svelte + xterm.js WebGL addon; PTY bytes over a binary Tauri channel (no JSON), batched per frame; same features as T2.2.
**Gate** Same correctness checklist; full harness numbers recorded.

## T2.4 SSH stack spike
**Do** Docker fixtures: modern OpenSSH, legacy (CBC/ssh-rsa/DH-group1, explicitly opt-in), keyboard-interactive/MFA (PAM google-authenticator), certs, jump host, SFTP-disabled, slow SFTP (tc netem).
Test russh vs libssh vs system OpenSSH (ControlMaster) on: compat matrix, auth methods, agent, FIDO/sk keys, GSSAPI, forwarding, SFTP throughput on 50 ms RTT, connection setup time.
**Gate** Matrix in `docs/architecture/SSH_STACK_EVAL.md` with real results; recommendation (likely: embedded lib for core + system OpenSSH fallback behind a common transport trait).

## T2.4b Non-terminal UI spikes (in the native candidate)
**Do** Fable PERF-001 P3/P4: (P3) winit+wgpu atlas renderer ceiling, 1 day; (P4a) 10k-node tree + fuzzy filter; (P4b) 100k-row sortable table;
(P4c) IME matrix — macOS Pinyin/Japanese/Hangul, Windows TSF, Linux fcitx5 + IBus on Wayland and X11; (P4d) 1080p60 RGBA frames (RDP path);
(P4e) the pass/fail accessibility flows from UI_SPEC §12. Plus NOGPU start in a VM per OS.
**Gate** Pass/fail table recorded per environment.

## Decision gates (written before measuring — from PERF-001 §5.1)
Native candidate (B) is accepted only if, on all three tier-1 OSes: cold start ≤ 400 ms · input-to-present p99 ≤ 10 ms ·
≤ 1 % frames > 16.7 ms in a 60 s flood · 1-tab RSS ≤ 150 MB · IME correct in ≥ 5 of 6 environments with a fix path for the 6th ·
NOGPU starts and types at ≤ 33 ms frames · RDP spike 30 fps under 50 % of a core.
Fails on NOGPU/IME with no fix path → evaluate Qt Quick + Rust core (D) for one more week. Fails broadly → Tauri (A) with
web-realistic budgets **only with the owner's explicit sign-off** that "superfast" was redefined. Hybrid (C) is struck (child webviews are X11-only on Linux).

## T2.5 Decision  · Fable gate
**Do** Compare against the pre-written kill criteria. Write ADRs: UI stack, terminal engine, SSH stack, storage, vault, async runtime, IPC, plugin isolation direction.
Ask Fable to attack the decision with the raw numbers (not your conclusion). Max 2 rounds; disagreements settled with an extra benchmark.
**Gate** ADRs merged; Fable file in `docs/reviews/architecture/`; budget file updated with measured baselines; prototypes archived.
