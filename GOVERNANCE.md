# Governance

## Roles
- **Maintainer / project owner:** Pavel Stegnii. Final decisions on scope, releases, licensing, security disclosures and anything that costs money or is published.
- **Implementer:** Claude Code (AI coding agent), working under [CLAUDE.md](CLAUDE.md), with every change committed to this repository and reviewable.
- **Independent reviewer:** Fable (AI reviewer), whose design, architecture, security and performance reviews are stored verbatim under `docs/design/fable/` and `docs/reviews/`. Fable advises; it does not approve releases.
- **Contributors:** anyone submitting issues or pull requests under [CONTRIBUTING](CONTRIBUTING.md).

## How decisions are made
1. Significant technical decisions are written as ADRs in `docs/architecture/adr/`, with alternatives and evidence (benchmarks, prototypes, tests).
2. Mandatory review gates (architecture, terminal engine, SSH, vault, SFTP, UI, threat model, plugins, release readiness) get an independent Fable review before they're finalised; disagreements are settled by evidence, max two rounds, then decided by the maintainer and recorded in `docs/reviews/FABLE_COLLABORATION.md`.
3. Disagreements between contributors are resolved by discussion on the issue; the maintainer decides if no consensus emerges.

## Permanent commitments
These can't be changed by any governance decision: the core application stays free and open source, with no paid editions, feature gating, mandatory accounts or mandatory telemetry.

## Releases
Only the maintainer approves public releases, publication of the repository, and release-signing operations.
