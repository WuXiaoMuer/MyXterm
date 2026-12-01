# Competitive analysis (T1.3)

- **Date:** 2026-11-27.
- Desk research only: four parallel web-research passes over official docs, changelogs, issue trackers, vendor forums and HN, then spot checks with the GitHub API.
- **Status:** research input for T1.5 (`docs/REQUIREMENTS.md`). Nothing here is a decision. Any feature ID marked "NEW" is a *proposal* until T1.5 accepts it into `docs/features.toml`.
- **Design baseline:** `docs/design/UI_SPEC.md` v1.1. Ideas are mapped *onto* it; they do not re-decide it.

**Rules followed**
- Patterns only. No branding, assets or complete layouts are copied.
- Everything is paraphrased, with at most one short quote per source.
- Every number says whose it is:
  - **[3P]** = a third-party measurement.
  - **[vendor]** = published by the product's own maker.
  - **[anecdote]** = a single user report.

**Limits of this research (honesty, ENGINEERING_RULES §10)**
- Reddit, G2, Capterra and TrustRadius blocked automated fetching (403). User complaints therefore come mainly from GitHub/GitLab trackers, vendor forums, HN, Trustpilot and AlternativeTo. Reddit sentiment is under-represented.
- The research passes hit their web-search quota late in the work. Items that could not be confirmed are marked *unverified*.
- Prices change often. Every price below is "as seen on the cited page in Nov 2026".
- No independent benchmark compares SSH clients or SFTP clients head-to-head. The latency studies cited cover terminal emulators only, and most are 2017–2024.
- These facts were spot-checked with the GitHub API on 2026-11-27:
  - OxideTerm: GPL-3.0, about 2.0k stars, active.
  - Warp: AGPL-3.0, about 66k stars.
  - WindTerm: latest release 2.7.0, 2025-03-11.
  - WezTerm: latest stable 20240203.

---

## 1. Summary

1. **Nobody combines breadth with quality.** The tools split into five groups:
   - **Broad but paid or Windows-bound:** MobaXterm, SecureCRT, RDM, Royal TS, Xshell.
   - **Excellent terminals with no infrastructure features:** Ghostty, kitty, iTerm2, WezTerm, Alacritty, Windows Terminal.
   - **Excellent file tools on one OS:** WinSCP, Transmit, ForkLift.
   - **Free all-in-ones with stability, memory or security problems:** Tabby, Electerm, WindTerm.
   - **Team-server or SaaS models:** Termius, Termix, Nexterm, Warp.

   A free, fast, safe, cross-platform workstation is still an open slot.
2. **Paywalls are the most visible complaint where a commercial tier exists:**
   - Termius puts serial and sync behind Pro.
   - XPipe's free tier allows 1 tunnel.
   - Royal TS Lite allows 10 connections.
   - FileZilla Pro is a subscription.
   - RDM Team is about $400 per user per year.

   "Everything free" is a real differentiator, as long as it does not come with the Electron-era problems below.
3. **The most common complaints across the category are:**
   - memory growth and leaks in Electron/JVM clients, clustered around port forwarding, SFTP and auto-reconnect;
   - weak secret storage: default keys, zero IVs, plaintext post-login commands;
   - maintenance risk: no stable release for years;
   - freezes on large output;
   - slow SFTP on high-latency links.
4. **No GPU-rendered terminal ships real screen-reader support on all three OSes.** Windows Terminal (UIA) is the only well-documented model. This is both our biggest risk and a chance to stand out (UI_SPEC O-1).
5. **The closest direct competitor** is OxideTerm: Rust + GPUI, GPL-3.0, about 2k stars. It already has SSH, SFTP, serial, RDP/VNC, keychain storage and an MCP server. We should watch it, not imitate it.

---

## 2. Pricing and licensing at a glance

| Product | Platforms | License / price model (Nov 2026) | Free tier limits |
|---|---|---|---|
| Termius | Win, mac, Linux, iOS, Android | Proprietary subscription. Pro $10/user/mo (annual), Team $20, Business $30. SSO is an add-on. ([pricing](https://termius.com/pricing)) | Starter: local vault, SSH, SFTP, forwarding. Sync, serial and automation are paid |
| SecureCRT 9.7 | Win, mac, Linux, iOS | Perpetual with 1 or 3 years of updates. $119/$190, or $129/$206 bundled with SecureFX ([pricing](https://www.vandyke.com/pricing/)) | Evaluation only |
| Royal TS / TSX | Win, mac (Linux announced, unconfirmed) | Perpetual with maintenance. v26: Individual €59, Site €1,399, Global €2,999 ([blog](https://royalapps.com/blog/licensing-and-versioning)) | Lite: 10 connections, 10 credentials, 1 document |
| Devolutions RDM | Win, mac, Linux, mobile | Free single-user. Team subscription about $400/user/yr per the product page's structured data ([product](https://devolutions.net/remote-desktop-manager/)). PAM extra | Free edition has no team features |
| mRemoteNG | Windows | GPL-2.0, free | None. Last *stable* release 1.76.20 (2019) |
| Remmina | Linux | GPL-2.0+, free | None |
| Microsoft Windows App | Win, mac, iOS, Android, web (no Linux) | Free, proprietary | Needs a work/school account for AVD/W365. RDS not supported on Windows |
| Ásbrú CM | Linux | GPL-3.0, free | None |
| Xshell 8 | Windows | Perpetual $119; with Xftp $139 ([site](https://www.netsarang.com/en/xshell/)) | Free licence for home/school only |
| iTerm2 | macOS | GPL-2.0, free | None |
| Windows Terminal | Windows | MIT, free | None |
| Ghostty | mac, Linux (no Windows GUI planned) | MIT, free, nonprofit | None |
| kitty | mac, Linux | GPL-3.0, free | None |
| WezTerm | Win, mac, Linux, BSD | MIT, free | None. Last stable 2024-02 |
| Alacritty | Win, mac, Linux, BSD | Apache-2.0/MIT, free | None |
| Zed terminal | Win, mac, Linux | GPL/AGPL editor, free | None |
| Warp | Win, mac, Linux | Client AGPL-3.0 since Apr 2026. Paid AI tiers $20–$200/mo, Business $50/user ([pricing](https://www.warp.dev/pricing)) | Free tier. Login was mandatory until Nov 2024 |
| Wave Terminal | Win, mac, Linux | Apache-2.0, free, no account | Telemetry on by default |
| Tabby | Win, mac, Linux, web | MIT, free | None |
| WindTerm | Win, mac, Linux | Free; partly open source (Apache-2.0 parts) | None |
| Electerm | Win, mac, Linux, mobile | MIT, free | None |
| PuTTY 0.85 | Windows binaries; Unix source | MIT, free | None |
| KiTTY | Windows | Free (PuTTY fork, based on 0.76) | None |
| Bitvise SSH Client | Windows | Free for all use, closed source. Paid support licences $39.95/seat ([pricing](https://bitvise.com/tunnelier-pricing)) | None |
| Solar-PuTTY | Windows | Free, closed, appears unmaintained | — |
| XPipe | Win, mac, Linux | Apache-2.0 core plus paid closed extensions. $5–$10/mo ([pricing](https://xpipe.io/pricing)) | 1 active tunnel, 1 Docker context, 1 Proxmox node |
| WinSCP 6.7.1 | Windows | Free, open source (GPL) | None |
| Cyberduck 9.5 | mac, Windows (+ `duck` CLI on Linux) | GPL, donationware. Paid on the Mac App Store. Mountain Duck paid per seat | Donation prompt |
| FileZilla 3.70 | Win, mac, Linux | GPL client. Pro €12.99/yr, Pro CLI €12.99/yr, Enterprise Server €199.99/yr ([pricing](https://filezillapro.com/filezilla-pro-pricing/)) | The default Windows download is the installer with bundled offers |
| Transmit 5 | macOS | $45 one-time, or $24.99/yr on the App Store | Trial |
| ForkLift 4 | macOS | $19.95 lifetime with 1 year of updates | Trial |
| OxideTerm | Win, mac, Linux | GPL-3.0, free | None |
| Termix / Nexterm | Self-hosted web plus apps | Apache-2.0 / MIT | Server model |

**Where "free with everything" wins:**
- **Termius:** serial and sync sit behind a paywall.
- **XPipe:** the free tier allows one tunnel.
- **Royal:** Lite stops at 10 connections.
- **RDM:** team features cost about $400 per user per year.
- **SecureCRT:** about $119+ per seat.
- **FileZilla:** Pro is a subscription, and the default download comes with bundled offers.
- **MobaXterm Home:** has its own caps; see the T1.1 matrix.

The free open-source alternatives are where users run into memory leaks, weak vaults or abandonment. "Free" alone is not enough: it has to be free *and* trustworthy.

---

## 3. Competitor profiles

### 3.1 Connection and session managers

#### Termius
- **Platforms:** desktop (Electron) and mobile.
- **License:** proprietary subscription.
- **Better than MobaXterm:**
  - End-to-end encrypted sync between desktop and mobile.
  - Team vaults: each vault key is wrapped to each member's public key ([encryption overview](https://docs.termius.com/security/encryption-overview)).
  - Real-time shared sessions and shared session logs.
  - Snippets.
  - A modern UI with mobile parity.
  - SOC 2 Type II ([compliance](https://docs.termius.com/security/compliance)).
  - Local store encrypted with a key held in the OS keychain.
- **Complaints:**
  - Hosts, keys and settings lost after logout, an update or an encryption-password reset.
  - Basics paywalled (serial needs Pro).
  - No export of hosts or keys.
  - Slow SFTP, including a freeze when deleting more than 1000 files.
  - Sources: Trustpilot, 17 reviews, average 2.4 ([Trustpilot](https://ca.trustpilot.com/review/termius.com)); [Findstack](https://findstack.com/products/termius/reviews?page=1).
  - Its own changelog warns that installing an older version resets local storage ([changelog](https://docs.termius.com/changelog)).
- **Performance:**
  - Electron memory is a recurring complaint [anecdote].
  - A competitor claims about 649 MB of RAM [competitor claim, not neutral] ([Product Hunt](https://www.producthunt.com/products/omnyssh)).
  - No neutral measurement found.

#### SecureCRT (VanDyke)
- **Platforms:** Win, mac, Linux.
- **License:** perpetual with update terms.
- **Better than MobaXterm** ([product](https://www.vandyke.com/products/securecrt/)):
  - **Named credential sets** that sessions reference: change a password once and every session follows; renaming keeps the references ([tip](https://vandyke.com/support/tips/how-to-manage-credentials-in-securecrt-securefx.html)).
  - Python 3, VBScript and JScript scripting API, with a **script recorder**.
  - Button bar plus a dockable Command Manager.
  - Regex keyword highlighting with colour, bold and reverse video.
  - Tab groups with tiling.
  - PIV/CAC smart-card certificates.
  - A session database sized for thousands of sessions, with multi-session edits ([session mgmt](https://vandyke.com/products/securecrt/session_management.html)).
- **Complaints:**
  - Price.
  - A dated UI with small toolbar buttons.
  - A download form required by US export rules ([AlternativeTo](https://alternativeto.net/software/securecrt/about/)).
  - Delays filtering very large session databases, seen in the SecureFX changelog ([Softpedia changelog](https://www.softpedia.com/progChangelog/SecureFX-Changelog-10668.html)).
  - Few 2025–26 complaint threads found.
- **Performance:** reputed fast [anecdote]. No measurement found.

#### Royal TS / Royal TSX
- **Platforms:** Win, mac.
- **License:** perpetual with maintenance; new v26 model announced 2026-04-28.
- **Better than MobaXterm** ([features](https://royalapps.com/ts/win/features)):
  - Credential inheritance from folders.
  - **Credentials referenced by name**, so a document can be shared without its secrets.
  - Document sync through a file share or cloud folder.
  - **Dynamic Folders**: the inventory is generated by a script, and credentials are fetched when a connection opens ([docs](https://docs.royalapps.com/r2023/scripting/rjson/dynamic-folders.html)). Community CyberArk integration: [cyberRoyal](https://github.com/itdistrict/cyberRoyal).
  - Command and key-sequence tasks run across many connections.
  - A PowerShell module.
  - Royal Server as a gateway.
  - KeePass and LastPass integration.
- **Complaints** (forum posts may predate 2025):
  - "Not responding" with about 4,400 objects ([forum](https://community.royalapps.com/t/royalts-not-responding/911)).
  - 2.3 GB of RAM and about 5 s to switch sessions, which staff linked to GDI rendering ([forum](https://community.royalapps.com/t/very-slow-laggy-after-some-time/1319)).
  - Slowdowns caused by custom icons ([forum](https://community.royalapps.com/t/significant-document-speed-differences-between-v6-v7-icons-appear-to-be-the-key/1919)).
  - Problems resolving credentials for dynamic folders.
- **Performance:** anecdotes only.

#### Devolutions Remote Desktop Manager
- **Platforms:** Win, mac, Linux, mobile.
- **License:** free single-user edition; Team subscription.
- **Better than MobaXterm:**
  - 150+ entry types and 200+ integrations, including the major password managers.
  - RBAC.
  - Activity and audit logs that include password views.
  - PAM: credential injection so users never see the secret, approvals.
  - An encrypted offline cache.
  - **Enterprise deployment:**
    - MSI via GPO ([KB](https://docs.devolutions.net/rdm/knowledge-base/how-to-articles/deploy-or-update-remote-desktop-manager-through-gpos.md)).
    - A custom installer with a preset data source.
    - PowerShell cmdlets ([gallery](https://www.powershellgallery.com/packages/devolutions.powershell/2026.3.2)).
  - Self-hosted server or zero-knowledge cloud.
  - SOC 2 and ISO 27001.
- **Complaints:**
  - Chronic slow startup, 1–2 minutes in one report ([forum](https://forum.devolutions.net/topics/52713/extreamely-slow-startup), [forum](https://forum.devolutions.net/topics/51868/rdm-client-always-slow-to-start)). The vendor's own startup-tuning KB names JIT compilation, a news fetch at launch and antivirus ([KB](https://docs.devolutions.net/rdm/kb/troubleshooting-articles/startup-performance/)).
  - Requests for a modern UI.
  - Complexity and price (review sites not reachable; seen in snippets only).
- **Performance:** startup anecdotes, plus the vendor's own tuning KB.

#### mRemoteNG
- **Platforms:** Windows.
- **License:** GPL, free.
- **Better than MobaXterm:**
  - Free with no caps.
  - Folder inheritance.
  - SQL Server as a shared backend.
  - External-tools framework.
- **Complaints:**
  - No stable release since 2019; an employer reportedly banned it ([#2474](https://github.com/mRemoteNG/mRemoteNG/issues/2474)).
  - No RDP proxy support (#420).
  - RDP multi-monitor problems (#192).
  - Bundled PuTTY.
  - About 836 open issues.
- **Security:**
  - CVE-2023-30367: the configuration is decrypted into memory as plaintext, and a public dumping tool exists ([NVD](https://nvd.nist.gov/vuln/detail/CVE-2023-30367)).
  - Passwords are decryptable with the default key unless a custom one is set ([advisory](https://www.secuvera.de/advisories/secuvera-SA-2023-01.txt)).
  - Recent nightlies fix SQL injection, command injection, XXE and path traversal ([releases](https://github.com/mRemoteNG/mRemoteNG/releases)).

#### Remmina
- **Platforms:** Linux (GTK).
- **License:** GPL.
- **Better than MobaXterm:**
  - Native Linux client for RDP, VNC, SPICE, SSH and X2Go.
  - Secrets in libsecret (GNOME Keyring or KWallet).
  - Packaged by every distribution.
- **Complaints** (mostly **Wayland**):
  - Clipboard sync ([Arch](https://bugs.archlinux.org/task/76249)).
  - Multi-monitor ([GitLab #3403](https://gitlab.com/Remmina/Remmina/-/issues/3403)).
  - Black screens.
  - Crash when closing a session that used the SSH tunnel (fixed in 1.4.44).
  - Without a keyring, passwords fall back to the profile files ([Arch](https://bugs.archlinux.org/task/58018)).
- **Note:** reliable RDP on Wayland is an open gap. It matters for PROTO-003 on Linux.

#### Microsoft Windows App
- **Platforms:** everywhere except Linux.
- **License:** free.
- **Better than MobaXterm:**
  - Best RDP/AVD fidelity: RDP Multipath, Teams optimisation, multi-monitor, dynamic resolution, device redirection.
  - Protection against keyloggers for keyboard input.
  - Intune Settings Catalog and MAM ([overview](https://learn.microsoft.com/en-us/windows-app/overview), [Intune](https://learn.microsoft.com/en-us/intune/whats-new/)).
- **Complaints:**
  - Fewer resolution and window options than the old client.
  - Wrong-credential bug with multiple accounts ([Tech Community](https://techcommunity.microsoft.com/t5/windows-it-pro-blog/windows-app-updates-reliability-productivity-and-security/ba-p/4494681)).
  - A name that is hard to search for ([Windows Central](https://www.windowscentral.com/microsoft/windows/the-transition-to-windows-app-is-complete-good-luck-searching-for-that-name-on-google)).
  - Early crashes ([The Register](https://www.theregister.com/2025/03/11/microsoft_remote_desktop_support/)).
  - No SSH, no session tree, no Linux.

#### Ásbrú Connection Manager
- **Platforms:** Linux.
- **License:** GPL-3.0; Perl/GTK.
- **Better than MobaXterm:**
  - Cluster broadcast.
  - Expect-style conditional sends and chained hops.
  - Pre-, mid- and post-connection local commands.
  - KeePassXC lookups, including for jump and proxy hosts ([README](https://github.com/asbru-cm/asbru-cm/blob/master/README.md)).
- **Complaints:**
  - "Is this repo dead?" thread ([#1182](https://github.com/asbru-cm/asbru-cm/issues/1182)).
  - Proxy credentials visible in the process list (#642).
  - Agent forwarding broken (#519).

#### Xshell 8 (NetSarang)
- **Platforms:** Windows.
- **License:** perpetual; free for home/school.
- **Better than MobaXterm:**
  - **Compose pane** for drafting multi-line input.
  - Quick-command buttons.
  - Highlight rules plus **triggers**.
  - Authentication profiles shared by many sessions.
  - Several tab groups per window.
  - Script recorder.
- **Complaints:** Windows only; the free licence excludes commercial use.
- **Security:** in 2017 the signed builds shipped the ShadowPad backdoor, CVE-2017-20203 ([Securelist](https://securelist.com/shadowpad-in-corporate-networks/81432/)). It remains a lasting procurement lesson about supply-chain trust.

### 3.2 Terminal emulators

#### iTerm2
- **Platforms:** macOS.
- **License:** GPL-2.0.
- **Better than MobaXterm:**
  - **Triggers** (regex on output fires actions).
  - **tmux `-CC` control mode**: tmux windows become native tabs and splits.
  - Shell-integration marks.
  - Instant Replay.
  - Password manager with 1Password, LastPass and KeePassXC backends ([news](https://iterm2.com/news.html)).
  - Python API.
  - 3.7 (about Sep 2026) adds tab groups, session notes and a session archive ([AlternativeTo](https://alternativeto.net/news/2026/9/iterm2-3-7-released-with-ios-companion-app-claude-code-integration-tab-groups-and-more/)).
- **Complaints:**
  - Idle CPU. A GitLab issue reports about 40 % CPU while idle ([#8868](https://gitlab.com/gnachman/iterm2/-/issues/8868)).
  - High CPU after heavy scrollback in 3.5.
  - Backlash over built-in AI in 3.5, which was later moved into an optional plugin ([GitLab #11470](https://gitlab.com/gnachman/iterm2/-/issues/11470), [HN](https://news.ycombinator.com/item?id=40434091), [plugin](https://iterm2.com/ai-plugin.html)).
- **Performance [3P]:**
  - Dan Luu (2017, camera, 2014 MacBook Pro): **44 ms median**, the worst in his macOS table; Terminal.app was 6 ms ([danluu.com](https://danluu.com/term-latency/)).
  - No modern measurement found.
- **Accessibility:** works with VoiceOver, per user reports ([iAccessibility](https://iaccessibility.net/?p=382)). Terminal.app is the documented baseline.

#### Windows Terminal
- **Platforms:** Windows.
- **License:** MIT.
- **Better than MobaXterm:**
  - JSON profiles plus drop-in **fragment extensions** ([1.24 notes](https://devblogs.microsoft.com/commandline/windows-terminal-preview-1-24-release/)).
  - A full Settings UI with **settings search and an action editor** in 1.25 ([1.25 notes](https://devblogs.microsoft.com/commandline/windows-terminal-preview-1-25-release/)).
  - Quake-style global summon.
  - `wt.exe` command-line layouts.
  - **Mark mode** for keyboard selection.
  - SSH profile auto-generation.
  - Kitty keyboard protocol and synchronized output (mode 2026) in 1.25.
- **Complaints:**
  - Tab tear-out bugs (#14900, #14957).
  - Sessions lost after moving tabs between windows.
  - Slow start, often caused by the shell profile rather than WT.
- **Performance:**
  - **[3P]** Chad Austin (2024, 240 Hz camera, Windows): WT 66.7 ms vs conhost and mintty 33.3 ms. His follow-up says WT 1.19 roughly halved latency ([chadaustin.me](https://chadaustin.me/2024/02/windows-terminal-latency/)).
  - **[vendor]** AtlasEngine is the default renderer ([1.21 notes](https://devblogs.microsoft.com/commandline/windows-terminal-preview-1-21-release/)).
- **Accessibility:** **best documented of any terminal.**
  - A UIA text provider shared with conhost.
  - UIA notifications that carry the new output text.
  - A published gap analysis and a proposed VT sequence for screen-reader control ([a11y doc](https://github.com/microsoft/terminal/blob/main/doc/terminal-a11y-2023.md), [#13666](https://github.com/microsoft/terminal/issues/13666)).
  - Known gaps: NVDA hangs on event floods; search result counts are not announced.

#### Ghostty
- **Platforms:** macOS, Linux. No Windows GUI planned; libghostty builds for Windows ([1.4 notes](https://ghostty.org/docs/install/release-notes/1-4-0)).
- **License:** MIT.
- **Better than MobaXterm:**
  - Native UI per OS (AppKit, GTK4) on a shared core.
  - **libghostty-vt**, an embeddable core.
  - Quick terminal.
  - Scrollback search on a thread that exits when search closes, so it costs nothing while idle ([1.3 notes](https://ghostty.org/docs/install/release-notes/1-3-0)).
  - **Idle scrollback compression** [vendor: 70–90 % less resident memory].
  - The esctest conformance suite in CI.
  - Kitty graphics and clipboard protocols.
  - `+ssh` helper that installs terminfo on the remote host.
- **Complaints:**
  - SSH breakage from the custom `TERM` ([terminfo docs](https://ghostty.org/docs/help/terminfo)).
  - The automatic terminfo install fails on hosts without `tic` ([vninja 2026](https://vninja.net/2026/07/19/ghostty-ssh-terminfo-whats-actually-fixed/)).
  - The install repeats on IPv6 connections ([#9251](https://github.com/ghostty-org/ghostty/issues/9251)).
  - No Windows.
- **Performance [vendor, M4 Max, 1.4]:**
  - PTY throughput +25–55 %.
  - ASCII parsing from 128 to 725 MB/s.
  - `cat` of 150 MB from 1.5 s to 0.57 s.
  - GPU memory for 21 tabs from about 385 MiB to 18 MiB.
  - No credible third-party latency study found. A 2026 dev.to "camera test" was rejected because its details contradict each other.
- **Accessibility:**
  - VoiceOver work is still a draft PR ([#10992](https://github.com/ghostty-org/ghostty/pull/10992)).
  - The maintainer warned that change notifications could be CPU-heavy.
  - Nothing for Linux AT-SPI.

#### kitty
- **Platforms:** macOS, Linux.
- **License:** GPL-3.0.
- **Better than MobaXterm:**
  - **Keyboard protocol**, now adopted by most modern terminals ([docs](https://sw.kovidgoyal.net/kitty/keyboard-protocol/), [survey](https://blog.fsck.com/agent-blog/2026/02/26/terminal-keyboard-protocol/)).
  - Graphics protocol.
  - **Remote control** over the TTY or a socket, with per-action password ACLs, an allow-hook and JSON introspection ([remote control](https://sw.kovidgoyal.net/kitty/remote-control/)).
  - Kittens: ssh (copies terminfo), diff, broadcast.
  - Exposed latency knobs.
- **Complaints:**
  - "unknown terminal type" over SSH ([Arch wiki](https://wiki.archlinux.org/title/Kitty)).
  - Maintainer tone ([blog](https://gavinhoward.com/2022/02/goodbye-kitty)).
  - No Windows.
- **Performance:**
  - **[vendor]** parser throughput: kitty 134.6 MB/s vs Alacritty 54.1 and WezTerm 48.5 ([performance](https://sw.kovidgoyal.net/kitty/performance/)).
  - **[3P]** beuke.org (Typometer, 2024): 23.8 ms default, **10.7 ms tuned** ([beuke.org](https://beuke.org/terminal-latency/)).
  - The defaults matter as much as the renderer.
- **Accessibility:** none found.

#### WezTerm
- **Platforms:** Win, mac, Linux, BSD.
- **License:** MIT.
- **Better than MobaXterm:**
  - Lua configuration and event hooks.
  - **Multiplexer domains**, including SSH and WSL domains with persistent remote mux.
  - `wezterm cli` for scripting.
  - Real parity across three OSes from one codebase.
- **Complaints:**
  - Stable release from Feb 2024. A project member said in June 2026 that the project had been effectively on hold ([#7825](https://github.com/wezterm/wezterm/issues/7825)).
  - Laggy SSH/tmux interaction ([#5370](https://github.com/wez/wezterm/issues/5370)).
  - CPU spikes on mouse-over and heavy output (#5366, #5357).
  - SSH-domain deadlock when the remote `.bashrc` prints output ([#1860](https://github.com/wez/wezterm/issues/1860)).
- **Performance [3P]:**
  - beuke.org: 26.1 ms average, with the highest jitter in that set.
  - Chad Austin (Windows): 62.5–66.7 ms.

#### Alacritty
- **Platforms:** Win, mac, Linux, BSD.
- **License:** Apache-2.0/MIT.
- **Better than MobaXterm:**
  - Minimal and fast.
  - Maintains **vtebench**.
  - The reusable `alacritty_terminal` crate, used by Zed and the starting point for Warp.
  - Vi mode, regex hints, IPC via `alacritty msg`.
- **Complaints:**
  - Tabs, splits and ligatures refused by design (#3129, [#50](https://github.com/alacritty/alacritty/issues/50)).
  - No screen reader support: one compositor's docs tell screen-reader users to switch terminals ([niri](https://niri-wm.github.io/niri/Accessibility.html)).
- **Performance [3P]:**
  - beuke.org 2024: **6.9 ms**, best among the modern GPU terminals.
  - LWN/Beaupré 2018: 15.1 ms, about 30 MB RSS ([LWN](https://lwn.net/Articles/751763/), [anarc.at](https://anarc.at/blog/2018-05-04-terminal-emulators-2/)).
  - Dan Luu 2017: 31 ms.
  - Chad Austin (Windows): 62.5 ms.

#### Zed's integrated terminal
- **Platforms:** Win, mac, Linux.
- **License:** free; GPL/AGPL editor.
- **Approach:** `alacritty_terminal` core inside the GPUI GPU UI ([Cargo.toml](https://raw.githubusercontent.com/zed-industries/zed/main/crates/terminal/Cargo.toml)). This is architecturally the closest to us. An RFC proposes terminal sessions that persist across restarts ([#50584](https://github.com/zed-industries/zed/discussions/50584)).
- **Complaints:**
  - Typing lag compared with standalone Alacritty ([#18263](https://github.com/zed-industries/zed/issues/18263)).
  - TUI redraw glitches on Windows ([#52184](https://github.com/zed-industries/zed/issues/52184)).
- **Lesson:** a fast core does not guarantee fast embedding. The lag is in the integration layer.
- **Performance:** no measurement found.
- **Accessibility:** unverified.

#### Warp
- **Platforms:** Win, mac, Linux.
- **License:** client AGPL-3.0 since Apr 2026; the cloud agent stays proprietary ([blog](https://www.warp.dev/blog/warp-is-now-open-source)).
- **Better than MobaXterm:**
  - **Blocks**: each command and its output as one unit.
  - An IDE-like input editor.
  - Command palette.
  - A **network log** that shows the app's own outbound traffic.
- **Complaints:**
  - Mandatory login until Nov 2024 ([blog](https://www.warp.dev/blog/lifting-login-requirement)).
  - Telemetry on by default, with 2026 claims (unverified) that it re-enables itself ([HN](https://news.ycombinator.com/item?id=47945823)).
  - Memory leaks into the multi-GB range ([#7520](https://github.com/warpdotdev/Warp/issues/7520), [#8934](https://github.com/warpdotdev/Warp/issues/8934)).
  - Upsell nags.
  - AI-first direction.
- **Performance:** only a vendor comparison page. No third-party measurement.
- **Accessibility:** VoiceOver only, through Warp's own announcements; no NVDA or Orca ([docs](https://docs.warp.dev/terminal/more-features/accessibility/)).

#### Wave Terminal
- **Platforms:** Win, mac, Linux.
- **License:** Apache-2.0; no account.
- **Better than MobaXterm:**
  - A tiled block layout that mixes terminals, a file browser, previews and web widgets.
  - **Remote file preview and editing over SSH** via the `wsh` helper ([README](https://raw.githubusercontent.com/wavetermdev/waveterm/HEAD/README.md)).
  - This is the closest "workstation" UX among the terminals.
- **Complaints:**
  - Electron weight, 400–800 MB in one review [anecdote] ([review](https://moltamp-site.pages.dev/blog/wave-terminal-review-2026)).
  - Telemetry on by default ([docs](https://docs.waveterm.dev/telemetry)).
  - An RPC memory leak, since fixed.
- **Performance and accessibility:** none found.

#### Others
- **Rio:** Rust + WebGPU, pre-1.0. Not a category leader.
- **foot:** supports the kitty keyboard protocol.
- **GNOME Terminal / VTE:** the de facto Linux accessibility choice with Orca. GTK4 accessibility is still in progress ([VTE #2753](https://gitlab.gnome.org/GNOME/vte/-/issues/2753)).
- **Konsole:** Orca does not read output in real time ([KDE 495102](https://bugs.kde.org/show_bug.cgi?id=495102)).

### 3.3 SSH-centric clients

#### Tabby
- **Platforms:** Win, mac, Linux, web.
- **License:** MIT.
- **Better than MobaXterm:**
  - A truly cross-platform app.
  - Strong **serial**: hex input and output, auto-reconnect.
  - Jump chains, forwarding, login scripts.
  - Encrypted vault, or the OS keychain via keytar.
  - Plugins installed from inside Settings.
  - Zmodem ([repo](https://github.com/Eugeny/tabby), [HN](https://news.ycombinator.com/item?id=45272692)).
- **Complaints:**
  - **Memory leaks**: one report of about 27 GB tied to port-forward tabs ([#10777](https://github.com/Eugeny/tabby/issues/10777)); 33 issues match "memory usage".
  - Renderer stuck at about 130 % CPU while idle (#11972).
  - Startup of about 3 s and freezes on large output (HN).
  - Slow SFTP (#8972).
  - Google Analytics on by default (HN).
  - About 2.6k open issues.
  - It depends on keytar, which is archived upstream.
- **Performance:** no neutral measurement found.

#### WindTerm
- **Platforms:** Win, mac, Linux.
- **License:** free; partly open source.
- **Better than MobaXterm:**
  - Very fast C++/Qt rendering.
  - Session and layout restore.
  - Sync Input.
  - Serial, Telnet, raw TCP and X/Y/Zmodem.
  - Integrated SFTP.
  - tmux integration.
- **Complaints:**
  - "Abandoned" thread with 81 comments ([#1596](https://github.com/kingToolbox/WindTerm/issues/1596)); the post itself was an April Fools' joke of 1 April 2023 that says WindTerm will not be easily abandoned, but the comments show users fear it (corrected 2026-12-01).
  - No release after 2.7.0 (2025-03-11).
  - The promised scripting has not arrived.
  - **Post-login commands such as enable passwords are stored in plaintext** ([#3579](https://github.com/kingToolbox/WindTerm/issues/3579)).
  - Confusion around master-password unlock ([#1445](https://github.com/kingToolbox/WindTerm/discussions/1445)).
- **Performance [vendor]:**
  - SSH `cat` of a 97.6 MB file: 41.8 MB/s vs PuTTY 4.8 MB/s.
  - SFTP with a 5 GB file: about 216 MB/s vs FileZilla about 161 and WinSCP about 64.
  - 1.2M lines of scrollback: 1.3 s and 50 MB, vs PuTTY 9.8 s and 555 MB, and WT 6.8 s ([vendor benchmark](https://kingtoolbox.github.io/2023/11/15/benchmark-terminal), [README](https://github.com/kingToolbox/WindTerm)).
  - All vendor-published, partly on 2020 builds.

#### Electerm
- **Platforms:** Win, mac, Linux, mobile.
- **License:** MIT.
- **Better than MobaXterm:**
  - SSH, SFTP, FTP, Telnet, serial, RDP, VNC and Spice in one cross-platform app.
  - Bookmark sync to a gist, WebDAV or a custom server.
  - Batch input.
  - Quick commands and triggers.
  - Zmodem and trzsz.
- **Complaints:**
  - Many in-band transfer bugs (#2976, #1937, #4258).
  - Reconnect errors.
  - Slow tab switching.
  - Leak with auto-reconnect (#4284).
  - Child-process explosion through jump servers (#4342) ([issues](https://github.com/electerm/electerm/issues)).
- **Security:** **CVE-2026-45787**: sync encryption used AES-192-CBC with a zero IV, a constant salt and no MAC ([OSV](https://osv.dev/vulnerability/CVE-2026-45787)).

#### PuTTY 0.85 and KiTTY
- **PuTTY** (MIT, Windows binaries):
  - **Strengths:**
    - Ubiquitous and auditable.
    - `plink`, `pscp`, `psftp` and Pageant are the de facto scripting toolset.
    - Tiny idle footprint.
    - Reasonable NVDA usability, per a blind developer's account ([blog](https://mltony.github.io/2022/09/11/Working-with-Linux.html)).
  - **Complaints:**
    - No tabs, which spawned a family of wrappers.
    - Dated settings tree.
    - Sessions stored in the registry.
    - No macros.
  - **Security:**
    - **CVE-2024-31497**: biased P-521 nonces allow key recovery; affected 0.68–0.80 ([oss-security](https://openwall.com/lists/oss-security/2024/04/15/6)).
    - It also hit WinSCP, FileZilla and other tools that embed PuTTY code. Shared SSH code spreads its bugs to every embedder.
- **KiTTY** (Windows):
  - **Strengths:** session filter, auto-login scripts, duplicate session, portable mode ([repo](https://github.com/cyd01/KiTTY)).
  - **Weakness:** based on PuTTY 0.76, so it lags upstream security fixes.

#### Bitvise SSH Client
- **Platforms:** Windows.
- **License:** free for all use, closed source.
- **Better than MobaXterm** ([product](https://bitvise.com/tunnelier)):
  - Strong SFTP: resume, mirroring, a mounted SFTP drive.
  - **CLI suite**: `sftpc`, `sexec`, `stermc`, `stnlc`, and `BvSshCtrl` to drive the GUI.
  - Kerberos/GSSAPI single sign-on.
  - One-click RDP forwarding.
  - Host-key synchronisation.
- **Complaints:** Windows only; basic terminal.

#### Solar-PuTTY
- **Platforms:** Windows.
- **License:** free, closed.
- **Status:** appears unmaintained.
- **Security:** a public tool decrypts saved credentials ([SolarPuttyDecrypt write-up](https://hackmd.io/@tahaafarooq/cracking-solar-putty)).

#### Muon / Snowflake
- **Platforms:** Java, cross-platform.
- **License:** GPL-3.0.
- **Strengths:** sysadmin "server panels" beside SFTP: remote editor, large-log viewer, process manager, disk analyzer.
- **Weaknesses:** low activity; needs a Java runtime ([fork](https://github.com/devlinx9/muon-ssh)).

#### XPipe
- **Platforms:** Win, mac, Linux.
- **License:** open core.
- **Better than MobaXterm:**
  - **Drives existing tools**: your terminal, your `~/.ssh/config`, your agent.
  - Docker, Podman, LXD, Kubernetes, Proxmox and Hyper-V as first-class targets.
  - **Secrets fetched at runtime** from 1Password, Bitwarden, KeePassXC or a custom command ([docs](https://docs.xpipe.io/guide/password-manager)).
  - Vault synced over your own git repository.
  - An MCP server.
- **Complaints:**
  - 3–4 GB of memory in v15.4, reduced to under about 800 MB by v15.6 ([#481](https://github.com/xpipe-io/xpipe/issues/481)).
  - The free tier's caps.
  - "Not fully free software" debates.

#### Other open-source projects
- **OxideTerm** ([repo](https://github.com/AnalyseDeCircuit/oxideterm)): Rust + GPUI, GPL-3.0, active on 2026-11-26.
  - SSH, Mosh, Telnet, serial, RDP, VNC, SFTP and FTP.
  - OS keychain, secrets zeroized in memory.
  - **[vendor]** idle memory about 81 MB on macOS and about 24 MB on Windows.
  - Watch it, especially for name, positioning and benchmark comparisons.
- **Termix** and **Nexterm**: self-hosted web or team-server models with OIDC, TOTP and organisations ([Termix](https://github.com/Termix-SSH/Termix), [Nexterm](https://github.com/gnmyt/Nexterm)). Not local workstations.

### 3.4 File-transfer clients

#### WinSCP 6.7.1
- **Platforms:** Windows.
- **License:** GPL, free.
- **Better than MobaXterm:**
  - **`.filepart` temp-name upload with resume**, on by default above 100 KB. It is skipped when the target belongs to another user, because the rename would lose the owner ([resume](https://winscp.net/eng/docs/resume)).
  - **Edit in an external editor, upload on save**, with an optional check that the remote timestamp has not changed ([task_edit](https://winscp.net/eng/docs/task_edit)).
  - Keep Remote Directory up to Date ([doc](https://winscp.net/eng/docs/task_keep_up_to_date)).
  - **Generate Session URL/Code**: URL with the host-key fingerprint, script, batch file, PowerShell or C# ([doc](https://winscp.net/eng/docs/ui_generateurl)).
  - Checksum command, plus a published local-vs-remote hash example.
  - `/ini=nul` isolated mode for automation.
  - Admin restrictions, including banning password saving ([config](https://winscp.net/eng/docs/config), [credentials](https://winscp.net/eng/docs/security_credentials)).
  - A host-key mismatch aborts before any credentials are sent ([host key](https://winscp.net/eng/docs/ssh_verifying_the_host_key)).
  - States it supports screen readers ([requirements](https://winscp.net/eng/docs/requirements)); no VPAT yet ([tracker 2314](https://winscp.net/tracker/2314)).
- **Complaints:**
  - Windows only; Mac users keep asking for an equivalent, including an accessible one ([AppleVis](https://www.applevis.com/forum/macos-mac-apps/there-accessible-mac-equivalent-winscp)).
  - Slower than FileZilla on many small files [anecdote: 1,508 files took 59 s vs 2 min 38 s] ([forum](https://winscp.net/forum/viewtopic.php?p=115488)).
  - Dated UI.
- **Performance:**
  - **[vendor FAQ]** Encryption runs on a single core; one connection by default; 32 × 32 KB requests in flight by default, which it says can be too small on high bandwidth-delay links ([faq_slow](https://winscp.net/eng/docs/faq_slow)).
  - **[3P anecdote]** FTP over TLS 1.3 on a 1 Gb LAN: 23–27 MB/s vs FileZilla 42–55 MB/s ([forum](https://winscp.net/forum/viewtopic.php?p=100878)).

#### Cyberduck 9.5 / Mountain Duck
- **Platforms:** mac, Win.
- **License:** GPL, donationware.
- **Better than MobaXterm:**
  - Many backends: S3, Azure, B2, WebDAV, Drive, Dropbox and more ([protocols](https://docs.cyberduck.io/protocols/)).
  - Cryptomator vaults on any backend.
  - **Edit-on-save with a version history**: up to 5 previous versions kept in a hidden folder, restorable ([edit](https://docs.cyberduck.io/cyberduck/edit/)).
  - Optional temp-name upload ([upload](https://docs.cyberduck.io/cyberduck/upload/)).
  - **`duck` CLI** with sync, `--parallel` and package-manager distribution ([CLI](https://docs.duck.sh/cli/)).
- **Complaints:**
  - SFTP much slower than the `sftp` command; a ticket open since 2006 ([trac #185](https://lists.cyberduck.io/pipermail/cyberduck-trac/2010-November/015434.html), [#10702](https://lists.cyberduck.io/pipermail/cyberduck-trac/2019-May/041167.html)).
  - About 1 GB of RAM ([G2](https://www.g2.com/products/Cyberduck/reviews)).
  - Single pane only.
  - On Linux the CLI stores credentials in plaintext.
- **Security:**
  - CVE-2025-41255: untrusted certificates installed into the Windows store ([SBA](https://www.sba-research.org/2025/06/25/sba-security-advisory-cyberduck-and-mountain-duck-improper-certificate-store-handling-cve-2025-41255/)).
  - CVE-2025-41256: certificate pinning used SHA-1 fingerprints.
  - No checksum verification for SFTP, per a 2016 ticket; no evidence this changed.

#### FileZilla 3.70
- **Platforms:** Win, mac, Linux.
- **License:** GPL; Pro is a subscription.
- **Better than MobaXterm:**
  - Persistent queue with a concurrency limit (1–10) and separate upload and download speed limits.
  - **Directory comparison plus synchronized browsing** ([wiki](https://wiki.filezilla-project.org/Other_Features)).
  - Per-site SFTP compatibility flags.
  - A new in-house SSH library (fzssh) in 2026 ([Neowin](https://www.neowin.net/software/filezilla-3706/)).
- **Complaints:**
  - **Passwords in plaintext XML for about 10 years**; the master password (2017) is opt-in ([gHacks](https://www.ghacks.net/2017/05/26/filezilla-integrates-master-password-support/)).
  - **Bundled offers in the default Windows installer**, which led some organisations to ban it ([BornCity](https://borncity.com/blog/2018/06/26/achtung-filezilla-installer-verteilt-adware-bloatware/), [MalwareTips](https://malwaretips.com/threads/filezillas-use-of-bundled-offers-sparks-outrage-from-users-security-professionals-advise-against-using-filezilla.84689/)).
  - NVDA problems: queue items read as just "list item", a crash with NVDA running ([trac #12368](https://trac.filezilla-project.org/ticket/12368), [#12949](https://trac.filezilla-project.org/ticket/12949)).
  - List views inaccessible on Linux.
- **Performance [3P anecdote]:** at 16 ms ping, FileZilla beat rclone because it keeps several reads in flight on one file ([rclone forum](https://forum.rclone.org/t/sftp-80-slower-on-16ms-ping/5288)).
- **Security:** CVE-2024-31497, inherited through the embedded PuTTY code.

#### Transmit 5 and ForkLift 4 (macOS)
- **Transmit:** the polish leader; encrypted sync of saved sites; many cloud backends ([FAQ](https://help.panic.com/transmit/transmit5/purchase-faq/)).
- **ForkLift:** dual pane with one- or two-way sync that detects new, changed and deleted items, plus sync browsing ([versions](https://binarynights.com/versionhistory)).
- **Performance:** no numbers found for either.

#### Termius (SFTP side)
- Drag and drop between panes ([docs](https://docs.termius.com/organize-and-connect-to-hosts/managing-files-with-sftp)).
- No documented resume, checksum, sync or temp-name upload.

### 3.5 SFTP throughput physics (applies to SFTP-001)
- SFTP throughput is roughly bytes in flight divided by RTT.
- **[3P]** OpenSSH `sftp` defaults to about 16 outstanding requests (about 512 KiB in flight) ([PSC slides](https://www.psc.edu/wp-content/uploads/2020/12/MG08-rapier-bennett.pdf)).
- **[vendor]** WinSCP defaults to 32 × 32 KB ([faq_slow](https://winscp.net/eng/docs/faq_slow)).
- **[3P]** ESnet: stock scp/sftp is limited by window and buffer to about 32 Mbps on its long path, vs 4.5 Gbps for HPN-SSH; tuning `-R`/`-B` gained at most 20 % ([ESnet](https://fasterdata.es.net/data-transfer-tools/hpn-ssh/)).
- **[3P]** libssh2 pipelining gave an 8× upload speed-up on high-latency links ([Stenberg](https://daniel.haxx.se/blog/2010/12/08)).

**Implication:** adaptive pipelining of several MB in flight, plus parallel files, wins by default. It must be benchmarked against OpenSSH `sftp`, WinSCP and FileZilla on emulated 0, 20, 80 and 200 ms RTT links (PERFORMANCE_BUDGET).

### 3.6 Third-party terminal latency studies

| Study | Method | Key results |
|---|---|---|
| [Dan Luu 2017](https://danluu.com/term-latency/) | Camera, macOS, 10k presses | Terminal.app 6 ms median · Alacritty 31 · iTerm2 44. Tail latency dominates; throughput is not latency |
| [LWN / Beaupré 2018](https://lwn.net/Articles/751763/) | Typometer, X11 | xterm 1.7 · Konsole 13.4 · Alacritty 15.1 · GNOME Terminal 27.1 ms. GNOME/Mutter at least doubled latency |
| [beuke.org 2024](https://beuke.org/terminal-latency/) | Typometer, Arch/Xorg | xterm 5.3 · Alacritty 6.9 · kitty 23.8 (10.7 tuned) · WezTerm 26.1 · GNOME Terminal 30.2 ms |
| [Chad Austin 2024](https://chadaustin.me/2024/02/windows-terminal-latency/) | 240 Hz camera, Windows | conhost/mintty 33.3 · WT, WezTerm, Alacritty 62.5–66.7 ms. WT 1.19 later about halved |
| [bxt.rs 2024](https://bxt.rs/blog/just-how-much-faster-are-the-gnome-46-terminals/) | Hardware light sensor | VTE (GNOME 46) roughly level with Alacritty |

**Lessons:**
- A GPU renderer does not by itself mean low latency.
- Defaults and frame-pacing decide the result.
- The compositor adds its own latency.
- No neutral study covers Ghostty, Warp, Wave, Zed or any SSH client.

Our budget's "within +2 ms of the fastest reference terminal" therefore needs our *own* rig (PERFORMANCE_BUDGET), and publishing its results is itself a differentiator.

---

## 4. Best-in-class by category

| Category | Leader(s) | What they do best | What we take from it |
|---|---|---|---|
| Terminal experience | **iTerm2**; Ghostty for "native + fast" | Triggers, tmux `-CC`, marks, password manager, Python API; per-OS native chrome on a shared core | TERM-010 marks (already planned), triggers (NEW), tmux integration (NEW) |
| SSH workflow | **XPipe** (integration), **SecureCRT** (depth), Tabby (free all-in-one) | Reuses `~/.ssh/config`, agents and secret managers; credential sets, multi-session edit | Named credential profiles, secret providers (NEW); SSH-011/SSH-005 already planned |
| SFTP | **WinSCP**; Transmit/ForkLift for Mac polish | `.filepart` resume, edit-on-save with remote check, sync, generated scripts | Already in XFER-002 and SFTP-006; add sync with preview and edit version history (NEW) |
| Remote desktop integration | **Windows App** (fidelity); **RDM / Royal** (mixed RDP+SSH tree) | Multipath, dynamic resolution, multi-monitor; RDP beside SSH with shared credentials | PROTO-003 acceptance criteria; Linux/Wayland is the open gap |
| Session management | **SecureCRT** (thousands of sessions, credential sets, bulk edit); **RDM** (breadth) | Hierarchical DB, filter, multi-edit, credential references | SESS-001/002 cover it; credential profiles are the gap |
| Workspace organization | **Royal TS** (documents, dynamic folders); Wave (mixed tiles) | Shareable documents without secrets, inventory from script | SESS-003 linked folders already match; dynamic folders (NEW, P2) |
| Security model | **RDM + Devolutions Server** (RBAC, PAM, audit); **Termius** (cleanest E2E sharing design) | Credential injection, audit of password views, zero-knowledge sync | Local audit log (NEW); OS keychain everywhere (VAULT-001); no team-secret files (UI_SPEC §7) |
| Performance | **Ghostty** (throughput, idle-aware design); **Alacritty** (measured latency); WindTerm (vendor numbers for SSH/SFTP) | Search thread that exits, idle scrollback compression, vtebench | TERM-005/006 already match; publish neutral benchmarks (NEW) |
| Cross-platform implementation | **WezTerm** (real 3-OS parity); Ghostty's shared core + native UI is the better-liked architecture | One core, platform polish | Our "Rust core + stateless renderers" (UI_SPEC §2) matches; deliver Windows, which Ghostty won't |
| Enterprise deployment | **RDM** (MSI/GPO, preset data source, SSO); **Windows App** (Intune catalog) | Preconfigured installs, central config | ENT-001 (P2) + POL-001 (P1). See blind spot B5 |
| Keyboard navigation | **Windows Terminal** (mark mode, palette, action editor, settings search); kitty (keyboard protocol); WinSCP (Commander keys) | Everything reachable without a mouse | APP-004, APP-007, APP-009 already planned; keyboard copy mode and hints (NEW) |
| Accessibility | **Windows Terminal** (UIA provider + notifications); VTE/GNOME Terminal on Linux; Terminal.app on macOS | Output read live, published gap analysis | TERM-013 + UI_SPEC §12. Model on WT's UIA approach |
| Automation | **SecureCRT** (Python API + recorder); **kitty** (remote control with ACLs); WinSCP (.NET + generated code); Bitvise (CLI suite) | Scriptable sessions, safe local API | AUTO-001, API-001; generated scripts (NEW) |
| Most common complaints | Electron/JVM clients (Tabby, Electerm, Termius, Wave, Warp, XPipe) | Memory leaks (port forwards, SFTP, reconnect), weak vaults, abandonment, freezes on big output, paywalls, telemetry on by default | Our budgets plus "free forever" already target these; add leak soak tests (see B7) |

---

## 5. Steal-worthy ideas

**Column key**
- **Our feature ID:**
  - An existing ID from `docs/features.toml` means the idea refines that feature's acceptance criteria.
  - "NEW: …" proposes a row for T1.5, numbered from 101 with the area prefix.
- **Conflicts with UI_SPEC?** "yes" means it cannot be adopted as competitors built it. The note says how it maps onto the spec, or why it is rejected.

| # | Idea | From | Why it matters | Our feature ID | Conflicts with UI_SPEC? |
|---|---|---|---|---|---|
| 1 | Named **credential profiles**. Sessions and folders reference a profile; one password rotation updates every session; renaming keeps the references | SecureCRT, Royal TS, Xshell | Network engineers rotate TACACS/RADIUS credentials every 30–90 days across hundreds of devices. MobaXterm has only per-session credentials | NEW: **VAULT-101** Named credential profiles (keychain-backed, referenced by sessions/folders, shown in session dialog) **P0** | no. Keychain references only, as §7 requires |
| 2 | **External secret providers** resolved at connect time (1Password, Bitwarden, KeePassXC CLIs, custom command with structured args) | XPipe, Royal TS, iTerm2, Ásbrú | Teams keep secrets in a vault already; no copy in our store; fewer secrets on disk | NEW: **VAULT-102** External secret providers (connect-time lookup, never cached to disk) **P1** | no. The auth broker (§3.6) still prompts once, in-pane |
| 3 | Credential **references** in shared session files, never secrets | Royal TS (documents shared without secrets) | Sharing session trees safely in git or a file share | SESS-003 (already planned) | no. Matches §7 exactly |
| 4 | **Dynamic inventory folders**: a read-only folder generated by a user-configured command or file (CMDB export, NetBox, Ansible inventory) | Royal TS Dynamic Folders, mRemoteNG SQL backend | Big shops' inventories live in a CMDB; hand-maintained trees drift | NEW: **SESS-101** Dynamic inventory folders (read-only, structured-args command or file, schema-validated, refresh on demand) **P2** | no. Fits §7 "linked folder, files are truth"; must not run on a timer (§10) |
| 5 | **Output triggers**: regex on output → highlight, notify, add a mark, or (opt-in) send text | iTerm2, Xshell, Electerm, Ásbrú (expect) | Alert when a long job finishes or a device prints `%LINK-3-UPDOWN`; reduces watching | NEW: **AUTO-101** Output triggers (highlight/notify/mark by default; "send text" is opt-in, never on PROD panes, never for credentials) **P1** | partly. §5 rejects a "dangerous command" interceptor, which this is not; auto-send must obey the §5 PROD defaults |
| 6 | **Script recorder** that produces an editable snippet | SecureCRT, Xshell | Turns a manual procedure into a macro without coding | AUTO-001 (already planned: "no credential recording") | no |
| 7 | **Compose box**: draft and edit multi-line input, then send it to the pane or to Run-on-N with a preview | Xshell compose pane, SecureCRT command window | Safely pasting long config into network gear; pairs with the paste guard | NEW: **AUTO-102** Compose box (opened explicitly, sends through paste guard / Run-on-N) **P1** | **yes (soft)**. §16 says "no input editor between the keyboard and the shell". Acceptable only as an explicitly opened tool tab or dock that is never in the keystroke path |
| 8 | **Button bar** of commands | SecureCRT, Xshell quick commands, MobaXterm macros | One-click repeated commands | AUTO-001 via the Snippets rail view, the box and the Leader layer | **yes**. §2 forbids a toolbar row and §3.7 allows only navigation and status as permanent chrome. Map to the Snippets sidebar view plus Leader keys; no bar |
| 9 | **Generate script/CLI/code** from a session or transfer, with the host-key fingerprint pinned and logging on | WinSCP "Generate Session URL/Code" | Bridges GUI to automation; pinned fingerprint prevents insecure scripts | NEW: **API-101** Generate CLI command / script from session or transfer (fingerprint pinned, no secrets embedded) **P1**; extends §15 "Copy as ssh command" (SESS-004) | no |
| 10 | Temp-name upload + resume, **preserving owner/group** (fall back with a warning when the rename would lose ownership) | WinSCP `.filepart` | Never leaves a half-written config file in place | XFER-002 (already planned; add the ownership case to acceptance) | no |
| 11 | **Local version history of remotely edited files** (last N saves, restore, diff) | Cyberduck `.duckversions` (we keep it *locally*, not on the remote) | Undo for a bad remote edit; evidence trail | NEW: **SFTP-101** Edit version history (local, bounded, encrypted at rest like scrollback spill) **P1** | no. Complements the §8 safe-save conditions |
| 12 | **Directory compare + synchronize with dry-run preview** (one-way/two-way, delete opt-in) and synchronized browsing | WinSCP, FileZilla, ForkLift | Deploying config trees and pulling logs; MobaXterm lacks proper sync | NEW: **SFTP-102** Compare & synchronize with preview (no deletes without explicit tick; PROD confirms host+path) **P1** | no. §5 confirmation rules apply |
| 13 | **Keep remote up to date** (watch local folder, sync on change) | WinSCP | Dev loop on a lab box | SFTP-102 (sub-mode, P2) | no. OS file events only, never polling (§7, §10) |
| 14 | Deep adaptive **pipelining** by default plus parallel files; publish throughput vs OpenSSH, WinSCP and FileZilla | FileZilla (multiple reads in flight), WinSCP FAQ, ESnet/HPN | SFTP speed is a top complaint (Cyberduck, Tabby, Termius) | SFTP-001 (already planned) + NEW **PERF-101** (row 30) | no |
| 15 | **tmux control-mode integration**: tmux windows and panes as native tabs and splits | iTerm2 `-CC` | SREs live in remote tmux; native scrollback, search and copy for tmux panes | NEW: **TERM-101** tmux control-mode integration **P2** | no, with a note. §4 currently says tmux contents are not tracked; control mode makes identity per tmux pane *known*, so the strip may show the tmux session |
| 16 | Opt-in **reattach to remote tmux/screen** on reconnect | WezTerm SSH mux domains, Zed RFC, WindTerm restore | Network drops and laptop sleep stop costing shell state | NEW: **SSH-101** Auto-reattach to a named remote tmux/screen session on reconnect (per session, off by default) **P1** | no. Never auto for PROD (§5 "no auto-reconnect") unless the user explicitly reconnects |
| 17 | Safe **TERM handling**: default `xterm-256color`; never install terminfo on remotes without explicit consent; per-host override | Lesson from Ghostty/kitty SSH breakage | Custom TERM values break SSH on network gear and old Unix | TERM-016 (already planned: acceptance gets a "no remote writes without consent" rule) | no |
| 18 | **Kitty keyboard protocol + synchronized output (mode 2026)** | kitty, adopted by WT 1.25, Ghostty, WezTerm, foot | Modern TUIs (neovim, helix) depend on them; synchronized output removes tearing | NEW: **TERM-102** Modern input/output protocols (kitty keyboard, DEC 2026 sync output, focus events) **P1** | no. The §6 keyboard model still decides which chords the app takes |
| 19 | **Inline images** (sixel / kitty graphics), bounded memory | kitty, Ghostty, WezTerm, iTerm2 | Plots and dashboards in SSH; rising TUI usage | NEW: **TERM-103** Inline image protocols with byte caps, off for PROD by default **P2** | no |
| 20 | **Keyboard copy mode** (vi-style selection) + **hints** (label and pick IPs, URLs, hashes, paths on screen) | Windows Terminal mark mode, Alacritty vi mode and hints, kitty hints | Copy an IP from output without a mouse; accessibility | NEW: **TERM-104** Keyboard copy mode and hints **P0** (an a11y/keyboard gate need) | no. Must not take Ctrl/Alt letters (§6); enter via Leader |
| 21 | Search on a thread that exits when search closes; **idle scrollback compression** | Ghostty | Idle = 0 % and RAM at 100 tabs | TERM-005, TERM-006 (already planned) | no |
| 22 | **VT conformance suites** (esctest, vttest) in CI | Ghostty | Correctness on legacy gear without regressions | TERM-018 (already planned; add conformance suites to acceptance) | no |
| 23 | **UIA text provider + output notifications** (Windows), AccessKit-style NSAccessibility/AT-SPI bridges; publish an a11y gap analysis | Windows Terminal | No GPU terminal does this on all OSes; it's both a gate (§12) and a differentiator | TERM-013 (already planned) | no. Supports §12; scope is still owner decision O-1 |
| 24 | **Quick terminal**: global summon hotkey, drop-down window | WT quake mode, Ghostty, iTerm2 hotkey window | Fast local shell and box access from anywhere | NEW: **APP-101** Quick terminal (opt-in global hotkey, local shells by default) **P1** | no. Identity strip rules (§4) still apply; must not steal focus on background events |
| 25 | **Settings search + action/keybinding editor**; drop-in config fragments | Windows Terminal 1.25 | Discoverability for migrants; packagers and admins can drop in profiles | APP-007, APP-009 (already planned); fragments = SESS-003 + ENT-001 | no |
| 26 | Auto-discovered **local profiles** (WSL distros, PowerShell 5/7, Git Bash, VS dev shells) and SSH profiles from `~/.ssh/config` | Windows Terminal | Zero-config first run | TERM-001, SSH-011 (already planned) | no |
| 27 | **Network activity log**: every outbound connection the app itself makes (update checks etc.) | Warp network log | Trust; makes offline mode checkable | APP-011 (already planned: "Where is my data?" page; add a live log) | no |
| 28 | **Local audit log** of app actions: connect, host-key decisions, transfers, policy loads, input-lock changes; tamper-evident; exportable | RDM activity logs, PAM audit | SOC/NOC compliance; feeds the incident timeline | NEW: **SAFE-101** Local audit log (append-only, hash-chained, no terminal content by default) **P1** | no. Same "loud failure" rule as logging (§8) |
| 29 | **Reproducible, signed builds + SBOM; never bundled offers** | Lessons from the Xshell ShadowPad compromise and FileZilla's bundled offers | Supply-chain trust is a procurement gate for our users | NEW: **REL-101** Reproducible builds, SBOM, signed artifacts, provenance attestations **P0** | no. Fits UPD-001 |
| 30 | **Publish neutral, reproducible benchmarks**: latency rig, vtebench, SFTP over emulated RTT, memory at 100 tabs, 24 h leak soak | Gap: no neutral SSH/SFTP benchmark exists; WindTerm publishes only vendor numbers | Turns "faster" into evidence; finds leaks before users do | NEW: **PERF-101** Public benchmark suite + results page vs named tools **P1** | no. Required by ENGINEERING_RULES §4 and §10 |
| 31 | **Serial**: hex view and hex send, per-line timestamps, auto-reopen on replug | Tabby, WindTerm | Console work on switches and embedded devices | SER-001 (already planned; add to acceptance) | no |
| 32 | **In-band transfers**: X/Y/ZMODEM (and trzsz) over serial, telnet and jump chains without SFTP | WindTerm, Tabby, Electerm (whose bug count shows it must be done carefully) | Firmware and config transfer to devices without SFTP or SCP | NEW: **XFER-101** X/Y/ZMODEM transfers (explicit start, never auto-triggered by remote bytes, integrity-checked) **P1**. Check the T1.1 matrix for MobaXterm parity | no. Remote data is untrusted (ENGINEERING_RULES §5) |
| 33 | **Host-key rotation** support (`hostkeys-00@openssh.com` / UpdateHostKeys), several accepted keys per host | Bitvise host-key sync, WinSCP multiple fingerprints | Avoids scary "changed key" cards after planned rotations | NEW: **SSH-102** Host-key rotation (accept server-announced new keys only over an already-verified session; card shows the change) **P1** | no. §3.6 "no accept once" is unchanged; this applies only to keys proven by the current verified key |
| 34 | Abort on host-key mismatch **before** any credential is sent; admin can ban saving passwords | WinSCP | Prevents credential theft through MITM | SSH-008, POL-001 (already planned) | no |
| 35 | **Post-login secret sends** (enable / `sudo` passwords) stored as keychain refs, sent only when a prompt matches, never echoed into logs | Lesson from WindTerm's plaintext post-login commands; KiTTY auto-login | Network gear needs enable passwords; plaintext storage is a known failure | APPL-001 (already planned; uses VAULT-101) | no. Must not count as a second auth prompt under §3.6 |
| 36 | **Container / cluster shells as session types**: `docker`/`podman exec`, `kubectl exec`, LXD/incus, with the hop chain showing host › container | XPipe, Wave | SREs reach most workloads through containers, not SSH | NEW: **PROTO-101** Container and Kubernetes exec sessions (structured args, identity strip shows context/namespace) **P2** | no. §17 hop chains extend naturally |
| 37 | **Mounted remote drive** (SFTP as a local filesystem) | Bitvise SFTP drive, Mountain Duck | Edit with any app | NEW: **SFTP-103** SFTP mount **P2, parked**. Needs system-level drivers (macFUSE/WinFsp), which is an owner-gated install (ENGINEERING_RULES §8) | no; parked for dependency reasons |
| 38 | **Session notes** per host | iTerm2 3.7, RDM | Runbook links, quirks of a device | SESS-002 / SRCH-001 (notes are already in unified search) | no |
| 39 | **Instant replay** of recent screen states | iTerm2 | "What did that screen show 2 minutes ago?" | REC-001 (P2, already planned) | no |
| 40 | Sysadmin **server panels** (process list, disk usage, log tail) beside the terminal | Muon, Wave widgets | Day-to-day triage without typing commands | MON-001, TOOL-002 (already planned) | no. Tools are tabs (§3.7) |
| 41 | Export everything, downgrade-safe storage | Lesson from Termius (no export; storage wiped on downgrade) | Data ownership; trust in updates | SESS-007, UPD-002 (already planned; add "older version never wipes newer data" to acceptance) | no |
| 42 | RDP: dynamic resolution, multi-monitor, Wayland-safe clipboard | Windows App, Remmina's failures | RDP is where Linux users are worst served | PROTO-003 (P2, already planned; acceptance) | no |

### Considered and rejected (or kept as-is) because of UI_SPEC or the engineering rules
| Idea | From | Reason |
|---|---|---|
| Team secret sharing via encrypted vault files (keys wrapped per member) | Termius, RDM | **Conflicts with UI_SPEC §7** ("no secrets in files") and with the keychain-only rule. Use VAULT-102 providers (bring your own vault) instead |
| Mandatory account / cloud sync | Termius, Warp (historic) | ENGINEERING_RULES §3. Sync happens through the user's own folder or git via SESS-003 |
| Command auto-completion / IDE input editor | WindTerm, Warp | **Conflicts with §16** ("no input editor between the keyboard and the shell"); breaks appliances. Shell-native completion only |
| Blocks as the default view | Warp | §16: classic stream is the default; blocks stay optional (TERM-010) |
| Built-in AI / MCP on by default | Warp, iTerm2 3.5, Electerm, XPipe, RDM 2026.3 | Engineering rules plus AI-001: off by default with no affordances when off. iTerm2's backlash confirms this. An MCP endpoint, if any, belongs to API-001 under its per-user local-only rule |
| Telemetry on by default | Wave, Tabby, Warp | ENGINEERING_RULES §3 |
| Custom per-app `TERM` value by default | Ghostty, kitty | Breaks SSH; see row 17 |
| Multi-row tab bars | various | §3.3 Open view |

---

## 6. Blind spots in our plan (for T1.5)

- **B1. Credential profiles are missing.**
  - `features.toml` has keychain storage (VAULT-001) and folder inheritance (SESS-002), but no named credential set that many sessions *reference*.
  - SecureCRT, Royal and Xshell all treat this as core. Without it, a password rotation means bulk-editing sessions.
  - Proposal: VAULT-101 at **P0**.
- **B2. No external secret-manager integration.** XPipe, Royal, iTerm2 and Ásbrú all fetch from a password manager at connect time. For teams this is the safe way to share credentials, given that §7 forbids secrets in files. Proposal: VAULT-102 at P1.
- **B3. Accessibility risk is bigger than the plan implies.**
  - No GPU-rendered terminal (Ghostty, kitty, Alacritty, WezTerm, Warp) ships real cross-platform screen-reader support.
  - Ghostty's maintainer flagged the CPU cost of change notifications.
  - Windows Terminal's UIA design is the only proven model.
  - O-1 should be decided before the M02 stack bake-off, and the spike (T-1) should include a screen-reader read-out of output.
- **B4. File sync and in-band transfers are absent.** There is no directory compare/synchronize row, and no X/Y/ZMODEM row for serial or telnet-only devices. Both are daily needs for the network audience. Proposals: SFTP-102, XFER-101.
- **B5. Enterprise deployment may be tiered too late.**
  - ENT-001 is P2, but RDM's and Windows App's enterprise wins come from preconfigured installs: MSI/pkg with a preset linked folder and policy.
  - Suggest that T1.5 consider a minimal P1 slice: system-wide config directory plus a policy file location. This would be ENT-001a, which T1.5 would name.
- **B6. No neutral benchmark exists in this category.**
  - Our "faster" claim needs a public rig and results (PERF-101).
  - It would also be the first credible SSH/SFTP comparison.
  - WindTerm's numbers are vendor-only and from 2020–2023.
- **B7. Memory leaks around port forwarding, SFTP and auto-reconnect are the most-reported failure across Electron/JVM rivals.**
  - The perf suite should include a **24 h soak**: 100 tabs, active forwards, repeated reconnects, SFTP churn. It needs hard RSS-growth limits.
  - Proposal: add this to PERFORMANCE_BUDGET or REG rows in T1.2.
- **B8. Host-key rotation (SSH-102) is missing.**
  - Without it, planned key rotations produce "changed key" hard stops.
  - Users then learn to click through them, which is risk R3 (prompt fatigue).
- **B9. Containers and Kubernetes are absent.**
  - The SRE persona reaches workloads via `kubectl` and `docker exec`; XPipe and Wave serve them.
  - Proposal: PROTO-101 at P2.
- **B10. Supply-chain trust is not a feature row.**
  - Reproducible builds, SBOM and provenance (REL-101) matter to our users' procurement teams.
  - The Xshell and FileZilla histories show why.
- **B11. Competitive watch.**
  - OxideTerm (Rust/GPUI, GPL-3.0) targets the same niche and is shipping now.
  - Re-check its scope, name and benchmarks before public launch (NAME_CHECK, T1.3 refresh).
  - Its GPL licence means we must not copy its code into an Apache-2.0 project.

---

## 7. Sources

Grouped by product. The fuller URL set is inline in §3. Dates are when the pages were read (2026-11-27) unless the page itself carries a date.

- **Termius:**
  - https://termius.com/pricing
  - https://docs.termius.com/security/encryption-overview
  - https://docs.termius.com/security/compliance
  - https://docs.termius.com/changelog
  - https://ca.trustpilot.com/review/termius.com
  - https://findstack.com/products/termius/reviews?page=1
  - https://docs.termius.com/organize-and-connect-to-hosts/managing-files-with-sftp
- **SecureCRT:**
  - https://www.vandyke.com/pricing/
  - https://www.vandyke.com/products/securecrt/
  - https://vandyke.com/products/securecrt/session_management.html
  - https://vandyke.com/support/tips/how-to-manage-credentials-in-securecrt-securefx.html
  - https://alternativeto.net/software/securecrt/about/
- **Royal TS:**
  - https://royalapps.com/ts/win/features
  - https://royalapps.com/blog/licensing-and-versioning
  - https://royalapps.com/ts/buy
  - https://docs.royalapps.com/r2023/scripting/rjson/dynamic-folders.html
  - https://community.royalapps.com/t/royalts-not-responding/911
  - https://community.royalapps.com/t/very-slow-laggy-after-some-time/1319
- **Devolutions RDM:**
  - https://devolutions.net/remote-desktop-manager/
  - https://docs.devolutions.net/rdm/knowledge-base/how-to-articles/deploy-or-update-remote-desktop-manager-through-gpos.md
  - https://docs.devolutions.net/rdm/kb/troubleshooting-articles/startup-performance/
  - https://forum.devolutions.net/topics/52713/extreamely-slow-startup
  - https://www.powershellgallery.com/packages/devolutions.powershell/2026.3.2
- **mRemoteNG:**
  - https://github.com/mRemoteNG/mRemoteNG/releases
  - https://github.com/mRemoteNG/mRemoteNG/issues/2474
  - https://nvd.nist.gov/vuln/detail/CVE-2023-30367
  - https://www.secuvera.de/advisories/secuvera-SA-2023-01.txt
- **Remmina:**
  - https://gitlab.com/Remmina/Remmina/-/issues/3403
  - https://bugs.archlinux.org/task/76249
  - https://bugs.archlinux.org/task/58018
- **Windows App:**
  - https://learn.microsoft.com/en-us/windows-app/overview
  - https://techcommunity.microsoft.com/t5/windows-it-pro-blog/windows-app-updates-reliability-productivity-and-security/ba-p/4494681
  - https://www.theregister.com/2025/03/11/microsoft_remote_desktop_support/
- **Ásbrú:**
  - https://github.com/asbru-cm/asbru-cm
  - https://github.com/asbru-cm/asbru-cm/issues/1182
- **Xshell:**
  - https://www.netsarang.com/en/xshell/
  - https://securelist.com/shadowpad-in-corporate-networks/81432/
- **iTerm2:**
  - https://iterm2.com/news.html
  - https://iterm2.com/ai-plugin.html
  - https://gitlab.com/gnachman/iterm2/-/issues/8868
  - https://news.ycombinator.com/item?id=40434091
- **Windows Terminal:**
  - https://devblogs.microsoft.com/commandline/windows-terminal-preview-1-25-release/
  - https://devblogs.microsoft.com/commandline/windows-terminal-preview-1-24-release/
  - https://devblogs.microsoft.com/commandline/windows-terminal-preview-1-21-release/
  - https://github.com/microsoft/terminal/blob/main/doc/terminal-a11y-2023.md
  - https://github.com/microsoft/terminal/issues/13666
- **Ghostty:**
  - https://ghostty.org/docs/install/release-notes/1-4-0
  - https://ghostty.org/docs/install/release-notes/1-3-0
  - https://ghostty.org/docs/help/terminfo
  - https://github.com/ghostty-org/ghostty/pull/10992
  - https://vninja.net/2026/07/19/ghostty-ssh-terminfo-whats-actually-fixed/
- **kitty:**
  - https://sw.kovidgoyal.net/kitty/performance/
  - https://sw.kovidgoyal.net/kitty/remote-control/
  - https://sw.kovidgoyal.net/kitty/keyboard-protocol/
  - https://blog.fsck.com/agent-blog/2026/02/26/terminal-keyboard-protocol/
- **WezTerm:**
  - https://github.com/wezterm/wezterm/releases
  - https://github.com/wezterm/wezterm/issues/7825
  - https://github.com/wez/wezterm/issues/5370
  - https://github.com/wez/wezterm/issues/1860
- **Alacritty:**
  - https://github.com/alacritty/alacritty/issues/50
  - https://niri-wm.github.io/niri/Accessibility.html
- **Zed:**
  - https://raw.githubusercontent.com/zed-industries/zed/main/crates/terminal/Cargo.toml
  - https://github.com/zed-industries/zed/issues/18263
  - https://github.com/zed-industries/zed/discussions/50584
- **Warp:**
  - https://www.warp.dev/blog/warp-is-now-open-source
  - https://www.warp.dev/pricing
  - https://www.warp.dev/blog/lifting-login-requirement
  - https://docs.warp.dev/terminal/more-features/accessibility/
  - https://github.com/warpdotdev/Warp/issues/7520
- **Wave:**
  - https://www.waveterm.dev/
  - https://docs.waveterm.dev/telemetry
  - https://raw.githubusercontent.com/wavetermdev/waveterm/HEAD/README.md
- **Tabby:**
  - https://github.com/Eugeny/tabby
  - https://github.com/Eugeny/tabby/issues/10777
  - https://news.ycombinator.com/item?id=45272692
- **WindTerm:**
  - https://github.com/kingToolbox/WindTerm
  - https://kingtoolbox.github.io/2023/11/15/benchmark-terminal
  - https://github.com/kingToolbox/WindTerm/issues/1596
  - https://github.com/kingToolbox/WindTerm/issues/3579
- **Electerm:**
  - https://github.com/electerm/electerm
  - https://osv.dev/vulnerability/CVE-2026-45787
- **PuTTY / KiTTY:**
  - https://openwall.com/lists/oss-security/2024/04/15/6
  - https://nvd.nist.gov/vuln/detail/CVE-2024-31497
  - https://github.com/cyd01/KiTTY
  - https://mltony.github.io/2022/09/11/Working-with-Linux.html
- **Bitvise:**
  - https://bitvise.com/tunnelier
  - https://bitvise.com/tunnelier-pricing
- **XPipe:**
  - https://github.com/xpipe-io/xpipe
  - https://xpipe.io/pricing
  - https://docs.xpipe.io/guide/password-manager
  - https://github.com/xpipe-io/xpipe/issues/481
- **Other open source:**
  - https://github.com/AnalyseDeCircuit/oxideterm
  - https://github.com/Termix-SSH/Termix
  - https://github.com/gnmyt/Nexterm
  - https://github.com/devlinx9/muon-ssh
- **WinSCP:**
  - https://winscp.net/eng/docs/resume
  - https://winscp.net/eng/docs/task_edit
  - https://winscp.net/eng/docs/task_keep_up_to_date
  - https://winscp.net/eng/docs/ui_generateurl
  - https://winscp.net/eng/docs/faq_slow
  - https://winscp.net/eng/docs/ssh_verifying_the_host_key
  - https://winscp.net/eng/docs/security_credentials
  - https://winscp.net/eng/docs/config
  - https://winscp.net/forum/viewtopic.php?p=115488
- **Cyberduck:**
  - https://docs.cyberduck.io/cyberduck/edit/
  - https://docs.cyberduck.io/cyberduck/upload/
  - https://docs.duck.sh/cli/
  - https://docs.cyberduck.io/protocols/
  - https://www.sba-research.org/2025/06/25/sba-security-advisory-cyberduck-and-mountain-duck-improper-certificate-store-handling-cve-2025-41255/
- **FileZilla:**
  - https://filezillapro.com/filezilla-pro-pricing/
  - https://wiki.filezilla-project.org/Other_Features
  - https://www.ghacks.net/2017/05/26/filezilla-integrates-master-password-support/
  - https://borncity.com/blog/2018/06/26/achtung-filezilla-installer-verteilt-adware-bloatware/
  - https://trac.filezilla-project.org/ticket/12368
  - https://forum.rclone.org/t/sftp-80-slower-on-16ms-ping/5288
- **Transmit / ForkLift:**
  - https://help.panic.com/transmit/transmit5/purchase-faq/
  - https://binarynights.com/versionhistory
- **Latency and throughput studies (third-party):**
  - https://danluu.com/term-latency/
  - https://lwn.net/Articles/751763/
  - https://anarc.at/blog/2018-05-04-terminal-emulators-2/
  - https://beuke.org/terminal-latency/
  - https://chadaustin.me/2024/02/windows-terminal-latency/
  - https://bxt.rs/blog/just-how-much-faster-are-the-gnome-46-terminals/
  - https://fasterdata.es.net/data-transfer-tools/hpn-ssh/
  - https://www.psc.edu/wp-content/uploads/2020/12/MG08-rapier-bennett.pdf
  - https://daniel.haxx.se/blog/2010/12/08
