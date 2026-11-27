# MyXterm requirements (T1.5 freeze)

Status: **frozen v1 2026-11-27, pending Fable review ARCH-001** (`docs/reviews/architecture/`).
Machine-readable truth: `docs/features.toml` (178 features) and `docs/bugs.toml` (57 regression requirements, 140 MobaXterm defects).
Counts and progress: `docs/PROJECT_STATUS.md` (generated). This document explains scope and decisions; it doesn't duplicate the rows.

## 1. Product scope
A free, Apache-2.0, local-first workstation for people who manage infrastructure, native on macOS, Windows and Linux (x64 + ARM64),
that replaces MobaXterm Professional for everyday work and beats it on speed, safety and cross-platform reach.
Not in scope: a bundled X server, a Cygwin-style Unix userland, games, cloud sync, accounts, telemetry, paid tiers.

## 2. Tiers
| Tier | Meaning | Features |
|---|---|---|
| **P0** | v1.0: required to replace MobaXterm for terminal, SSH, files, tunnels, serial and sessions | 91 |
| **P1** | v1.x: power features and protocols right after 1.0 | 56 |
| **P2** | later: remote desktop, servers, monitoring, enterprise, AI | 31 |

### v1.0 by area (IDs in `docs/features.toml`)
- **App shell**: native windows/menus/DPI (APP-001), themes (APP-002), densities and chrome levels (APP-003), command box (APP-004), status/notifications (APP-005), first run (APP-006), searchable settings with policy-lock state (APP-007), About (APP-008), keyboard model (APP-009), presets (APP-010), offline mode and data page (APP-011), native installers (APP-102), automatic config backups (APP-104).
- **Updates and release**: checker (UPD-001), installer and rollback (UPD-002), reproducible builds/SBOM/provenance (REL-001).
- **Terminal**: PTY and shells (TERM-001, TERM-111), GPU renderer + software fallback (TERM-002), tabs, splits, scrollback, search, selection, links, paste guard, marks, OSC 7, IME, screen reader on macOS, logging, highlighting, special keys, identity strip, hardening, fonts (TERM-003…019), xterm baseline (TERM-102), zoom (TERM-103), paste pacing (TERM-104), close guards (TERM-105), auto-detected links/paths/IPs (TERM-107), bell (TERM-109), synchronized output (TERM-114), keyboard copy mode and hints (TERM-117).
- **SSH**: state machine, diagnostics, all auth methods incl. FIDO and certificates, host keys, jump hosts, proxies, config import, reconnect, auth broker, key manager UI, legacy opt-in, OpenSSH fallback, agent forwarding (SSH-001…017), startup command / exec mode (SSH-101), algorithm preferences incl. post-quantum hybrids (SSH-106).
- **Vault**: OS keychain (VAULT-001), opt-in encrypted fallback (VAULT-002), locking (VAULT-003), named reusable credentials (VAULT-101).
- **Files**: SFTP engine, SCP fallback, identity-bound Files panel, file operations, dual pane, external-editor safe save (SFTP-001…006), transfer queue and integrity (XFER-001/002), conflict policy (XFER-102).
- **Tunnels, serial**: TUN-001, SER-001.
- **Sessions and workspaces**: store, folders, linked TOML folders, paste-to-connect, MobaXterm/PuTTY/CSV/JSON import (SESS-001…007), open-state in the tree (SESS-104), duplicate/clone (SESS-106), workspaces (WS-001).
- **Safety**: production policy (SAFE-001), input lock (SAFE-002), paste-risk analysis (SAFE-101).

## 3. Non-functional requirements
| Area | Requirement | Source |
|---|---|---|
| Speed | Every row of PERFORMANCE_BUDGET (approved); perf CI gates | `docs/performance/PERFORMANCE_BUDGET.md` |
| Security | CLAUDE.md §5 rules; threat model (T13.1); REG-014/022/025/026–057 security requirements; no plaintext secrets ever | CLAUDE.md, bugs.toml |
| Safety | UI_SPEC §5 production policy, release-gating test suite; step-count floors (UI_SPEC §11) | UI_SPEC |
| Accessibility | WCAG 2.2 AA by analogy; UI_SPEC §12 pass/fail flows; v1.0 macOS VoiceOver; Windows/Linux in v1.x | UI_SPEC, ACCESS_STATUS |
| Privacy | zero network calls a user didn't ask for (fresh install, undecided update consent, offline mode) | UPDATE_SYSTEM.md |
| Platforms | tier-1: macOS arm64, Windows x64, Linux x64 (Wayland + X11); tier-2 build+functional: macOS x64, Windows arm64, Linux arm64 | PERFORMANCE_BUDGET |
| No caps | no limits on sessions, tunnels, macros or anything else (MobaXterm Home caps at 12/2/4) | MOBAXTERM_FEATURE_MATRIX |
| Licensing | Apache-2.0; `deny.toml` allow-list; no GPL/LGPL linked into the binary | DEPENDENCY_EVALUATION |

## 4. What the research changed
**From the MobaXterm inventory (T1.1, MobaXterm 26.6):** 252 features found, 95.2 % mapped; 57 new features. MobaXterm Home already has paste-risk
analysis, so ours (SAFE-101) is P0. X11 forwarding moves P2 → **P1** (headline MobaXterm feature; system X server only). RDP stays P2 but is
flagged as a likely migration blocker for mixed Windows/Linux admins: revisit after the bake-off.
**From the defect database (T1.2):** the top three pain points (SFTP freezes the terminal, duplicate MFA prompts, file browser on the wrong host)
share one root cause: the file browser runs on a separate SSH connection. Our architecture answers it with one authenticated transport per
connection (SSH-013) and an identity-bound browser (SFTP-003); REG-026…057 lock that in.
**From competitors (T1.3):** 19 proposals accepted (VAULT-102, SESS-110, AUTO-101/102, API-102, SFTP-102/103/104, TERM-113…117, SSH-108/109,
SAFE-102, REL-001, BENCH-001, PROTO-104); duplicates merged into existing rows (credential profiles = VAULT-101, ZMODEM = XFER-101,
quick terminal = TERM-101, raised to P1). Rejected: shared team vault files (violates UI_SPEC §7: no secrets in files); a permanent button bar
(no toolbar row: becomes the Snippets view). Constraints carried: the compose box is an explicitly opened tool, never in the keystroke path;
output triggers that send text obey the PROD defaults.
**From the dependency audit (T1.4)**, which corrects three claims in PERF-001:
- GPUI **has** AccessKit screen-reader support on all three OSes (since 2026-05) and a wgpu path on Linux that can run on software GPUs.
  This lowers the accessibility risk of the native stack; the M02 gate still has to measure it.
- russh **has** GSSAPI, X11 forwarding and FIDO keys (via agent). The OpenSSH fallback (SSH-016) stays for methods it still lacks and for interop, but carries less weight.
- GPUI on crates.io is stale (0.2.2): pin a Zed git revision. libghostty-vt 1.0.0 exists, but needs Zig 0.17, is GNU-ABI-only on Windows, and its types aren't `Send`.
- Licence red flags: Slint (rejected), Qt (LGPL-3.0, ADR needed if considered), `libssh-rs-sys` (statically links LGPL libssh: banned by name in `deny.toml`).
  Never copy or bundle: Zed's terminal crates (GPL), cosmic-term, mosh, VcXsrv.
**From design research (T3.0):** the spec holds. 11 questions go to Fable (below).

## 5. Open questions for the Fable gate (ARCH-001)
1. Is the P0 list (91) achievable at the UI_SPEC quality bar, or which P0 rows should drop to P1?
2. Are any P1/P2 rows actually migration blockers (RDP, monitoring, X11)?
3. Do the PERF-001 corrections change the bake-off design or ranking?
4. The T3.0 design items: default theme follows the OS; 11 px vs Windows' 12 px minimum; row heights must grow with OS text scaling up to 225 %;
   Windows/Linux menu access (Alt keys, F10, optional menubar); GNOME Wayland title bars and Windows snap layouts; macOS 26 glass menus vs "no translucency";
   grouping/auto-resolving repeated error toasts; `Cmd+K` "clear" expectation in macOS terminals and a per-result action panel; static orientation cues;
   Compact-default risk; Windows 11 window restore vs ours.
