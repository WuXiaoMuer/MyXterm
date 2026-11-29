# RDP tab clipboard (text), live test 2026-11-29

Build: `feature/rdp-clipboard` at 501154b, debug, as a separate test bundle on the Mac (macOS 26.6). Target: win-lab
(Windows Server 2022, NLA, saved credential). Lab addresses are not recorded here.

| Check | Result |
|---|---|
| Mac → Windows: ⌘V pastes the Mac clipboard into PowerShell (sent as Ctrl+V) | Verified |
| Non-ASCII Mac → Windows (`ü`) | Verified (UTF-16 correct; `✓` shows as a box only because conhost's font lacks the glyph) |
| Windows → Mac: `Set-Clipboard` right after input in the tab reaches the Mac clipboard | Verified (`from-windows ä ok`, UTF-8 bytes correct) |
| Guard: a remote copy 6 s after the last input does not replace the Mac clipboard | Verified; "Copy remote text" appears in the strip |
| "Copy remote text" puts the held text on the Mac clipboard | Verified |
| PROD multi-line confirmation, Settings switch Off, xrdp, GNOME | Not verified live (unit-tested only) |
| Files | Not built yet |

Side finding (not clipboard): keystrokes synthesized by the test tooling reach the remote as `a` when typed into the
RDP tab of this debug bundle; real keyboard input is not affected as far as known. Earlier in the day the same
tooling typed correctly through the RDP tab into a Linux desktop. Not investigated.
