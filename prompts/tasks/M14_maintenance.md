# M14 — Open-source maintenance (standing card, repeat)

## T14.1 Triage loop
**Do** Read new issues/PRs/Dependabot alerts; label; reproduce bugs with a failing test first; security reports via private advisories only; update bugs.toml.
**Gate** Every confirmed bug has a regression test or a documented reason.

## T14.2 Dependency & perf hygiene (monthly)
**Do** Update deps in a branch; full test + perf run; compare to the last release; review new licenses (cargo-deny).
**Gate** No perf regression beyond threshold merged without an ADR.

## T14.3 Release train
**Do** Changelog, version bump, tag, CI release, checksums/SBOM, release notes, package-manager manifests.
**Gate** Same as T13.3/T13.4 (owner approval for each public release until the owner says otherwise).
