# M09 — Tunnels, snippets, macros, broadcast  (completes P0 → v1.0 release candidate)

## T9.1 Tunnel manager
**Do** Local/remote/dynamic (SOCKS), IPv4/IPv6, named tunnels & groups, via jump hosts, start/stop, autostart, auto-reconnect, bind address (loopback default; non-loopback needs explicit confirm + visible warning), port-conflict detection, traffic counters, logs, import from SSH config, topology view (simple graph, lazy-loaded).
**Gate** REG-012 (start/stop ×1000 during failures → no orphan sockets/processes, verified by OS socket listing).

## T9.2 Snippets & macros
**Do** Snippet library (folders, search, variables, parameters prompt), macro record/replay with delays, prompt detection (regex), timeouts, cancellation, conditional steps, history, output capture, import/export, shortcuts.
Never record passwords/OTP (detect no-echo input and exclude).
**Gate** Macro engine unit-tested with fake PTY; credential-exclusion test.

## T9.3 Broadcast input & multi-host run
**Do** Explicit activation, persistent high-visibility banner + per-pane outline, exact target list, prod targets require extra confirm, instant kill switch (Esc×2 / hotkey), excludes disconnected targets, never auto-replays after reconnect, optional preview mode.
Controlled concurrent "run on N hosts" with per-host results + exportable report.
**Gate** Safety test cases from UI_SPEC all pass; Fable design check of the safety UX.

## T9.4 v1.0 RC readiness
**Do** Run M13 cards T13.1–T13.3 scoped to P0. Fix blockers.
**Gate** All P0 features verified on macOS; Windows/Linux verified via CI + manual VM pass (document what was manual).
