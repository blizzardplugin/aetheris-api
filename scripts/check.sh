#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
python3 scripts/update_compatibility.py --check
cargo fmt --all -- --check
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo test --locked --workspace
cargo build --locked --release
python3 scripts/smoke.py
python3 scripts/mcpe_smoke.py
python3 scripts/plugin_gameplay_smoke.py
python3 scripts/compatibility_capture_test.py
python3 scripts/compatibility_relay_smoke.py
