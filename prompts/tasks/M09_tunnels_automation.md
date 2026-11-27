# M09 — Tunnels, serial, then v1.0 RC; snippets / Run-on-N / broadcast are P1

## T9.1 Tunnel manager
**Do** Local/remote/dynamic (SOCKS), IPv4/IPv6, named tunnels & groups, via jump hosts, start/stop, autostart, auto-reconnect, bind address (loopback default; non-loopback needs explicit confirm + visible warning), port-conflict detection, traffic counters, logs, import from SSH config, topology view (simple graph, lazy-loaded).
**Gate** REG-012 (start/stop ×1000 during failures → no orphan sockets/processes, verified by OS socket listing).

## T9.1b Serial console (P0 — moved from M10 per Fable DES-001 R2)
**Do** Device discovery + hot-plug (USB, COM), baud/data/stop/parity/flow, BREAK, logging, presets for Cisco/Juniper/Check Point/Fortinet consoles; Flatpak/Snap limits documented.
**Gate** Serial loopback via `socat`/virtual pairs in CI; hot-unplug doesn't hang the tab.

## T9.2 Snippets & macros (P1)
**Do** Snippet library (folders, search, variables, parameters prompt), macro record/replay with delays, prompt detection (regex), timeouts, cancellation, conditional steps, history, output capture, import/export, shortcuts.
Never record passwords/OTP (detect no-echo input and exclude).
**Gate** Macro engine unit-tested with fake PTY; credential-exclusion test.

## T9.3 Run on N hosts, then broadcast (P1 — Run-on-N ships first, never broadcast alone)
**Do** Run-on-N (Fable R2 §2e): targets by tag query or selection, preview, canary host (not user-disableable for PROD/destructive), continue,
per-host results with diff, incident-log record; floor of 3 advances, plain Enter never executes.
Then live broadcast: explicit activation, persistent high-visibility banner + per-pane outline, exact target list, prod targets require extra confirm, instant kill switch (Esc×2 / hotkey), excludes disconnected targets, never auto-replays after reconnect, optional preview mode.
**Gate** Safety test cases from UI_SPEC all pass; Fable design check of the safety UX.

## T9.4 v1.0 RC readiness (run after T9.1 + T9.1b; T9.2/T9.3 are P1)
**Do** Run M13 cards T13.1–T13.3 scoped to P0 (UI_SPEC §8 P0 list). Usability gate UI_SPEC §11 and accessibility gate §12. Fix blockers.
**Gate** All P0 features verified on macOS; Windows/Linux verified via CI + manual VM pass (document what was manual).
