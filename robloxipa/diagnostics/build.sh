#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")"
rustup target add aarch64-apple-ios
mkdir -p build
rm -f build/BeatballDiagnostics.dylib build/MACHO-VALIDATION.json build/SOURCE-SHA256SUMS
rustc --edition=2024 --crate-name beatball_diagnostics --crate-type staticlib \
  --target aarch64-apple-ios -D warnings -C panic=abort -C opt-level=z -C codegen-units=1 \
  diagnostics.rs -o build/libbeatball_diagnostics.a
toolchain_root=$(rustc --print sysroot)
host_triple=$(rustc -vV | sed -n 's/^host: //p')
linker="$toolchain_root/lib/rustlib/$host_triple/bin/rust-lld"
"$linker" -flavor darwin -dylib -arch arm64 -platform_version ios 14.0 14.0 \
  -undefined dynamic_lookup -dead_strip -u _BTDiagnosticsInitialize \
  -install_name @rpath/BeatballDiagnostics.dylib \
  build/libbeatball_diagnostics.a -o build/BeatballDiagnostics.dylib
sha256sum build/BeatballDiagnostics.dylib > build/SHA256SUMS
sha256sum diagnostics.rs ui_layout.rs runtime_catalog.rs build.sh > build/SOURCE-SHA256SUMS
