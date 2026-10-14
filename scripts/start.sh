#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
exec ./target/release/aetheris-server --config "${AETHERIS_CONFIG:-config/server.toml}" "$@"
