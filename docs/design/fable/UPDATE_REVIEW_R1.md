Review ID: DES-002
Author: Fable (claude-fable-5-2 subagent)
Date: 2026-11-27
Round: 1

# MyXterm — Update System Review, Round 1

Scope: critique of the implementer's eight-point proposal, answers to questions (a)–(f), and UI specs in the DES-001 §2 format. Nothing here is tested. Statements about third-party behaviour (GitHub redirects and rate limits, Homebrew, WinGet, Gatekeeper, Flathub policy) are from my own knowledge and must be verified before they are relied on.

Contents

1. Verdict
2. Point-by-point critique of the proposal
3. Answers to (a), (b), (e)
4. (d) What a security engineer will object to
5. (c) UI element specs
6. (f) Step-count ceilings and floors
7. What I refuse
8. Open questions

---

## 1. Verdict

The architecture is sound: static signed metadata, local version comparison, no modal, install on quit, notify-only where a package manager owns the install. I would ship most of it. Six things need to change.

1. **Default: ask, do not assume.** Until the user answers, the app makes no update call. "Default ON with a disclosure line" makes the first network connection before the user can read the line, and contradicts DES-001 R2 §2(h), which was adopted with the words "update checks are opt-in" and "all off after first run". Details in 3(a).
2. **Add a no-network staleness backstop.** The build date is compiled in. A build older than 180 days with checks off shows a quiet local notice. This covers the user who declines, and the freeze attack, without a single packet.
3. **Release notes travel inside the signed metadata as plain text.** No fetching and rendering of a remote notes URL inside the app.
4. **Key handling is too weak as proposed.** Rotation "signed by the old key" lets whoever steals the old key rotate to their own. Compile in two public keys: a release key and an offline root key that never touches CI. Only the root may authorise a new release key.
5. **No remote kill switch.** "Minimum safe version" may change an indicator's colour. It must never disable, degrade or nag-block the application.
6. **Database snapshot before a new version first runs**, or auto-rollback will roll the binary back onto a migrated session store.

---

## 2. Point-by-point critique

### 2.1 Check timing — accept with changes

- Run the launch check 10–60 s (random) after first frame, not immediately after it. It keeps the check off the cold-start measurement, away from the user's first keystrokes, and stops launch time being readable from the request time.
- The 24-hour repeat must be one OS timer armed for the next due time, re-evaluated on wake from sleep. Not a periodic tick. One wakeup a day is inside the idle budget.
- Keep the 6-hour floor for automatic checks and add a hard floor of 1 hour that no setting can lower, so a crash loop or a launch-per-command usage pattern cannot hammer the host.
- Back off on failure: 1 h, 6 h, 24 h. An automatic check that fails is silent.
- Use the system proxy configuration. Never route the check through a session's tunnel, SOCKS forward or jump host. Never show a proxy-authentication prompt from a background check; fail quietly instead.
- No check while the machine reports no network. Do not try to detect metered links or VPNs; that needs platform APIs of uneven quality and gets it wrong.

### 2.2 Default ON — reject as proposed

See 3(a).

### 2.3 Source — accept, with hardening

The static signed file is the right choice over the REST API (rate-limited, unsigned, large) and over a self-hosted single point of failure.

- The `releases/latest/download/…` path redirects to a second host that serves the asset. The disclosure and the documentation must name both hosts so firewall administrators can allow or block them deliberately. Allow redirects only to an allow-list of hosts, HTTPS only, at most three hops.
- Cap the metadata at 64 KB and the request at 10 s. Parse strictly; unknown fields are ignored, malformed files are rejected.
- Do not pin TLS certificates. Corporate TLS inspection would break pinning, and the signature is the root of trust anyway. Do validate TLS normally.
- I believe release-asset downloads are not subject to the REST API's 60-per-hour limit, but I have not verified what limits do apply. Check, and make sure a rate-limit response is treated as "try later", silently.
- `latest` on GitHub excludes pre-releases. Good for stable; it means a beta channel would need a different path (see 3(e)).
- A mirror serves the same signed files byte for byte. A mirror can withhold or delay; it cannot forge. Keep it that way: no per-mirror trust keys in v1.

### 2.4 Privacy — accept, and be exact in the wording

"Sends no data about you" is not quite true and this audience will say so. The request reveals the IP address, the time, and by its path the fact that MyXterm is installed there. Say exactly that: "Fetches one small file from github.com. No identifiers, no version, no system details. GitHub sees your IP address, as with any download." Honest wording earns more trust than a slogan.

A generic User-Agent is right. Also send no `Accept-Language`, no `Referer`, no conditional headers carrying state from a previous response unless they are the standard validator the server issued.

### 2.5 Metadata and signature — accept the fields, change four things

1. **Notes**: replace `notes URL` with `notes` text inside the signed file (plain text or a strict subset: headings, lists, emphasis; no HTML, no images, no remote content; size-capped). A URL to the full notes may be included, opened only in the system browser on an explicit click that shows the address first. Rendering remotely fetched content in an application that holds SSH credentials is an avoidable attack surface, and in a webview stack it is a direct route to script execution in a privileged context.
2. **Key rotation**: two compiled-in public keys. The release key signs metadata. The root key is generated and kept offline (hardware token or paper, with a backup the owner can actually retrieve) and signs only "the release key is now X" statements. A rotation signed solely by the outgoing release key is rejected.
3. **`expires` creates an operational duty.** Someone must re-sign the metadata before it expires even when there is no release. If that is automated, the signing key is reachable without the reviewer gate; if it is manual, a solo maintainer on holiday lets it lapse. Proposal: a long expiry (120 days), expired metadata is treated as "cannot confirm freshness" — never installable, shown as a calm state rather than an alarm — and the local build-age notice (5.6) is the real backstop against a freeze.
4. **`minimum safe version`** is advisory only. See section 7.

Also specify: expiry is evaluated against the local clock, and lab machines have wrong clocks. If the clock is before the metadata's signing date, say "system clock looks wrong", do not say "expired".

Be honest about what the signature proves: that the holder of the key published these hashes. It does not prove the binary is benign or matches the source. Publish build provenance attestations alongside and aim for reproducible builds; the client need not check them, auditors will.

### 2.6 UI — accept the shape; details in section 5

Changes: "Remind me later" is redundant when nothing is modal — the indicator simply stays; drop the button. "Skip this version" cannot skip a security release below the minimum safe version (the indicator can be muted for 7 days at most). The default button of the restart sheet must not be "Restart".

### 2.7 Apply — accept with corrections

- **Never auto-download.** A download starts only from a user action. If the user wants unattended downloads, that is a setting, off by default.
- **Homebrew cask and WinGet are not automatically "notify only".** Both use the same DMG/EXE artifacts as a direct install, and as far as I know both have a supported way to say an application updates itself (a cask stanza for that purpose; WinGet reading the installed version from the system's installed-programs record). If that holds, treat those installs as self-updating and keep the installed-version record correct after a self-update. Verify before deciding. Notify-only then applies to: distribution packages (DEB/RPM, compile-time marker), Flatpak, per-machine MSI, and any location the user cannot write.
- **Flatpak: compile the checker out entirely.** The sandbox cannot self-update and store policy, as I understand it, discourages in-app update prompts. The Updates page there says "Updates are delivered by Flatpak".
- **macOS**: an app launched from a quarantined download location may run from a read-only translocated path, where self-update cannot work. Detect it and say "Move MyXterm to Applications to enable updates". Unsigned builds that rewrite themselves will also interact with Gatekeeper and endpoint-protection tools in ways that need testing on a clean machine.
- **Windows**: the swap needs a small helper that runs after the main process exits. It must run unelevated, from the install directory, with no service, no scheduled task and no auto-start entry. Never request elevation for an update.
- **AppImage**: replace the file only if it is writable by the user; otherwise notify.
- **"Install on quit" on an app that stays open for weeks** means the update may never land. That is the user's call. The indicator changes to "1.3.0 ready — installs when you quit" and stays.
- **Auto-rollback needs a definition and a data story.** "Started" means reached first frame and survived 10 s. The session database is snapshotted before the new version first opens it, and rollback restores the snapshot (changes made in the failed 10 seconds are lost, and the rollback notice says so). Without the snapshot, drop auto-rollback rather than ship it.
- **User-initiated revert**: keep the previous version for 14 days and offer "Revert to 1.2.4" in the Updates page. This is not a rollback attack: the binary is local and was verified when installed. Reverting below the minimum safe version shows the advisory.
- Bandwidth cap and resume: keep. This audience is often on a site VPN or a tether. Default cap: none on first use, but the download row shows the rate and a one-click limit.

### 2.8 Release signing — strengthen

A secret in CI gated by a reviewer is released to the whole workflow once approved; a compromised action or build dependency in that run can read it. Since the thing to sign is one small file per release, sign it offline: CI builds artifacts and publishes hashes and provenance; the owner signs the metadata on their own machine with a hardware-held key and uploads the signature. That is one manual step per release and removes the most valuable secret from CI. If the owner will not accept the manual step, keep the proposal but restrict the signing job to a separate workflow with no third-party actions and no build steps.

Bus factor: a solo maintainer with one key is a single point of failure for every installed copy. The offline root key, with a recovery procedure written down, is what makes loss or theft of the release key survivable.

---

## 3. Answers to (a), (b), (e)

### (a) Default: ask on first run; undecided means no calls

The audience splits cleanly. A sysadmin on a home laptop wants updates and will never look for the setting. An engineer on a management network works where an unexpected outbound connection from a new tool is an incident, and that person's first impression decides whether the tool is allowed at all. A default that is right for one is a breach of trust for the other, so do not pick: ask, once, without blocking.

Mechanics:

- First run: the existing one-line strip (DES-001 2.45) carries the question: "Check for updates daily? Fetches one small file from github.com; sends nothing about you. [Turn on] [Keep off] [Details]". The shell is usable throughout. Keyboard focus is not taken.
- Until answered, state is **undecided**: no network calls. If the strip is dismissed unanswered, the state stays undecided and the question reappears once, on the fifth launch, then never again.
- "Turn on" is the visually primary button. I expect most people to accept; measure it in usability rounds, not in telemetry.
- Policy may preset the answer (on, off, mirror) so managed installs never see the question.
- Distribution-package and Flatpak builds never ask.
- **Backstop for "off" and "undecided"**: when the compiled-in build date is more than 180 days old, a quiet local notice appears (5.6). No network involved.

This makes the product's claim literal and testable: a fresh install makes zero network connections the user did not ask for. That sentence is worth more to this audience than the adoption rate of the update check.

### (b) "Every run" versus daily

Honour the owner's wording as: **every launch is an opportunity to check; a check actually runs if the last successful one is older than 6 hours.** Plus once every 24 hours while running. Someone who opens the app each morning gets a check each morning; someone who opens twenty windows a day costs GitHub one request.

Expose it as one setting with four values: At launch and daily (default once enabled) · Daily · Weekly · Only when I ask. "At every launch, unthrottled" is not offered; the 1-hour hard floor applies to everything automatic. Manual "Check now" always runs, limited to once per minute.

### (e) Beta channel in v1.0: no

- Put the `channel` field in the metadata schema now, and have the 1.0 client ignore everything that is not `stable`. That is all the forward compatibility needed.
- Do not ship a channel selector. Each channel adds a signing path, a test matrix and a downgrade question ("I left beta; do I go back to stable 1.2 from beta 1.3?") for a solo maintainer, and a beta build of a tool used on production devices needs its own safety thinking.
- Pre-releases stay on the releases page for manual download, clearly marked. A build that is itself a pre-release shows "pre-release build — updates are manual" in the Updates page and checks nothing.
- Revisit at 1.1 when there are testers asking for it.

---

## 4. (d) What a security engineer will object to

Listed so each has an answer before the first public release.

| Objection | Answer required |
|---|---|
| "It phones home by default." | It does not. Undecided means zero calls; air-gapped mode and policy force zero calls. Automated test: fresh profile, full UI exercise, zero sockets. |
| "The request tells a third party that this host runs your tool, from my management network." | True, and stated in the disclosure. Mirror URL and off switch exist. Even a blocked request leaks a DNS lookup; with checks off there is no lookup. |
| "A self-updating binary is a remote code execution channel into every admin workstation." | Signed metadata, two-key scheme, hash-verified artifacts, no auto-download, no auto-install, user action required for every install, self-apply can be disabled by policy leaving notify-only. |
| "One maintainer, one key, in CI." | Offline signing and offline root key (2.8). Publish the key fingerprints, the rotation procedure and the incident procedure for a stolen key. |
| "Signature proves origin, not content." | Provenance attestations, SBOM per release, reproducible builds as a stated goal. |
| "Self-modifying executables break application allow-listing and trigger endpoint protection." | Policy switch "notify only"; per-machine MSI never self-updates; document the helper's behaviour; test against common endpoint tools before claiming compatibility. |
| "Does the updater elevate, install a service, or persist?" | No elevation, no service, no scheduled task, no launch agent. Checks happen only while the app runs. |
| "Can your metadata disable my terminal during an incident?" | No. Advisory only (section 7). |
| "You render release notes fetched from the internet inside an app holding my keys." | Notes are signed plain text; links open in the browser on explicit click. |
| "The mirror setting is a redirect an attacker can plant." | A mirror cannot forge; signature and anti-rollback still apply. The worst it can do is withhold, which the build-age notice exposes. The mirror URL is shown in the Updates page and the network log. |
| "My organisation must approve versions before rollout." | Policy: off, or mirror plus `max_version`. With a policy pin, expiry of the pinned metadata is ignored and the page says "version managed by your organisation". |
| "Can I audit it?" | Every check and download is an entry in the network activity log (DES-001 R2 §2h) with time, URL, result and bytes, attributed to "update check". |
| "Rollback and freeze attacks?" | Version monotonicity, expiry, and the local build-age notice. A user-initiated revert uses only the locally retained, previously verified binary. |
| "Redirects and oversized or hostile responses?" | Host allow-list, HTTPS only, size caps, strict parser, fuzzed. Captive-portal HTML is recognised as "unexpected response" and ignored quietly. |
| "The download staging directory is user-writable." | Verify immediately before the swap, in the helper, on the bytes being installed; not only after download. |

---

## 5. (c) UI element specs

Format: **Purpose · Placement · Anatomy · States · Interaction and keys · Performance · Accessibility · Pitfall avoided.** No dedicated shortcuts are assigned; everything is in the palette under "Updates: …" and in the application menu.

### 5.1 First-run choice

- **Purpose**: obtain consent for update checks before any network call.
- **Placement**: the one-line first-run strip under the title row (DES-001 2.45).
- **Anatomy**: text as in 3(a) · `Turn on` (primary) · `Keep off` · `Details` (opens the Updates settings page).
- **States**: shown · answered (gone for good) · dismissed unanswered (returns once at fifth launch) · preset by policy (never shown) · package-managed build (never shown).
- **Interaction**: reachable by `Tab` from the title row and by palette "Updates: Choose…"; never takes focus by itself.
- **Performance**: static; no work until answered.
- **Accessibility**: announced once, politely, after the first prompt is ready.
- **Pitfall avoided**: a network call made before the disclosure can be read; a blocking first-run dialog.

### 5.2 Update indicator

- **Purpose**: say that a verified update exists, without interrupting.
- **Placement**: status bar, right side, leftmost of the application segments. In Compact chrome it is the same segment. In Focus chrome there is no indicator for ordinary releases; security releases use the toast below.
- **Anatomy**: glyph plus short text.
- **States**:
  - none: no segment (up to date, off, undecided, air-gapped).
  - available: down-arrow glyph, "Update 1.3.0", neutral text colour.
  - security update: shield glyph, "Security update 1.3.1", warning role. One non-modal toast per version, ever: "Security update 1.3.1 is available: fixes a high-severity issue in agent forwarding. Nothing will restart unless you choose it. [Details]". Not repeated per launch.
  - downloading: "Update 1.3.0 · 42%", text updated at most once per second.
  - ready: "1.3.0 installs when you quit".
  - below minimum safe version: shield glyph, "This version has a known security issue", warning role; can be muted for 7 days, not dismissed for good.
  - attention: info glyph, "Update check needs attention" — only for a signature failure on well-formed metadata or after an automatic rollback.
  - managed: nothing in the status bar; the page explains.
- **Interaction**: click or palette "Updates: Show" opens the Updates tab. The segment never animates or badges.
- **Performance**: changes on events only; appears between frames with no layout shift (reserved segment width class).
- **Accessibility**: a button with a full name ("Security update 1.3.1 available, high severity"). Appearance is announced politely once per version; security updates assertively once.
- **Pitfall avoided**: update modals over a terminal; a red badge that is indistinguishable from an error; nagging on every launch.

### 5.3 Updates tab ("What's new")

- **Purpose**: everything needed to decide: what, how big, how verified, and what will happen to open sessions.
- **Placement**: a tool tab.
- **Anatomy**: header: "MyXterm 1.3.0", release date, "You have 1.2.4" · **verification line**: "Signed by the MyXterm release key `…fingerprint tail` · verified 14:02 · source: github.com" (or the mirror host) with a "Details" disclosure showing hashes, sizes, metadata expiry and both key fingerprints · severity line for security releases · notes as plain text from the signed metadata, with "Full notes on the web" showing its address · download size and install type ("this copy updates itself" or the reason it does not) · action row.
- **Actions by install type**:
  - self-updating: `Download and install when I quit` (primary) · `Download and restart…` · `Skip this version`.
  - notify-only: the exact command in a copyable monospace field (`sudo apt upgrade myxterm`, `flatpak update …`) or "Download installer from the releases page" (opens browser, address shown) · `Skip this version`.
- **States**: checking (manual check only: one line "Checking…" with elapsed seconds) · up to date ("1.2.4 is the latest. Checked 14:02, verified.") · available · downloading (bar, rate, remaining, Pause, Limit rate, Cancel) · paused · verifying · ready · failed, each with the raw reason and a Retry: no network; unexpected response ("received a web page instead of update data: proxy or captive portal?"); signature invalid (never installable; "Do not install from this source. [Copy details]"); metadata older than its validity ("cannot confirm this is the newest information"); clock looks wrong; hash mismatch after download (file deleted, Retry); disk full; location not writable; app running from a temporary location (macOS: "Move to Applications") · managed by policy · air-gapped · pre-release build.
- **Interaction**: ordinary tab; plain `Enter` activates the focused button, and the primary button is never a restart.
- **Performance**: built on demand. Download and verification run off the UI thread; progress coalesced to 1 Hz. Hidden tab costs nothing.
- **Accessibility**: headings, text, buttons; progress has a text value; failures announced assertively.
- **Pitfall avoided**: "an update is available" with no way to see what is in it or whether it is authentic; release notes as a remote web view.

### 5.4 Restart-with-sessions sheet

- **Purpose**: make a restart with live sessions a deliberate act, and show its cost.
- **Placement**: sheet over the Updates tab, shown after `Download and restart…` once the download is verified, and also when the user quits with an update ready and live sessions open (then titled "Quit and install").
- **Anatomy**: heading "Restarting will close 14 sessions" · virtualized list grouped by environment, production first with the `PROD` tag: host, state, **foreground process when known** ("running: tail", "transfer in progress", "tunnel in use by 3 connections") · consequences in two lines: "Sessions will be closed, not suspended. They reopen as cold tabs; nothing reconnects by itself. Unsaved editor buffers: 1 [Review]." · running transfers, tunnels with active connections and built-in servers are listed separately · buttons: `Install when I quit instead` (default, focused) · `Restart now and close 14 sessions (3 PRODUCTION)` · `Cancel`.
- **States**: no live sessions (the sheet is skipped; restart proceeds on the first click) · unsaved editor buffers (restart button disabled until reviewed) · active transfer (warning line; restart allowed, transfer is recorded as interrupted and resumable) · session logging active (logs are closed with a footer line "ended: application update").
- **Interaction**: `Esc` cancels. `Enter` chooses install-on-quit. The restart button needs a pointer click or `Tab` to it and `Space`.
- **Performance**: the list is a snapshot taken when the sheet opens.
- **Accessibility**: dialog semantics; the count and the production count are in the accessible name of the restart button.
- **Pitfall avoided**: an updater that closes forty SSH sessions because someone pressed Enter on a dialog.

### 5.5 After the update: confirmation, rollback, revert

- **Purpose**: tell the user what version they are now on and give a way back.
- **Placement**: one line in the restore bar on the first launch after an update (DES-001 R2 §2g): "Updated to 1.3.0. [What changed] [Revert to 1.2.4]". No toast, no tab opened automatically.
- **States**:
  - updated: as above; the line goes when dismissed or at next launch.
  - **automatic rollback**: when the new version failed to start twice, the old version starts and shows a persistent line: "1.3.0 failed to start twice. You are back on 1.2.4 and your sessions were restored from the snapshot taken before the update. 1.3.0 will not be offered again. [Details] [Copy report]". The report is local text; nothing is sent. The failed version is added to the skip list.
  - swap failed at quit (file in use, permissions): next launch is the old version with "The update could not be installed: `reason`. [Try again when I quit]".
  - revert available: Updates page shows "Previous version 1.2.4 kept until 11 Dec. [Revert]". Revert opens the same sessions sheet as 5.4, restores the pre-update snapshot and warns that session-store changes made since the update will be lost unless exported first, with an Export button.
- **Performance**: the start-success marker is written once, 10 s after first frame, by a one-shot timer.
- **Accessibility**: rollback line announced assertively at first prompt.
- **Pitfall avoided**: silent version changes; a failed update that leaves no working terminal at 03:00.

### 5.6 Build-age notice (no network)

- **Purpose**: tell users who do not check for updates that their build is old.
- **Placement**: restore-bar line at launch; also a line on the Updates page.
- **Anatomy**: "This build is 7 months old and update checks are off. [Check once now] [Turn on daily checks] [Not now]".
- **States**: hidden when checks are on and succeeding, in air-gapped mode with policy "managed" set, and in package-managed builds · shown at 180 days, then every 90 days · in air-gapped mode the buttons are replaced by "Updates are disabled in air-gapped mode. Latest releases: github.com/…" as copyable text.
- **Performance**: a date comparison at launch.
- **Pitfall avoided**: an SSH client left unpatched for years because its only update signal needs a network; also the backstop against a withheld-update attack.

### 5.7 Settings → Updates

- **Purpose**: every control and every fact about updates on one page.
- **Anatomy**:
  - **Status block**: installed version, build date, install type and what that means, last check time and result, next scheduled check, source host.
  - `Check now`.
  - **Check for updates**: Off · At launch and daily · Daily · Weekly · Only when I ask.
  - **When an update is found**: Tell me (default) · Download it, install when I quit.
  - **Download rate limit**.
  - **Source**: default, or mirror list (read-only when set by policy).
  - **What is sent**: the exact request, shown verbatim (method, hosts, headers).
  - **Signing keys**: release and root fingerprints, with a link to where they are published.
  - **Skipped versions**: list with "un-skip".
  - **Previous version**: revert control.
  - **Activity**: the last 20 update-related network events, linking to the full network log.
- **States**: undecided ("You have not chosen yet") · on · off · **air-gapped** (all controls disabled, shield glyph: "Air-gapped mode is on: no update checks are made." and a link to that setting) · **locked by policy** (padlock per row with origin; "Updates are managed by your organisation" plus contact text if the policy supplies it) · **mirror** (host shown; unreachable mirror does not fall back to the public source unless policy allows it) · **version pinned** ("Held at 1.2.x by policy") · package-managed · pre-release build.
- **Interaction**: changes apply immediately. Turning checks on triggers one check after 10 s, not instantly, so a mis-click can be undone before any packet leaves.
- **Performance**: the page reads persisted state; no call is made by opening it.
- **Accessibility**: plain form; the "what is sent" block is selectable text.
- **Pitfall avoided**: update behaviour that cannot be inspected; a mirror that silently falls back to the internet from a restricted network.

---

## 6. (f) Step-count ceilings and floors

Counting rule as in DES-001 R2 §3.

| Flow | Default path | Steps | Other targets |
|---|---|---|---|
| Answer the first-run question | one button | ceiling 1 | Zero network calls before the answer. |
| Check manually | palette chord → type `upd` → `Enter` | ceiling 3 | Result visible in the tab within the request timeout; no dialog. |
| Install safely (no restart) | open indicator → `Download and install when I quit` | ceiling 2; **floor 1** | No update is ever downloaded or applied with zero user actions under default settings. No session is touched. |
| Install now with live sessions | open indicator → `Download and restart…` → restart button in the sheet | ceiling 3; **floor 2** | Plain `Enter` at every stage must lead to install-on-quit, never to a restart. Unsaved editor buffers block the restart. Verified by the automated "repeat Enter" test. |
| Install now with no live sessions | open indicator → `Download and restart…` | ceiling 2 | Sheet skipped. |
| Notify-only install | open indicator → copy command | ceiling 2 | The command is exact for the detected package type. |
| Revert to previous version | Updates page → `Revert` → confirm in sheet | ceiling 3; **floor 2** | Snapshot restore stated before confirmation. |
| Turn checks off | settings chord → Updates → Off | ceiling 3 | Takes effect immediately; a scheduled check is cancelled. |
| Security update | toast `Details` → `Download and install when I quit` | ceiling 2 | Exactly one toast per version. |

Gate: the release fails if any install or restart happens without a user action, if `Enter` alone can reach a restart with live sessions, or if a fresh profile makes any network connection before the first-run answer.

---

## 7. What I refuse

1. **A first network call before consent.** Default ON with a disclosure line is default ON. Ask, and treat silence as no.
2. **Any remote ability to disable, block or degrade the application**, including through `minimum safe version`. The update channel may inform. It may not take a terminal away from someone in the middle of an outage.
3. **Auto-download or auto-install as a default**, and any restart or quit the user did not choose.
4. **Remote release notes rendered in-app.**
5. **Key rotation authorised only by the key being replaced.**
6. **Elevation, background services, scheduled tasks or launch agents for updating.** The updater exists only while the app runs.
7. **Silent fallback from a configured mirror to the public internet.**
8. **Auto-rollback without a session-store snapshot.** Ship both or neither.
9. **A beta channel selector in 1.0.**

---

## 8. Open questions

1. Will the owner accept one manual offline signing step per release? If not, which CI isolation is acceptable instead?
2. Is the 180-day build-age threshold right for a project that may release monthly early on and quarterly later? It should probably be a multiple of the actual release cadence.
3. Can install type be detected reliably for Homebrew cask and WinGet installs, and do both tolerate an application that updates itself? This decides whether those users get self-update or a command to copy.
4. Does the session store's migration design allow a cheap pre-update snapshot at 10,000 sessions plus linked-folder cache? If the snapshot is slow it belongs in the quit-time helper, not on the next cold start.
5. Who answers when a signature check fails in the field? The "attention" state needs a documented page that explains benign causes (inspection proxies, captive portals) and the serious one.

---

## 9. About screen (addition)

### 9.1 Critique of the proposal

The proposal is right in its essentials: explicit-click links, nothing loaded remotely, works offline, zero network calls. Decisions and corrections:

1. **Tool tab, not a sheet.** It follows the "tools are tabs" rule, cannot steal focus from a terminal, and the third-party licence viewer needs the room. On macOS the menu item "About MyXterm" opens the tab; do not also build the small native About window, or there will be two sources of version truth.
2. **Show destinations as text.** Each link displays its full address (`https://myxterm.org`, the email address, the repository URL) rather than a label hiding it, each with a Copy action. This audience checks where a click goes, and copy is what works on a machine with no browser or mail client.
3. **Separate "contact the developer" from "report a bug" from "report a vulnerability".** If all three lead to one personal mailbox, bug reports arrive by email with no version information and vulnerabilities arrive in public issues. Bugs go to the issue tracker, next to "Copy version info". Vulnerabilities go to the address or process in `SECURITY.md`; if that is the same email address, state it explicitly under its own heading so the reader knows it is the intended channel. The `mailto:` link carries no prefilled subject or body; system details are never attached automatically.
4. **"Copy version info" must show exactly what it copies.** The text is displayed in a selectable block; the button copies that block and nothing else. Install path is included only with the home directory replaced by `~`, because paths contain usernames. No hostname, no username, no session names, no locale. Display scale and refresh rate are worth including: they matter for latency and rendering bugs and identify nobody.
5. **"Free and open source forever" is a promise, not a fact.** The licence guarantees that released versions stay Apache-2.0; it cannot bind the future. I suggest "Free and open source under Apache-2.0. No accounts. No telemetry." If the owner wants "forever", that is the owner's call; it should then also appear in the repository as a stated commitment, not only in a dialog.
6. **"Check for updates" here is an explicit user action**, so it is allowed when automatic checks are off or undecided (one check, no change to the setting), and disabled in air-gapped mode and where policy forbids it. The About tab shows one status line and hands off to the Updates tab; it does not duplicate that UI.
7. **Third-party licences must cover everything shipped**, not only Rust crates: bundled fonts, the icon set, any bundled runtime. Apache-2.0 also expects the `NOTICE` content to be available; put it in the same viewer.
8. **No decoration.** Static icon, no animation, no avatar, no easter egg, no "what's new" teaser, no donation prompt loading anything.
9. **No channel label in 1.0** beyond "stable" or "pre-release build", consistent with 3(e).

### 9.2 Spec

- **Purpose**: say what this program is, exactly which build is running, who made it, under what terms, and how to reach the project; and give a one-action way to collect version details for a bug report.
- **Placement**: tool tab "About MyXterm". Entry points: macOS application menu "About MyXterm"; Windows and Linux menu button → Help → About; palette "About MyXterm"; the version text in Settings → Updates. A second palette command, "Copy version info", copies without opening the tab.
- **Anatomy**, top to bottom in one scrolling column (max width about 720 px):
  1. **Identity**: static icon, "MyXterm", one-line description.
  2. **Build**: version · "stable" or "pre-release build" · commit (short hash, full hash on copy) · build date · platform and architecture · install type (as in Settings → Updates) · OS signing state.
  3. **Update status line**: one sentence plus one button, mirroring 5.3 ("1.2.4 is the latest, checked today 14:02" · "Update 1.3.0 available [Show]" · "Update checks are off [Check once now]").
  4. **Developer**: "Developed by Pavel Stegnii" · email `p.s.adramelech@gmail.com` (opens the mail client on click; Copy) · website `https://myxterm.org` (opens the system browser on click; Copy).
  5. **Project**: source repository address · "Report a bug" (issue tracker address) · "Report a security issue" (the `SECURITY.md` process, shown as text, bundled with the build).
  6. **Licence**: "Free and open source under Apache-2.0. No accounts. No telemetry." · `View licence` · `Third-party licences`.
  7. **Version info for bug reports**: the selectable text block and `Copy version info`. Contents: app version, commit, build date, install type, OS name and version, architecture, renderer and GPU backend, GPU adapter and driver strings, display scale and refresh rate, chrome level and density, whether a policy file is loaded (yes/no only).
  8. **Signing keys**: release and root key fingerprints, linking to Settings → Updates.
- **Third-party licences viewer**: opens within the same tab (back returns to About). A virtualized list of components (name, version, licence identifier) with a filter field; selecting one shows its full licence text. Includes fonts, icons and `NOTICE`. Generated at build time and embedded; a build that cannot generate it fails.
- **States**:
  - **normal**: as above.
  - **offline or air-gapped**: identical content. The update line reads "Air-gapped mode: no update checks are made" with no button. Links stay visible and copyable; clicking one hands the address to the system browser or mail client, which is that program's network activity, and in air-gapped mode the click shows the address with Copy as the default action and "Open anyway" second.
  - **update available**: update line shows the version and `Show`; a security update uses the warning role and shield glyph, same wording as 5.2. Nothing else on the page changes.
  - **below minimum safe version**: the advisory sentence from 5.2 under the version; no blocking.
  - **policy-managed**: a line under Build: "Managed by your organisation" with the policy file path and hash and a link to the list of locked settings. The update line reads "Updates are managed by your organisation". If the policy supplies a support contact it is shown under its own heading "Your organisation's support", clearly separate from the developer credit, which a policy cannot remove or alter.
  - **unsigned OS build**: a neutral information line, not a warning: "This build is not signed with an Apple or Microsoft developer certificate, so your system may show a warning when it is first opened. Updates are verified with the project's own signing key." Where the build is signed, the line names the signer instead.
  - **pre-release build**: "Pre-release build: updates are manual" in the info role; the update line has no button.
  - **modified or unofficial build** (compiled without the release marker): "Unofficial build" and the commit; the update line is absent, since official metadata does not apply.
  - **licence data missing** (should not happen): the viewer says so and gives the repository address; it does not fetch anything.
- **Interaction**: ordinary tab; `Tab` moves through links and buttons in reading order; `Enter` or `Space` activates. No dedicated shortcut. Links never open on focus or hover. `Cmd+C / Ctrl+C` copies the current selection, since this is not a terminal pane.
- **Performance**: built on demand from compiled-in constants and already-known update state; opening it makes no network call and starts no check. Licence texts are stored compressed and loaded only when the viewer opens; the list is virtualized. Nothing on this tab runs on a timer.
- **Accessibility**: real headings per block; every link's accessible name includes its destination ("Website, myxterm.org, opens in browser"); the version block is plain selectable text; copy actions confirm with a polite announcement, not a toast.
- **Pitfall avoided**: About boxes that phone home for news or avatars; version dialogs you cannot copy from; bug reports that leak hostnames or usernames; a licence list that omits fonts and icons; an administrator's policy silently rebranding or hiding who made the software.

### 9.3 Step counts

| Flow | Default path | Steps |
|---|---|---|
| Open About | palette chord → type `about` → `Enter` (or one menu item) | ceiling 3 |
| Copy version info | palette chord → type `copy ver` → `Enter` | ceiling 3 |
| Find a third-party licence | About → `Third-party licences` → type name | ceiling 3 after About is open |
| Open the website or write to the developer | one click on the address | floor 1: never opened without an explicit click |

Gate addition: opening the About tab and the licence viewer on a fresh profile produces zero sockets.

End of DES-002, round 1.
