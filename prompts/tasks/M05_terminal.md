# M05 — Terminal (the hot path — budgets are enforced here)

## T5.1 PTY core
**Do** Unix PTY + Windows ConPTY behind one trait; spawn bash/zsh/fish/sh/pwsh/cmd/WSL distros; login shell, cwd, env, startup cmd; resize; exit codes; process-group kill on close; no orphans (REG-019, REG-024).
Unix: non-blocking master fd on the reactor (`AsyncFd`), no thread per PTY. Windows: bundle current ConPTY + OpenConsole (MIT),
one 128 KiB-stack reader thread per PTY. Reader and parser are the same task (reusable 1 MiB buffer); backpressure = stop reading.
**Gate** Unit + integration tests on all 3 OSes in CI; orphan test (kill app mid-session → no child processes remain).

## T5.2 Render pipeline  · Fable gate (terminal engine)
**Do** VT parser → grid with damage tracking → frame-paced renderer (display-linked, coalesce bytes per frame, skip frames under flood but never drop data), glyph atlas, font fallback chain, ligatures (optional), wide/emoji width tables, true color, cursor styles, software-render fallback.
Scrollback: ring buffer with hard cap (lines + bytes), compressed cold segments, optional disk-backed.
**Perf** Must meet throughput, latency, frame-time, memory-per-tab budgets. Flame-graph every regression.
**Gate** vttest + esctest subsets pass (document which); vim/neovim/tmux/screen/htop/btop/mc/less/claude/codex work; REG-005, REG-009 pass; Fable reviews the numbers.

## T5.3 Tabs, splits, windows, focus, keys
**Do** Tabs (rename, color, groups, duplicate, drag reorder, overflow for 100 tabs, activity/bell/disconnected badges), nested splits (keyboard resize/move), detach to new window, focus model, keyboard scheme from UI_SPEC (no collisions with terminal control sequences; Option-as-Meta; AltGr), IME/CJK composition, dead keys.
**Gate** Keyboard-only usage of all of the above; IME test with Japanese/Chinese input; 100 tabs open stays within budget.

## T5.4 Terminal features & safety
**Do** Scrollback search (plain/regex, highlight, < 50 ms on 100k lines), selection (word/line/rect), copy-on-select option, right-click behavior option, OSC 8 hyperlinks (show URL, confirm non-http schemes), multi-line/bracketed paste guard, bell modes, OSC 7 cwd, OSC 133 command marks (jump between prompts), session logging (raw/plain/timestamped), zoom, custom keymaps, TERM setting.
Security: escape-sequence fuzzing (cargo-fuzz on the parser) — no local actions from remote output, clipboard write (OSC 52) off by default/ask, title-reporting disabled (REG-014).
**Gate** Fuzzer ran ≥ 1 h with no crash/unbounded alloc; screen-reader mode reads output on macOS (VoiceOver) — Win/Linux marked pending if not testable.
