#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
dbus-run-session -- env AIRDROP_TEST_BUS=1 cargo test --locked -- --include-ignored
cargo build --release --locked
scripts/test-install.sh
