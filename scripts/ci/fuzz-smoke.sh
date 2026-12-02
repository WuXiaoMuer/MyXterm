#!/usr/bin/env bash
# Short fuzz run of every target of one fuzz crate, on the stable toolchain with libFuzzer's coverage flags and no
# sanitizer (the way the vault fuzz job runs). A crash, a failed check or an out-of-memory report fails the script;
# reproducers land in <fuzz dir>/artifacts/.
#
#   scripts/ci/fuzz-smoke.sh <fuzz dir> [seconds per target, default 30]
#   scripts/ci/fuzz-smoke.sh crates/terminal/fuzz 30
#   scripts/ci/fuzz-smoke.sh crates/zmodem/fuzz 30
set -euo pipefail

dir=${1:?usage: fuzz-smoke.sh <fuzz dir> [seconds per target]}
seconds=${2:-30}
case "$seconds" in '' | *[!0-9]*) echo "seconds must be a number" >&2; exit 2 ;; esac

cd "$dir"
host=$(rustc -vV | sed -n 's/^host: //p')
flags="-Cpasses=sancov-module -Cllvm-args=-sanitizer-coverage-level=4"
flags="$flags -Cllvm-args=-sanitizer-coverage-inline-8bit-counters -Cllvm-args=-sanitizer-coverage-pc-table"
flags="$flags -Cllvm-args=-sanitizer-coverage-trace-compares --cfg fuzzing -Cdebug-assertions -Coverflow-checks"

RUSTFLAGS="$flags" cargo build --locked --release --target "$host"

target_dir=${CARGO_TARGET_DIR:-target}
mkdir -p artifacts
for src in fuzz_targets/*.rs; do
    name=$(basename "$src" .rs)
    mkdir -p "corpus/$name"
    echo "== $dir: $name (${seconds}s)"
    "$target_dir/$host/release/$name" "corpus/$name" seeds \
        -max_total_time="$seconds" -rss_limit_mb=1024 -timeout=10 -max_len=4096 \
        -artifact_prefix=artifacts/ -print_final_stats=1 2>&1 | tail -n 12
done
