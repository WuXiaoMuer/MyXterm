Review ID: ARCH-001
Author: Fable (claude-fable-5-2 subagent)
Date: 2026-11-27
Round: 1

# ARCH-001 — Requirements freeze (T1.5): Fable response

**What I read.** In full: `ARCH-001_requirements_freeze.md`, `REQUIREMENTS.md`, `USER_PAIN_POINTS.md`, the tier, name and notes of all 178 rows of `features.toml`, `DESIGN_RESEARCH.md` §9. In part: `DEPENDENCY_EVALUATION.md` (§1, §2.1, §2.6, §2.9, §2.10, §4, §5), `COMPETITIVE_ANALYSIS.md` (§5, §6), `MOBAXTERM_FEATURE_MATRIX.md` (summary counts, tier-review notes, gaps list). **Not read:** `bugs.toml`, the per-area tables of the feature matrix, the competitor profiles, `DESIGN_RESEARCH.md` §1–8, and the acceptance criteria. Where a judgement below depends on those, it is weaker than it looks. Nothing here is measured; third-party behaviour I state from memory is marked as such.

## 0. Verdicts

| # | Question | Verdict |
|---|---|---|
| 1 | Scope | Neither A nor B. Keep A's breadth, cut depth: demote 6 rows, narrow 10, promote 4. B cuts the wrong rows. |
| 2 | Hidden blockers | Telnet, PAM-gateway logins, RDP sessions at import, Kerberos, a second running instance, and unsigned binaries. RDP embedding and X11 stay out of v1.0, with one cheap mitigation each. |
| 3 | Bake-off | Ranking unchanged; the design changes from a comparison to an ordered set of kill gates for the native stack. Three things have never been demonstrated and go first. |
| 4 | RF-1…11 | Accept 9 (5 with amendments), change RF-10 now instead of only measuring it, narrow RF-9. |
| 5 | Ignored contradictions | Seven. The two that matter most: the shared-transport bet is unproven for interactivity, and the native stack multiplies UI cost that the 91-row scope assumes is cheap. |

---

## 1. Scope

### 1.1 Why not B

Option B would move zoom, paste pacing, link detection, close guards, bell and credential profiles to v1.1. Those are the cheap rows, and several are exactly what a migrant notices in the first hour or what the network-device persona needs daily (paste pacing, close guards). The expensive rows in P0 are elsewhere: a self-updating installer, a second SSH transport, an encrypted vault file, eight package formats, five layout presets, a dual-pane file manager. B saves little time and costs the first impression.

### 1.2 Why not A as written

A is 91 rows at a quality bar that includes step-count gates, a production-safety test suite and a three-platform visual regression matrix, on a UI toolkit where most widgets must be built (see 5.2). Several P0 rows also bundle a cheap core with an expensive extension.

### 1.3 Demote to P1 (6 rows)

| Row | Reason |
|---|---|
| **UPD-002** update installer, rollback, revert | No pain-point evidence asks for self-update. It is the most security-sensitive code after SSH, and its key-handling process is new. v1.0 ships the checker (UPD-001) in notify-only form; Homebrew and WinGet do the installing. Keep the pre-migration data snapshot, which belongs to APP-104. |
| **SSH-016** OpenSSH-process fallback transport | T1.4 removed most of its justification. It is a second transport with its own prompt path, and Windows OpenSSH has no connection multiplexing, so it cannot honour SSH-013's one-prompt guarantee (see 5.3). |
| **VAULT-002** encrypted vault file, **VAULT-003** locking and biometric | Pain point 4 is about a home-made credential store done badly. v1.0: OS keychain, or "ask every time, keep in memory". The vault file belongs with portable mode (APP-101, P1). First P1 item; revisit if the headless-Linux keychain check (T1.4 open item 7) fails for common desktops. |
| **APP-010** five workspace presets | No MobaXterm counterpart and no pain-point evidence. The skeleton must support presets; v1.0 ships chrome levels only. |
| **SFTP-005** dual-pane local⇄remote | The evidence (pain points 1–3, request 5) is about the side browser bound to the terminal. Dual pane is a second file manager. |

### 1.4 Narrow in place (10 rows; the row stays P0, the listed part moves to P1)

| Row | Stays in v1.0 | Moves out |
|---|---|---|
| APP-003 | Compact, Comfortable; three chrome levels | Spacious (RF-3 text scaling covers its accessibility purpose) |
| APP-102 | DMG; per-user Windows installer needing no admin rights, plus ZIP; AppImage, deb, tar.gz | MSIX, pkg, rpm, Flatpak |
| REL-001 | SBOM, provenance attestation, signed update metadata | Bit-for-bit reproducibility on all three OSes (a goal, not a gate) |
| TERM-003 | Tabs, pin, colours, badges, Open view, move to window by command | Tab groups; drag-out detach gesture |
| TERM-005 | Bounded ring plus compressed cold tier | Encrypted disk spill |
| TERM-010 | Command marks | Blocks view |
| TERM-117 | Keyboard copy mode (a keyboard-access need) | On-screen hints |
| SSH-007 | FIDO keys through an agent, with an honest "waiting for agent — touch your key if it is blinking" state | Direct device access and a known touch state (see 5.4) |
| SSH-106 | Sensible default order including whatever post-quantum KEX the library offers; per-host legacy opt-in (SSH-015) | The sortable preference editor |
| SESS-003, SSH-011, WS-001, SAFE-101 | Export and import of a TOML tree; one-time `~/.ssh/config` import; workspace save and restore; paste checks for control characters, zero-width and bidirectional characters, trailing newline | Live linked folders with file watching; live config linking; workspace templates; heuristic pattern detection (`curl \| sh` and similar), which risks false confidence |

### 1.5 Promote to P0 (4)

| Row | Reason |
|---|---|
| **PROTO-001** Telnet | The stated primary persona is network and security engineers. Console servers, lab gear and old devices are telnet; serial is already P0 and telnet is its sibling in the same workflow. The protocol is small. Without it that persona keeps PuTTY installed, and "replace" fails. |
| **SESS-102** open all sessions in a folder or selection | Daily MobaXterm habit; with cold tabs it is nearly free; the tree spec already has multi-select. |
| **APP-105**, minimal form | What happens when a second copy starts is a data-safety question for the session store (pain point 16), not a convenience. v1.0 must define it: one instance per profile, second launch hands off to the first. |
| **SSH-107**, minimal slice | Usernames passed verbatim whatever characters they contain, and a per-session "no file channel" switch. Enterprise security engineers reach devices through privileged-access gateways; if the login string is mangled they cannot connect at all. Product-specific integrations stay P1. |

Net: 91 − 6 + 4 = 89 rows, with roughly a quarter of the build effort removed. The count barely moves; the content does.

### 1.6 Add an order inside P0

A frozen list does not say what gives way when time runs short. Add a `wave` field to `features.toml`:

- **Wave 1**: what the bake-off and the first vertical slice need, and what answers pain points 1–10: terminal core, SSH transport and auth broker, identity strip, Files panel on the shared transport, transfer integrity, paste guard, production policy, host keys, reconnect.
- **Wave 2**: sessions, import, tunnels, serial, telnet, logging, keychain, settings, the box.
- **Wave 3**, the agreed drop order if the schedule slips, last listed drops first: highlighting rule sets beyond a generic one, CSV/JSON import, file previews and chown in SFTP-004, tab colours, fixed-geometry option in TERM-103, About extras beyond the licence viewer.

Wave 1 must reach "verified" on all three platforms before Wave 3 work starts. That rule protects the quality bar better than any row count.

---

## 2. Hidden migration blockers

Ordered by how many of the stated users I believe they stop, which is judgement, not data.

| Blocker | Today | Recommendation |
|---|---|---|
| **Unsigned binaries** | Not a feature row | On managed Windows and current macOS an unsigned, un-notarised app is blocked or needs an administrator. For corporate users this outranks every feature. It costs money, so it is the owner's decision; record it as the top non-feature blocker and do not describe v1.0 as enterprise-ready without it. |
| **Telnet** | P1 | Promote (1.5). |
| **RDP sessions** | P2 | Do not embed in v1.0. But a migrant whose import marks a third of their sessions "not supported" stops there. v1.0: imported RDP and VNC sessions are kept and open in the system client (`mstsc`, Windows App, the desktop's client) with structured arguments and no password on the command line. Raise embedded RDP (PROTO-003) to P1; with TUN-101 it then answers request 8 (RDP through jump hosts), which is the thing actually asked for. |
| **Privileged-access gateways** | P1 | Promote the minimal slice (1.5). |
| **Kerberos / GSSAPI** | Was reachable only via SSH-016 | Domain-joined Linux fleets and HPC sites use it as the only login method. With SSH-016 demoted, add an explicit P1 row for GSSAPI through the embedded library and say plainly that v1.0 lacks it. |
| **Smart cards (PIV/CAC)** | P1 | Mandatory in government and defence. Native support stays P1, but add to SSH-005's acceptance: a PIV key works through the system agent on each OS. That covers most cases at test cost only. |
| **No GPU: jump servers, VDI, the app used over RDP** | Inside TERM-002 | Many administrators run their terminal tool on a Windows jump host. The software-rendering path is a platform requirement for them. Make it a bake-off gate (3.2). |
| **Saved-password import** | Assumed by SESS-005 | The hero flow assumes MobaXterm's stored passwords can be imported with the user's master password. I did not see evidence that this was tried against real files. Verify before M02 closes; if it cannot be done, the "first 60 seconds" promise changes. |
| **Macros and MultiExec** | P1 | Requests 4 and 12. Users who live in MultiExec will not move until 1.1. Accepted, but snippets and Run-on-N should be the first P1 deliveries. |
| **XMODEM/ZMODEM** | P1 | Recovering a device over its console is the scenario that justified serial in P0, and it needs XMODEM. P1-first; not a blocker for most. |
| **X11** | P1, system X server only | See 5.5. Correct tier, but it writes off a segment. |
| **Local Unix tools on Windows** | Out of scope | Many Windows users treat MobaXterm as their Unix shell. Shell detection (TERM-111) is the mitigation; on locked-down PCs with no WSL or Git Bash there is none. Say so in the migration notes. |
| **Monitoring** | P2 | Not a blocker. Imported sessions that had it enabled should say "not yet available", not drop the setting silently. |

---

## 3. The bake-off after the T1.4 corrections

### 3.1 What changes

The corrections do not change the ranking; they change what kind of exercise this is.

- All three corrected claims moved from "absent" to "present, never exercised". None is evidence that the native stack works for a terminal. They are reasons to test, not reasons to relax a gate.
- Qt is banned by licence policy and Slint is rejected, so there is one primary candidate and one fallback. A side-by-side comparison of equals no longer describes the situation. Run the native stack through ordered kill gates, cheapest first, and build the Tauri prototype only if a gate fails. That withdraws half of the two-stack spike I asked for in DES-001; the three spike items remain, on the native stack, with a build-effort report.
- RDP is not in v1.0, so the custom-surface question (P4d) becomes informational and leaves the gate list.

### 3.2 Order of measurement

Each step is pass/fail and should stop the line if it fails.

1. **Supply chain and build (days).** The pinned Zed revision builds hermetically on all six targets. A licence scan of the full transitive tree confirms nothing GPL arrives from the Zed monorepo's internal crates. Move the pin forward four weeks and count the breakages: that number is the maintenance cost of depending on an unreleased, unversioned library. With networking blocked, confirm the toolkit itself makes no connection.
2. **Terminal engine link test (one day).** Link the `windows-gnu` libghostty-vt static library into an MSVC Rust binary. If that fails, or the exact-Zig-version requirement breaks the hermetic build, the engine question is settled for `alacritty_terminal`, whose known gap (no scrollback eviction hook) is a fork-sized problem. Do this before writing any bindings. The `!Send` types are a second strike against libghostty-vt given the planned worker pool.
3. **Screen-reader read-out of a custom-drawn terminal.** This has never been shown on this toolkit and, per the design research, on almost no GPU terminal. The test is not "buttons have roles". It is: a screen reader reads new output from our own terminal element, reviews earlier lines, and survives an output flood without stalling, with the CPU cost recorded. Windows with NVDA and macOS with VoiceOver. See 5.6 for why Windows is not optional.
4. **IME pre-edit inside the terminal element** on macOS, Windows and Linux (Wayland, with ibus and fcitx).
5. **Shared transport under load.** This is the product's central architectural bet and it has no measurement behind it. On one SSH connection over an emulated link (50 ms round trip, 1 % loss): keystroke echo latency p99 in the terminal channel while a bulk SFTP transfer saturates the same connection; the same under a `yes` flood. Then the refusal cases: a server allowing one session per connection, and a gateway that forbids a file channel. Count the prompts the user sees in each. See 5.1.
6. **SSH interoperability matrix.** Auth methods (password, keyboard-interactive with MFA, keys, certificates, agent including `sk-` and PIV keys, GSSAPI) against current and old OpenSSH, Dropbear, and servers restricted to legacy algorithms; post-quantum KEX availability. Real appliance images are hard to obtain legally; record which vendors were not tested rather than implying coverage.
7. **Latency, idle and no-GPU.** The approved budget on the prototype; zero frames when idle; the software path on Windows and Linux against the no-GPU budget.
8. **Design spike.** Identity strip with an overlay that does not resize the terminal; the 10,000-row tree with filter; the session form with inheritance. Report hours, and which widgets had to be written from nothing.

Two prerequisites. The latency budget is "within 2 ms of the fastest reference terminal on the same machine", and the only baseline so far is Terminal.app throughput. Baselines for the fast references on each OS are needed before step 7 means anything. And gpui-kit depends on a one-person republication of the toolkit; treat it as unusable until proven otherwise, which makes step 8's widget count the real input to scope.

---

## 4. Decisions on the eleven design-research items

| # | Decision | Exact change to UI_SPEC |
|---|---|---|
| **RF-1** | **Accept.** | §9: default appearance is System. Light and high-contrast get the same computed contrast and colour-vision pass the dark palette got in DES-003; until then they are not final. Terminal scheme stays independent: the bundled scheme has a dark and a light variant that follow the appearance; a scheme the user chose never changes by itself. An OS-driven switch is applied in one frame. |
| **RF-2** | **Accept, simplified.** | §9 type: on Windows the floor is 12 px everywhere. No semibold-uppercase exception; one rule is easier to keep. macOS and Linux keep 11 px for tags and status bar in Compact only. Status-bar segment widths are derived from text metrics, not fixed pixel values. |
| **RF-3** | **Accept, with one limit.** | §9 density: token values are sizes at OS text scale 1.0; rows and controls grow with the OS factor and never clip. Add 150 % and 200 % to the gallery and regression matrix; nothing may clip at 225 %. Chrome-level thresholds are evaluated after scaling. Limit: the terminal font does not follow a runtime change of OS text scale, because that would resize every remote session; the factor sets only the first-run default terminal size. |
| **RF-4** | **Accept (a), (b), (d); (c) as an opt-in.** | §6: when focus is outside a terminal, F6 / Shift+F6 cycle regions, F10 opens the menu, Shift+F10 and the Menu key open the context menu, F1 opens help. Inside a terminal none of the function keys are taken; the Menu key alone opens the pane's context menu, since it has no terminal meaning. Access-key letters work inside an open menu. Bare Alt still opens nothing. A real menu bar row on Windows and Linux is a setting, off by default; it does not capture Alt+letter while a terminal has focus. The menu button shows a short curated top level ending in "All commands…", which opens the box. |
| **RF-5** | **Accept.** | §2: on GNOME Wayland, "native title bar" means toolkit-drawn decorations that honour the desktop's button placement. On Windows keep the 34–38 px title row as a recorded deviation; snap-layout flyout on the maximise button and inactive-window dimming are gating checks in M04. Add both to the design spike, since they depend on the toolkit. |
| **RF-6** | **Accept.** | §9: "no blur, translucency or vibrancy" applies to surfaces MyXterm draws. System-drawn menus look as the OS draws them. The Sessions view never uses a system floating sidebar; the box and popovers stay opaque. |
| **RF-7** | **Accept, with an exception list.** | §2.44: events with the same cause within 2 seconds form one toast with a count that updates in place ("12 sessions disconnected, 3 PROD"); the offered action applies to non-production only, and goes through the single sign-in queue. An error toast is withdrawn when its condition clears; the history entry stays. **Never auto-withdrawn**: failed transfers, logging failures, host-key events, update-signature failures, anything implying lost data or a security decision. Per-pane sheets are unchanged. OS notifications respect Do Not Disturb. Maximum of three toasts stays. |
| **RF-8** | **Accept.** | §6: with the box open, pressing its chord again opens an action panel for the selected row, listing each action with its direct shortcut. Escape closes the panel, then the box. Actions that need confirmation still need it. The hint "Clear is ⌘⇧K" appears once, in the box footer, the first time the box is opened from a terminal on macOS; the equivalent appears on Windows and Linux. Not a toast. |
| **RF-9** | **Accept, narrowed.** | §3.10: keep the 120 ms cap. A static cue is used only where focus does not follow the moved item (a tab or pane sent to another window). The cue is a highlighted state on that item's tab and identity strip, not an outline around the pane, so it cannot be confused with the focus border. It clears on the next key or pointer input in that window, or on focus change; no timer. New splits need no cue: focus moves there. |
| **RF-10** | **Change the spec now; still measure.** | §2: separate the triggers. Window height under 800 px merges the title row and tab bar. Window width under 1280 px folds the rail and makes the sidebar an overlay. At 1280 px and wider the rail stays and the sidebar is pinned by default (a 260 px sidebar at 1366 px still leaves about 135 columns). So a 1366×768 laptop gets one merged top row and full navigation. The R1 rule tied both to 1440×800 and would have hidden navigation from most corporate laptops; the lesson from the research is to save height, not navigation. |
| **RF-11** | **Accept, with a split.** | §2: two cases. Windows that are already open when monitors change: the app does nothing and leaves placement to the OS. Workspace restore at launch: placement is keyed on a monitor-layout fingerprint, clamped to the work area, never off-screen, falling back to one window on the primary display. My understanding is that the Windows 11 setting concerns the first case only; verify. |

**O-1 (screen-reader scope).** The recorded decision is macOS VoiceOver in v1.0. The research in the same document says most VoiceOver users avoid terminals and that the only proven model is Windows Terminal's; migrants from MobaXterm are Windows users by definition. Re-decide after gate 3, with Windows first if only one platform passes. Design recommendation whatever the stack: an accessible buffer view — a standard text control holding the pane's text, keeping the review position — plus coalesced polite announcements of new output, in preference to exposing the live GPU grid. It is the approach least dependent on toolkit maturity.

---

## 5. Contradictions between the research and the architecture

### 5.1 The shared transport is assumed to cure the freeze

`USER_PAIN_POINTS.md` says pain points 1–3 share one root cause, the separate file-browser connection, and the architecture answers with one transport per connection. That holds for duplicate prompts and for the wrong-host browser. It does not obviously hold for the freeze. A second connection does not freeze a terminal; blocking work on the UI thread does. Putting bulk file transfer and keystrokes on one TCP connection couples them more tightly at the network level, not less: a lost packet stalls both, and a window filled by a transfer delays echo. MobaXterm's design at least isolated them. The architecture may still be right, but only if scheduling and window handling keep the interactive channel responsive, and nothing has measured that. Hence gate 5. Decide now what happens when it fails or the server refuses a second channel: probably a dedicated transfer connection, opened only when it needs no new prompt (key or agent sign-in), with the Files header saying so.

### 5.2 The native stack multiplies the cost the scope assumes

The dependency audit says the usable widget library rests on a single person's snapshot and should be avoided, and that the toolkit must be pinned to an unreleased revision. The scope then lists a searchable settings UI, a session form with per-field inheritance, a key and known-hosts manager, a transfer queue, a diagnostics timeline and a file browser, each needing text input with IME, tables, trees, menus and accessibility. On this stack most of those controls are ours to write. The plan's "at most 30 % toolkit-dependent code" does not look compatible with a product whose value is largely its interface. The design spike's hour count should be treated as a scope input: if the form costs weeks, more rows move to P1, or the fallback stack deserves a serious look for the non-terminal surfaces.

### 5.3 SSH-016 and SSH-013 cannot both be true on Windows

The audit confirms Windows OpenSSH has no multiplexing. A session using the external-process transport therefore opens extra authenticated connections for files and tunnels: pain point 2 exactly. Resolved by demoting SSH-016; when it ships, its sessions must be labelled as outside the one-prompt guarantee.

### 5.4 The "touch your key" state assumes knowledge the app will not have

The audit says the embedded library reaches FIDO keys only through an agent. An agent blocks while waiting for a touch and does not report why. The spec's named state has to become "waiting for the agent" with a hint, as in 1.4.

### 5.5 "No bundled X server" against the sixth most requested feature

Request 6 is an X server that works out of the box, and the best-documented MobaXterm users in the evidence — the HPC sites — recommend it largely for that. Windows has no general-purpose system X server. The decision not to bundle one is right on licence and scope grounds; the consequence is that this segment does not migrate in v1.0 or v1.x without installing a separate server. The requirements should state that as an accepted loss, not leave it implied.

### 5.6 The evidence base and the persona are different populations

The pain-point ranking is built from vendor changelogs, CVEs, HPC and university documentation, and forum snippets. The stated primary users are network and security engineers, who mostly work on devices with no SFTP subsystem and seldom use a side file browser. For them the daily items are serial, telnet, session logging, paste pacing, legacy algorithms, macros and multi-host execution; several of those sit in P1. The file states its own limits (judgement-scored, forum content read through snippets). I am not disputing the top three pains; I am saying the freeze should not treat the ranking as covering the primary persona. This is the reason for the telnet and gateway promotions and for putting snippets and Run-on-N first in P1. The usability rounds already planned should recruit from that persona specifically.

### 5.7 Smaller items

- **Accessibility scope against the mandate.** WCAG 2.2 AA "by analogy" with a screen reader on one platform, the one with the fewest affected users, is a weak reading of the mandate. See O-1.
- **SSH library risk.** One lead maintainer, 33 releases in a year with frequent breaking changes, seven advisories in 2026. Active fuzzing is good news; it is still the component whose failure is a security incident. Keep it behind our own transport interface, keep the advisory check as a hard gate, and budget recurring upgrade work as a standing cost, not a surprise.
- **A direct competitor exists on the same stack.** The competitive analysis notes a Rust/GPUI product in the same niche already shipping. It is free evidence about what that stack can do for IME and accessibility; look at its behaviour (never its GPL code) before gate 3. It also means "native and fast" is not the differentiator. Identity, the sign-in broker and production safety are.
- **Benchmarks.** "Faster" claims need the fast reference terminals as baselines, per platform. Terminal.app alone cannot support them.

---

## 6. What should change in the freeze documents

1. `features.toml`: apply 1.3–1.5; add the `wave` field; add rows for GSSAPI via the embedded library (P1) and "open imported RDP/VNC sessions in the system client" (P0, small).
2. `REQUIREMENTS.md` §2: state the accepted losses for v1.0 in one list: embedded RDP, X11, Kerberos, macros and MultiExec, self-update, a Unix userland on Windows.
3. `REQUIREMENTS.md` §3: record unsigned binaries as an open blocker awaiting an owner decision on cost.
4. Bake-off plan: replace the two-stack comparison with the ordered gates in 3.2; drop the custom-surface gate; add the no-GPU gate and the shared-transport test.
5. UI_SPEC: apply section 4, and reopen O-1 after gate 3.

## 7. What I do not concede

1. Freezing 91 rows with no order inside P0.
2. Treating the T1.4 corrections as lowered risk before gates 3 and 5 have run.
3. A v1.0 for network engineers without telnet.
4. The shared transport as settled architecture without the interactivity measurement.
5. Screen-reader support defined by which platform is easiest rather than where the users are.

End of ARCH-001, Fable round 1.
