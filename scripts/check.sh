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

if command -v cargo-deny >/dev/null 2>&1; then
  echo "==> cargo deny"
  cargo deny check
else
  echo "!! cargo-deny not installed; CI runs it (https://embarkstudios.github.io/cargo-deny/)"
fi

# Windows is Tier 1; the target is optional locally but checked in CI.
if rustup target list --installed 2>/dev/null | grep -qx x86_64-pc-windows-gnu; then
  echo "==> cargo check (windows-gnu)"
  cargo check --workspace --all-targets --target x86_64-pc-windows-gnu
fi
