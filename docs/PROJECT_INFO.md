# Project identity (single source of truth)

These values feed the About screen, `Cargo.toml` workspace metadata (`authors`, `homepage`, `repository`, `license`),
installers (macOS `Info.plist`, Windows version resource/MSI, Linux `.desktop` + AppStream metainfo), README, SECURITY.md and release notes.
They are generated into code at build time from this file (or a `project.toml` mirror of it), never hand-copied.

| Field | Value | Notes |
|---|---|---|
| Product name | MyXterm | Working name; trademark/confusion check pending (T0.2) |
| Developer / author | **Pavel Stegnii** | Owner-requested credit in About |
| Contact email | **p.s.adramelech@gmail.com** | Owner-provided for public display in About and docs. Becomes public when the repo is published. |
| Website | **https://myxterm.org** | ⚠ **Not registered as of 2026-11-27** (.org registry: "Domain not found"). Owner action: register the domain (costs money). Until then the link shows, but the site doesn't exist. |
| Repository | https://github.com/adramelech/MyXterm | Private until T13.4 |
| License | Apache-2.0 (pending owner confirmation) | |
| Copyright line | © 2026 Pavel Stegnii and MyXterm contributors | |
| In-app statement | Owner decision: "Free and open source forever, no accounts, no telemetry" **or** Fable's "Free and open source under Apache-2.0. No accounts. No telemetry." (a license can't bind future versions) | DES-002 §9 |
| Security contact | GitHub private security advisories (+ email above until a dedicated address exists) | SECURITY.md |
| Update sources | 1. GitHub Releases `latest.json` · 2. `https://myxterm.org/latest.json` (once the site exists) | See `docs/architecture/UPDATE_SYSTEM.md` |
