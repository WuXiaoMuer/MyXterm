# Run on N hosts (AUTO-002), design proposal

Status: **proposal** for review (Fable gates: UI design, production safety). Date 2026-11-29. Rules it must keep:
UI_SPEC §0 item 9 (Run-on-N ships before live broadcast; the canary can't be turned off for production or destructive
commands), UI_SPEC §5 (PROD safety; no dangerous-command interceptor), the §11 ceilings table row "Run-on-N, 3 hosts,
canary: floor 3 advances (preview, canary, continue); +1 per PROD host; plain Enter never executes", USER_PAIN_POINTS
PP-03 (one mistyped command hits many machines).

## 1. What the user does

1. **Choose hosts**: multi-select SSH sessions in the sidebar or Hosts page (⌘/Ctrl-click, Shift-click, a folder),
   then "Run command on N hosts…" (context menu, palette command, Tools menu). Non-SSH sessions are listed as skipped.
2. **Compose**: a dialog with the command (multi-line allowed; sent as one `exec` request per host, not typed into a
   terminal), and options: concurrency (default 5, max 20), per-host timeout (default 60 s), stop rule ("stop after
   the first failure" on by default; "stop when more than N fail").
3. **Preview** (advance 1): every target as a row: environment plate, name, `user@host:port`, jump chain, how it will
   authenticate (key / agent / saved credential / *needs sign-in*). Hosts that would need an interactive sign-in are
   excluded up front, never prompted mid-run (no prompt storm). The exact command bytes are shown in a monospace
   block; a trailing newline, non-ASCII look-alikes and control characters are made visible (reusing the paste-risk
   analysis, SAFE-101).
4. **Canary** (advance 2): runs on one host (the first non-PROD target by default; the user may pick another).
   Shows stdout/stderr (capped), exit status, duration. Nothing else has run.
5. **Continue** (advance 3): "Run on the other N-1 hosts". With PROD targets: one extra confirmation per the ceiling
   table (a second press within 5 s, naming the PROD count). Plain Enter never executes in any step; the run buttons
   need a click or a distinct chord (⌘/Ctrl+Enter), and the dialog never steals focus while a run is going.
6. **Results**: a live table: status (queued, running, ok, failed, timed out, skipped, cancelled), exit code, duration,
   first line of output. Outputs are grouped: "34 hosts: same output as the canary", "3 hosts: different" (line diff
   against the canary, side by side). Cancel stops queued hosts and closes running channels (a running remote
   process may continue: said plainly). Export results as JSON or TSV to a file the user picks.

## 2. How it runs

- One SSH `exec` channel per host on the built-in engine (connect, authenticate non-interactively, exec, collect, close);
  hosts already open in a tab reuse nothing in v1 (separate connection, so a run never disturbs a live terminal).
- The system-OpenSSH engine: `ssh -o BatchMode=yes … -- host <command>` with structured argv (the command is one
  argv element; OpenSSH sends it as the exec string). BatchMode guarantees no prompt.
- Bounded everywhere: concurrency semaphore; per-host output cap 1 MiB (beyond: "output truncated at 1 MiB");
  results kept in memory only up to N × cap with N ≤ 500 targets per run.
- Host keys: unknown or changed host keys fail that host ("host key not trusted: open it once to check"), never
  auto-accepted.
- Local audit record (always on, local only): time, target names, command, per-host status and exit code, written to
  the session-log folder as one JSON line per run. Command text is stored; outputs are not.

## 3. Safety choices

- No dangerous-command interceptor (UI_SPEC §5): we don't pretend to know what's dangerous. Instead every run has a
  canary and an explicit continue, and PROD adds a step.
- The canary can be skipped only when no target is PROD **and** the user ticks "skip canary" for that run (not a
  setting). For PROD targets it can't be skipped.
- Read-only mode is not offered: we can't know what a command does.
- Nothing persists across runs except the audit line and the last command in the compose box (per window, memory only).

## 4. Out of scope for v1

Scripts with variables per host, file push, sudo prompts, interactive commands (vim, top), running inside existing
terminals, live broadcast (AUTO-003 stays gated behind this), saved runbooks (RB-*).

## 5. Questions for review

1. Is "first non-PROD host as default canary" right, or should the canary be a user choice every time?
2. Exec channel vs typing into a PTY: exec gives clean exit codes but differs from interactive shells (no rc files,
   no TTY). Acceptable for v1 with a note, or offer "with a TTY" (`-t`)?
3. Output grouping/diff against the canary: enough, or group by identical output across all hosts?
4. Is the audit line (command text stored locally) acceptable given commands can contain secrets (e.g. passwords in
   arguments)? Option: store a hash plus first 80 characters.
5. Anything in the step/ceiling design that still lets a single stray keystroke run on many hosts?

## 6. Decisions after review RUN_ON_N_R1 (2026-11-29)

Fable verdict: go with changes (B1–B9, S1–S10; docs/reviews/automation/RUN_ON_N_R1.md, local). Claude accepts all
must-fix items; where this proposal and R1 differ, R1 wins:
- B1 immutable run plan frozen at Preview (address, port, user, jump chain, credential ref, environment); any edit
  returns to Preview; dedupe by endpoint+user; record connected IP and host-key fingerprint per host.
- B2 one extra tick per PROD host up to 10, typed PROD count above that (UI_SPEC §11 kept, not weakened).
- B3 untagged = PROD for every safety rule.
- B4 no default-focused run button, Space/Enter on run buttons inert, chord auto-repeat ignored, Continue enabled only
  after a minimum dwell on the canary result, failed canary disables Continue (no PROD override), any edit discards it.
- B5 per host only the method shown at Preview, no fall-through; stop after 3 consecutive auth failures; no agent
  confirm/touch keys, no forwarding; unlock once at Preview.
- B6 v1 runs on the built-in engine only (system-ssh hosts are listed as "not supported in this version").
- B7 group by exact (state, exit, stdout, stderr) across all hosts; empty/truncated never "same"; summary counts every
  selected host; no escape interpretation; TSV formula neutralised.
- B8 states: never started / sent, outcome unknown / finished; Esc never cancels; window close/quit/sleep defined.
- B9 audit: start record before the canary, per-host lines, end record; write failure blocks PROD runs; full command
  text by default with a per-run "don't record the command" tick; file mode 0600.
- Canary staging (Q1): non-PROD canary → rest of non-PROD → PROD canary → rest of PROD; an all-PROD run needs an
  explicit canary pick.
