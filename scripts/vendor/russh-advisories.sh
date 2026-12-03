#!/usr/bin/env bash
# RustSec advisories for the vendored russh (FLOW_CONTROL_R1 M6, R3 S4). cargo-deny and cargo-audit match advisories
# only against registry packages, and the [patch] makes russh a path package, so the normal advisory check skips it
# (verified 2026-12-02 with a fake advisory). This copies Cargo.lock, gives the russh entry back its crates.io source
# and checksum (from russh.env), and runs cargo-audit on that copy: the real dependency set, with russh visible.
# Fails on any vulnerability advisory; yanked/unmaintained notices stay warnings, like the main cargo-deny policy.
#
#   scripts/vendor/russh-advisories.sh [extra cargo-audit args, e.g. --db DIR --no-fetch]
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
# shellcheck source=russh.env
source "$root/scripts/vendor/russh.env"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT

awk -v ver="$RUSSH_VERSION" -v sum="$RUSSH_CRATE_SHA256" '
  { print }
  prev == "name = \"russh\"" && $0 == "version = \"" ver "\"" {
    print "source = \"registry+https://github.com/rust-lang/crates.io-index\""
    print "checksum = \"" sum "\""
    n++
  }
  { prev = $0 }
  END { if (n != 1) { print "russh " ver " not found exactly once in Cargo.lock" > "/dev/stderr"; exit 1 } }
' "$root/Cargo.lock" >"$work/Cargo.lock"

# The rewritten entry must be the only change.
if [ "$(diff "$root/Cargo.lock" "$work/Cargo.lock" | grep -c '^>')" != 2 ]; then
  echo "russh-advisories.sh: unexpected lockfile rewrite" >&2
  exit 1
fi
cargo audit --file "$work/Cargo.lock" "$@"
