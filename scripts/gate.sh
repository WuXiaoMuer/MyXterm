#!/usr/bin/env bash
# Full pre-commit gate (ENGINEERING_RULES §7). Stops at the first failure; nothing is committed by this script.
# Throttled so it can run next to other builds on a 16 GB machine.
set -euo pipefail
cd "$(dirname "$0")/.."
export CARGO_BUILD_JOBS="${CARGO_BUILD_JOBS:-4}"
run() { echo "== $*"; "$@"; }
run cargo xtask status --check
run cargo fmt --all --check
run cargo clippy -q --workspace --all-targets -- -D warnings
run cargo nextest run --workspace --no-fail-fast
run cargo deny check
run gitleaks dir . --no-banner --config .gitleaks.toml --redact
echo "gate: all green"
