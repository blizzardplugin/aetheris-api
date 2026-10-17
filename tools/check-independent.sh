#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
if [[ $# -gt 1 || ( $# -eq 1 && $1 != --host-smoke ) ]]; then
  echo 'Uso: tools/check-independent.sh [--host-smoke]' >&2
  exit 1
fi
migration_python="${AETHERIS_MIGRATION_PYTHON:-python3}"
cargo fmt --manifest-path tools/commercial-policy/Cargo.toml -- --check
cargo clippy --locked --manifest-path tools/commercial-policy/Cargo.toml --all-targets -- -D warnings
cargo test --locked --manifest-path tools/commercial-policy/Cargo.toml
cargo build --locked --manifest-path tools/commercial-policy/Cargo.toml --release
PYTHONPATH=tools/php-migrate "$migration_python" -m unittest discover -s tools/php-migrate/tests -v
if [[ ${1:-} == --host-smoke ]]; then
  python3 tools/php-migrate/smoke_server.py --converter-python "$migration_python"
  python3 tools/php-migrate/smoke_advanced.py --converter-python "$migration_python"
  python3 tools/php-migrate/smoke_advanced.py --batch --converter-python "$migration_python"
  "$migration_python" tools/php-migrate/smoke_transition.py
fi
