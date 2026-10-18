use super::*;
use crate::tests::{joined, setup};
use aetheris_plugin_api::PluginId;
use aetheris_world::{CACHE_ENTRY_BYTES, Chunk};
fn cold() -> (
    tempfile::TempDir,
    Game,
    aetheris_network::bridge::NetworkSide,
) {
    let (d, mut g, s) = setup();
    g.world = World::new(CACHE_ENTRY_BYTES * 16).unwrap();
    for x in -1..=1 {
        for z in -1..=1 {
            let mut c = Chunk::flat(ChunkPos { x, z });
            for lx in 0..16 {
                for lz in 0..16 {
                    c.set_biome(lx, lz, 12, 0x83b593).unwrap();
                }
            }
            g.world.insert(c, &[]).unwrap();
        }
    }
    g.config.gameplay.weather.surface_random_tick_speed = 16;
    g.config.gameplay.weather.lightning_interval_seconds = 0;
    g.config.gameplay.weather.cycle = false;
    g.set_weather(WeatherKind::Rain, 2400).unwrap();
    (d, g, s)
}
fn put(g: &mut Game, p: [i32; 3], id: u8, data: u8) {
    g.world
        .set_block(p[0], p[1] as u8, p[2], Block { id, data })
        .unwrap();
}
fn get(g: &Game, p: [i32; 3]) -> Block {
    g.world.resident_block(p).unwrap()
}
fn item(id: u16, count: u8) -> ItemStack {
    ItemStack {
        id,
        count,
        ..Default::default()
    }
}
#[test]
fn snowfall_requires_cold_rain_sky_support_and_has_bounded_layers() {
    let (_d, mut g, _s) = cold();
    assert!(g.precipitation_column([3, 3, 3]));
    assert_eq!(get(&g, [3, 4, 3]), Block { id: 78, data: 0 });
    assert!(!g.precipitation_column([3, 4, 3]));
    g.config.gameplay.weather.snow_max_layers = 8;
    for expected in 1..=7 {
        assert!(g.winter_block([3, 4, 3]));
        assert_eq!(get(&g, [3, 4, 3]).data, expected);
    }
    assert!(!g.winter_block([3, 4, 3]));
    assert_eq!(get(&g, [3, 5, 3]).id, 0);
    g.set_weather(WeatherKind::Clear, 200).unwrap();
    assert!(!g.precipitation_column([4, 3, 4]));
    assert!(!g.winter_block([3, 4, 3])); // limpar não derrete neve fria
    g.set_weather(WeatherKind::Rain, 200).unwrap();
    put(&mut g, [4, 8, 4], 20, 0);
    assert!(!g.precipitation_column([4, 3, 4]));
    put(&mut g, [5, 3, 5], 44, 0);
    assert!(!g.precipitation_column([5, 3, 5]));
    put(&mut g, [5, 3, 5], 18, 0);
    assert!(g.precipitation_column([5, 3, 5]));
    g.shutdown().unwrap();
}
#[test]
fn supported_snow_melts_only_when_warm_or_exposed_to_live_heat() {
    let (_d, mut g, _s) = cold();
    put(&mut g, [3, 4, 3], 78, 0);
    assert!(!g.winter_block([3, 4, 3])); // céu 15 não é calor de tocha
    put(&mut g, [4, 4, 3], 50, 0);
    assert!(g.winter_block([3, 4, 3]));
    assert_eq!(get(&g, [3, 4, 3]).id, 0);
    put(&mut g, [4, 4, 3], 0, 0);
    put(&mut g, [3, 4, 3], 78, 0);
    assert!(!g.winter_block([3, 4, 3]));
    put(&mut g, [3, 3, 3], 0, 0);
    assert!(g.winter_block([3, 4, 3])); // suporte perdido mesmo sem sorteio
    let mut warm = Chunk::flat(ChunkPos { x: 0, z: 0 });
    warm.set_block(3, 4, 3, Block { id: 78, data: 0 }).unwrap();
    g.world = World::new(CACHE_ENTRY_BYTES).unwrap();
    g.world.insert(warm, &[]).unwrap();
    assert!(g.winter_block([3, 4, 3]));
    assert_eq!(get(&g, [3, 4, 3]).id, 0);
    put(&mut g, [3, 4, 3], 79, 0);
    assert!(g.winter_block([3, 4, 3]));
    assert_eq!(get(&g, [3, 4, 3]), Block { id: 8, data: 0 });
    put(&mut g, [3, 4, 3], 174, 0);
    for _ in 0..5 {
        g.tick_precipitation();
    }
    assert_eq!(get(&g, [3, 4, 3]).id, 174);
    g.shutdown().unwrap();
}
#[test]
fn freeze_checks_source_edges_light_roof_missing_neighbors_and_occupants() {
    let (_d, mut g, _s) = cold();
    put(&mut g, [3, 3, 3], 9, 0);
    assert!(g.precipitation_column([3, 3, 3]));
    assert_eq!(get(&g, [3, 3, 3]).id, 79);
    put(&mut g, [4, 3, 4], 8, 1);
    assert!(!g.precipitation_column([4, 3, 4]));
    put(&mut g, [4, 3, 4], 8, 0);
    put(&mut g, [4, 4, 4], 20, 0);
    assert!(!g.precipitation_column([4, 3, 4]));
    put(&mut g, [4, 4, 4], 0, 0);
    put(&mut g, [5, 4, 4], 50, 0);
    assert!(!g.precipitation_column([4, 3, 4]));
    put(&mut g, [5, 4, 4], 0, 0);
    let id = ConnectionId(2101);
    joined(&mut g, id);
    g.players.get_mut(&id).unwrap().position = Position {
        x: 4.5,
        y: 3.0,
        z: 4.5,
    };
    assert!(!g.precipitation_column([4, 3, 4]));
    g.players.remove(&id);
    assert!(g.precipitation_column([4, 3, 4]));
    for x in 7..=9 {
        for z in 7..=9 {
            put(&mut g, [x, 3, z], 8, 0);
        }
    }
    assert!(!g.precipitation_column([8, 3, 8])); // centro sem margem exposta
    g.world = World::new(CACHE_ENTRY_BYTES).unwrap();
    let mut edge = Chunk::flat(ChunkPos { x: 0, z: 0 });
    for x in 0..16 {
        for z in 0..16 {
            edge.set_biome(x, z, 12, 0).unwrap();
        }
    }
    edge.set_block(0, 3, 0, Block { id: 8, data: 0 }).unwrap();
    g.world.insert(edge, &[]).unwrap();
    assert!(!g.precipitation_column([0, 3, 0])); // vizinho ausente não vira ar presumido
    g.shutdown().unwrap();
}
#[test]
fn dry_biomes_and_snow_never_hydrate_farmland_or_extinguish_players() {
    let (_d, mut g, _s) = cold();
    let id = ConnectionId(2102);
    joined(&mut g, id);
    {
        let p = g.players.get_mut(&id).unwrap();
        p.position = Position {
            x: 3.5,
            y: 4.0,
            z: 3.5,
        };
        p.fire_ticks = 100;
    }
    assert_eq!(
        g.precipitation_at(g.players[&id].position),
        Some(Precipitation::Snow)
    );
    g.tick_effects();
    assert_eq!(g.players[&id].fire_ticks, 99);
    let mut desert = Chunk::flat(ChunkPos { x: 0, z: 0 });
    for x in 0..16 {
        for z in 0..16 {
            desert.set_biome(x, z, 2, 0).unwrap();
        }
    }
    g.world = World::new(CACHE_ENTRY_BYTES).unwrap();
    g.world.insert(desert, &[]).unwrap();
    g.sync_weather_rain();
    assert_eq!(
        g.precipitation_at(g.players[&id].position),
        Some(Precipitation::None)
    );
    assert!(!g.world.rain_reaches([3, 4, 3]));
    assert!(!g.precipitation_column([3, 3, 3]));
    g.shutdown().unwrap();
}
#[test]
fn cancellations_and_wasm_cause_ten_prevent_natural_snow_and_item_consumption() {
    let (_d, mut g, _s) = cold();
    g.events
        .agriculture
        .register(PluginId(94), 0, false, |e| {
            e.cancelled = true;
            Ok(())
        })
        .unwrap();
    assert!(!g.precipitation_column([3, 3, 3]));
    assert_eq!(get(&g, [3, 4, 3]).id, 0);
    g.events.agriculture.remove_owner(PluginId(94));
    let mut plugins = PluginManager::new().unwrap();
    let manifest = toml::from_str(include_str!(
        "../../../../../plugins/hello-world/plugin.toml"
    ))
    .unwrap();
    let wasm = r#"(module(import "aetheris" "subscribe_event"(func $s(param i32 i32)(result i32)))
     (import "aetheris" "event_read"(func $r(param i32 i32)(result i32)))(memory(export "memory")1)
     (func(export "on_load"))(func(export "on_enable")i32.const 8 i32.const 0 call $s drop)
     (func(export "on_disable"))(func(export "on_unload"))(func(export "on_error"))
     (func(export "on_event")(param i32 i64)(result i32)i32.const 0 i32.const 32 call $r drop i32.const 0 i32.load8_u i32.const 10 i32.eq))"#;
    plugins.install(manifest, wasm.as_bytes()).unwrap();
    g.install_plugins(plugins).unwrap();
    assert!(!g.precipitation_column([3, 3, 3]));
    let id = ConnectionId(2103);
    joined(&mut g, id);
    let p = g.players.get_mut(&id).unwrap();
    p.survival = true;
    p.inventory[0] = item(78, 3);
    p.hotbar[0] = Some(0);
    p.selected = 0;
    let request = game::BlockUse {
        hit: [0.5; 3],
        x: 2,
        y: 3,
        z: 2,
        item: item(78, 3),
        face: 1,
        slot: 0,
    };
    g.place_block(id, request);
    assert_eq!(get(&g, [2, 4, 2]).id, 0);
    assert_eq!(g.players[&id].inventory[0].count, 3);
    g.shutdown().unwrap();
}
#[test]
fn manual_layers_conserve_items_reject_bad_support_and_do_not_entomb_players() {
    let (_d, mut g, _s) = cold();
    let id = ConnectionId(2104);
    joined(&mut g, id);
    let p = g.players.get_mut(&id).unwrap();
    p.survival = true;
    p.inventory[0] = item(78, 9);
    p.hotbar[0] = Some(0);
    p.selected = 0;
    for n in 0..8 {
        g.now += Duration::from_secs(1);
        g.place_block(
            id,
            game::BlockUse {
                hit: [0.5; 3],
                x: 2,
                y: if n == 0 { 3 } else { 4 },
                z: 2,
                item: g.players[&id].held_item(),
                face: 1,
                slot: 0,
            },
        );
        assert_eq!(get(&g, [2, 4, 2]).data, n);
    }
    assert_eq!(g.players[&id].inventory[0].count, 1);
    put(&mut g, [3, 3, 3], 20, 0);
    g.now += Duration::from_secs(1);
    g.place_block(
        id,
        game::BlockUse {
            hit: [0.5; 3],
            x: 3,
            y: 3,
            z: 3,
            item: g.players[&id].held_item(),
            face: 1,
            slot: 0,
        },
    );
    assert_eq!(g.players[&id].inventory[0].count, 1);
    g.players.get_mut(&id).unwrap().position = Position {
        x: 2.5,
        y: 4.0,
        z: 2.5,
    };
    put(&mut g, [2, 4, 2], 78, 0);
    assert!(!g.winter_block([2, 4, 2]));
    assert_eq!(get(&g, [2, 4, 2]).data, 0);
    g.shutdown().unwrap();
}
#[test]
fn weather_surface_budget_is_finite_and_disabled_random_updates_keep_support_checks() {
    let (_d, mut g, _s) = cold();
    g.tick_precipitation();
    assert!(g.world.winter_cells(1000).len() <= MAX_MUTATIONS);
    put(&mut g, [3, 4, 3], 78, 0);
    put(&mut g, [3, 3, 3], 0, 0);
    g.config.gameplay.weather.surface_random_tick_speed = 0;
    assert!(g.winter_block([3, 4, 3]));
    put(&mut g, [3, 3, 3], 8, 0);
    for _ in 0..30 {
        g.tick_precipitation();
    }
    assert_eq!(get(&g, [3, 3, 3]).id, 8);
    g.shutdown().unwrap();
}
#[test]
fn snow_ice_biomes_and_metadata_survive_the_existing_joint_journal() {
    let (_d, mut g, _s) = cold();
    let config = g.config.clone();
    put(&mut g, [3, 4, 3], 78, 6);
    put(&mut g, [4, 3, 4], 79, 0);
    g.shutdown().unwrap();
    drop(g);
    let (_net, side) = aetheris_network::bridge::bridge();
    let mut restored = Game::new(config, side, Metrics::new().unwrap()).unwrap();
    let deadline = Instant::now() + Duration::from_secs(10);
    while !restored.world.contains(ChunkPos { x: 0, z: 0 }) {
        assert!(Instant::now() < deadline);
        restored.tick(0).unwrap();
        std::thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(restored.world.biome_id(3, 3), Some(12));
    assert_eq!(get(&restored, [3, 4, 3]), Block { id: 78, data: 6 });
    assert_eq!(get(&restored, [4, 3, 4]).id, 79);
    restored.shutdown().unwrap();
}

#[test]
fn survival_shovels_snowballs_and_silk_ice_preserve_real_world_and_inventory() {
    let (_d, mut g, _s) = cold();
    let id = ConnectionId(2105);
    joined(&mut g, id);
    let p = g.players.get_mut(&id).unwrap();
    p.survival = true;
    p.inventory[0] = item(256, 1);
    p.hotbar[0] = Some(0);
    p.selected = 0;
    put(&mut g, [2, 4, 2], 78, 5);
    g.start_mining(id, [2, 4, 2]);
    g.now += Duration::from_secs(2);
    g.break_block(id, 2, 4, 2);
    assert_eq!(get(&g, [2, 4, 2]).id, 0);
    assert_eq!(g.players[&id].inventory[0].data, 1);
    assert_eq!(
        g.dynamics
            .entities
            .values()
            .filter(|e| e.kind == 0 && e.item.id == 332)
            .count(),
        1
    );
    put(&mut g, [2, 4, 2], 80, 0);
    g.start_mining(id, [2, 4, 2]);
    g.now += Duration::from_secs(2);
    g.break_block(id, 2, 4, 2);
    assert!(
        g.dynamics
            .entities
            .values()
            .any(|e| e.kind == 0 && e.item.id == 332 && e.item.count == 4)
    );
    g.players.get_mut(&id).unwrap().inventory[0] = item(257, 1);
    put(&mut g, [2, 4, 2], 79, 0);
    g.start_mining(id, [2, 4, 2]);
    g.now += Duration::from_secs(2);
    g.break_block(id, 2, 4, 2);
    assert_eq!(get(&g, [2, 4, 2]), Block { id: 8, data: 0 });
    assert!(!g.dynamics.entities.values().any(|e| e.item.id == 79));
    g.players.get_mut(&id).unwrap().inventory[0].enchantments[16] = 1;
    put(&mut g, [2, 4, 2], 79, 0);
    g.start_mining(id, [2, 4, 2]);
    g.now += Duration::from_secs(2);
    g.break_block(id, 2, 4, 2);
    assert_eq!(get(&g, [2, 4, 2]).id, 0);
    assert!(
        g.dynamics
            .entities
            .values()
            .any(|e| e.kind == 0 && e.item.id == 79 && e.item.count == 1)
    );
    g.shutdown().unwrap();
}
#[test]
fn water_washes_snow_only_after_existing_native_and_wasm_block_decision() {
    let (_d, mut g, _s) = cold();
    put(&mut g, [2, 4, 2], 78, 0);
    put(&mut g, [3, 4, 2], 8, 0);
    for p in [[4, 4, 2], [3, 4, 1], [3, 4, 3]] {
        put(&mut g, p, 1, 0);
    }
    g.events
        .agriculture
        .register(PluginId(97), 0, false, |e| {
            if e.cause == Cause::Wash {
                e.cancelled = true;
            }
            Ok(())
        })
        .unwrap();
    g.water.changed((3, 4, 2), 0);
    for t in [5, 10, 15] {
        g.tick = t;
        g.step_water();
    }
    assert_eq!(get(&g, [2, 4, 2]).id, 78);
    g.events.agriculture.remove_owner(PluginId(97));
    for t in [20, 25, 30] {
        g.tick = t;
        g.step_water();
    }
    assert_eq!(get(&g, [2, 4, 2]).id, 8);
    assert!(!g.dynamics.entities.values().any(|e| e.item.id == 332));
    g.shutdown().unwrap();
}
