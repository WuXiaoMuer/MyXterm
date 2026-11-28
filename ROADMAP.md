# Roadmap

Tiers come from `docs/design/UI_SPEC.md` §8. Nothing is released yet; dates are not promised. Every tier is free.

## Milestones
| Milestone | Content | Tier |
|---|---|---|
| M00 Bootstrap | environment, repo, legal, state tracking, review protocol | — |
| M01 Research | MobaXterm feature inventory, bug database, competitors, dependency and license audit, requirements freeze | — |
| M02 Bake-off | benchmark harness; native vs webview prototypes; SSH stack spike; stack decision (ADRs) | — |
| M03 Design | design research, three concept configurations, tokens, component gallery, visual regression, usability gate | — |
| M04 Foundation | workspace, CI on 3 OSes, app shell, settings, About screen, update checker · UI localisation (P2) | P0 (localisation P2) |
| M05 Terminal | PTY, GPU renderer, tabs/splits, terminal features, identity strip, logging, highlighting | P0 |
| M06 SSH | transport state machine, auth, host keys, vault, jump hosts, reconnect · jump-host failover (P2) | P0 (failover P2) |
| M07 Sessions | 10k-session store, linked TOML folders, importers (MobaXterm hero flow), workspaces · templates + bulk add, custom fields, connect with options, recently deleted, external tools (P1) · RDCMan/iTerm2/.rdp imports (P2) | P0 (extras P1/P2) |
| M08 Files | SFTP engine, transfer engine, Files panel, external-editor safe save | P0 (built-in editor P1) |
| M09 Tunnels/Serial | tunnel manager, serial console → **v1.0 release candidate** | P0 (snippets, Run-on-N, broadcast, login scripts P1) |
| M10 Protocols | Telnet, mosh (P1) · RDP/VNC, X11, FTP/FTPS/S3 (P2) | P1/P2 |
| M11 Toolbox/Ops | network toolbox, log viewer, unified search, appliance profiles (P1) · monitoring, servers, incident workspace, mDNS service browser (P2) | P1/P2 |
| M12 Enterprise | policy file, automation CLI, plugins, optional local AI | P1/P2 |
| M13 Hardening/Release | security audit, perf/soak, packaging, update installer, design audit, public release | each tier |
| M14 Maintenance | triage, dependency hygiene, release train | ongoing |

## v1.0 (P0) in one line
Fast GPU terminal · local shells · SSH with jump hosts/agent/MFA · host-identity safety · SFTP with verified transfers · tunnels · serial ·
10k sessions + import from MobaXterm/PuTTY/OpenSSH · workspaces · logging · highlighting · command palette · signed update checks · macOS, Windows, Linux.
