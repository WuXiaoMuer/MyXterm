# Next actions

Last updated: 2026-11-28 (Claude Code session, autonomy grant active).

## 2026-11-28 (evening): RDP in a tab, first slice (PROTO-003) on `ci/rdp-tab`
Built (experimental, Settings > Remote desktop > "Open RDP sessions in a tab (experimental)", default OFF; per-session
"Open in" in the editor): `crates/tlstrust` (FTPS verifier moved and shared, RDP_EMBED_R1 B2), `crates/rdp` (pipe
protocol, helper supervisor, framebuffer, input), `engines/rdp-engine` (helper process per tab on IronRDP, own
workspace + lockfile + deny.toml), `apps/desktop/src/rdp_view.rs`. CI: engine gate on 3 OSes, `rdp-interop` job (xrdp).
Verified against xrdp in CI: certificate card, pinned TLS, logon-screen frames, input, clean disconnect. NOT verified:
NLA against Windows, the pane by hand (no screen access in that session), Windows/Linux rendering, frame cost.
Next exact actions:
1. Owner: on the lab Windows Server, run the CI preview of `ci/rdp-tab`, turn the setting on, open an RDP session
   (NLA), trust the certificate after comparing its SHA-256, type the password in the pane. Report: frames, keyboard,
   resize, Ctrl+Alt+Del, disconnect.
2. Inspect the pane on macOS by hand (sign-in, trust, changed, connecting, ended cards; dark/light/HC; small pane).
3. Fable review of the slice (UI gate + RDP_EMBED_R1 follow-up), then ADR-0008 after P-5..P-10 measurements.
4. Helper into deb/rpm/AppImage/MSI; shared-memory frames; GPUI patches (BGRA surface, sub-rect upload, key codes).

## 2026-11-28 (late night): redesign shipped, Windows runtime bugs, website, domain
Done on `feature/v0.4-tree-polish`: ENV_COLOUR_R1 (quiet env markers, PROD-only edge, Light planes, folder glyph,
output-colouring profiles Standard/Rich with contrast guard) verified on screen in Dark/Light/HC; 11 new screenshots;
public interop (FTP, telnet, SSH, nettools) with three client fixes; RDP window titled by session name; website
(`website/`, Cloudflare Pages) merged; myxterm.org zone on Cloudflare (name servers switched at IONOS, resolving).
First Windows run on the lab Windows Server 2022 (CI preview pre-release `preview-2396081`): SmartScreen warning
(unsigned, expected) and **VCRUNTIME140.dll missing** + console window → fixed in ae3070e (static CRT, GUI subsystem,
CI import check). Running: ci-desktop for ae3070e; Fable WEBSITE_R1; release packaging agent (`ci/release-packages`).
Next exact actions:
1. When ci-desktop for ae3070e is green: publish a new CI preview pre-release, re-run on win-lab (typing into Windows
   App needs full-screen control + the On-Screen Keyboard; key events arrive as "a" otherwise).
2. Apply Fable WEBSITE_R1 must-fixes; open PR feature/v0.4-tree-polish → main; then Cloudflare Pages project
   (owner OK needed to connect Cloudflare's GitHub app), custom domains myxterm.org + www.
3. Merge `ci/release-packages` after review; first tagged pre-release (draft) once the owner says so.
4. Owner decisions pending: code signing route (SignPath Foundation recommended, free for OSS; Apple Developer ID
   $99/yr), logo (Fable advises B), RDP-in-a-tab prototype go (Fable RDP_EMBED_R1: helper process, own TLS verifier,
   GPUI patches), Windows Server eval VMs for the RDP prototype.

## 2026-11-28 (night): PR #1 merged; public interop; colour/Light/folder review; RDP research
PR #1 (`feature/v0.3-hosts-home`) merged into `main` (da005fb) with CI green on all three OSes. Work continues on
`feature/v0.4-tree-polish`. Done: FTP public-server interop (docs/testing/FTP_INTEROP_2026-11-28.md: explicit FTPS end to
end on a real server, plain FTP on 4 servers, refusals close before PASS); clearer server-ended TLS handshake message;
staggered connect (RFC 8305) in crates/ftp. On screen (screen unlocked): session tree (nested folders, kind glyphs),
output colouring on a sample log, split, palette with a query, close confirmation, theme picker all work.
Owner feedback on screen: environment colours are "too poison", Light is "too hard for the eyes", folders need icons
(macOS-style blue folders?), and RDP should be embedded (own engine on macOS/Linux, Windows like MobaXterm).
Running: Fable ENV_COLOUR_R1 (env plates, Light tokens, folder icons, output-colour loudness); public interop agent
(telnet, SSH transport, nettools; worktree branch); RDP embedding research (docs/research/RDP_EMBED_2026-11-28.md).
Next exact actions:
1. When Fable reports: implement ENV_COLOUR_R1 (theme.rs tokens, plate(), sidebar/cards roll-up, folder glyphs,
   highlight role colours) with tests; inspect Dark/Light/HC in the app.
2. Then retake every documentation/website screenshot as 1440x900 PNG (`screencapture -x -o -l <window id>` of the demo
   Test.app): hosts dark/light/HC, list view, terminal colouring, split, palette with a query, close confirmation,
   session editor, Settings, About, PROD identity strip; index in docs/screenshots/README.md; README uses them.
3. Merge the interop agent's branch after review + gate. Apply its follow-ups (staggered connect for SSH/telnet).
4. RDP: research report → Fable architecture gate → ADR-0008 → prototype (success criterion from the report).
5. Earlier queue (below): tree remainder, highlight rules files/vendor sets (Cisco %FAC-SEV-MNEMONIC severities),
   FTP in the Commander, R3 T7-T13, Royal TSX items.

## 2026-11-28 (evening): R2 leftovers done, VNC verified, owner answers
Owner answers (ACCESS_STATUS Decisions 15-18): make the repo public to unblock CI (owner flips it; pre-public audit
recorded), Claude drafts 3 brand marks (`docs/design/logo/preview.html`, recommendation B "Cross"), FTP/FTPS next, a lab VNC
target (address not in the repo). Done: both host search fields are real TextInputs, segmented grid/list toggle, 38 %
empty states, status bar prose in the UI font, About copy block on demand, files_panel uses the shared plate/keycap,
list-view env plates fixed, "Recent" hidden with < 8 hosts; VNC session → Screen Sharing password prompt (lab, owner signs
in); Files follow a built-in-engine reconnect (unit-tested; **not yet verified on the lab**). Running: FTP protocol-core
agent (`crates/ftp`, worktree branch). Next exact actions:
1. When the FTP agent reports: review against FTP_COMMANDER_R1 B1-B4/m1, gate, merge. Then RemoteFs extraction in
   `crates/files` (zero behaviour change, engine tests unmodified, own commit, Fable B5), then FTP in the Commander.
2. Verify the reconnect → Files hand-off on a lab VM (built-in engine: `exit`, Reconnect, Files lists again).
3. Owner picks a brand mark → put it in About, empty Hosts and first run; later the app icon.
4. Fable round 3 (terminal panes, splits, Files dock, palette, menus, sign-in card); phase C first-run + density.
5. After the owner makes the repo public: read CI (Windows/Linux), fix anything platform-specific.

## 2026-11-28 (UI/UX plan: phases A-D)
Done: phase A (DES-007 leftovers), phase B (Fable R2 `docs/design/fable/PREMIUM_R2.md`: verdict "not premium yet"),
R2 fixes 1-5, 7, 8 + signature S1 selection line, S2 hop chain, S3 ruled headers, outline/radius debt pass, list view;
phase C so far: Settings tab (APP-007), toasts (APP-005). Commander agent still running (`feature/files-commander`).
Next exact actions:
1. Look at the list view on screen (committed b479629 while the screen was locked).
2. R2 leftovers: grid/list toggle as a segmented control (D6); both filter fields as real TextInput (#10/#12);
   empty states at 38 % (D18); About mono block; status bar prose in the UI font (D17); delete files_panel.rs
   plate/keycap copies (after the Commander merge, same file); S4 band mark = owner identity decision (pending).
3. Fable round 3 with terminal panes, splits, Files dock, palette, menus, sign-in card (launch with HOME pointing at an
   empty folder so the shell prompt is neutral).
4. Phase C rest: first-run screen (imports), density (compact/comfortable). Phase D: screenshot tests in CI,
   a11y pass, UI_SPEC §19 usability tasks.

## 2026-11-28 (later): merged reconnect bar + SFTP auto-open; redesign parts 1-4 done
Verified on the lab: Files opens by itself on system-ssh and built-in-engine tabs once SFTP is up, stays away on
non-SSH tabs; reconnect bar (click, Enter) restarts the same pane. Running: Commander slice 1 agent
(`feature/files-commander`, Fable FTP_COMMANDER_R1 first slice). Next exact actions:
1. Merge `feature/files-commander` when it reports; check the Commander on the lab VM (both engines), dark/light.
2. Follow-up from the merge: after a built-in-engine reconnect, hand the new EngineLink to the pane's Files panel.
3. FTP/FTPS per FTP_COMMANDER_R1 (RemoteFs extraction first, then crates/ftp with explicit FTPS + explicit-unencrypted
   FTP; suppaftp spike vs own control channel), then the standalone SFTP session kind.
4. Session logging (TERM-014), snippets (AUTO-001), Run-on-N (AUTO-002) — start when memory allows (swap was full).
5. Tunnels inline host-key card. 6. After development: GitHub description, homepage, topics, README with screenshots
   (making the repo public stays the owner's decision).

## 2026-11-28: real-server pass + premium redesign (DES-007) on `feature/v0.3-hosts-home`
Verified in the app against the home lab (key-only): system SSH, built-in SSH (host-key card, fingerprint matches,
publickey, typing, resize), Files over system SSH, tunnel local forward (RDP handshake through it), RDP launch into
Windows App up to the credential prompt, telnet to a switch (login prompt). Not done: VNC (no target), serial, mosh.
Redesign commits 1-3 + palette landed (see CHANGELOG). Running agents: reconnect bar (SSH-012), SFTP over the
built-in engine + Files auto-open when SFTP works.
Next exact actions:
1. Merge `feature/ssh-012-reconnect` and `feature/sftp-builtin-auto` when they report; gate; check in the app.
2. Redesign part 4 (after the merges, same files): identity strip (tinted LOCAL plate, focus line instead of the
   box), status bar, no Files dock on local tabs, editor checkboxes/chips/env segmented, empty states with the action,
   UI_SPEC §9/§17 amendments, retake screenshots.
3. Fonts: JetBrains Mono bundling needs the owner's OK to download it (OFL-1.1); else the per-OS fallback chain.
4. Tunnels: inline host-key card (unknown key → fingerprint + Trust/Save; changed key → hard stop), never "go elsewhere".
5. FTP/FTPS back end (PROTO-006) and a two-panel local ↔ remote file commander tab for SFTP/FTP (owner request).
6. Gap list top items (docs/research/GAP_ANALYSIS_2026-11-28.md): session logging (TERM-014), snippets (AUTO-001),
   Run-on-N (AUTO-002, before any public release of multi-input), startup command (SSH-101).

## 2026-11-27 (late): command bar (DES-006) + merges on `feature/v0.3-hosts-home`
Merged: VAULT-102 R1 fixes, built-in-engine SSH tabs with in-pane sign-in + SecureInput, Files R1 fixes + `crates/pty-tap`.
Built: command bar (34 px, pinned by default, pin/unpin, labels toggle), menus from one table, OS title bar on Windows/X11,
drawn controls for client-side decorations, window close goes through the live-session guard.
Next exact actions:
1. Read CI for `9cbd004` (Windows + macOS in ci-desktop, Linux in ci). The last Windows failure was a vault clippy lint in
   code since rewritten; fix anything new on a `fix/` commit.
2. Visual pass in the app (needs computer-use approval): bar in light + HC, 560 px window (menus fold into ☰, »), keyboard
   walk through menu titles and menus, unpinned ☰ overlay, the new sign-in cards and the Files confirmation cards.
3. Windows title bar and GNOME Wayland drawn controls: verify on real builds (CI artifact / VM) — currently "not verified".
4. Fable follow-ups: Alt+1…9 / Alt+[ ] / Ctrl+Alt+K taken from terminals on Windows/Linux (UI_SPEC §6); Alt-tap setting;
   F10 outside terminals; enabled/checked fields in `palette::Cmd`.
5. Files panel for built-in-engine sessions: SFTP over the engine's `Connection::open_sftp_stream()`.

## 2026-11-27: Files parity (work package H) on `feature/files-integrity-osc7`
Done (engine-tested, not visually verified): XFER-002 temp + rename + verify, XFER-102 conflict card, TERM-011 OSC 7 tap,
SFTP-003 follow terminal folder, SFTP-004 rename/delete/chmod/copy path, SFTP-105 open terminal here.
Next exact actions:
1. Run the app against the lab host: conflict card layout at 340 px, delete/chmod rows, the different-host strip after a
   nested ssh, Open terminal here (one prompt-free pane in the folder); dark + light.
2. Fable review of the PTY tap (`crates/terminal/src/pty_tap.rs`, the crate's only `unsafe`) and of the conflict UX.
3. Keyboard access to the conflict card; a PROD second confirmation for Overwrite and Delete; a context menu for file ops.


## 2026-11-27 late: in flight
- In-pane sign-in on the built-in SSH engine (agent): keychain credentials only; SecureInput for secrets.
- VAULT-102 fixes for Fable R1 blockers (agent). Then switch the Credentials tab's secret fields to SecureInput.
- Files panel parity (agent). After it merges: runtime theme (light / high contrast) in one sweep.

## 2026-11-27 evening: session editor landed; parallel work in flight
Done: session editor + session/folder actions (see CHANGELOG). Fable DES-005 reviewed vault + editor (`docs/reviews/DES-005_assessment.md`).
In flight on agent worktree branches (merge each after review + gate): vault crate (keychain, named credentials, askpass building
blocks with DES-005 fixes), PuTTY + SecureCRT importers, Files panel restyle, terminal scheme + scrollback search, native SSH
engine (russh), CI desktop builds on Linux/Windows/macOS (branch `ci/desktop-all-os`).
Next exact actions:
1. Merge the agent branches one by one (gate after each), wire the importers into File > Import, wire the credential picker.
2. Verify the folder right-click menu in the running app (needs a right-click; background automation can't send one).
3. PROD diff-confirm on risky edits; show the remote command at connect (DES-005 M9).
4. Auth broker in-pane cards (DES-005 B4) on top of the native SSH engine; then stored passwords.

## Done
- **M00 Bootstrap** · **M01 Research**: MobaXterm inventory (252 features), defect DB (140), competitors (30), dependency/licence audit, design research,
  **requirements frozen** (T1.5 + Fable ARCH-001): 180 features, 90 P0 with waves and acceptance criteria, 59 regression requirements.
- **M02 so far**: T2.1 `mxbench` harness; Terminal.app baseline (18–30 MB/s); SSH fixtures (`cargo xtask ssh-fixtures up`); T2.4 spike first pass
  (`docs/architecture/SSH_STACK_EVAL.md`: russh passes the matrix; SFTP 1.9× OpenSSH on LAN but 0.7× at 50 ms → own pipelined engine; shared-transport p99 doubles under bulk → REG-058).

## v0.1 macOS build (owner request, 2026-11-27): DONE, see ADR-0002
`cargo xtask run` (everyday, seconds) or `cargo xtask bundle-macos` → `target/release/MyXterm.app`: GPUI window, local login-shell tabs, colours, scrollback, selection/copy, paste guard,
zoom, identity strip, status bar, About tab with credit, ⌘K quick connect via system OpenSSH. 12 features `partial`.
**v0.2 done (visually verified on macOS):** Sessions sidebar (saved TOML store + read-only ~/.ssh/config), IME/text-input path, wide chars, exit bar.
**v0.3 done:** Files panel (SFTP over the session's ControlMaster; fixture + real-host tested), MobaXterm import, Hosts start tab + DES-004 visual pass
(`docs/reviews/DES-004_assessment.md`), demo inventory for screenshots.
**Next (exact):** (1) inspect v0.3 interactively once the screen is unlocked: type in Hosts search, open a local tab and an SSH tab (tab strip + status
plate), hover states; (2) Files dock restyle (DES-004 §3.3) + visual test against the lab host; (3) terminal default scheme with a contrast check and
8/6 px padding; (4) new/edit session dialog (environment, folder, jump); (5) scrollback search, splits, settings; then russh transport + auth broker (M06).

## Bake-off (continues alongside) (`prompts/tasks/M02_architecture_bakeoff.md`)
1. **Gate 2 first** (cheap, decisive): headless engine bench of `alacritty_terminal` (and libghostty-vt if the Zig toolchain is obtainable) on the
   `mxbench` corpora → parser MB/s and bytes/100k lines; try the libghostty-vt MSVC link in CI later.
2. **Gate 1**: pin a Zed revision; minimal GPUI window builds on macOS; then CI build matrix for six targets (needs T4.2 CI).
3. Fast-reference baselines: Ghostty (needs one manual first launch: owner can open Ghostty.app once), Alacritty (cask disabled; use GitHub release or build).

## Pending owner actions
See `docs/ACCESS_STATUS.md` → Pending owner actions (signing keys, repo publication, optional purchases, a Windows machine, open Ghostty once).
