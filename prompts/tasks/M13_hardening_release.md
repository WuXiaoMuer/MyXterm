# M13 — Hardening & release (run once for v1.0 = P0, then per tier)

## T13.1 Security audit  · Fable gate (threat model)
**Do** `docs/security/THREAT_MODEL.md` (V2 §30 list: malicious servers/output/escape sequences, clipboard, SFTP paths/symlinks, imports, injection, credential theft, agent-forwarding abuse, plugins, web content, IPC, supply chain, updates, listeners, temp files, privilege escalation).
Run: fuzzers (parser, config, importers, SFTP paths), cargo-deny/audit/vet, secret-scan, IPC permission tests, temp-file audit, listener audit. Fable security review.
**Gate** No open critical/high findings; each fixed issue has a regression test.

## T13.2 Performance, stress, soak
**Do** Full harness on macOS (local) + Windows/Linux (CI and VMs): budgets, 10/25/50/100 sessions, connect/disconnect ×1000, parallel transfers, continuous output, 10k/100k catalogs, 8 h soak (RSS/CPU growth). Compare to competitors on identical hardware only.
Write `docs/PERFORMANCE_REPORT.md` with hardware, OS, version, method, runs, median, p95/p99, peaks. Fable reviews methodology.
**Gate** Budgets met or exceptions documented with owner approval; soak only reported after it actually finished.

## T13.3 Packaging & update pipeline
**Do** macOS: arm64 + x64 (or universal) .app, DMG, ZIP, Homebrew cask; Windows: x64 (+ARM64) MSI/EXE + portable ZIP, WinGet manifest; Linux: AppImage, DEB, RPM, tar.gz, Flatpak (limits documented).
SHA-256 checksums, SBOM (CycloneDX). Update **install** path (`update-apply`, design in `docs/architecture/UPDATE_SYSTEM.md`): user-initiated resumable download, verify, stage, swap at quit via an unelevated helper (no services or scheduled tasks), session-store snapshot + auto-rollback, 14-day revert, a restart sheet where Enter never restarts; notify-only for DEB/RPM/MSI-per-machine; Flatpak without the checker; verify Homebrew/WinGet self-update tolerance. Homebrew cask + WinGet manifests updated by the release job.
Signing: if no Apple Developer ID / Windows cert → unsigned builds with honest install notes (never tell users to disable Gatekeeper/SIP). Buying certificates = Owner gate.
**Gate** `release.yml` builds every artifact from a tag in CI; artifacts install and launch on each OS (record which were tested by hand).

## T13.4 Public release  · Owner gate + Fable gate (release readiness)
**Do** Owner approves name + making repo public. README with real screenshots, real download links, honest limitations; release notes, KNOWN_LIMITATIONS, PLATFORM_SUPPORT, USER_GUIDE; final comparison matrix vs MobaXterm Pro (claims backed by measurements only).
**Gate** Release checklist (`docs/RELEASE_CHECKLIST.md`) 100 % ticked; Fable release review recorded.

## T13.5 Final design audit  · Fable gate (final design assessment)
**Do** App-wide audit before the first stable release: inconsistent or duplicate components, unused elements, duplicate settings, unnecessary steps; review typography, spacing, colour,
a11y states, shortcuts, dialogs, error/loading/empty states, defaults, platform behaviour, key workflows, performance under realistic load. README and release screenshots come
only from the real build with synthetic data (never concept mockups).
**Gate** Fable final assessment recorded; significant findings fixed; VR baselines re-approved.
