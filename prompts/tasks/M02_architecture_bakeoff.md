# M02 — Perf harness, then ordered kill gates for the native stack

Read first: `docs/reviews/architecture/FABLE_ARCH-001_R1.md` §3, `docs/reviews/performance/FABLE_PERF_REVIEW_R1.md`, `docs/performance/PERFORMANCE_BUDGET.md`,
`docs/research/DEPENDENCY_EVALUATION.md`, `docs/architecture/SSH_STACK_EVAL.md`.

**Method (ARCH-001):** Qt is excluded by licence policy and Slint is rejected, so this isn't a comparison of equals. The native stack
(GPUI pinned to a Zed git revision + a Rust VT engine + our renderer) goes through **ordered pass/fail gates, cheapest first**. A failed gate stops
the line and triggers either a fix path or the fallback: Tauri 2 + xterm.js with web-realistic budgets, and **only with an ADR** recording that "superfast" was redefined.
Prototypes live in `prototypes/` (excluded from the workspace) and are thrown away.

## T2.1 Benchmark harness: ✅ done (`benchmarks/mxbench`)
Corpora, in-terminal throughput via DSR, RSS/CPU process-tree sampler, JSON results, comparator.
**Still open:** baselines of the fast references on each OS (Ghostty, Alacritty, WezTerm, kitty, Windows Terminal) before gate 7 means anything:
Ghostty on this Mac needs one manual first launch (Gatekeeper); the Alacritty Homebrew cask is disabled (build from source or use the GitHub release).
Add the in-app latency trace (input event → present) when the prototype exists.

## Gate 1 — Supply chain and build (days)
Pinned Zed revision builds hermetically for all six targets (CI); full transitive licence scan with `cargo deny` (no GPL from Zed's internal crates);
move the pin forward 4 weeks and count breakages (= the maintenance cost); with networking blocked, the toolkit makes no connection.
**Gate:** all pass, breakage count recorded.

## Gate 2 — Terminal engine link test (1 day)
Link the `windows-gnu` libghostty-vt static library into an MSVC Rust binary, and check the exact-Zig requirement against hermetic builds.
If either fails, the engine is `alacritty_terminal` (plus our scrollback eviction patch or an owned grid on `vte`). `!Send` types count against libghostty-vt.
Also measure each candidate engine headless: parser MB/s (budget row 9), bytes per 100k lines of scrollback (row 19).
**Gate:** engine chosen with numbers; ADR.

## Gate 3 — Screen reader on a custom-drawn terminal
Prototype terminal element: NVDA (Windows) and VoiceOver (macOS) read new output, review earlier lines, survive a flood without stalling; record CPU cost.
Prefer an **accessible buffer view** (standard text control holding the pane text, keeping the review position) + coalesced polite announcements.
**Gate:** UI_SPEC §12 flows pass on at least one platform; decides O-1 (Windows first if only one passes).

## Gate 4 — IME pre-edit inside the terminal element
macOS (Pinyin, Japanese, Hangul), Windows TSF, Linux Wayland with IBus and fcitx5 (and X11). **Gate:** correct in ≥ 5 of 6 with a credible fix path for the 6th.

## Gate 5 — Shared transport under load (first pass done in the T2.4 spike)
On one SSH connection, 50 ms RTT **and 1 % loss**: echo p99 while SFTP saturates the connection (spike: p99 ~doubles without mitigation, REG-058),
and while a `yes` flood runs on another channel; refusal cases: one-session-per-connection server, gateway that forbids file channels; count prompts per case.
**Gate:** with the M06/M08 mitigations designed (bulk caps, channel-class scheduling, window sizing, optional prompt-free second connection), REG-058 holds.

## Gate 6 — SSH interoperability matrix (T2.4, partly done)
Done: password, kbd-interactive MFA, ed25519, certificates, jump host, legacy opt-in, no-SFTP isolation (`SSH_STACK_EVAL.md`).
To do: agent incl. `sk-` and PIV keys via the system agent, GSSAPI, Dropbear, old OpenSSH, post-quantum KEX interop. Record untested vendors explicitly.

## Gate 7 — Latency, idle, no-GPU
The approved budget on the prototype: input-to-present, frame times, zero frames when idle, 1/25/100-tab RSS; software path (WARP, llvmpipe) on Windows and Linux VMs against the no-GPU budget.
**Gate:** PERF-001 §5.1 thresholds (cold start ≤ 400 ms, input-to-present p99 ≤ 10 ms, ≤ 1 % frames > 16.7 ms in a 60 s flood, 1-tab RSS ≤ 150 MB, NOGPU types at ≤ 33 ms frames).

## Gate 8 — Design spike (native stack)
Identity strip with an overlay that doesn't resize the terminal; 10k-row tree with fuzzy filter in the same frame; session form with inheritance markers.
Report **hours and which widgets had to be written from scratch**; that number is a scope input (ARCH-001 §5.2). `gpui-kit` counts as unusable until proven.
Also: Windows snap-layout flyout + inactive dimming, GNOME Wayland decorations (UI_SPEC RF-5).

## T2.5 Decision  · Fable gate
ADRs: UI stack, terminal engine, SSH stack (russh core, our own SFTP engine, OpenSSH fallback P1), storage, vault, async runtime/thread layout, plugin isolation direction.
Send Fable the raw gate results (not conclusions). Max 2 rounds. Update PERFORMANCE_BUDGET with measured baselines.
