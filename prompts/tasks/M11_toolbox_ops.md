# M11 — Toolbox & operations (toolbox, log viewer, unified search, appliance profiles = P1 · monitoring, built-in servers, incident workspace = P2)

## T11.1 Network toolbox
**Do** Ping/continuous, traceroute, MTR-style, DNS/reverse/dig-like, TCP/UDP test, scoped port scan (explicit targets only, rate-limited), interfaces/routes/ARP/neighbors/listening/connections, HTTP(S) request, TLS cert inspector + expiry, SSH diagnostics, WHOIS, IPv4/IPv6/CIDR calc, Base64, hashes, checksums, Wake-on-LAN, file/dir compare, pcap integration (external tcpdump/dumpcap).
Native Rust implementations where possible (no GNU-only assumptions); privileged ops request minimum rights; exportable results.
**Gate** Each tool has unit tests + one integration test per OS in CI where the runner allows.

## T11.2 Remote monitoring
**Do** Separate exec channel (never the user's shell), capability discovery (Linux /proc, BSD/macOS sysctl, network-appliance adapters), configurable polling, compact visuals (current value, sparkline, last updated, collection status; "unavailable" is never shown as 0; local vs remote metrics clearly distinguished), pauses when tab hidden/disconnected, zero extra auth prompts, no privilege escalation.
**Perf** Monitoring off: zero cost. On: ≤ budget CPU/network.
**Gate** Fixture servers (Alpine, Debian, FreeBSD where possible); failure never affects the terminal.

## T11.3 Large log viewer & compare
**Do** mmap + background line index, open 10 GB in time-to-first-line budget, regex search streaming, tail mode, severity/time filters, range export; synchronized side-by-side compare for configs/outputs/routing tables.
**Gate** 10 GB synthetic log test; RSS stays within budget.

## T11.4 Built-in servers
**Do** TFTP, HTTP(S), FTP (and SFTP if research confirms); off by default, explicit start/stop, restricted root, loopback default, visible listening address, plaintext warnings, connection log, cleanup on exit, no firewall changes.
**Gate** Listener audit test: nothing listens after stop/exit.

## T11.5 Incident workspace & unified search
**Do** Incident workspace: related hosts, timestamped logs, notes, output bookmarks, timeline, download queue, command history, evidence export, redacted support bundle. Unified search across sessions/notes/tags/IPs/snippets/tunnels/workspaces/enabled logs.
**Gate** Redaction test: no secrets/IPs (configurable) in support bundle.

## T11.6 Network-appliance specialization
**Do** Profiles for Gaia/VSX/Maestro, IOS/XE/NX-OS/ASA, Junos, FortiOS, PAN-OS, EOS, BIG-IP, VRP, RouterOS, VyOS, pfSense/OPNsense: pager handling, prompt patterns, SCP-only, legacy SSH opt-in per host, optional highlighting (IPs, MACs, interfaces, states, severities). Never auto-enter privileged modes or run config commands.
**Gate** Fixture transcripts tested; real-device testing marked pending unless a lab exists.
