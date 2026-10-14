#!/usr/bin/env bash
# Carregar com: source scripts/dev-env.sh
export RUSTUP_HOME="${RUSTUP_HOME:-/workspace/.toolchains/rustup}"
export CARGO_HOME="${CARGO_HOME:-/workspace/.toolchains/cargo}"
export PATH="$CARGO_HOME/bin:$PATH"
if [[ -x /workspace/.toolchains/test-python/bin/python3 ]]; then
  export PATH="/workspace/.toolchains/test-python/bin:$PATH"
fi
export CARGO_BUILD_JOBS="${CARGO_BUILD_JOBS:-3}"
