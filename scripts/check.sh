#!/bin/bash
# RustWorld CI-style checks: format, lint, tests.
# Usage: ./scripts/check.sh [--release]
set -euo pipefail
cd "$(dirname "$0")/.."

echo '== cargo fmt --check =='
cargo fmt --check

echo '== cargo clippy --all-targets -- -D warnings =='
cargo clippy --all-targets -- -D warnings

echo '== cargo test --all-targets =='
cargo test --all-targets

if [[ "${1:-}" == "--release" ]]; then
    echo '== cargo check --release =='
    cargo check --release
fi

echo 'All checks passed.'
