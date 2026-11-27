# M10 — Additional protocols (P1)

Each protocol is a separate crate behind the common session trait; disabled-by-default for insecure ones.

## T10.1 Serial & Telnet
**Do** Serial: device discovery + hot-plug (USB, COM), baud/data/stop/parity/flow, BREAK, logging, presets for Cisco/Juniper/Check Point consoles; Flatpak/Snap limits documented. Telnet: negotiation (NAWS, TTYPE), plaintext warning.
**Gate** Serial loopback via `socat`/virtual pairs in CI; Telnet against a fixture.

## T10.2 Mosh & X11
**Do** Mosh via external `mosh-client` (GPLv3 → not linked); SSH bootstrap, UDP diagnostics, roaming. X11: detect XQuartz/VcXsrv/X410/Xwayland; forwarding trusted/untrusted, Xauthority, DISPLAY handling, lifecycle; never disable X auth. Document redistributable X servers per OS.
**Gate** xclock/xeyes/xterm via forwarding on macOS + Linux CI (Xvfb).

## T10.3 RDP & VNC  · Fable gate
**Do** Evaluate IronRDP vs FreeRDP (license, features, perf) → embedded tab: NLA, TLS cert validation, gateway, dynamic resolution, HiDPI, multi-monitor, clipboard, audio, drive redirection, keyboard focus model (REG-011). VNC: RFB, auth, TLS, SSH tunnel, scaling, view-only.
Video path must not touch the terminal render loop; decode off main thread.
**Gate** Against Windows Server/xrdp fixtures; external-client fallback is labeled as such, never as "embedded".

## T10.4 FTP/FTPS & S3
**Do** FTP active/passive, FTPS with cert verification, plaintext warnings; S3/S3-compatible (profiles, temp creds, custom endpoints, multipart) — reuse transfer engine (integrity rules from T8.2).
**Gate** vsftpd and MinIO fixtures in CI.

## T10.5 Browser sessions (evaluate first)
**Do** Write an ADR: is an embedded browser worth the security surface? If yes: separate process, isolated profile, zero access to app IPC, tunnel integration.
**Gate** Fable security review of the ADR before any code.
