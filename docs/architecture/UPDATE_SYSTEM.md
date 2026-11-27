# Update system: design

Status: **v0.1 Claude proposal, Fable review DES-002 pending** (`docs/design/fable/UPDATE_REVIEW_R1.md`).
Owner request (2026-11-27): "every run, the application can check for a new version on the website or git".

## Goals
1. Users learn about new versions, especially security fixes, without any account, tracking or nagging.
2. Updating is safe: signed, verified, atomic, reversible, and never kills live sessions without consent.
3. Zero cost to speed: nothing runs before first frame; no idle wakeups beyond the scheduled check.
4. Works in every environment: home user, corporate (internal mirror, policy lock), air-gapped (zero network calls).

## Components
| Piece | Where | Job |
|---|---|---|
| `update-core` crate | `crates/update-core` | fetch metadata, verify signature/expiry/rollback, compare versions, decide what to offer. Pure logic + HTTP behind a trait (testable offline). |
| `update-apply` crate | `crates/update-apply` + `platform-*` | download/resume, SHA-256 verify, stage, atomic swap at quit, rollback. Per-platform adapters. |
| Install-type detector | `platform-*` | self-managed (DMG/ZIP .app, Windows per-user EXE/portable, AppImage) vs package-managed (Homebrew, WinGet, DEB/RPM repo, Flatpak, MSI deployed by IT) |
| Release pipeline | `.github/workflows/release.yml` | builds artifacts, computes SHA-256, generates `latest.json`, signs it (ed25519/minisign) in a protected environment, attaches it to the GitHub Release |
| UI | status bar/title-row indicator, "What's new" tab, Settings → Updates, restart sheet | spec from Fable DES-002 → `docs/design/UI_SPEC.md` |

## Check flow
1. **When:** on each launch, the check is *scheduled* after first frame on the background network runtime. It actually hits the network
   only if the last successful check was more than 6 h ago (so "every run" is honored without hammering GitHub on 20 restarts a day); while running, every 24 h ± jitter.
   "Check for updates" (palette, menu) always checks immediately.
2. **Source order:** policy/enterprise mirror URL(s) → `https://github.com/adramelech/MyXterm/releases/latest/download/latest.json`
   (stable redirect, no API key, no REST rate limit) → `https://myxterm.org/latest.json` (once the domain is registered and hosted; see `docs/PROJECT_INFO.md`). Beta channel reads `latest-beta.json`.
3. **Request:** plain HTTPS GET, TLS verified, no cookies, no query string, generic User-Agent `MyXterm-Updater` (no version, no OS).
   The comparison is local, so the server learns nothing beyond "someone fetched latest.json" and the IP address. Timeout 10 s, one retry, then silent until the next window.
   **Note:** while `adramelech/MyXterm` is private, GitHub requires authentication for release assets, so the GitHub source works only
   once the repo is public (T13.4). Until then, private alpha builds use a configured mirror, or the check reports "no update source reachable".
   The app never embeds a GitHub token.
4. **Disabled when:** user turned it off · offline/air-gapped mode · policy disables or locks it · a metered connection where the OS exposes it (check only, no download).

## Metadata (`latest.json`, signed)
```json
{
  "schema": 1, "channel": "stable", "version": "1.3.0", "date": "2027-02-01T10:00:00Z",
  "expires": "2027-03-03T10:00:00Z",
  "notes_url": "https://github.com/adramelech/MyXterm/releases/tag/v1.3.0",
  "security": { "severity": "high", "advisories": ["GHSA-…"] },
  "min_safe_version": "1.2.4",
  "targets": {
    "macos-aarch64-app": { "url": "…/MyXterm-1.3.0-macos-arm64.zip", "sha256": "…", "size": 21345678 },
    "windows-x86_64-exe": { "url": "…", "sha256": "…", "size": 0 },
    "linux-x86_64-appimage": { "url": "…", "sha256": "…", "size": 0 }
  },
  "next_key": null
}
```
Detached signature `latest.json.minisig`, ed25519, public key compiled into the binary.
The client **rejects** a bad or missing signature, `expires` in the past (freeze attack), a version lower than the installed one (rollback attack),
an unknown schema, or a target/hash mismatch. Key rotation: `next_key` is announced in metadata signed by the current key; clients
trust it after it has appeared in two consecutive releases.

## Apply flow (self-managed installs only)
Background download (bandwidth cap, resumable, temp dir 0700) → verify SHA-256 **and** the signature chain → stage next to the
current install → swap atomically **at quit** (or "Restart now") → keep the previous version → after two failed launches of the new version, roll back
automatically and show why. Package-managed installs only show the exact upgrade command (`brew upgrade --cask myxterm`, `winget upgrade MyXterm`, `sudo apt upgrade myxterm`, `flatpak update`).

## Safety rules
- No modal and no popup for normal releases; a quiet indicator only. Security releases get one non-modal toast.
- Never restart while sessions are live without listing them (PROD flagged) and getting explicit confirmation; after the restart, the workspace comes back as cold tabs.
- Never auto-install without a user action, unless the user enabled "install automatically on quit".
- Updates never change settings, sessions or keys without a migration that has its own test and a backup.

## Release signing key
Stored only as a GitHub Actions environment secret in an environment that requires the owner's approval for each release job, plus an
offline backup held by the owner. It never appears in the repo or logs. Rotation and compromise procedure documented in `SECURITY.md`.
OS code signing (Apple Developer ID, Windows Authenticode) is separate and optional (it costs money, so it's an owner gate); our ed25519 verification works without it.

## Performance
The update code isn't linked into the startup path; the network runtime starts lazily. The check is one HTTPS GET of a < 4 KB file.
An idle running app adds exactly one scheduled wakeup per 24 h. Benchmarks: cold-start budget unchanged with updates enabled (CI gate).

## Tests
Signature (valid/invalid/missing), expired metadata, downgrade offer, wrong-target hash, truncated download + resume, kill during swap,
new version that crashes at start → rollback, offline mode makes zero network calls (socket-level test), policy lock, mirror fallback order,
6-hour throttle, package-managed install shows a command and never self-modifies.
