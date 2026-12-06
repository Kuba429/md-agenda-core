#!/usr/bin/env bash
# The gate for every change: formatting, clippy with warnings as errors, every test.
set -euo pipefail
cd "$(dirname "$0")/.."
cargo fmt --check
cargo clippy --all-targets -- -D warnings
AGENDA_VAULT_DIR="$PWD/test-vault" cargo test -- --test-threads=1
