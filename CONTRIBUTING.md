# Contributing to MyXterm

Thanks for your interest! MyXterm is pre-alpha: it runs on macOS and builds on Windows and Linux. The most useful
contributions right now are bug reports, workflow descriptions from real infrastructure work, testing on Windows and
Linux, and reviews of the design documents in `docs/`.

## Ground rules
- **Free forever.** Contributions must not add paid features, license checks, mandatory accounts, ads or telemetry.
- **Security and speed first.** Read [docs/ENGINEERING_RULES.md](docs/ENGINEERING_RULES.md), [docs/performance/PERFORMANCE_BUDGET.md](docs/performance/PERFORMANCE_BUDGET.md) and [docs/design/UI_SPEC.md](docs/design/UI_SPEC.md).
- **No real data.** Never include real hostnames, IP addresses, credentials, keys or customer output in issues, tests, fixtures or screenshots. Use synthetic data.
- **Honesty.** Don't claim a platform, test or benchmark result you didn't actually run.

## Developer Certificate of Origin (DCO)
We use the [DCO](https://developercertificate.org/) instead of a CLA. Sign off every commit:
```
git commit -s -m "feat(ssh): host-key store [SSH-004]"
```
This adds `Signed-off-by: Your Name <you@example.com>`, certifying you have the right to submit the work under the Apache-2.0 license.

## Workflow
1. Open or pick an issue; for larger changes, discuss the design first.
2. Branch from `main`: `feature/…`, `fix/…`, `perf/…`, `security/…`, `docs/…`.
3. Conventional commits with an ID where one exists: `fix(terminal): prevent resize race [REG-005]`.
4. Open a pull request using the template. UI changes need before/after screenshots (dark, light, small screen) with synthetic data.
5. CI must pass on macOS, Windows and Linux, including performance and visual-regression gates once they exist. Tests are never disabled to get green CI.

## Building
See [docs/BUILD_GUIDE.md](docs/BUILD_GUIDE.md). In short: Rust 1.100, then `cargo run -p myxterm-desktop`; run
`./scripts/gate.sh` before every commit.

## Licensing of contributions
By contributing, you agree that your contributions are licensed under the [Apache License 2.0](LICENSE).
New dependencies must have licenses compatible with Apache-2.0 (checked by `cargo-deny`); copyleft components only as separate external programs.
