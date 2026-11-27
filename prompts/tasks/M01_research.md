# M01 — Research (time-boxed, run cards in parallel with subagents)

Rules for all M01 cards: public sources only; record URL + access date for every claim; distinguish
confirmed / historical-fixed / unverified / feature request; never copy proprietary text or assets
(paraphrase, ≤15-word quotes). Time-box: stop when 3 consecutive searches add nothing new.

## T1.1 MobaXterm feature inventory
**Do** Official site (features, documentation, download, home edition, plugins, preview, license, blog). Identify current stable + preview version.
Inventory: every session type & its settings, terminal settings, SSH auth/advanced, SFTP/SCP, remote edit, monitoring, X11, RDP, VNC,
serial, mosh, telnet, FTP, S3, local shells/WSL, session mgmt, import/export, macros, multi-exec, tunnels, network servers & tools,
editor, plugins, shortcuts, CLI options, Pro deployment options.
**Output** `docs/research/MOBAXTERM_FEATURE_MATRIX.md` + rows in `features.toml` (assign tier P0/P1/P2 and platform applicability).
**Gate** ≥ 95 % of documented features have an ID; each has a source URL.

## T1.2 Known bugs & pain points
**Do** Reddit (r/mobaxterm, r/sysadmin, r/networking, r/linuxadmin), Stack Exchange sites, GitHub issues, vendor communities (CyberArk, Check Point), Mobatek release notes.
Topics: V2 §9 list (freezes, SFTP stalls/corruption, duplicate MFA prompts, bastions, resize, Unicode, clipboard, tmux, sleep/wake, VPN switching, leaks, CPU, RDP focus/scaling, X11, serial…).
**Output** `docs/research/MOBAXTERM_BUG_DATABASE.md`, `USER_PAIN_POINTS.md`, rows in `bugs.toml`; every confirmed relevant defect → a `REG-xxx` regression requirement (start from V2 REG-001…025).
**Gate** Each bug has verification status + regression test ID or "not testable: reason".

## T1.3 Competitive analysis
**Do** Termius, SecureCRT, Royal TS/TSX, Devolutions RDM, mRemoteNG, iTerm2, Windows Terminal, Ghostty, Kitty, WezTerm, Alacritty, Zed terminal, Tabby, WindTerm, Electerm, Remmina, PuTTY, WinSCP, Cyberduck, FileZilla, Windows App.
For each: best idea worth adopting, biggest complaint, performance reputation (cite measurements if any exist).
**Output** `docs/research/COMPETITIVE_ANALYSIS.md` with a "steal-worthy ideas" table mapped to feature IDs.
**Gate** Every idea we adopt is mapped to a feature ID; no protected branding copied.

## T1.4 Dependency & license evaluation
**Do** For each candidate (Tauri, GPUI, Slint, iced, wgpu, xterm.js, alacritty_terminal, libghostty-vt, vte, portable-pty, russh, libssh, libssh2, OpenSSH, IronRDP, FreeRDP, VNC libs, rusqlite, keyring, serialport, mosh, X servers, mimalloc…):
version, license, maintainer activity (commits/releases last 12 months), security history, OS/arch support, build complexity, replacement plan.
Flag copyleft obligations (GPL/LGPL) and how to comply (external binary, dynamic linking) or avoid.
**Output** `docs/research/DEPENDENCY_EVALUATION.md`, `docs/research/PLATFORM_GAPS.md`, `deny.toml` license allow-list draft.
**Gate** No candidate with an incompatible license is left unflagged.

## T1.5 Requirements freeze  · Fable gate
**Do** Merge T1.1–T1.4 into `docs/REQUIREMENTS.md` (P0/P1/P2, acceptance criteria per feature). Ask Fable to find missing requirements, wrong tiers, and risky assumptions.
**Gate** Fable review file exists in `docs/reviews/architecture/`; decisions recorded; ROADMAP updated.
