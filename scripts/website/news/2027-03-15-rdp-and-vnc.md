---
title: RDP and VNC today, and the plan for RDP in a tab
slug: rdp-and-vnc
publish: 2027-03-15
summary: RDP and VNC sessions open in your system's own client today, with no password ever passed. Embedded RDP in a MyXterm tab is planned: here is the plan.
---

People who manage servers rarely manage only Linux. MyXterm can store RDP and VNC sessions next to SSH ones, and since 27 November 2026 it can open them ([5c7f4b9](https://github.com/adramelech/MyXterm/commit/5c7f4b9)). They don't open inside MyXterm yet. That part is planned, and this post explains both.

## Today: your system's client

RDP and VNC are tiles in the session editor: host, port, an RDP user name, full screen, and trust-on-first-use for FreeRDP. They have their own icons in the sidebar, on Hosts cards and in the palette. Opening one starts the platform's client and opens no tab:

| | RDP | VNC |
|---|---|---|
| macOS | Windows App through a temporary `.rdp` file; FreeRDP from Homebrew if no Microsoft app is installed | Screen Sharing (`vnc://`) |
| Windows | `mstsc.exe` | TigerVNC, RealVNC, TightVNC or UltraVNC |
| Linux | Remmina or FreeRDP | `vncviewer` or Remmina |

A banner says which client opened, or exactly why none could, with what to install.

**No password is ever written or passed.** The `.rdp` file holds only the address, user name and screen mode. It sits in a private folder (0700, the file 0600) and is deleted after launch. Since 28 November each launch gets its own folder and the file is named after the session, so the remote window title shows the session name instead of a random temporary name ([86c81bb](https://github.com/adramelech/MyXterm/commit/86c81bb)). Production sessions need a second open.

An optional "via SSH" setting starts a local forward through a saved SSH session, using the tunnel engine, and points the client at `127.0.0.1`.

On the development Mac, Screen Sharing and Windows App started with the right addresses, and the `.rdp` file was gone 22 seconds after launch. As of 28 November 2026, the launches on Windows and Linux and the full "via SSH" path are covered by unit tests of the generated arguments only, not checked on real machines.

## Planned: RDP in a tab

Embedded RDP (PROTO-003 in [features.toml](https://github.com/adramelech/MyXterm/blob/main/docs/features.toml)) is **planned. No code exists yet.** On 28 November a research note compared the options ([RDP_EMBED_2026-11-28.md](https://github.com/adramelech/MyXterm/blob/f9b76f6e4d3b69458f12ea57a6480626d7d6d765/docs/research/RDP_EMBED_2026-11-28.md)): hosting Microsoft's RDP control on Windows, FreeRDP through a C interface, or IronRDP, a Rust RDP implementation.

The recommendation is IronRDP on all three systems, with the external client kept one click away as a fallback for things like smart cards and RemoteApp. One engine means one security model, consistent with SSH host keys and FTPS pins. MyXterm would draw the remote screen itself, so the identity strip and focus rules work as they do for terminals.

The plan starts with a prototype that has to pass hard checks before anything ships. It must connect with NLA to Windows Server 2022 and 2025, Windows 11 and xrdp. A changed server certificate must stop the connection before any credential leaves the machine. And it must hold a smooth frame rate at 1080p with an idle desktop costing no CPU on MyXterm's side. If connecting or the certificate check fails, FreeRDP is evaluated instead. The research gives effort estimates, but they are proposals, not promises.
