#!/usr/bin/env bash
# Local gate for Pandion. Mirrors the PR CI checks.
set -euo pipefail
cd "$(dirname "$0")/.."

echo "==> cargo fmt"
cargo fmt --all -- --check

echo "==> cargo clippy"
cargo clippy --workspace --all-targets -- -D warnings

echo "==> cargo test"
cargo test --workspace

if [[ -x tools/rust-perf-lint/scripts/perf-lint.sh ]]; then
  echo "==> perf-lint (report)"
  bash tools/rust-perf-lint/scripts/perf-lint.sh \
    --workspace . --mode report --tier strict
else
  echo "!! tools/rust-perf-lint missing; run: git submodule update --init --recursive" >&2
fi
