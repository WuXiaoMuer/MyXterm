# Update system: design

Status: **v1.0, agreed with Fable (DES-002 R1, `docs/design/fable/UPDATE_REVIEW_R1.md`)**. Two items need the owner (see the end of this file).
Owner request (2026-11-27): "every run, the application can check for a new version on the website or git".
UI element specs (first-run choice, indicator, Updates tab, restart sheet, rollback/revert, build-age notice, settings): Fable DES-002 §5.

## Goals
1. Users learn about new versions, especially security fixes, without any account, tracking or nagging.
2. Updating is safe: signed, verified, atomic, reversible, and never touches live sessions without consent.
3. Zero cost to speed: nothing before first frame; one scheduled OS timer per day; idle UI thread wakeups stay at zero.
4. Works everywhere: home, corporate (mirror, policy), air-gapped (zero network calls).
5. Claim we can test literally: **a fresh install makes zero network connections the user did not ask for.**

## Consent and timing (DES-002 §3a/3b)
- **First run asks once, non-blocking**, in the first-run strip: "Check for updates daily? Fetches one small file from github.com. No identifiers, no version, no system details. GitHub sees your IP address, as with any download. [Turn on] [Keep off] [Details]". "Turn on" is the primary button. Focus is never taken.
- Until answered, the state is **undecided = no calls**. If dismissed unanswered, the question returns once on the 5th launch, then never. Policy can preset on/off/mirror; distro-package and Flatpak builds never ask.
- **"Every run" honored**: once enabled, each launch is a chance to check; a check runs 10–60 s (random) after first frame if the last success is older than 6 h. While running, one OS timer is armed for the next due time (24 h), re-evaluated on wake. Hard floor of 1 h for anything automatic; manual "Check now" at most once a minute. Failure backoff 1 h → 6 h → 24 h, silent.
- Setting values: At launch and daily (default once on) · Daily · Weekly · Only when I ask · Off.
- Uses the system proxy; never routes through a session tunnel, SOCKS forward or jump host; never shows a proxy-auth prompt from a background check. No check while the OS reports no network.
- **Build-age notice** (no network): when the compiled-in build date is older than 180 days (to be tuned to the release cadence) and checks are off or undecided, a quiet local notice suggests checking manually.

## Source
Order: policy mirror(s) → `https://github.com/adramelech/MyXterm/releases/latest/download/latest.json` → `https://myxterm.org/latest.json` (after the domain exists).
**A configured mirror never silently falls back to the public internet.** HTTPS only; redirects only to an allow-list of hosts (github.com and its release-asset host, named in docs for firewall admins), max 3 hops.
Metadata ≤ 64 KB, 10 s timeout, strict parsing, unknown fields ignored. Normal TLS validation, no certificate pinning (it would break corporate TLS inspection; the signature is the root of trust).
Request: no cookies, no query string, no `Accept-Language`/`Referer`, generic User-Agent; the comparison is local.
A rate-limit response just means "try later", silently. Mirrors serve identical signed bytes (they can withhold, never forge).
While the repo is private, GitHub release assets need authentication, so private alpha builds use a mirror or report "no update source reachable". The app never embeds a token.

## Metadata (`latest.json` + detached minisign signature)
Fields: `schema`, `channel` (1.0 clients accept only `stable`), `version`, `date`, `expires` (120 days), `notes` (**signed plain text**, strict subset, size-capped, no HTML/images/remote content), optional `notes_url` (opened in the system browser only on an explicit click that shows the address),
`security {severity, advisories}`, `min_safe_version` (**advisory only: it can never block, disable or degrade the app**), `targets {id: {url, sha256, size}}`, `provenance` link.
Client rejects: bad/missing signature, downgrade below the installed version, wrong target, unknown schema. Expired metadata = "can't confirm freshness" (calm state, never installable). Clock earlier than the signing date → "system clock looks wrong", not "expired".
**Keys**: two compiled-in public keys. The *release key* signs metadata; the *root key* (offline, hardware token or paper + retrievable backup) signs only "release key is now X" statements. A rotation signed only by the outgoing release key is rejected.
The signature proves who published the hashes, not that the binary is benign: we also publish build provenance attestations and work toward reproducible builds.

## Apply (DES-002 §2.7)
- **No auto-download, no auto-install by default.** Every download starts from a user action ("install automatically" is an opt-in setting).
- Self-updating installs: macOS .app (DMG/ZIP), Windows per-user EXE/portable, AppImage if user-writable, and probably Homebrew cask and WinGet (**verify** that cask "updates itself" stanzas and WinGet's installed-version tracking tolerate self-update; keep the installed-version record correct).
  Notify-only (exact command shown): DEB/RPM (compile-time marker), per-machine MSI, non-writable locations. **Flatpak: checker compiled out**; Updates page says "Updates are delivered by Flatpak".
- macOS: detect App Translocation / read-only path → "Move MyXterm to Applications to enable updates". Test unsigned self-replacement against Gatekeeper and endpoint protection on a clean machine.
- Windows: a small unelevated swap helper runs from the install dir after the main process exits. **Never elevation, services, scheduled tasks, launch agents or auto-start entries.** The updater exists only while the app runs.
- Flow: download (resumable, rate shown, one-click limit) → verify SHA-256 + signature chain → stage → swap at quit. The indicator reads "1.3.0 ready, installs when you quit" until then.
- **Restart sheet**: the default button is "Install when I quit"; plain Enter can never restart; live sessions are listed (PROD flagged); unsaved editor buffers block the restart; sessions come back as cold tabs.
- **Auto-rollback only together with a session-store snapshot** taken before the new version first opens the database. "Started" = first frame + 10 s alive; after two failed starts, roll back and restore the snapshot (the notice says changes from the failed seconds are lost). The snapshot is taken by the quit-time helper if it's slow at 10k sessions.
- **User revert**: the previous version is kept for 14 days ("Revert to 1.2.4" in the Updates page; floor of 2 steps).
- "Skip this version" can't skip a security release below `min_safe_version`; muting is limited to 7 days. No "Remind me later" (nothing is modal; the indicator just stays).
- Beta: no channel selector in 1.0. Pre-release builds say "pre-release build, updates are manual" and check nothing.

## Release signing (DES-002 §2.8)
Recommended: **CI builds artifacts, hashes and provenance; the owner signs `latest.json` offline** with a hardware-held key and uploads the signature (one manual step per release; the most valuable secret never enters CI).
Fallback if the owner rejects the manual step: sign in a separate workflow with no third-party actions and no build steps, in an environment that requires owner approval.
Bus factor: the offline root key and a written recovery procedure make loss or theft of the release key survivable. OS code signing (Apple/Windows certs) is separate and optional (owner gate: costs money).

## Performance
Updater code isn't on the startup path; the network runtime starts lazily; the check is one GET of a < 64 KB file; one OS timer per day. CI gate: cold start is unchanged with updates on.

## Step-count gate (DES-002 §6)
First-run answer ceiling 1 · manual check 3 · install on quit 2 (floor 1) · install now with live sessions 3 (floor 2, Enter never restarts) · notify-only 2 · revert 3 (floor 2) · turn off 3 · security update 2.
**Release fails** if any install or restart happens without a user action, if Enter alone reaches a restart with live sessions, or if a fresh profile makes any network connection before the first-run answer.

## Tests
Signature valid/invalid/missing · rotation signed only by the old key is rejected · root-signed rotation is accepted · expired and wrong-clock states · downgrade rejected · wrong-target hash ·
truncated download + resume · kill during swap · crash-at-start → rollback with snapshot restore · revert within 14 days · undecided/offline → zero sockets (socket-level test) ·
mirror configured + unreachable → no public fallback · redirect outside allow-list rejected · 1 h hard floor under a crash loop · Flatpak build has no checker symbol · repeat-Enter safety test on the restart sheet.

## Owner decisions
1. Consent model: ask on first run (Fable; adopted) vs. default on. The owner asked for "every run". This design does that once the user turns checks on.
2. Release signing: one manual offline signing step per release (recommended) vs. the isolated CI fallback.
