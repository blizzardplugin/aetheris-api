#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
source scripts/dev-env.sh
if ! command -v rustup >/dev/null; then
  mkdir -p "$RUSTUP_HOME" "$CARGO_HOME"
  installer=$(mktemp /tmp/aetheris-rustup-XXXXXX.sh)
  trap 'rm -f "$installer"' EXIT
  curl --fail --show-error --silent --proto '=https' --tlsv1.2 https://sh.rustup.rs -o "$installer"
  sh "$installer" -y --no-modify-path --profile minimal --default-toolchain 1.99.0
fi
command -v cc >/dev/null || { echo 'Instale o compilador C/linker do sistema antes de continuar.' >&2; exit 1; }
rustup toolchain install 1.99.0 --profile minimal --component rustfmt --component clippy
test_python_dir=/workspace/.toolchains/test-python
if [[ ! -x "$test_python_dir/bin/python3" ]]; then python3 -m venv "$test_python_dir"; fi
"$test_python_dir/bin/python3" -m pip install --disable-pip-version-check --no-input -r scripts/requirements-test.txt
export PATH="$test_python_dir/bin:$PATH"
cargo fetch --locked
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
