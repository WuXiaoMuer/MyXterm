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
**Do** Tabs (rename, color, groups, duplicate, drag reorder, overflow for 100 tabs, activity/bell/disconnected badges), pinning, close disconnected / close related, move between windows, search across tabs, optional vertical tabs, nested splits (keyboard resize/move), detach to new window, focus model, keyboard scheme from UI_SPEC (no collisions with terminal control sequences; Option-as-Meta; AltGr), IME/CJK composition, dead keys.
**Gate** Keyboard-only usage of all of the above; IME test with Japanese/Chinese input; 100 tabs open stays within budget.

## T5.4 Terminal features & safety
**Do** Scrollback search (plain/regex, highlight, < 50 ms on 100k lines), selection (word/line/rect), copy-on-select option, right-click behavior option, OSC 8 hyperlinks (show URL, confirm non-http schemes), multi-line/bracketed paste guard, bell modes, OSC 7 cwd, OSC 133 command marks (jump between prompts), session logging (raw/plain/timestamped), zoom, custom keymaps (+ export/import of shortcut profiles, conflict detection), TERM setting.
Optional **command blocks** (command, start, duration, exit code, output; copy/bookmark/export) only where OSC 133 shell integration is reliable; **classic mode** keeps normal terminal semantics and is forced for appliance CLIs (default per DES-003 C9).
Security: escape-sequence fuzzing (cargo-fuzz on the parser) — no local actions from remote output, clipboard write (OSC 52) off by default/ask, title-reporting disabled (REG-014).
**Gate** Fuzzer ran ≥ 1 h with no crash/unbounded alloc; accessibility flows from UI_SPEC §12 pass on macOS (VoiceOver) — Win/Linux marked pending if not testable.

## T5.5 Identity strip, logging, highlighting, special keys (P0 — UI_SPEC §3–4, §8; Fable R2 §2a/2c/2d)
**Do** Identity strip on every pane (user@host, hops, env tag, verified/reported/unknown); local-pane opt-in collapse with the event-driven
re-expansion trigger list and per-platform kill switch. Session logging to disk (per-line timestamps, name templates, rotation, strip indicator;
**failure is loud** + optional input lock; policy-forceable for PROD). Keyword highlighting: built-in vendor rule sets + a rules text file,
per session/folder switch, renderer decoration within budget, off in alternate screen. Special keys menu (Break, Ctrl+Alt+Del, F-key/keypad modes),
backspace/delete mapping, TERM/answerback, charset per session.
**Gate** Strip re-expansion test (ssh, kubectl exec, sudo -i, tmux attach) passes per platform or collapse is disabled there; logging-failure test;
highlighting stays within the frame-time budget on the flood corpus.
