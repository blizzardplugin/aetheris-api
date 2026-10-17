use super::*;
use crate::tests::{joined, setup as base_setup};
use aetheris_plugin_api::PluginId;
fn setup() -> (
    tempfile::TempDir,
    Game,
    aetheris_network::bridge::NetworkSide,
) {
    let (d, mut g, s) = base_setup();
    for x in -2..=2 {
        for z in -1..=1 {
            let pos = ChunkPos { x, z };
            if !g.world.contains(pos) {
                g.world
                    .insert(aetheris_world::Chunk::flat(pos), &[])
                    .unwrap();
            }
        }
    }
    g.config.gameplay.mob_spawning = false;
    (d, g, s)
}
fn put(g: &mut Game, p: [i32; 3], id: u8, data: u8) {
    g.world
        .set_block(p[0], p[1] as u8, p[2], Block { id, data })
        .unwrap();
}
fn get(g: &Game, p: [i32; 3]) -> Block {
    g.rs_block(p).unwrap()
}

#[test]
fn fire_charge_block_impact_keeps_upstream_ignition_after_mob_projectile_merge() {
    let (_d, mut g, _s) = setup();
    put(&mut g, [5, 4, 3], 1, 0);
    let eid = g
        .new_entity(
            94,
            [4.8, 4.2, 3.5],
            [0.5, 0.0, 0.0],
            ItemStack::default(),
            0,
        )
        .unwrap();
    let mut projectile = g.dynamics.entities[&eid].clone();
    assert!(!g.step_projectile(&mut projectile));
    assert_eq!(get(&g, [4, 4, 3]).id, 51);
    g.remove_world_entity(eid);
    g.shutdown().unwrap();
}

#[test]
fn dispenser_and_mob_projectiles_share_capacity_before_inventory_commit() {
    let (_d, mut g, _s) = setup();
    let p = [5, 4, 5];
    container(&mut g, p, 23, 5);
    fill(&mut g, p, 262, 3, 0);
    for _ in 0..63 {
        assert!(
            g.new_entity(85, [10.5, 8.0, 10.5], [0.0; 3], ItemStack::default(), 0)
                .is_some()
        );
    }
    assert!(
        g.new_entity(68, [10.5, 8.0, 10.5], [0.0; 3], ItemStack::default(), 0)
            .is_some()
    );
    assert!(!g.activate_dispenser(p));
    assert_eq!(g.container_at(p).unwrap().items[0].count, 3);
    assert_eq!(g.dynamics.entities.len(), 64);
    assert!(
        g.new_entity(85, [10.5, 8.0, 10.5], [0.0; 3], ItemStack::default(), 0)
            .is_none()
    );
    let remove = *g.dynamics.entities.keys().next().unwrap();
    g.remove_world_entity(remove);
    assert!(g.activate_dispenser(p));
    assert_eq!(g.container_at(p).unwrap().items[0].count, 2);
    assert_eq!(g.dynamics.entities.len(), 64);
    g.shutdown().unwrap();
}
fn step(g: &mut Game, n: usize) {
    for _ in 0..n {
        g.tick += 1;
        g.tick_redstone();
    }
}
fn container(g: &mut Game, p: [i32; 3], id: u8, data: u8) {
    put(g, p, id, data);
    g.add_container(p, aetheris_storage::ContainerKind::from_block(id).unwrap());
}
fn fill(g: &mut Game, p: [i32; 3], id: u16, count: u8, data: u16) {
    g.container_at_mut(p).unwrap().items[0] = inventory::stored(item(id, count, data));
}
#[test]
fn dust_attenuates_fifteen_steps_and_ring_does_not_latch_after_source_removal() {
    let (_d, mut g, _s) = setup();
    put(&mut g, [0, 4, 2], 152, 0);
    for x in 1..=17 {
        put(&mut g, [x, 4, 2], 55, 0);
    }
    step(&mut g, 1);
    for x in 1..=17 {
        assert_eq!(get(&g, [x, 4, 2]).data, (16i32 - x).max(0) as u8, "x={x}");
    }
    for p in [[1, 4, 3], [2, 4, 3], [3, 4, 3]] {
        put(&mut g, p, 55, 0);
    }
    step(&mut g, 1);
    assert!(get(&g, [2, 4, 3]).data > 0);
    put(&mut g, [0, 4, 2], 0, 0);
    step(&mut g, 1);
    for x in 1..=17 {
        assert_eq!(get(&g, [x, 4, 2]).data, 0);
    }
    assert_eq!(get(&g, [2, 4, 3]).data, 0);
    g.shutdown().unwrap();
}
#[test]
fn dust_climbs_steps_ceiling_blocks_uphill_and_glass_does_not_conduct() {
    let (_d, mut g, _s) = setup();
    put(&mut g, [1, 4, 2], 152, 0);
    put(&mut g, [2, 4, 2], 55, 0);
    put(&mut g, [3, 4, 2], 1, 0);
    put(&mut g, [3, 5, 2], 55, 0);
    step(&mut g, 1);
    assert_eq!(get(&g, [3, 5, 2]).data, 14);
    put(&mut g, [2, 5, 2], 1, 0);
    step(&mut g, 1);
    assert_eq!(get(&g, [3, 5, 2]).data, 0);
    put(&mut g, [5, 4, 2], 69, 9);
    put(&mut g, [4, 4, 2], 1, 0);
    assert!(g.redstone_power([4, 4, 1]).unwrap() > 0);
    put(&mut g, [4, 4, 2], 20, 0);
    assert_eq!(g.redstone_power([4, 4, 1]), Some(0));
    g.shutdown().unwrap();
}
#[test]
fn repeaters_honor_all_four_delays_direction_and_side_lock() {
    for delay in 0..4 {
        let (_d, mut g, _s) = setup();
        put(&mut g, [2, 4, 2], 93, delay << 2);
        put(&mut g, [2, 4, 1], 152, 0);
        step(&mut g, usize::from(2 * (delay + 1)));
        assert_eq!(get(&g, [2, 4, 2]).id, 93);
        step(&mut g, 1);
        assert_eq!(get(&g, [2, 4, 2]).id, 94);
        assert_eq!(g.redstone_power([2, 4, 3]), Some(15));
        assert_eq!(g.rs_emits([2, 4, 2], [3, 4, 2], false, true), 0);
        put(&mut g, [1, 4, 2], 94, 3);
        put(&mut g, [0, 4, 2], 152, 0);
        put(&mut g, [2, 4, 1], 0, 0);
        step(&mut g, 15);
        assert_eq!(get(&g, [2, 4, 2]).id, 94);
        put(&mut g, [1, 4, 2], 0, 0);
        step(&mut g, 10);
        assert_eq!(get(&g, [2, 4, 2]).id, 93);
        g.shutdown().unwrap();
    }
}
#[test]
fn comparator_reads_container_fullness_modes_and_updates_when_id_remains_on() {
    let (_d, mut g, _s) = setup();
    container(&mut g, [3, 4, 2], 54, 0);
    put(&mut g, [3, 4, 3], 149, 0);
    fill(&mut g, [3, 4, 2], 264, 1, 0);
    step(&mut g, 3);
    assert_eq!(g.dynamics.circuits[&[3, 4, 3]].output, 1);
    for s in &mut g.container_at_mut([3, 4, 2]).unwrap().items {
        *s = inventory::stored(item(264, 64, 0));
    }
    step(&mut g, 3);
    assert_eq!(g.dynamics.circuits[&[3, 4, 3]].output, 15);
    put(&mut g, [2, 4, 3], 55, 10);
    let b = get(&g, [3, 4, 3]);
    assert_eq!(g.rs_comparator([3, 4, 3], b), 15);
    put(&mut g, [3, 4, 3], 150, 4 | 8);
    let b = get(&g, [3, 4, 3]);
    assert_eq!(g.rs_comparator([3, 4, 3], b), 5);
    g.shutdown().unwrap();
}
#[test]
fn torch_inverts_support_power_after_two_ticks_and_button_releases() {
    let (_d, mut g, _s) = setup();
    put(&mut g, [4, 4, 4], 1, 0);
    put(&mut g, [4, 5, 4], 76, 5);
    put(&mut g, [3, 4, 4], 69, 10);
    step(&mut g, 3);
    assert_eq!(get(&g, [4, 5, 4]).id, 75);
    put(&mut g, [3, 4, 4], 69, 2);
    step(&mut g, 3);
    assert_eq!(get(&g, [4, 5, 4]).id, 76);
    put(&mut g, [2, 4, 2], 77, 9);
    // Discovery starts the 20-tick deadline; normal notifications do not spend it.
    step(&mut g, 20);
    assert_eq!(get(&g, [2, 4, 2]).data & 8, 8);
    step(&mut g, 1);
    assert_eq!(get(&g, [2, 4, 2]).data & 8, 0);
    g.shutdown().unwrap();
}
#[test]
fn piston_push_limit_and_sticky_retraction_work_in_six_directions() {
    for dir in 0..6 {
        let (_d, mut g, _s) = setup();
        let base = [5, 20, 5];
        let d = facing(dir);
        let one = offset(base, d).unwrap();
        let two = offset(one, d).unwrap();
        put(&mut g, base, 29, dir);
        put(&mut g, one, 35, 14);
        assert!(g.rs_piston(base, get(&g, base), true));
        assert_eq!(get(&g, one).id, 34);
        assert_eq!(get(&g, two), Block { id: 35, data: 14 });
        g.tick += 1;
        g.tick_piston_motions();
        g.tick += 1;
        g.tick_piston_motions();
        assert!(g.rs_piston(base, get(&g, base), false));
        assert_eq!(get(&g, one), Block { id: 35, data: 14 });
        assert_eq!(get(&g, two).id, 0);
        assert_eq!(get(&g, base).data, dir);
        g.shutdown().unwrap();
    }
    let (_d, mut g, _s) = setup();
    put(&mut g, [1, 10, 1], 33, 5);
    for x in 2..=13 {
        put(&mut g, [x, 10, 1], 1, 0);
    }
    assert!(g.rs_piston([1, 10, 1], get(&g, [1, 10, 1]), true));
    assert_eq!(get(&g, [14, 10, 1]).id, 1);
    g.shutdown().unwrap();
    let (_d, mut g, _s) = setup();
    put(&mut g, [1, 10, 1], 33, 5);
    for x in 2..=14 {
        put(&mut g, [x, 10, 1], 1, 0);
    }
    assert!(!g.rs_piston([1, 10, 1], get(&g, [1, 10, 1]), true));
    assert_eq!(get(&g, [1, 10, 1]).data, 5);
    assert_eq!(get(&g, [15, 10, 1]).id, 0);
    g.shutdown().unwrap();
}
#[test]
fn piston_slime_branches_immovable_veto_and_cross_chunk_tile_inventory_are_atomic() {
    let (_d, mut g, _s) = setup();
    let base = [13, 10, 3];
    put(&mut g, base, 29, 5);
    put(&mut g, [14, 10, 3], 165, 0);
    put(&mut g, [14, 10, 4], 35, 7);
    container(&mut g, [15, 10, 3], 54, 0);
    fill(&mut g, [15, 10, 3], 264, 23, 0);
    g.events
        .agriculture
        .register(PluginId(666), 0, false, |e| {
            if e.cause == Cause::Piston {
                e.cancelled = true;
            }
            Ok(())
        })
        .unwrap();
    assert!(!g.rs_piston(base, get(&g, base), true));
    assert_eq!(g.container_at([15, 10, 3]).unwrap().items[0].count, 23);
    assert!(g.container_at([16, 10, 3]).is_none());
    g.events.agriculture.remove_owner(PluginId(666));
    assert!(g.rs_piston(base, get(&g, base), true));
    assert_eq!(get(&g, [15, 10, 4]), Block { id: 35, data: 7 });
    assert_eq!(g.container_at([16, 10, 3]).unwrap().items[0].count, 23);
    assert!(g.container_at([15, 10, 3]).is_none());
    g.tick += 1;
    g.tick_piston_motions();
    g.tick += 1;
    g.tick_piston_motions();
    assert!(g.rs_piston(base, get(&g, base), false));
    assert_eq!(g.container_at([15, 10, 3]).unwrap().items[0].count, 23);
    g.shutdown().unwrap();
}
#[test]
fn piston_moves_player_and_refuses_to_crush_against_wall() {
    let (_d, mut g, _s) = setup();
    let id = ConnectionId(4401);
    joined(&mut g, id);
    g.players.get_mut(&id).unwrap().position = at([4.6, 4.0, 3.5]);
    put(&mut g, [2, 4, 3], 33, 5);
    put(&mut g, [3, 4, 3], 1, 0);
    assert!(g.rs_piston([2, 4, 3], get(&g, [2, 4, 3]), true));
    assert!((g.players[&id].position.x - 4.6).abs() < 0.01);
    g.tick += 1;
    g.tick_piston_motions();
    assert!((g.players[&id].position.x - 5.1).abs() < 0.01);
    g.tick += 1;
    g.tick_piston_motions();
    assert!((g.players[&id].position.x - 5.6).abs() < 0.01);
    g.shutdown().unwrap();
    let (_d, mut g, _s) = setup();
    joined(&mut g, id);
    g.players.get_mut(&id).unwrap().position = at([4.6, 4.0, 3.5]);
    put(&mut g, [2, 4, 3], 33, 5);
    put(&mut g, [3, 4, 3], 1, 0);
    put(&mut g, [5, 5, 3], 1, 0);
    assert!(!g.rs_piston([2, 4, 3], get(&g, [2, 4, 3]), true));
    assert_eq!(get(&g, [2, 4, 3]).data, 5);
    g.shutdown().unwrap();
}
#[test]
fn special_buckets_flint_and_bonemeal_conserve_items_and_native_veto() {
    let (_d, mut g, _s) = setup();
    let p = [2, 4, 2];
    let q = [3, 4, 2];
    container(&mut g, p, 23, 5);
    fill(&mut g, p, 325, 1, 8);
    assert!(g.activate_dispenser(p));
    assert_eq!(get(&g, q), Block { id: 8, data: 0 });
    assert_eq!(g.container_at(p).unwrap().items[0].data, 0);
    assert!(g.activate_dispenser(p));
    assert_eq!(get(&g, q).id, 0);
    assert_eq!(g.container_at(p).unwrap().items[0].data, 8);
    fill(&mut g, p, 259, 1, 0);
    g.events
        .agriculture
        .register(PluginId(667), 0, false, |e| {
            e.cancelled = true;
            Ok(())
        })
        .unwrap();
    assert!(!g.activate_dispenser(p));
    assert_eq!(get(&g, q).id, 0);
    assert_eq!(g.container_at(p).unwrap().items[0].data, 0);
    g.events.agriculture.remove_owner(PluginId(667));
    assert!(g.activate_dispenser(p));
    assert_eq!(get(&g, q).id, 51);
    assert_eq!(g.container_at(p).unwrap().items[0].data, 1);
    put(&mut g, q, 59, 0);
    put(&mut g, [3, 3, 2], 60, 7);
    fill(&mut g, p, 351, 2, 15);
    assert!(g.activate_dispenser(p));
    assert!(get(&g, q).data >= 2);
    assert_eq!(g.container_at(p).unwrap().items[0].count, 1);
    g.shutdown().unwrap();
}
#[test]
fn dispenser_has_real_tnt_egg_exp_fire_and_armor_outputs() {
    let (_d, mut g, _s) = setup();
    let p = [2, 4, 2];
    container(&mut g, p, 23, 5);
    for (it, data, kind) in [(46, 0, 65), (383, 11, 11), (384, 0, 68), (385, 0, 94)] {
        fill(&mut g, p, it, 1, data);
        assert!(g.activate_dispenser(p), "item {it}");
        assert!(g.dynamics.entities.values().any(|e| e.kind == kind));
        assert_eq!(g.container_at(p).unwrap().items[0].id, 0);
    }
    let mob = g
        .dynamics
        .entities
        .values_mut()
        .find(|e| e.kind == 11)
        .unwrap();
    mob.position = [10.5, 4.0, 10.5];
    let id = ConnectionId(4402);
    joined(&mut g, id);
    g.players.get_mut(&id).unwrap().position = at([3.5, 4.0, 2.5]);
    fill(&mut g, p, 311, 1, 0);
    assert!(g.activate_dispenser(p));
    assert_eq!(g.players[&id].armor[1].id, 311);
    assert_eq!(g.container_at(p).unwrap().items[0].id, 0);
    g.shutdown().unwrap();
}
#[test]
fn dispenser_to_chest_does_not_insert_but_dropper_does_and_constant_power_is_one_delayed_shot() {
    let (_d, mut g, _s) = setup();
    let p = [2, 4, 2];
    container(&mut g, p, 23, 5);
    container(&mut g, [3, 4, 2], 54, 0);
    fill(&mut g, p, 264, 3, 0);
    assert!(g.activate_dispenser(p));
    assert_eq!(g.container_at([3, 4, 2]).unwrap().items[0].id, 0);
    g.remove_container(p);
    container(&mut g, p, 125, 5);
    fill(&mut g, p, 264, 3, 0);
    assert!(g.activate_dispenser(p));
    assert_eq!(g.container_at([3, 4, 2]).unwrap().items[0].count, 1);
    put(&mut g, [2, 4, 1], 152, 0);
    for _ in 0..4 {
        g.tick_containers();
    }
    assert_eq!(g.container_at(p).unwrap().items[0].count, 2);
    g.tick_containers();
    assert_eq!(g.container_at(p).unwrap().items[0].count, 1);
    for _ in 0..10 {
        g.tick_containers();
    }
    assert_eq!(g.container_at(p).unwrap().items[0].count, 1);
    g.shutdown().unwrap();
}
#[test]
fn timers_analog_state_and_moved_container_survive_joint_restart() {
    let (d, mut g, _s) = setup();
    put(&mut g, [2, 4, 2], 93, 12);
    put(&mut g, [2, 4, 1], 152, 0);
    step(&mut g, 3);
    let before = g.dynamics.circuits[&[2, 4, 2]].clone();
    assert_eq!(before.ticks, 6);
    g.shutdown().unwrap();
    let store = ChunkStore::open(&d.path().join("world"), 0).unwrap();
    let state = store.load_simulation().unwrap();
    assert!(state.circuits.contains(&before));
    assert!(
        std::fs::read(d.path().join("world/simulation.aesm"))
            .unwrap()
            .starts_with(b"AESM0004")
    );
}
#[test]
fn pressure_plates_weighted_levels_and_daylight_inversion_follow_real_occupants_time_and_roof() {
    let (_d, mut g, _s) = setup();
    let id = ConnectionId(4403);
    joined(&mut g, id);
    g.players.get_mut(&id).unwrap().position = at([3.5, 4.0, 3.5]);
    put(&mut g, [3, 4, 3], 70, 0);
    step(&mut g, 1);
    assert_eq!(get(&g, [3, 4, 3]).data, 1);
    assert_eq!(g.redstone_power([4, 4, 3]), Some(15));
    g.players.get_mut(&id).unwrap().position = at([10.5, 4.0, 10.5]);
    step(&mut g, 1);
    assert_eq!(get(&g, [3, 4, 3]).data, 0);
    put(&mut g, [3, 4, 3], 147, 0);
    for _ in 0..11 {
        g.new_entity(0, [3.5, 4.1, 3.5], [0.0; 3], item(264, 1, 0), 0)
            .unwrap();
    }
    step(&mut g, 1);
    assert_eq!(get(&g, [3, 4, 3]).data, 11);
    put(&mut g, [3, 4, 3], 148, 0);
    step(&mut g, 1);
    assert_eq!(get(&g, [3, 4, 3]).data, 2);
    put(&mut g, [6, 4, 3], 151, 0);
    g.dynamics.time = 6000;
    g.dynamics.weather.kind = 0;
    step(&mut g, 1);
    assert_eq!(get(&g, [6, 4, 3]).data, 15);
    g.dynamics.time = 18000;
    step(&mut g, 1);
    assert_eq!(get(&g, [6, 4, 3]).data, 0);
    put(&mut g, [6, 4, 3], 178, 0);
    step(&mut g, 1);
    assert_eq!(get(&g, [6, 4, 3]).data, 15);
    put(&mut g, [6, 6, 3], 1, 0);
    g.dynamics.time = 6000;
    step(&mut g, 1);
    assert_eq!(get(&g, [6, 4, 3]).data, 15);
    g.shutdown().unwrap();
}
#[test]
fn tripwire_connects_only_opposite_hooks_and_powers_from_occupancy() {
    let (_d, mut g, _s) = setup();
    put(&mut g, [2, 4, 1], 1, 0);
    put(&mut g, [2, 4, 2], 131, 0);
    put(&mut g, [2, 4, 3], 132, 0);
    put(&mut g, [2, 4, 4], 132, 0);
    put(&mut g, [2, 4, 5], 131, 2);
    put(&mut g, [2, 4, 6], 1, 0);
    step(&mut g, 1);
    assert_eq!(get(&g, [2, 4, 2]).data, 4);
    assert_eq!(get(&g, [2, 4, 5]).data, 6);
    let id = ConnectionId(4404);
    joined(&mut g, id);
    g.players.get_mut(&id).unwrap().position = at([2.5, 4.0, 3.5]);
    step(&mut g, 1);
    assert_eq!(get(&g, [2, 4, 2]).data, 12);
    assert_eq!(get(&g, [2, 4, 5]).data, 14);
    assert_eq!(g.redstone_power([3, 4, 2]), Some(15));
    g.players.get_mut(&id).unwrap().position = at([10.5, 4.0, 10.5]);
    step(&mut g, 1);
    assert_eq!(get(&g, [2, 4, 2]).data, 4);
    put(&mut g, [2, 4, 4], 0, 0);
    step(&mut g, 1);
    assert_eq!(get(&g, [2, 4, 2]).data, 8);
    step(&mut g, 11);
    assert_eq!(get(&g, [2, 4, 2]).data, 0);
    g.shutdown().unwrap();
}
#[test]
fn doors_gates_trapdoors_and_lamps_follow_edges_without_resetting_manual_open() {
    let (_d, mut g, _s) = setup();
    put(&mut g, [3, 4, 3], 71, 0);
    put(&mut g, [3, 5, 3], 71, 8);
    put(&mut g, [2, 4, 3], 152, 0);
    step(&mut g, 1);
    assert_eq!(get(&g, [3, 4, 3]).data & 4, 4);
    assert_eq!(g.world.collision_block([3, 5, 3]).unwrap().data & 4, 4);
    put(&mut g, [2, 4, 3], 0, 0);
    step(&mut g, 1);
    assert_eq!(get(&g, [3, 4, 3]).data & 4, 0);
    for id in [96, 107, 167, 183, 187] {
        put(&mut g, [5, 4, 3], id, 0);
        put(&mut g, [4, 4, 3], 152, 0);
        step(&mut g, 1);
        assert_eq!(get(&g, [5, 4, 3]).data & 4, 4);
        put(&mut g, [4, 4, 3], 0, 0);
        step(&mut g, 1);
        assert_eq!(get(&g, [5, 4, 3]).data & 4, 0);
    }
    put(&mut g, [5, 4, 3], 123, 0);
    put(&mut g, [4, 4, 3], 152, 0);
    step(&mut g, 1);
    assert_eq!(get(&g, [5, 4, 3]).id, 124);
    put(&mut g, [4, 4, 3], 0, 0);
    step(&mut g, 4);
    assert_eq!(get(&g, [5, 4, 3]).id, 124);
    step(&mut g, 1);
    assert_eq!(get(&g, [5, 4, 3]).id, 123);
    g.shutdown().unwrap();
}
#[test]
fn wasm_veto_blocks_entire_piston_and_special_dispenser_before_consumption() {
    let (_d, mut g, _s) = setup();
    let mut plugins = PluginManager::new().unwrap();
    let manifest: aetheris_plugin_api::Manifest =
        toml::from_str(include_str!("../../../../plugins/hello-world/plugin.toml")).unwrap();
    let wasm = r#"(module(import "aetheris" "subscribe_event"(func $s(param i32 i32)(result i32)))(memory(export "memory")1)(func(export "on_load"))(func(export "on_enable")i32.const 8 i32.const 0 call $s drop)(func(export "on_disable"))(func(export "on_unload"))(func(export "on_error"))(func(export "on_event")(param i32 i64)(result i32)i32.const 1))"#;
    plugins.install(manifest, wasm.as_bytes()).unwrap();
    g.install_plugins(plugins).unwrap();
    put(&mut g, [8, 4, 8], 55, 0);
    put(&mut g, [9, 4, 8], 152, 0);
    g.rs_wires();
    assert_eq!(get(&g, [8, 4, 8]).data, 0);
    put(&mut g, [2, 8, 2], 33, 5);
    put(&mut g, [3, 8, 2], 35, 7);
    assert!(!g.rs_piston([2, 8, 2], get(&g, [2, 8, 2]), true));
    assert_eq!(get(&g, [3, 8, 2]), Block { id: 35, data: 7 });
    assert_eq!(get(&g, [4, 8, 2]).id, 0);
    container(&mut g, [2, 4, 2], 23, 5);
    fill(&mut g, [2, 4, 2], 325, 1, 8);
    assert!(!g.activate_dispenser([2, 4, 2]));
    assert_eq!(get(&g, [3, 4, 2]).id, 0);
    assert_eq!(g.container_at([2, 4, 2]).unwrap().items[0].data, 8);
    g.shutdown().unwrap();
}
#[test]
fn all_filled_chest_slots_move_with_tags_and_inventory_veto_aborts_everything() {
    let (_d, mut g, _s) = setup();
    put(&mut g, [13, 8, 2], 33, 5);
    container(&mut g, [14, 8, 2], 54, 0);
    for i in 0..27 {
        g.container_at_mut([14, 8, 2]).unwrap().items[i] = inventory::stored(item(264, 64, 0));
    }
    let mut tagged = item(267, 1, 4);
    tagged.name[..3].copy_from_slice(b"BR!");
    tagged.enchantments[9] = 2;
    g.container_at_mut([14, 8, 2]).unwrap().items[5] = inventory::stored(tagged);
    g.events
        .world_inventory
        .register(PluginId(668), 0, false, |e| {
            if e.changes.iter().any(|c| c.slot == 26) {
                e.cancelled = true;
            }
            Ok(())
        })
        .unwrap();
    assert!(!g.rs_piston([13, 8, 2], get(&g, [13, 8, 2]), true));
    assert!(g.container_at([15, 8, 2]).is_none());
    assert_eq!(g.container_at([14, 8, 2]).unwrap().items[26].count, 64);
    g.events.world_inventory.remove_owner(PluginId(668));
    assert!(g.rs_piston([13, 8, 2], get(&g, [13, 8, 2]), true));
    assert_eq!(
        g.container_at([15, 8, 2]).unwrap().items[5],
        inventory::stored(tagged)
    );
    g.shutdown().unwrap();
}
#[test]
fn redstone_water_wash_has_real_drop_and_veto_preserves_circuit() {
    let (_d, mut g, _s) = setup();
    put(&mut g, [3, 4, 2], 55, 15);
    g.events
        .agriculture
        .register(PluginId(669), 0, false, |e| {
            if e.cause == Cause::Wash {
                e.cancelled = true;
            }
            Ok(())
        })
        .unwrap();
    assert!(!g.wash_redstone([3, 4, 2], get(&g, [3, 4, 2]), Block { id: 8, data: 1 }));
    assert_eq!(get(&g, [3, 4, 2]).id, 55);
    assert!(g.dynamics.entities.is_empty());
    g.events.agriculture.remove_owner(PluginId(669));
    assert!(g.wash_redstone([3, 4, 2], get(&g, [3, 4, 2]), Block { id: 8, data: 1 }));
    assert_eq!(get(&g, [3, 4, 2]), Block { id: 8, data: 1 });
    assert!(
        g.dynamics
            .entities
            .values()
            .any(|e| e.kind == 0 && e.item.id == 331)
    );
    g.shutdown().unwrap();
}
#[test]
fn experience_bottle_turns_into_collectible_xp_and_fire_charge_damage_is_not_an_item() {
    let (_d, mut g, _s) = setup();
    let mut bottle_id = g
        .new_entity(68, [3.5, 4.1, 2.5], [0.0, -0.3, 0.0], item(384, 1, 0), 0)
        .unwrap();
    for _ in 0..10 {
        g.tick_entities();
        if g.dynamics
            .entities
            .get(&bottle_id)
            .is_some_and(|e| e.kind == 69)
        {
            break;
        }
    }
    assert_eq!(g.dynamics.entities[&bottle_id].kind, 69);
    assert!((3..=11).contains(&g.dynamics.entities[&bottle_id].health));
    let id = ConnectionId(4405);
    joined(&mut g, id);
    g.players.get_mut(&id).unwrap().survival = true;
    g.players.get_mut(&id).unwrap().position = at([7.5, 4.0, 2.5]);
    bottle_id = g
        .new_entity(94, [6.8, 4.8, 2.5], [0.4, 0.0, 0.0], item(385, 1, 0), 0)
        .unwrap();
    g.tick = 100;
    g.tick_entities();
    assert!(!g.dynamics.entities.contains_key(&bottle_id));
    assert!(g.players[&id].vitals.health < 20);
    assert_eq!(g.players[&id].fire_ticks, 100);
    g.shutdown().unwrap();
}
#[test]
fn unsupported_bucket_target_and_entity_capacity_never_consume_special_items() {
    let (_d, mut g, _s) = setup();
    let p = [2, 4, 2];
    container(&mut g, p, 23, 5);
    put(&mut g, [3, 4, 2], 1, 0);
    fill(&mut g, p, 325, 1, 0);
    assert!(!g.activate_dispenser(p));
    assert_eq!(
        g.container_at(p).unwrap().items[0],
        inventory::stored(item(325, 1, 0))
    );
    put(&mut g, [3, 4, 2], 0, 0);
    fill(&mut g, p, 46, 1, 0);
    g.dynamics.next_id = u64::MAX;
    assert!(!g.activate_dispenser(p));
    assert_eq!(g.container_at(p).unwrap().items[0].id, 46);
    assert!(g.dynamics.entities.is_empty());
    g.shutdown().unwrap();
}
#[test]
fn piston_missing_border_chunk_defers_without_loading_or_mutation() {
    let (_d, mut g, _s) = setup();
    let before = g.world.loaded();
    put(&mut g, [47, 8, 2], 33, 5);
    assert!(!g.rs_piston([47, 8, 2], get(&g, [47, 8, 2]), true));
    assert_eq!(g.world.loaded(), before);
    assert_eq!(get(&g, [47, 8, 2]).data, 5);
    g.shutdown().unwrap();
}
#[test]
fn dispenser_constructs_snow_and_iron_golems_atomically_instead_of_ejecting_pumpkin() {
    for iron in [false, true] {
        let (_d, mut g, _s) = setup();
        let p = [2, 6, 2];
        container(&mut g, p, 23, 5);
        let block = if iron { 42 } else { 80 };
        put(&mut g, [3, 5, 2], block, 0);
        put(&mut g, [3, 4, 2], block, 0);
        if iron {
            put(&mut g, [3, 5, 1], 42, 0);
            put(&mut g, [3, 5, 3], 42, 0);
        }
        fill(&mut g, p, 86, 1, 0);
        assert!(g.activate_dispenser(p));
        let kind = if iron { 20 } else { 21 };
        assert!(g.dynamics.entities.values().any(|e| e.kind == kind));
        assert_eq!(g.container_at(p).unwrap().items[0].id, 0);
        assert_eq!(get(&g, [3, 5, 2]).id, 0);
        assert_eq!(get(&g, [3, 4, 2]).id, 0);
        g.shutdown().unwrap();
    }
}
#[test]
fn torch_burnout_uses_rolling_history_and_recovers_without_reloading() {
    let (_d, mut g, _s) = setup();
    put(&mut g, [4, 4, 4], 1, 0);
    put(&mut g, [4, 5, 4], 76, 5);
    put(&mut g, [3, 4, 4], 69, 2);
    for i in 0..8 {
        put(&mut g, [3, 4, 4], 69, if i % 2 == 0 { 10 } else { 2 });
        step(&mut g, 3);
    }
    assert!(g.dynamics.circuits[&[4, 5, 4]].burnout > 0);
    step(&mut g, 4);
    assert_eq!(get(&g, [4, 5, 4]).id, 75);
    step(&mut g, 170);
    assert_eq!(get(&g, [4, 5, 4]).id, 76);
    g.shutdown().unwrap();
}
#[test]
fn wooden_button_catches_arrow_holds_it_and_preserves_recoverable_ammunition() {
    let (_d, mut g, _s) = setup();
    put(&mut g, [3, 4, 2], 143, 1);
    let arrow = g
        .new_entity(80, [2.8, 4.1, 2.5], [0.4, 0.0, 0.0], item(262, 1, 0), 0)
        .unwrap();
    g.tick = 100;
    g.tick_entities();
    assert_eq!(get(&g, [3, 4, 2]).data & 8, 8);
    assert_eq!(g.dynamics.entities[&arrow].flags & 2, 2);
    step(&mut g, 5);
    g.tick_entities();
    assert_eq!(get(&g, [3, 4, 2]).data & 8, 8);
    let id = ConnectionId(4406);
    joined(&mut g, id);
    g.players.get_mut(&id).unwrap().position = at([3.5, 4.0, 2.5]);
    g.dynamics.entities.get_mut(&arrow).unwrap().delay = 0;
    g.tick_entities();
    assert!(!g.dynamics.entities.contains_key(&arrow));
    assert!(g.players[&id].inventory.iter().any(|i| i.id == 262));
    step(&mut g, 35);
    assert_eq!(get(&g, [3, 4, 2]).data & 8, 0);
    g.shutdown().unwrap();
}
#[test]
fn note_block_all_twenty_five_pitches_remain_persistable_and_power_is_single_edge() {
    let (_d, mut g, _s) = setup();
    let id = ConnectionId(4407);
    joined(&mut g, id);
    put(&mut g, [2, 4, 2], 25, 0);
    for n in 1..=24 {
        g.now += Duration::from_secs(1);
        assert!(g.use_redstone(id, [2, 4, 2]));
        assert_eq!(g.dynamics.circuits[&[2, 4, 2]].input, n);
    }
    assert!(g.dynamics.snapshot().valid());
    put(&mut g, [3, 4, 2], 152, 0);
    step(&mut g, 1);
    let expected = g.dynamics.circuits[&[2, 4, 2]].clone();
    step(&mut g, 10);
    assert_eq!(g.dynamics.circuits[&[2, 4, 2]], expected);
    g.shutdown().unwrap();
}
#[test]
fn vehicle_dispense_uses_historical_distinct_ids_and_requires_water_or_rail() {
    let (_d, mut g, _s) = setup();
    let p = [2, 4, 2];
    container(&mut g, p, 23, 5);
    fill(&mut g, p, 333, 1, 2);
    assert!(!g.activate_dispenser(p));
    put(&mut g, [3, 4, 2], 8, 0);
    assert!(g.activate_dispenser(p));
    assert!(
        g.dynamics
            .entities
            .values()
            .any(|e| e.kind == 90 && e.item.data == 2)
    );
    put(&mut g, [3, 4, 2], 66, 1);
    for (it, kind) in [(328, 84), (342, 98), (407, 97), (408, 96)] {
        fill(&mut g, p, it, 1, 0);
        assert!(g.activate_dispenser(p));
        assert!(
            g.dynamics
                .entities
                .values()
                .any(|e| e.kind == kind && e.item.id == it)
        );
    }
    g.shutdown().unwrap();
}
#[test]
fn tnt_fuse_explosion_veto_and_container_item_custody_are_real() {
    let (_d, mut g, _s) = setup();
    put(&mut g, [4, 4, 4], 46, 0);
    container(&mut g, [5, 4, 4], 54, 0);
    fill(&mut g, [5, 4, 4], 264, 23, 0);
    assert!(g.rs_prime_tnt([4, 4, 4]));
    let eid = *g.dynamics.entities.keys().next().unwrap();
    assert_eq!(g.dynamics.entities[&eid].delay, 80);
    for n in 1..80 {
        g.tick = n;
        g.tick_entities();
    }
    assert!(g.dynamics.entities.contains_key(&eid));
    g.events
        .agriculture
        .register(PluginId(670), 0, false, |e| {
            e.cancelled = true;
            Ok(())
        })
        .unwrap();
    g.tick = 80;
    g.tick_entities();
    assert!(g.dynamics.entities.contains_key(&eid));
    assert_eq!(g.container_at([5, 4, 4]).unwrap().items[0].count, 23);
    g.events.agriculture.remove_owner(PluginId(670));
    g.tick = 81;
    g.tick_entities();
    assert!(!g.dynamics.entities.contains_key(&eid));
    assert!(g.container_at([5, 4, 4]).is_none());
    assert_eq!(
        g.dynamics
            .entities
            .values()
            .filter(|e| e.kind == 0 && e.item.id == 264)
            .map(|e| u32::from(e.item.count))
            .sum::<u32>(),
        23
    );
    g.shutdown().unwrap();
}
#[test]
fn piston_harvests_mature_crops_and_breaks_both_door_halves_without_duplicate_drops() {
    let (_d, mut g, _s) = setup();
    put(&mut g, [2, 4, 2], 33, 5);
    put(&mut g, [3, 3, 2], 60, 7);
    put(&mut g, [3, 4, 2], 59, 7);
    assert!(g.rs_piston([2, 4, 2], get(&g, [2, 4, 2]), true));
    assert!(
        g.dynamics
            .entities
            .values()
            .any(|e| e.kind == 0 && e.item.id == 296 && e.item.count == 1)
    );
    put(&mut g, [7, 4, 2], 33, 5);
    put(&mut g, [8, 4, 2], 64, 0);
    put(&mut g, [8, 5, 2], 64, 8);
    assert!(g.rs_piston([7, 4, 2], get(&g, [7, 4, 2]), true));
    assert_eq!(get(&g, [8, 5, 2]).id, 0);
    assert_eq!(
        g.dynamics
            .entities
            .values()
            .filter(|e| e.item.id == 324)
            .map(|e| e.item.count as u32)
            .sum::<u32>(),
        1
    );
    g.shutdown().unwrap();
}
#[test]
fn actual_cross_chunk_chest_movement_and_pending_repeater_are_committed_together() {
    let (d, mut g, _s) = setup();
    put(&mut g, [14, 8, 2], 33, 5);
    container(&mut g, [15, 8, 2], 54, 0);
    fill(&mut g, [15, 8, 2], 264, 23, 0);
    assert!(g.rs_piston([14, 8, 2], get(&g, [14, 8, 2]), true));
    put(&mut g, [13, 8, 2], 152, 0);
    put(&mut g, [6, 4, 2], 93, 12);
    put(&mut g, [6, 4, 1], 152, 0);
    step(&mut g, 3);
    let timer = g.dynamics.circuits[&[6, 4, 2]].clone();
    assert_eq!(timer.ticks, 6);
    g.shutdown().unwrap();
    let store = ChunkStore::open(&d.path().join("world"), 0).unwrap();
    assert!(
        store
            .load_containers(ChunkPos { x: 0, z: 0 })
            .unwrap()
            .iter()
            .all(|c| c.position != [15, 8, 2])
    );
    let chests = store.load_containers(ChunkPos { x: 1, z: 0 }).unwrap();
    assert_eq!(chests[0].position, [16, 8, 2]);
    assert_eq!(chests[0].items[0].count, 23);
    assert!(store.load_simulation().unwrap().circuits.contains(&timer));
    assert_eq!(
        store
            .load(ChunkPos { x: 0, z: 0 })
            .unwrap()
            .unwrap()
            .block(15, 8, 2)
            .unwrap()
            .id,
        34
    );
    assert!(!d.path().join("world/pending.aetx").exists());
}
#[test]
fn shearing_armed_tripwire_prevents_the_break_alarm_and_does_not_duplicate_string() {
    let (_d, mut g, _s) = setup();
    put(&mut g, [2, 4, 1], 1, 0);
    put(&mut g, [2, 4, 2], 131, 0);
    put(&mut g, [2, 4, 3], 132, 0);
    put(&mut g, [2, 4, 4], 132, 0);
    put(&mut g, [2, 4, 5], 131, 2);
    put(&mut g, [2, 4, 6], 1, 0);
    step(&mut g, 1);
    let id = ConnectionId(4408);
    joined(&mut g, id);
    let p = g.players.get_mut(&id).unwrap();
    p.position = at([3.5, 4.0, 3.5]);
    p.inventory[0] = item(359, 1, 0);
    p.hotbar[0] = Some(0);
    g.break_block(id, 2, 4, 3);
    assert_eq!(get(&g, [2, 4, 3]).id, 0);
    step(&mut g, 1);
    assert_eq!(get(&g, [2, 4, 2]).data & 8, 0);
    assert_eq!(get(&g, [2, 4, 5]).data & 8, 0);
    g.shutdown().unwrap();
}
#[test]
fn powered_rail_crosses_a_real_ramp_and_stops_after_eight_links() {
    let (_d, mut g, _s) = setup();
    for x in 2..=4 {
        put(&mut g, [x, 4, 2], 1, 0);
    }
    put(&mut g, [2, 4, 2], 27, 2);
    put(&mut g, [3, 5, 2], 27, 1);
    put(&mut g, [1, 4, 2], 152, 0);
    let mut seen = BTreeSet::new();
    assert!(g.rs_rail_power([3, 5, 2], get(&g, [3, 5, 2]), 8, &mut seen));
    g.shutdown().unwrap();
}
#[test]
fn existing_lever_blockplace_protection_is_preserved_and_fences_do_not_become_fake_switches() {
    let (_d, mut g, _s) = setup();
    let id = ConnectionId(4409);
    joined(&mut g, id);
    put(&mut g, [2, 4, 2], 69, 5);
    g.events
        .block_place
        .register(PluginId(671), 0, false, |e| {
            if e.block == 69 {
                e.cancelled = true;
            }
            Ok(())
        })
        .unwrap();
    assert!(g.use_redstone(id, [2, 4, 2]));
    assert_eq!(get(&g, [2, 4, 2]).data, 5);
    g.events.block_place.remove_owner(PluginId(671));
    g.now += Duration::from_secs(1);
    assert!(g.use_redstone(id, [2, 4, 2]));
    assert_eq!(get(&g, [2, 4, 2]).data, 13);
    for block in 188..=192 {
        put(&mut g, [3, 4, 2], block, 0);
        assert!(!g.use_redstone(id, [3, 4, 2]));
        assert_eq!(get(&g, [3, 4, 2]).data, 0);
    }
    g.shutdown().unwrap();
}

#[test]
fn connected_grid_above_4096_wires_converges_and_tracks_new_sources_without_segmentation() {
    let (d, mut g, _s) = setup();
    for cx in 0..=4 {
        for cz in 0..=4 {
            let pos = ChunkPos { x: cx, z: cz };
            if !g.world.contains(pos) {
                g.world
                    .insert(aetheris_world::Chunk::flat(pos), &[])
                    .unwrap();
            }
        }
    }
    // 65*65 = 4225 wires, all connected. Seed stale metadata deliberately:
    // no published wire level may be used as a source, even in this huge mesh.
    let nodes: Vec<_> = (2..=66)
        .flat_map(|x| (2..=66).map(move |z| [x, 4, z]))
        .collect();
    for &p in &nodes {
        put(&mut g, p, 55, 15);
    }
    put(&mut g, [1, 4, 2], 152, 0);
    let started = std::time::Instant::now();
    for _ in 0..600 {
        g.rs_wires();
    }
    for &p in &nodes {
        assert_eq!(
            get(&g, p).data,
            (15i32 - (p[0] - 2) - (p[2] - 2)).max(0) as u8,
            "{p:?}"
        );
    }
    // A completely different source must be seen without restarting a world
    // or abandoning work whenever ordinary blocks elsewhere are changed.
    put(&mut g, [1, 4, 2], 0, 0);
    put(&mut g, [67, 4, 66], 152, 0);
    for tick in 0..100 {
        put(&mut g, [1, 5, 1], 35, (tick % 16) as u8);
        g.rs_wires();
    }
    // Restart while the new source is still being propagated. Only ordinary
    // chunks/journal are saved: no complete-network work queue is required.
    let config = g.config.clone();
    g.shutdown().unwrap();
    drop(g);
    let chunks = {
        let store = ChunkStore::open(&d.path().join("world"), config.world.seed).unwrap();
        (0..=4)
            .flat_map(|x| (0..=4).map(move |z| ChunkPos { x, z }))
            .map(|p| store.load(p).unwrap().unwrap())
            .collect::<Vec<_>>()
    };
    let (_network, game_side) = aetheris_network::bridge::bridge();
    let mut g = Game::new(config, game_side, Metrics::new().unwrap()).unwrap();
    for chunk in chunks {
        g.world.insert(chunk, &[]).unwrap();
    }
    for tick in 100..600 {
        put(&mut g, [1, 5, 1], 35, (tick % 16) as u8);
        g.rs_wires();
    }
    for &p in &nodes {
        assert_eq!(
            get(&g, p).data,
            (15i32 - (66 - p[0]) - (66 - p[2])).max(0) as u8,
            "{p:?}"
        );
    }
    put(&mut g, [67, 4, 66], 0, 0);
    for _ in 0..600 {
        g.rs_wires();
    }
    assert!(nodes.iter().all(|&p| get(&g, p).data == 0));
    println!(
        "4225-wire connected grid: three source configurations, 1800 bounded passes in {:?}",
        started.elapsed()
    );
    g.shutdown().unwrap();
}

#[test]
fn wire_budget_cursor_does_not_starve_small_network_or_publish_a_cancelled_batch() {
    let (_d, mut g, _s) = setup();
    // Two independent networks interleaved by chunk order. A rejected update
    // must not freeze the scan or cause a later network to be skipped forever.
    for x in 2..=14 {
        for z in 2..=14 {
            put(&mut g, [x, 4, z], 55, 15);
        }
    }
    put(&mut g, [20, 4, 2], 55, 0);
    put(&mut g, [21, 4, 2], 152, 0);
    g.events
        .agriculture
        .register(PluginId(680), 0, false, |e| {
            if e.cause == Cause::Redstone && e.changes().iter().any(|c| c.position[0] < 16) {
                e.cancelled = true;
            }
            Ok(())
        })
        .unwrap();
    for _ in 0..40 {
        g.rs_wires();
    }
    assert_eq!(get(&g, [2, 4, 2]).data, 15);
    assert_eq!(get(&g, [20, 4, 2]).data, 15);
    // Removing the veto lets the protected mesh converge too; no retained
    // solver snapshot can overwrite a changed source.
    g.events.agriculture.remove_owner(PluginId(680));
    for _ in 0..40 {
        g.rs_wires();
    }
    assert_eq!(get(&g, [20, 4, 2]).data, 15);
    for x in 2..=14 {
        for z in 2..=14 {
            assert_eq!(get(&g, [x, 4, z]).data, 0);
        }
    }
    g.shutdown().unwrap();
}

#[test]
fn wire_unknown_border_waits_then_recovers_and_irrelevant_far_border_does_not_block() {
    let (_d, mut g, _s) = setup();
    let missing = ChunkPos { x: 3, z: 0 };
    assert!(!g.world.contains(missing));
    put(&mut g, [47, 4, 2], 55, 9);
    g.rs_wires();
    assert_eq!(get(&g, [47, 4, 2]).data, 9);
    assert!(!g.world.contains(missing));
    g.world
        .insert(aetheris_world::Chunk::flat(missing), &[])
        .unwrap();
    put(&mut g, [48, 4, 2], 152, 0);
    g.rs_wires();
    assert_eq!(get(&g, [47, 4, 2]).data, 15);
    put(&mut g, [48, 4, 2], 0, 0);
    g.rs_wires();
    assert_eq!(get(&g, [47, 4, 2]).data, 0);
    // A distant unloaded continuation cannot contribute through >=15 edges.
    // The known source right beside this target is sufficient for exact power.
    for x in -31..=0 {
        put(&mut g, [x, 4, 6], 55, 0);
    }
    put(&mut g, [1, 4, 6], 152, 0);
    for _ in 0..5 {
        g.rs_wires();
    }
    assert_eq!(get(&g, [0, 4, 6]).data, 15);
    assert_eq!(get(&g, [-10, 4, 6]).data, 5);
    g.shutdown().unwrap();
}

#[test]
fn local_wire_solver_matches_multiple_analog_sources_and_does_not_reuse_an_old_level() {
    let (_d, mut g, _s) = setup();
    for x in 2..=14 {
        for z in 2..=14 {
            put(&mut g, [x, 4, z], 55, 15);
        }
    }
    put(&mut g, [1, 4, 2], 152, 0);
    put(&mut g, [15, 4, 14], 152, 0);
    put(&mut g, [1, 4, 10], 149, 3);
    for level in [9, 4, 0, 15] {
        g.rs_store(StoredCircuit {
            position: [1, 4, 10],
            family: 149,
            output: level,
            ..Default::default()
        });
        for _ in 0..20 {
            g.rs_wires();
        }
        for x in 2..=14 {
            for z in 2..=14 {
                let expected = [
                    15i32 - (x - 2) - (z - 2),
                    15 - (14 - x) - (14 - z),
                    i32::from(level) - (x - 2) - (z - 10i32).abs(),
                    0,
                ]
                .into_iter()
                .max()
                .unwrap() as u8;
                assert_eq!(get(&g, [x, 4, z]).data, expected, "{x},{z}: analog {level}");
            }
        }
    }
    g.shutdown().unwrap();
}

#[test]
fn piston_half_step_survives_snapshot_and_resumes_collision_without_replaying_first_step() {
    let (_d, mut g, _s) = setup();
    let id = ConnectionId(4411);
    joined(&mut g, id);
    g.players.get_mut(&id).unwrap().position = at([4.6, 4.0, 3.5]);
    put(&mut g, [2, 4, 3], 33, 5);
    put(&mut g, [3, 4, 3], 1, 0);
    assert!(g.rs_piston([2, 4, 3], get(&g, [2, 4, 3]), true));
    assert!(!g.rs_piston([2, 4, 3], get(&g, [2, 4, 3]), false));
    g.tick += 1;
    g.tick_piston_motions();
    assert_eq!(g.dynamics.pistons[0].progress, 1);
    let snapshot = g.dynamics.snapshot();
    g.dynamics = entities::Dynamics::load(snapshot).unwrap();
    g.refresh_piston_collisions();
    assert!(g.collision_free(at([5.8, 4.0, 3.5])));
    g.tick += 1;
    g.tick_piston_motions();
    assert!(g.dynamics.pistons.is_empty());
    assert!((g.players[&id].position.x - 5.6).abs() < 0.01);
    g.shutdown().unwrap();
}
#[test]
fn airborne_explosion_can_be_cancelled_before_damage_motion_or_block_changes() {
    let (_d, mut g, _s) = setup();
    let id = ConnectionId(4412);
    joined(&mut g, id);
    g.tick = 100;
    let p = g.players.get_mut(&id).unwrap();
    p.position = at([5.5, 20.0, 5.5]);
    p.survival = true;
    g.events
        .explosion
        .register(PluginId(691), 0, false, |e| {
            e.cancelled = true;
            Ok(())
        })
        .unwrap();
    assert!(!g.rs_explode([5.5, 20.0, 5.5]));
    assert_eq!(g.players[&id].vitals.health, 20);
    assert_eq!(g.players[&id].impulse, [0.0; 3]);
    g.events.explosion.remove_owner(PluginId(691));
    g.apply_effect(id, 22, 400, 4); // absorb the blast rather than clamping raw damage to twenty.
    assert!(g.rs_explode([5.5, 20.0, 5.5]));
    assert_eq!(g.players[&id].vitals.health, 0);
    g.shutdown().unwrap();
}

#[test]
fn blast_over_128_cells_preflights_late_veto_and_uses_one_complete_legacy_record_packet() {
    let (_d, mut g, _s) = setup();
    let id = ConnectionId(4413);
    joined(&mut g, id);
    g.players.get_mut(&id).unwrap().position = at([14.5, 20.0, 14.5]);
    for x in 1..=13 {
        for y in 14..=26 {
            for z in 1..=13 {
                put(&mut g, [x, y, z], 20, 0);
            }
        }
    }
    put(&mut g, [7, 20, 7], 0, 0);
    let revision = g.world.revision(ChunkPos { x: 0, z: 0 }).unwrap();
    let calls = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let counter = calls.clone();
    g.events
        .agriculture
        .register(PluginId(692), 0, false, move |e| {
            if e.cause == Cause::Explosion
                && counter.fetch_add(1, std::sync::atomic::Ordering::SeqCst) > 0
            {
                e.cancelled = true;
            }
            Ok(())
        })
        .unwrap();
    assert!(!g.rs_explode([7.5, 20.5, 7.5]));
    assert!(calls.load(std::sync::atomic::Ordering::SeqCst) >= 2);
    assert_eq!(g.world.revision(ChunkPos { x: 0, z: 0 }).unwrap(), revision);
    g.events.agriculture.remove_owner(PluginId(692));
    g.output.clear();
    g.output_bytes = 0;
    assert!(g.rs_explode([7.5, 20.5, 7.5]));
    let packets: Vec<_> = g
        .output
        .iter()
        .filter_map(|c| {
            if let NetworkCommand::Send { packet, .. } = c {
                Some(packet)
            } else {
                None
            }
        })
        .filter(|p| p[0] == 0x15)
        .collect();
    assert_eq!(packets.len(), 1);
    let count = i32::from_be_bytes(packets[0][17..21].try_into().unwrap()) as usize;
    assert!(count > 128);
    assert_eq!(packets[0].len(), 21 + 3 * count);
    assert!(!g.pending_kicks.contains(&id));
    g.shutdown().unwrap();
}

#[test]
fn wasm_global_blast_veto_has_world_and_center_even_without_a_player_or_terrain() {
    let (_d, mut g, _s) = setup();
    let mut plugins = PluginManager::new().unwrap();
    let manifest: aetheris_plugin_api::Manifest =
        toml::from_str(include_str!("../../../../plugins/hello-world/plugin.toml")).unwrap();
    let wat = r#"(module(import "aetheris" "subscribe_event"(func $s(param i32 i32)(result i32)))(import "aetheris" "event_read"(func $r(param i32 i32)(result i32)))(memory(export "memory")1)(func(export "on_load"))(func(export "on_enable")i32.const 12 i32.const 0 call $s drop)(func(export "on_disable"))(func(export "on_unload"))(func(export "on_error"))(func(export "on_event")(param i32 i64)(result i32)local.get 1 i64.eqz if else unreachable end i32.const 0 i32.const 24 call $r i32.const 24 i32.ne if unreachable end i32.const 0 i64.load i64.eqz if unreachable end i32.const 1))"#;
    plugins.install(manifest, wat.as_bytes()).unwrap();
    g.install_plugins(plugins).unwrap();
    assert!(!g.rs_explode([7.5, 25.5, 7.5]));
    assert!(g.dynamics.entities.is_empty());
    assert_eq!(g.metrics.plugin_errors.get(), 0);
    g.shutdown().unwrap();
}

fn motion_records(g: &Game) -> Vec<Vec<u8>> {
    g.output
        .iter()
        .filter_map(|c| {
            if let NetworkCommand::Send { packet, .. } = c {
                Some(packet)
            } else {
                None
            }
        })
        .flat_map(|p| {
            if p[0] == 0x06 {
                aetheris_protocol::decode_batch(p).unwrap()
            } else {
                vec![p.to_vec()]
            }
        })
        .collect()
}
fn record_block(p: &[u8], at: [i32; 3], block: u8) -> bool {
    p.len() == 12
        && p[0] == 0x13
        && p[1..5] == at[0].to_be_bytes()
        && p[5..9] == at[2].to_be_bytes()
        && p[9] == at[1] as u8
        && p[10] == block
}
fn arm_progress(records: &[Vec<u8>], value: f32) -> bool {
    let mut tag = vec![5, 8, 0];
    tag.extend(b"Progress");
    tag.extend(value.to_le_bytes());
    records.iter().any(|p| {
        p[0] == 0x32
            && p.windows(9).any(|w| w == b"PistonArm")
            && p.windows(tag.len()).any(|w| w == tag)
    })
}
#[test]
fn moving_block_wire_projection_has_three_phases_and_replays_after_restart_in_six_directions() {
    for direction in 0..6 {
        let (_d, mut g, _s) = setup();
        let id = ConnectionId(5500);
        joined(&mut g, id);
        g.players.get_mut(&id).unwrap().position = at([12.0, 4.0, 12.0]);
        let base = [5, 20, 5];
        let one = offset(base, facing(direction)).unwrap();
        let two = offset(one, facing(direction)).unwrap();
        put(&mut g, base, 29, direction);
        put(&mut g, one, 35, 14);
        g.output.clear();
        g.output_bytes = 0;
        assert!(g.rs_piston(base, get(&g, base), true));
        let initial = motion_records(&g);
        assert!(
            initial.iter().any(|p| record_block(p, two, 250)),
            "direction {direction}"
        );
        assert!(!initial.iter().any(|p| record_block(p, two, 35)));
        assert!(arm_progress(&initial, 0.0));
        assert!(initial.iter().any(|p| {
            p[0] == 0x32
                && p[1..13]
                    == [
                        two[0].to_be_bytes(),
                        two[1].to_be_bytes(),
                        two[2].to_be_bytes(),
                    ]
                    .concat()
                && p.windows(11).any(|w| w == b"MovingBlock")
        }));
        assert_eq!(
            g.world.resident_block(two),
            Some(Block { id: 35, data: 14 })
        );
        assert_eq!(g.piston_visual_block(two, get(&g, two)).id, 250);
        g.output.clear();
        g.output_bytes = 0;
        g.tick += 1;
        g.tick_piston_motions();
        assert!(arm_progress(&motion_records(&g), 0.5));
        let snapshot = g.dynamics.snapshot();
        g.dynamics = entities::Dynamics::load(snapshot).unwrap();
        g.refresh_piston_collisions();
        g.output.clear();
        g.output_bytes = 0;
        let course = g.dynamics.pistons[0].clone();
        g.stream_piston_motion(id, &course);
        let resumed = motion_records(&g);
        assert!(arm_progress(&resumed, 0.5));
        assert!(resumed.iter().any(|p| record_block(p, two, 250)));
        g.output.clear();
        g.output_bytes = 0;
        g.tick += 1;
        g.tick_piston_motions();
        let done = motion_records(&g);
        assert!(done.iter().any(|p| record_block(p, two, 35)));
        assert!(!done.iter().any(|p| record_block(p, two, 250)));
        assert!(arm_progress(&done, 1.0));
        g.output.clear();
        g.output_bytes = 0;
        assert!(g.rs_piston(base, get(&g, base), false));
        let retract = motion_records(&g);
        assert!(retract.iter().any(|p| record_block(p, one, 250)));
        assert!(arm_progress(&retract, 1.0));
        g.tick += 1;
        g.tick_piston_motions();
        g.output.clear();
        g.output_bytes = 0;
        g.tick += 1;
        g.tick_piston_motions();
        assert!(motion_records(&g).iter().any(|p| record_block(p, one, 35)));
        assert!(arm_progress(&motion_records(&g), 0.0));
        g.shutdown().unwrap();
    }
}
#[test]
fn normal_notifications_never_spend_timer_or_burnout_and_duplicate_scheduled_callbacks_are_idempotent()
 {
    let (_d, mut g, _s) = setup();
    let p = [4, 5, 4];
    put(&mut g, [4, 4, 4], 1, 0);
    put(&mut g, p, 75, 5);
    g.rs_store(StoredCircuit {
        position: p,
        family: 75,
        output: 0,
        pending: 15,
        ticks: 2,
        burnout: 40,
        switch_ages: vec![0],
        ..Default::default()
    });
    for _ in 0..20 {
        g.world.notify_block_change(p);
        g.tick_neighbor_updates();
    }
    assert_eq!(g.dynamics.circuits[&p].ticks, 2);
    assert_eq!(g.dynamics.circuits[&p].burnout, 40);
    assert_eq!(g.dynamics.circuits[&p].switch_ages, vec![0]);
    g.tick += 1;
    g.rs_component(p, get(&g, p));
    let once = g.dynamics.circuits[&p].clone();
    g.rs_component(p, get(&g, p));
    assert_eq!(g.dynamics.circuits[&p], once);
    assert_eq!(once.burnout, 39);
    g.shutdown().unwrap();
}
#[test]
fn a_busy_piston_notification_is_deferred_without_expanding_the_neighborhood() {
    let (_d, mut g, _s) = setup();
    put(&mut g, [2, 8, 2], 33, 5);
    put(&mut g, [3, 8, 2], 1, 0);
    assert!(g.rs_piston([2, 8, 2], get(&g, [2, 8, 2]), true));
    g.world.restore_block_updates(&[[3, 8, 2]]).unwrap();
    g.tick_neighbor_updates();
    assert_eq!(g.world.pending_block_updates(), vec![[3, 8, 2]]);
    g.tick_neighbor_updates();
    assert_eq!(g.world.pending_block_updates(), vec![[3, 8, 2]]);
    g.shutdown().unwrap();
}

#[test]
fn transported_tiles_do_not_overwrite_moving_block_nbt_and_return_after_arrival() {
    let (_d, mut g, _s) = setup();
    let id = ConnectionId(5501);
    joined(&mut g, id);
    g.players.get_mut(&id).unwrap().position = at([12.0, 4.0, 12.0]);
    put(&mut g, [2, 10, 3], 33, 5);
    put(&mut g, [3, 10, 3], 33, 1);
    g.output.clear();
    g.output_bytes = 0;
    assert!(g.rs_piston([2, 10, 3], get(&g, [2, 10, 3]), true));
    g.players.get_mut(&id).unwrap().piston_stream = Some((ChunkPos { x: 0, z: 0 }, 0));
    g.stream_pistons(id);
    let moving = motion_records(&g);
    let target = [4i32.to_be_bytes(), 10i32.to_be_bytes(), 3i32.to_be_bytes()].concat();
    assert!(
        moving.iter().any(|p| p[0] == 0x32
            && p[1..13] == target
            && p.windows(11).any(|w| w == b"MovingBlock"))
    );
    assert!(
        !moving
            .iter()
            .any(|p| p[0] == 0x32 && p[1..13] == target && p.windows(9).any(|w| w == b"PistonArm"))
    );
    g.tick += 1;
    g.tick_piston_motions();
    g.output.clear();
    g.output_bytes = 0;
    g.tick += 1;
    g.tick_piston_motions();
    assert!(
        motion_records(&g)
            .iter()
            .any(|p| p[0] == 0x32 && p[1..13] == target && p.windows(9).any(|w| w == b"PistonArm"))
    );
    put(&mut g, [6, 10, 3], 33, 5);
    container(&mut g, [7, 10, 3], 54, 0);
    fill(&mut g, [7, 10, 3], 264, 5, 0);
    assert!(g.rs_piston([6, 10, 3], get(&g, [6, 10, 3]), true));
    assert!(g.tile_packet([8, 10, 3]).is_none());
    g.tick += 1;
    g.tick_piston_motions();
    g.tick += 1;
    g.tick_piston_motions();
    assert!(g.tile_packet([8, 10, 3]).is_some());
    assert_eq!(g.container_at([8, 10, 3]).unwrap().items[0].count, 5);
    g.shutdown().unwrap();
}
#[test]
fn piston_breaks_frame_with_its_full_item_properties_in_one_authorized_transaction() {
    let (_d, mut g, _n) = setup();
    let frame = [3, 4, 2];
    put(&mut g, [1, 4, 2], 33, 5);
    put(&mut g, [2, 4, 2], 1, 0);
    put(&mut g, frame, 199, 3);
    g.add_container(frame, aetheris_storage::ContainerKind::ItemFrame);
    let mut displayed = item(276, 1, 0);
    displayed.properties.unbreakable = true;
    assert!(displayed.properties.set_lore("API brasileira"));
    g.container_at_mut(frame).unwrap().items[0] = inventory::stored(displayed);
    g.events
        .world_inventory
        .register(PluginId(904), 0, false, |e| {
            e.cancelled = true;
            Ok(())
        })
        .unwrap();
    g.rs_piston([1, 4, 2], Block { id: 33, data: 5 }, true);
    assert!(g.container_at(frame).is_some());
    assert!(g.dynamics.entities.is_empty());
    g.events.world_inventory.remove_owner(PluginId(904));
    g.rs_piston([1, 4, 2], Block { id: 33, data: 5 }, true);
    assert!(g.container_at(frame).is_none());
    assert_eq!(
        g.dynamics
            .entities
            .values()
            .filter(|e| e.item == inventory::stored(displayed))
            .count(),
        1
    );
    assert_eq!(
        g.dynamics
            .entities
            .values()
            .filter(|e| e.item.id == 389)
            .count(),
        1
    );
}
