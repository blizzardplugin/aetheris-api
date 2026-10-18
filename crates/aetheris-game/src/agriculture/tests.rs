use super::*;
use crate::tests::{joined, setup as base_setup};
fn setup() -> (
    tempfile::TempDir,
    Game,
    aetheris_network::bridge::NetworkSide,
) {
    let (d, mut g, s) = base_setup();
    for x in -1..=1 {
        for z in -1..=1 {
            g.world
                .insert(aetheris_world::Chunk::flat(ChunkPos { x, z }), &[])
                .unwrap();
        }
    }
    (d, g, s)
}
use aetheris_plugin_api::PluginId;
fn actor(g: &mut Game) -> ConnectionId {
    let id = ConnectionId(2901);
    joined(g, id);
    let p = g.players.get_mut(&id).unwrap();
    p.survival = true;
    p.inventory = [ItemStack::default(); 36];
    g.config.gameplay.mob_spawning = false;
    id
}
fn put(g: &mut Game, p: [i32; 3], id: u8, data: u8) {
    g.world
        .set_block(p[0], p[1] as u8, p[2], Block { id, data })
        .unwrap();
}
fn use_at(g: &mut Game, id: ConnectionId, p: [i32; 3], held: ItemStack, face: u8) {
    let player = g.players.get_mut(&id).unwrap();
    player.inventory[0] = held;
    player.hotbar[0] = Some(0);
    player.selected = 0;
    g.now += Duration::from_secs(1);
    g.place_block(
        id,
        game::BlockUse {
            hit: [0.5; 3],
            x: p[0],
            y: p[1],
            z: p[2],
            item: held,
            face,
            slot: 0,
        },
    );
}
#[test]
fn hoe_seeds_all_food_crops_and_bonemeal_conserve_inventory() {
    let (_d, mut g, _s) = setup();
    let id = actor(&mut g);
    use_at(&mut g, id, [2, 3, 0], item(290, 1, 0), 1);
    assert_eq!(g.farm_block([2, 3, 0]).unwrap().id, 60);
    assert_eq!(g.players[&id].inventory[0].data, 1);
    for (seed, block) in [
        (295, 59),
        (391, 141),
        (392, 142),
        (458, 244),
        (361, 104),
        (362, 105),
    ] {
        put(&mut g, [2, 4, 0], 0, 0);
        use_at(&mut g, id, [2, 3, 0], item(seed, 3, 0), 1);
        assert_eq!(g.farm_block([2, 4, 0]), Some(Block { id: block, data: 0 }));
        assert_eq!(g.players[&id].inventory[0].count, 2);
        for _ in 0..4 {
            use_at(&mut g, id, [2, 4, 0], item(351, 3, 15), 1);
        }
        assert_eq!(g.farm_block([2, 4, 0]).unwrap().data, 7);
    }
    g.shutdown().unwrap();
}
#[test]
fn canceled_native_wasm_and_inventory_operations_have_no_partial_commit() {
    let (_d, mut g, _s) = setup();
    let id = actor(&mut g);
    put(&mut g, [2, 3, 0], 60, 0);
    g.events
        .agriculture
        .register(PluginId(99), 0, false, |e| {
            e.cancelled = true;
            Ok(())
        })
        .unwrap();
    use_at(&mut g, id, [2, 3, 0], item(295, 3, 0), 1);
    assert_eq!(g.farm_block([2, 4, 0]).unwrap().id, 0);
    assert_eq!(g.players[&id].inventory[0].count, 3);
    g.events.agriculture.remove_owner(PluginId(99));
    g.events
        .inventory
        .register(PluginId(98), 0, false, |e| {
            e.cancelled = true;
            Ok(())
        })
        .unwrap();
    use_at(&mut g, id, [2, 3, 0], item(295, 3, 0), 1);
    assert_eq!(g.farm_block([2, 4, 0]).unwrap().id, 0);
    assert_eq!(g.players[&id].inventory[0].count, 3);
    g.events.inventory.remove_owner(PluginId(98));
    let mut plugins = PluginManager::new().unwrap();
    let manifest: aetheris_plugin_api::Manifest =
        toml::from_str(include_str!("../../../../plugins/hello-world/plugin.toml")).unwrap();
    let wasm = r#"(module (import "aetheris" "subscribe_event" (func $s (param i32 i32)(result i32))) (memory(export "memory")1) (func(export "on_load")) (func(export "on_enable")i32.const 8 i32.const 0 call $s drop) (func(export "on_disable")) (func(export "on_unload")) (func(export "on_error")) (func(export "on_event")(param i32 i64)(result i32)i32.const 1))"#;
    plugins.install(manifest, wasm.as_bytes()).unwrap();
    let player = g.players.remove(&id).unwrap();
    g.install_plugins(plugins).unwrap();
    g.players.insert(id, player);
    use_at(&mut g, id, [2, 3, 0], item(295, 3, 0), 1);
    assert_eq!(g.farm_block([2, 4, 0]).unwrap().id, 0);
    assert_eq!(g.players[&id].inventory[0].count, 3);
    g.shutdown().unwrap();
}
#[test]
fn water_hydration_distance_height_drying_and_cover_are_real() {
    let (_d, mut g, _s) = setup();
    put(&mut g, [4, 3, 4], 60, 0);
    put(&mut g, [8, 3, 8], 8, 0);
    assert_eq!(g.hydrated([4, 3, 4]), Some(true));
    g.agriculture_random([4, 3, 4], 1);
    assert_eq!(g.farm_block([4, 3, 4]).unwrap().data, 7);
    put(&mut g, [8, 3, 8], 0, 0);
    put(&mut g, [9, 3, 4], 8, 0);
    assert_eq!(g.hydrated([4, 3, 4]), Some(false));
    g.agriculture_random([4, 3, 4], 1);
    assert_eq!(g.farm_block([4, 3, 4]).unwrap().data, 6);
    put(&mut g, [4, 4, 4], 59, 0);
    for _ in 0..10 {
        g.agriculture_random([4, 3, 4], 1);
    }
    assert_eq!(g.farm_block([4, 3, 4]), Some(Block { id: 60, data: 0 }));
    put(&mut g, [4, 4, 4], 1, 0);
    g.agriculture_random([4, 3, 4], 1);
    assert_eq!(g.farm_block([4, 3, 4]).unwrap().id, 3);
    g.shutdown().unwrap();
}
#[test]
fn immature_mature_fortune_and_poison_drops_are_catalog_valid() {
    let (_d, mut g, _s) = setup();
    let mut poison = false;
    let mut varying = BTreeSet::new();
    for t in 0..2000 {
        g.tick = t;
        for (block, product) in [
            (59, 296),
            (141, 391),
            (142, 392),
            (244, 457),
            (115, 372),
            (127, 351),
        ] {
            let age = if block == 115 {
                3
            } else if block == 127 {
                8
            } else {
                7
            };
            let drops = g
                .agricultural_drops(
                    [2, 4, 0],
                    Block {
                        id: block,
                        data: age,
                    },
                    item(0, 0, 0),
                )
                .unwrap();
            assert!(drops.iter().any(|i| i.id == product));
            assert!(drops.iter().copied().all(catalog::allowed));
            poison |= drops.iter().any(|i| i.id == 394);
            if block == 141 {
                varying.insert(drops[0].count);
            }
        }
    }
    assert!(poison);
    assert!(varying.len() > 1);
    g.shutdown().unwrap();
}
#[test]
fn crops_require_light_and_soil_but_wart_grows_in_darkness() {
    let (_d, mut g, _s) = setup();
    put(&mut g, [2, 3, 0], 60, 7);
    put(&mut g, [2, 4, 0], 59, 0);
    g.dynamics.time = 0;
    assert!(g.crop_light([2, 4, 0], 9));
    for seed in 1..400 {
        g.agriculture_random([2, 4, 0], seed);
    }
    assert_eq!(g.farm_block([2, 4, 0]).unwrap().data, 7);
    put(&mut g, [2, 6, 0], 1, 0);
    g.dynamics.time = 18000;
    assert!(!g.crop_light([2, 4, 0], 8));
    put(&mut g, [3, 4, 0], 50, 0);
    assert!(g.crop_light([2, 4, 0], 9));
    put(&mut g, [3, 4, 0], 0, 0);
    g.agriculture_random([2, 4, 0], 1);
    assert_eq!(g.farm_block([2, 4, 0]).unwrap().id, 0);
    assert!(!g.dynamics.entities.is_empty());
    put(&mut g, [2, 3, 0], 88, 0);
    put(&mut g, [2, 4, 0], 115, 0);
    for seed in 1..400 {
        g.agriculture_random([2, 4, 0], seed);
    }
    assert_eq!(g.farm_block([2, 4, 0]).unwrap().data, 3);
    g.shutdown().unwrap();
}
#[test]
fn mature_stems_regrow_fruit_without_duplicate_neighbors() {
    let (_d, mut g, _s) = setup();
    for (stem, fruit) in [(104, 86), (105, 103)] {
        put(&mut g, [2, 3, 2], 60, 7);
        put(&mut g, [2, 4, 2], stem, 7);
        for d in SIDES {
            put(&mut g, offset([2, 4, 2], d).unwrap(), 0, 0);
        }
        for seed in 1..100 {
            g.agriculture_random([2, 4, 2], seed);
        }
        assert_eq!(
            SIDES
                .iter()
                .filter(|d| g.farm_block(offset([2, 4, 2], **d).unwrap()).unwrap().id == fruit)
                .count(),
            1
        );
        for d in SIDES {
            put(&mut g, offset([2, 4, 2], d).unwrap(), 0, 0);
        }
        for seed in 1..100 {
            g.agriculture_random([2, 4, 2], seed);
        }
        assert_eq!(
            SIDES
                .iter()
                .filter(|d| g.farm_block(offset([2, 4, 2], **d).unwrap()).unwrap().id == fruit)
                .count(),
            1
        );
    }
    g.shutdown().unwrap();
}
#[test]
fn cane_cactus_and_cocoa_validate_support_height_and_fertilizer() {
    let (_d, mut g, _s) = setup();
    let id = actor(&mut g);
    put(&mut g, [2, 3, 2], 12, 0);
    put(&mut g, [3, 3, 2], 8, 0);
    use_at(&mut g, id, [2, 3, 2], item(338, 3, 0), 1);
    assert_eq!(g.farm_block([2, 4, 2]).unwrap().id, 83);
    use_at(&mut g, id, [2, 4, 2], item(351, 3, 15), 1);
    assert_eq!(g.farm_block([2, 6, 2]).unwrap().id, 83);
    put(&mut g, [3, 3, 2], 0, 0);
    g.tick_agriculture();
    assert_eq!(g.farm_block([2, 4, 2]).unwrap().id, 0);
    g.tick_agriculture();
    assert_eq!(g.farm_block([2, 6, 2]).unwrap().id, 0);
    put(&mut g, [2, 4, 2], 81, 15);
    for seed in 1..100 {
        g.agriculture_random([2, 4, 2], seed);
    }
    assert_eq!(g.farm_block([2, 6, 2]).unwrap().id, 81);
    assert_eq!(g.farm_block([2, 7, 2]).unwrap().id, 0);
    put(&mut g, [3, 4, 2], 1, 0);
    g.tick_agriculture();
    assert_eq!(g.farm_block([2, 4, 2]).unwrap().id, 0);
    put(&mut g, [2, 4, 2], 17, 3);
    use_at(&mut g, id, [2, 4, 2], item(351, 3, 3), 2);
    assert_eq!(g.farm_block([2, 4, 1]), Some(Block { id: 127, data: 0 }));
    use_at(&mut g, id, [2, 4, 1], item(351, 3, 15), 2);
    assert_eq!(g.farm_block([2, 4, 1]).unwrap().data, 4);
    g.shutdown().unwrap();
}
#[test]
fn exposed_crops_survive_night_and_growth_speed_zero_does_not_stop_support_updates() {
    let (_d, mut g, _s) = setup();
    put(&mut g, [4, 3, 4], 60, 7);
    put(&mut g, [4, 4, 4], 59, 0);
    g.dynamics.time = 18000;
    assert!(g.world.agriculture_sky([4, 4, 4]));
    assert!(!g.crop_light([4, 4, 4], 9));
    g.agriculture_random([4, 4, 4], 1);
    assert_eq!(g.farm_block([4, 4, 4]), Some(Block { id: 59, data: 0 }));
    g.config.gameplay.agriculture_random_tick_speed = 0;
    g.dynamics.time = 0;
    for _ in 0..100 {
        g.tick_agriculture();
    }
    assert_eq!(g.farm_block([4, 4, 4]).unwrap().data, 0);
    put(&mut g, [4, 3, 4], 3, 0);
    g.tick_agriculture();
    assert_eq!(g.farm_block([4, 4, 4]).unwrap().id, 0);
    g.shutdown().unwrap();
}
#[test]
fn configured_random_ticks_grow_and_hydrate_without_direct_growth_calls() {
    let (_d, mut g, _s) = setup();
    put(&mut g, [4, 3, 4], 60, 0);
    put(&mut g, [4, 4, 4], 59, 0);
    put(&mut g, [7, 3, 4], 8, 0);
    g.config.gameplay.agriculture_random_tick_speed = 4096;
    for _ in 0..1000 {
        g.tick_agriculture();
        if g.farm_block([4, 4, 4]).unwrap().data == 7 {
            break;
        }
    }
    assert_eq!(g.farm_block([4, 3, 4]), Some(Block { id: 60, data: 7 }));
    assert_eq!(g.farm_block([4, 4, 4]).unwrap().data, 7);
    g.shutdown().unwrap();
}
#[test]
fn mushroom_light_mycelium_spread_density_and_giant_batch_are_real() {
    let (_d, mut g, _s) = setup();
    let p = [6, 4, 6];
    put(&mut g, [6, 3, 6], 110, 0);
    put(&mut g, p, 39, 0);
    assert_eq!(g.supports_plant(p, Block { id: 39, data: 0 }), Some(true));
    let plan = (1..100)
        .map(|s| g.fertilized(p, Block { id: 39, data: 0 }, s))
        .find(|v| v.len() > 1)
        .unwrap();
    assert!(plan.len() < 128);
    assert!(g.farm_commit(None, Cause::Fertilize, plan, None, vec![]));
    assert_eq!(g.farm_block(p).unwrap().id, 99);
    assert!(
        g.world
            .agriculture_cells(128)
            .iter()
            .all(|p| g.farm_block(*p).unwrap().id != 99)
    );
    let q = [10, 4, 10];
    put(&mut g, [10, 3, 10], 3, 0);
    assert_eq!(g.supports_plant(q, Block { id: 40, data: 0 }), Some(false));
    g.dynamics.time = 18000;
    assert_eq!(g.supports_plant(q, Block { id: 40, data: 0 }), Some(true));
    put(&mut g, q, 40, 0);
    for seed in 1..1000 {
        g.agriculture_random(q, seed);
    }
    let count = (6..=14)
        .flat_map(|x| (6..=14).map(move |z| [x, 4, z]))
        .filter(|p| g.farm_block(*p).unwrap().id == 40)
        .count();
    assert!((2..=5).contains(&count));
    g.shutdown().unwrap();
}
#[test]
fn washing_drops_and_entity_capacity_or_veto_are_conservative() {
    let (_d, mut g, _s) = setup();
    let p = [4, 4, 4];
    put(&mut g, [4, 3, 4], 60, 7);
    put(&mut g, p, 59, 7);
    g.events
        .agriculture
        .register(PluginId(9), 0, false, |e| {
            e.cancelled = true;
            Ok(())
        })
        .unwrap();
    assert!(!g.wash_plant(p, Block { id: 59, data: 7 }, Block { id: 8, data: 1 }));
    assert_eq!(g.farm_block(p).unwrap().id, 59);
    assert!(g.dynamics.entities.is_empty());
    g.events.agriculture.remove_owner(PluginId(9));
    assert!(g.wash_plant(p, Block { id: 59, data: 7 }, Block { id: 8, data: 1 }));
    assert_eq!(g.farm_block(p).unwrap().id, 8);
    assert!(g.dynamics.entities.values().any(|e| e.item.id == 296));
    put(&mut g, p, 59, 7);
    g.dynamics.next_id = u64::MAX;
    assert!(!g.wash_plant(p, Block { id: 59, data: 7 }, Block { id: 8, data: 1 }));
    assert_eq!(g.farm_block(p).unwrap().id, 59);
    g.dynamics.next_id = 10000;
    g.shutdown().unwrap();
}
#[test]
fn trample_is_cancelable_and_soil_stages_and_drops_survive_restart() {
    let (dir, mut g, _s) = setup();
    let id = actor(&mut g);
    let p = [4, 3, 4];
    put(&mut g, p, 60, 7);
    put(&mut g, [4, 4, 4], 59, 6);
    g.events
        .agriculture
        .register(PluginId(9), 0, false, |e| {
            e.cancelled = true;
            Ok(())
        })
        .unwrap();
    g.trample_farmland(id, p, 2.0);
    assert_eq!(g.farm_block(p).unwrap().id, 60);
    g.events.agriculture.remove_owner(PluginId(9));
    g.trample_farmland(id, p, 2.0);
    assert_eq!(g.farm_block(p).unwrap().id, 3);
    g.tick_agriculture();
    assert_eq!(g.farm_block([4, 4, 4]).unwrap().id, 0);
    put(&mut g, [5, 3, 4], 60, 6);
    put(&mut g, [5, 4, 4], 244, 7);
    let mut config = g.config.clone();
    config.gameplay.agriculture_random_tick_speed = 0;
    g.shutdown().unwrap();
    drop(g);
    let (_network, side) = aetheris_network::bridge::bridge();
    let mut next = Game::new(config, side, Metrics::new().unwrap()).unwrap();
    for t in 0..100 {
        next.tick(t).unwrap();
        if next.world.contains(ChunkPos { x: 0, z: 0 }) {
            break;
        }
        std::thread::sleep(Duration::from_millis(2));
    }
    assert_eq!(
        next.world.block(5, 3, 4).unwrap(),
        Block { id: 60, data: 6 }
    );
    assert_eq!(
        next.world.block(5, 4, 4).unwrap(),
        Block { id: 244, data: 7 }
    );
    assert!(!next.dynamics.entities.is_empty());
    next.shutdown().unwrap();
    drop(dir);
}
#[test]
fn rain_hydrates_exposed_soil_but_glass_roof_keeps_it_dry() {
    let (_d, mut g, _s) = setup();
    let p = [4, 3, 4];
    put(&mut g, p, 60, 0);
    assert_eq!(g.hydrated(p), Some(false));
    g.set_agriculture_rain(true);
    assert_eq!(g.hydrated(p), Some(true));
    g.agriculture_random(p, 1);
    assert_eq!(g.farm_block(p).unwrap().data, 7);
    put(&mut g, [4, 6, 4], 20, 0);
    assert_eq!(g.hydrated(p), Some(false));
    g.agriculture_random(p, 1);
    assert_eq!(g.farm_block(p).unwrap().data, 6);
    g.shutdown().unwrap();
}
#[test]
fn adult_mob_falls_trample_soil_and_switch_disables_only_mob_trampling() {
    for enabled in [false, true] {
        let (_d, mut g, _s) = setup();
        g.config.gameplay.mob_spawning = false;
        g.config.gameplay.agriculture_mob_trampling = enabled;
        for x in 2..=7 {
            for z in 2..=7 {
                put(&mut g, [x, 3, z], 60, 7);
            }
        }
        g.spawn_mob(
            11,
            Position {
                x: 4.5,
                y: 8.0,
                z: 4.5,
            },
        )
        .unwrap();
        for t in 0..80 {
            g.tick = t;
            g.tick_entities();
        }
        let dirt = (2..=7)
            .flat_map(|x| (2..=7).map(move |z| [x, 3, z]))
            .filter(|p| g.farm_block(*p).unwrap().id == 3)
            .count();
        assert_eq!(dirt > 0, enabled);
        g.shutdown().unwrap();
    }
}
#[test]
fn soil_reversion_raises_feet_to_full_block_instead_of_trapping_the_player() {
    let (_d, mut g, _s) = setup();
    let id = actor(&mut g);
    put(&mut g, [2, 3, 2], 60, 0);
    g.players.get_mut(&id).unwrap().position = Position {
        x: 2.5,
        y: 3.9375,
        z: 2.5,
    };
    g.agriculture_random([2, 3, 2], 1);
    assert_eq!(g.players[&id].position.y, 4.0);
    assert_eq!(g.farm_block([2, 3, 2]).unwrap().id, 3);
    g.shutdown().unwrap();
}
#[test]
fn wet_soil_and_rows_have_the_correct_growth_advantage_and_unknown_borders_defer() {
    let (_d, mut g, _s) = setup();
    let p = [4, 4, 4];
    for x in 3..=5 {
        for z in 3..=5 {
            put(&mut g, [x, 3, z], 60, 7);
        }
    }
    let wet = g.growth_bound(p, 59).unwrap();
    put(&mut g, [3, 4, 4], 59, 0);
    put(&mut g, [5, 4, 4], 59, 0);
    assert_eq!(g.growth_bound(p, 59), Some(wet));
    put(&mut g, [4, 4, 3], 59, 0);
    assert!(g.growth_bound(p, 59).unwrap() > wet);
    put(&mut g, [4, 4, 3], 0, 0);
    for x in 3..=5 {
        for z in 3..=5 {
            put(&mut g, [x, 3, z], 60, 0);
        }
    }
    assert!(g.growth_bound(p, 59).unwrap() > wet);
    g.shutdown().unwrap();
    let (_d, mut edge, _s) = base_setup();
    put(&mut edge, [0, 3, 0], 60, 7);
    assert_eq!(edge.hydrated([0, 3, 0]), None);
    edge.agriculture_random([0, 3, 0], 1);
    assert_eq!(edge.farm_block([0, 3, 0]).unwrap().data, 7);
    put(&mut edge, [1, 3, 0], 8, 0);
    assert_eq!(edge.hydrated([0, 3, 0]), Some(true));
    edge.shutdown().unwrap();
}
#[test]
fn cactus_auto_harvest_grows_then_breaks_against_a_high_neighbor_and_yields_an_item() {
    let (_d, mut g, _s) = setup();
    put(&mut g, [4, 3, 4], 12, 0);
    put(&mut g, [4, 4, 4], 81, 15);
    put(&mut g, [5, 5, 4], 1, 0);
    assert_eq!(
        g.supports_plant([4, 4, 4], Block { id: 81, data: 15 }),
        Some(true)
    );
    g.agriculture_random([4, 4, 4], 1);
    assert_eq!(g.farm_block([4, 5, 4]).unwrap().id, 81);
    g.tick_agriculture();
    assert_eq!(g.farm_block([4, 5, 4]).unwrap().id, 0);
    assert_eq!(g.farm_block([4, 4, 4]).unwrap().id, 81);
    assert!(
        g.dynamics
            .entities
            .values()
            .any(|e| e.kind == 0 && e.item.id == 81 && e.item.count == 1)
    );
    g.shutdown().unwrap();
}
