---
title: RDP and VNC: the system client and the new in-tab mode
slug: rdp-and-vnc
publish: 2027-03-15
summary: RDP and VNC sessions open in your system's own client, with no password passed. RDP can also open in a MyXterm tab: experimental and off by default.
---

People who manage servers rarely manage only Linux. MyXterm stores RDP and VNC sessions next to SSH ones, and since 27 November 2026 it can open them ([5c7f4b9](https://github.com/adramelech/MyXterm/commit/5c7f4b9)). By default they open in your system's own client. Since 28 November 2026 an RDP session can also open inside a MyXterm tab, as an experimental option. This post covers both.

## The default: your system's client

RDP and VNC are tiles in the session editor: host, port, an RDP user name, full screen, and trust-on-first-use for FreeRDP. They have their own icons in the sidebar, on Hosts cards and in the palette. Opening one starts the platform's client:

| | RDP | VNC |
|---|---|---|
| macOS | Windows App through a temporary `.rdp` file; FreeRDP from Homebrew if no Microsoft app is installed | Screen Sharing (`vnc://`) |
| Windows | `mstsc.exe` | TigerVNC, RealVNC, TightVNC or UltraVNC |
| Linux | Remmina or FreeRDP | `vncviewer` or Remmina |

A banner says which client opened, or exactly why none could, with what to install.

**No password is ever written or passed to the client.** The `.rdp` file holds only the address, user name and screen mode. It sits in a private folder (0700, the file 0600) and is deleted after launch. Each launch gets its own folder and the file is named after the session, so the remote window title shows the session name ([86c81bb](https://github.com/adramelech/MyXterm/commit/86c81bb)). Production sessions need a second open.

An optional "via SSH" setting starts a local forward through a saved SSH session, using the tunnel engine, and points the client at `127.0.0.1`.

On the development Mac, Screen Sharing and Windows App started with the right addresses, and the `.rdp` file was gone 22 seconds after launch. As of 28 November 2026, the launches on Windows and Linux and the full "via SSH" path are covered by unit tests of the generated arguments only, not checked on real machines.

## New: RDP in a MyXterm tab (experimental)

The [in-tab mode](/news/rdp-in-a-tab) shows the Windows desktop in its own tab, with the same identity strip and keyboard rules as an SSH pane. It is off by default: turn it on in **Settings → Remote desktop → "Open RDP sessions in a tab"**, or per session with **"Open in: MyXterm tab"**. VNC still opens in the system client.

- The protocol is handled by [IronRDP](https://github.com/Devolutions/IronRDP) in a separate helper process per tab, so a misbehaving server costs one tab.
- MyXterm checks the server certificate itself. On first connect you see it and its SHA-256 fingerprint before anything is sent; it is then pinned, and a changed certificate is a hard stop.
- The password is read only after the certificate is accepted, and only inside Network Level Authentication, which is required by default.
- Tested in CI against xrdp, and by hand from macOS to Windows Server 2022 on 28 November 2026; two keyboard bugs found there are being fixed. Not tested yet: the tab on Windows and Linux desktops.
- Not there yet: clipboard, drive and printer sharing, audio, multiple monitors, RD Gateway, auto-reconnect, and the tab through an SSH tunnel (a tunnelled session opens in the system client).

The system client stays one click away for everything the tab can't do yet.
