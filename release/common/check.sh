#!/usr/bin/env bash
# Run repository format, lint, and test checks.
set -euo pipefail
root="$(cd "$(dirname "$0")/../.." && pwd)"
cd "$root"
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test --locked
