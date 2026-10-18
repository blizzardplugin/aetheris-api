#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
rustup target add wasm32-unknown-unknown
cargo fmt --manifest-path sdk/rust/Cargo.toml -- --check
cargo fmt --manifest-path plugins/sdk-example/Cargo.toml -- --check
cargo clippy --manifest-path sdk/rust/Cargo.toml --target wasm32-unknown-unknown -- -D warnings
cargo clippy --locked --manifest-path plugins/sdk-example/Cargo.toml --target wasm32-unknown-unknown -- -D warnings
cargo build --locked --manifest-path plugins/sdk-example/Cargo.toml --target wasm32-unknown-unknown --release
cargo fmt --manifest-path plugins/sdk-writes/Cargo.toml -- --check
cargo clippy --locked --manifest-path plugins/sdk-writes/Cargo.toml --target wasm32-unknown-unknown -- -D warnings
cargo build --locked --manifest-path plugins/sdk-writes/Cargo.toml --target wasm32-unknown-unknown --release
cargo fmt --manifest-path plugins/survival-observer/Cargo.toml -- --check
cargo clippy --locked --manifest-path plugins/survival-observer/Cargo.toml --target wasm32-unknown-unknown -- -D warnings
cargo build --locked --manifest-path plugins/survival-observer/Cargo.toml --target wasm32-unknown-unknown --release
if [[ -n "${CARGO_TARGET_DIR:-}" ]]; then
  for guest in sdk-example sdk-writes survival-observer; do
    case "$guest" in
      sdk-example) module=aetheris_sdk_example ;;
      sdk-writes) module=aetheris_sdk_writes ;;
      survival-observer) module=aetheris_survival_observer ;;
    esac
    guest_output="plugins/$guest/target/wasm32-unknown-unknown/release"
    mkdir -p "$guest_output"
    cp "$CARGO_TARGET_DIR/wasm32-unknown-unknown/release/$module.wasm" "$guest_output/$module.wasm"
  done
fi
rustfmt --check scripts/sdk_parser_tests.rs
sdk_test_binary="$(mktemp /tmp/aetheris-sdk-parser.XXXXXX)"
trap 'rm -f "$sdk_test_binary"' EXIT
rustc --edition=2024 --test scripts/sdk_parser_tests.rs -o "$sdk_test_binary"
"$sdk_test_binary"
python3 scripts/update_item_properties.py --check
python3 scripts/update_compatibility.py --check
cargo fmt --all -- --check
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo test --locked --workspace
cargo build --locked --release
python3 scripts/smoke.py
python3 scripts/books_maps_smoke.py
python3 scripts/mcpe_smoke.py
python3 scripts/builtin_plugins_smoke.py
python3 scripts/plugin_permissions_smoke.py
python3 scripts/local_login_smoke.py
python3 scripts/gameplay_latency.py --verify
python3 scripts/terrain_smoke.py
python3 scripts/nature_smoke.py
python3 scripts/catalog_smoke.py
python3 scripts/inventory_crafting_smoke.py
python3 scripts/crafting_smelting_smoke.py
python3 scripts/inventory_events_smoke.py
python3 scripts/containers_survival_smoke.py
python3 scripts/survival_progress_smoke.py
python3 scripts/gameplay_precision_smoke.py
python3 scripts/survival_systems_smoke.py
python3 scripts/animals_smoke.py
python3 scripts/mobs_fixture_test.py
python3 scripts/mobs_smoke.py
python3 scripts/mobility_smoke.py
python3 scripts/equine_equipment_smoke.py
python3 scripts/ecology_smoke.py
python3 scripts/agriculture_smoke.py
python3 scripts/weather_smoke.py
python3 scripts/snow_biomes_smoke.py
python3 scripts/redstone_smoke.py
python3 scripts/mechanics_smoke.py
python3 scripts/water_smoke.py
python3 scripts/fluid_physics_smoke.py
python3 scripts/landscape_smoke.py
cargo build --locked --release -p aetheris-storage --example world_growth_probe
python3 scripts/world_growth_smoke.py
python3 scripts/plugin_gameplay_smoke.py
python3 scripts/historical_world_smoke.py
python3 scripts/migration_smoke.py
python3 scripts/historical_full_smoke.py
python3 scripts/dimension_migration_smoke.py
python3 scripts/portals_smoke.py
python3 scripts/nether_smoke.py
python3 scripts/sdk_lua_smoke.py
python3 scripts/sdk_writes_reload_smoke.py
python3 scripts/compatibility_capture_test.py
python3 scripts/login_diagnostics_test.py
python3 scripts/packet_diagnostics_test.py
python3 scripts/client_transport_test.py
python3 scripts/compatibility_relay_smoke.py
python3 scripts/enchantments_fishing_smoke.py
python3 scripts/legacy_interactions_smoke.py
python3 scripts/hosting_release_tests.py
python3 tools/ios-control/tests.py
