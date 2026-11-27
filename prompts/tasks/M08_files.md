# M08 — Remote files (SFTP/SCP, transfers, editor)

## T8.1 SFTP engine  · Fable gate (SFTP/transfer)
**Do** SFTP on its own channel (reusing the authenticated transport), never on the terminal's path; request pipelining (many outstanding reads/writes, tuned chunk size), directory listing streamed + cancellable, stale-response detection by request generation; SCP fallback; capability detection (no SFTP subsystem → terminal unaffected).
**Perf** Throughput within budget of OpenSSH `sftp` on 0/50/150 ms RTT (netem); listing 100k entries streamed.
**Gate** REG-001, REG-002, REG-017 pass.

## T8.2 Transfer engine
**Do** Queue with concurrency, priority, pause/resume (offset-based), retry, bandwidth limit, ETA, conflict policy (overwrite/skip/rename/ask), temp-file + atomic rename, timestamp/permission preservation, SHA-256 verification (remote `sha256sum` when allowed, else re-read), sparse files where supported, >4 GB and >10 GB, disk-full handling, history.
Success is reported only after verification.
**Gate** REG-003 (random binaries, interruption, resume) passes with hash equality; REG-016 path tests (Unicode, spaces, long, symlinks, traversal) pass; REG-023 (Windows paths).

## T8.3 File browser panel
**Do** Per-tab panel bound to an explicit host+identity badge; modes: follow terminal (OSC 7), follow browser, independent, manual sync. Nested ssh/sudo/su detected → banner "terminal is now on host X, browser still on host Y" — never auto-switch hosts.
Breadcrumbs, tree, back/forward/up/home, hidden files, sort/filter/search, metadata, permissions/chmod, chown where allowed, symlinks, drag-drop to/from OS, multi-select, inline rename, new/rename/delete (confirm showing host, path and whether recovery is possible), copy paths, preview, favorites + recent directories, editable path, **dual-pane local⇄remote mode**; transfers never block browsing; honest loading states for slow directories, no fake progress.
**Gate** REG-004 (rapid tab switching with pending listings) passes; virtualized list scrolls 100k entries smoothly.

## T8.4a External-editor safe save (P0)
**Do** Per UI_SPEC §8 condition: private 0700 temp dir per session, OS file watch, remote mtime/size/hash check before upload, conflict sheet (Overwrite / Keep mine as `name.local` / Open both), temp+rename upload, temp cleanup on close and after crash.
**Gate** REG-010 passes for the external-editor path.

## T8.4 Built-in remote editor & diff (P1)
**Do** Lightweight editor (evaluate embedding an existing permissive editor component vs. external editor round-trip), syntax highlight (tree-sitter), search/replace/regex, encodings, line endings preserved, read-only, large-file view mode, side-by-side diff.
Safe save: detect external change (mtime+size+hash) → conflict UI → temp upload → atomic replace → verify → optional backup.
**Gate** REG-010 passes; never reports saved before server confirms.
