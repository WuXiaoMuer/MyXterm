# RDP tab clipboard (text), live test 2026-11-29

Build: `feature/rdp-clipboard` at 501154b (text) and e3b3dd9 (files), debug, as a separate test bundle on the Mac (macOS 26.6). Target: win-lab
(Windows Server 2022, NLA, saved credential). Lab addresses are not recorded here.

| Check | Result |
|---|---|
| Mac → Windows: ⌘V pastes the Mac clipboard into PowerShell (sent as Ctrl+V) | Verified |
| Non-ASCII Mac → Windows (`ü`) | Verified (UTF-16 correct; `✓` shows as a box only because conhost's font lacks the glyph) |
| Windows → Mac: `Set-Clipboard` right after input in the tab reaches the Mac clipboard | Verified (`from-windows ä ok`, UTF-8 bytes correct) |
| Guard: a remote copy 6 s after the last input does not replace the Mac clipboard | Verified; "Copy remote text" appears in the strip |
| "Copy remote text" puts the held text on the Mac clipboard | Verified |
| PROD multi-line confirmation, Settings switch Off, xrdp, GNOME | Not verified live (unit-tested only) |
| Files Mac → Windows: two files copied as file URLs on the Mac, ⌘V in an Explorer folder | Verified (e3b3dd9): both arrived with the original modification time; SHA-256 on Windows equal to the Mac originals (a 19-byte text file and a 3,000,000-byte random file) |
| Files Windows → Mac: Ctrl+A, ⌘C in Explorer → "Save 2 remote files…" → folder picker | Verified: SHA-256 equal; `com.apple.quarantine` set on both; no `.part` files left |
| Saving the same files again into the same folder | Verified: `mac-to-win (1).txt`, `random-3mb (1).bin`; originals untouched |
| Leaving the tab withdraws a file offer | Seen once (a click on the sidebar released the keyboard; the offer was withdrawn) |
| Folders, FAT/exFAT targets, xrdp/GNOME file transfer, PROD (files off), 1000-file and multi-GB copies | Not verified |

Side finding (not clipboard): keystrokes synthesized by the test tooling reach the remote as `a` when typed into the
RDP tab of this debug bundle; real keyboard input is not affected as far as known. Earlier in the day the same
tooling typed correctly through the RDP tab into a Linux desktop. Not investigated.

Found and fixed during the test: the "N files on the remote clipboard" note stayed after the remote copied something (the offer was already void); the note and the app's offer are now cleared when the remote takes the clipboard.
