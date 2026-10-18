//! Regressões da ecologia, portas e explosões com estado autoritativo real.
use super::*;
use crate::tests::{joined, setup as base_setup};
fn setup() -> (
    tempfile::TempDir,
    Game,
    aetheris_network::bridge::NetworkSide,
) {
    let (d, mut g, s) = base_setup();
    for x in -2..=2 {
        for z in -2..=2 {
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
fn mob(g: &mut Game, kind: u8, at: [f32; 3]) -> u64 {
    g.spawn_mob(kind, position(at)).unwrap()
}
#[test]
fn enderman_transfer_is_conservative_vetoable_and_persistent() {
    let (d, mut g, _s) = setup();
    let id = mob(&mut g, 38, [5.5, 4.0, 5.5]);
    put(&mut g, [7, 4, 5], 12, 1);
    let mut e = g.dynamics.entities[&id].clone();
    assert!(g.enderman_transfer(&mut e, [7, 4, 5]));
    assert_eq!(e.mob.as_ref().unwrap().carried, Some([12, 1]));
    assert_eq!(g.world.resident_block([7, 4, 5]).unwrap().id, 0);
    assert!(!g.enderman_transfer(&mut e, [5, 4, 5])); // não sufoca a si mesmo
    assert!(g.enderman_transfer(&mut e, [7, 4, 6]));
    assert_eq!(
        g.world.resident_block([7, 4, 6]),
        Some(Block { id: 12, data: 1 })
    );
    assert!(e.mob.as_ref().unwrap().carried.is_none());
    assert!(g.enderman_transfer(&mut e, [7, 4, 6]));
    g.dynamics.entities.insert(id, e.clone());
    g.shutdown().unwrap();
    drop(g);
    let store = ChunkStore::open(&d.path().join("world"), 0).unwrap();
    assert_eq!(store.load_simulation().unwrap().entities, vec![e]);
    assert_eq!(
        &std::fs::read(d.path().join("world/simulation.aesm")).unwrap()[..8],
        b"AESM0010"
    );
}
use aetheris_plugin_api::{PluginId, block_updates::BlockUpdateCause as Cause};
use aetheris_storage::{MobState, VillagerState};
fn door(g: &mut Game, p: [i32; 3], id: u8) {
    put(g, p, id, 0);
    put(g, [p[0], p[1] + 1, p[2]], id, 8);
}
fn houses(g: &mut Game, n: i32) {
    for z in 0..n {
        door(g, [12, 4, z], 64);
        for x in 7..12 {
            put(g, [x, 6, z], 5, 0);
        }
    }
    g.tick = 20;
    g.discover_village_houses();
    assert_eq!(g.dynamics.village_houses.len(), n as usize);
}
fn villager(g: &mut Game, at: [f32; 3]) -> u64 {
    let id = mob(g, 15, at);
    g.dynamics.entities.get_mut(&id).unwrap().mob = Some(MobState {
        villager: Some(VillagerState {
            home: Some([12, 4, 0]),
            food: 12,
            ..Default::default()
        }),
        ..Default::default()
    });
    id
}
#[test]
fn enderman_rejects_tiles_walls_nonresident_cells_and_plugin_veto_without_losing_block() {
    let (_d, mut g, _s) = setup();
    let id = mob(&mut g, 38, [5.5, 4.0, 5.5]);
    let mut e = g.dynamics.entities[&id].clone();
    for block in [7, 46, 54, 61, 49] {
        put(&mut g, [7, 4, 5], block, 0);
        assert!(!g.enderman_transfer(&mut e, [7, 4, 5]));
    }
    put(&mut g, [7, 4, 5], 3, 0);
    for y in 4..8 {
        for z in 3..8 {
            put(&mut g, [6, y, z], 1, 0);
        }
    }
    assert!(!g.enderman_transfer(&mut e, [7, 4, 5]));
    for y in 4..8 {
        for z in 3..8 {
            put(&mut g, [6, y, z], 0, 0);
        }
    }
    assert!(!g.enderman_transfer(&mut e, [1000, 4, 5]));
    g.events
        .agriculture
        .register(PluginId(990), 0, false, |e| {
            assert_eq!(e.cause, Cause::EndermanPickup);
            e.cancelled = true;
            Ok(())
        })
        .unwrap();
    assert!(!g.enderman_transfer(&mut e, [7, 4, 5]));
    assert!(e.mob.as_ref().is_none_or(|m| m.carried.is_none()));
    assert_eq!(g.world.resident_block([7, 4, 5]).unwrap().id, 3);
}
#[test]
fn held_block_drops_once_on_enderman_death() {
    let (_d, mut g, _s) = setup();
    let id = mob(&mut g, 38, [5.5, 4.0, 5.5]);
    let mut e = g.dynamics.entities[&id].clone();
    e.mob = Some(MobState {
        carried: Some([12, 1]),
        ..Default::default()
    });
    e.health = 0;
    g.dynamics.entities.insert(id, e.clone());
    g.kill_mob(e);
    assert!(!g.dynamics.entities.contains_key(&id));
    assert_eq!(
        g.dynamics
            .entities
            .values()
            .filter(|i| i.kind == 0 && i.item.id == 12 && i.item.data == 1)
            .map(|i| i.item.count as usize)
            .sum::<usize>(),
        1
    );
}
#[test]
fn villager_opens_door_and_closure_is_delayed_persistent_and_safe_for_occupants() {
    let (d, mut g, _s) = setup();
    door(&mut g, [6, 4, 5], 64);
    let id = mob(&mut g, 15, [5.5, 4.0, 5.5]);
    let mut e = g.dynamics.entities[&id].clone();
    assert!(g.navigate_door(&mut e, [6, 4, 5]));
    assert_eq!(g.world.resident_block([6, 4, 5]).unwrap().data, 4);
    assert_eq!(g.dynamics.mob_doors.len(), 1);
    g.dynamics.entities.get_mut(&id).unwrap().position = [6.0, 4.0, 5.5];
    for _ in 0..60 {
        g.tick_mob_doors();
    }
    assert_eq!(g.world.resident_block([6, 4, 5]).unwrap().data, 4);
    g.shutdown().unwrap();
    drop(g);
    let store = ChunkStore::open(&d.path().join("world"), 0).unwrap();
    let state = store.load_simulation().unwrap();
    assert_eq!(state.mob_doors.len(), 1);
    assert!(state.valid());
    drop(store);
}
#[test]
fn mob_door_closes_without_occupants_but_never_overrides_redstone_or_manual_changes() {
    let (_d, mut g, _s) = setup();
    door(&mut g, [6, 4, 5], 64);
    let id = mob(&mut g, 15, [4.5, 4.0, 5.5]);
    let mut e = g.dynamics.entities[&id].clone();
    assert!(g.navigate_door(&mut e, [6, 4, 5]));
    for _ in 0..60 {
        g.tick_mob_doors();
    }
    assert_eq!(g.world.resident_block([6, 4, 5]).unwrap().data, 0);
    assert!(g.dynamics.mob_doors.is_empty());
    assert!(g.navigate_door(&mut e, [6, 4, 5]));
    put(&mut g, [6, 4, 4], 152, 0);
    g.tick_mob_doors();
    assert!(g.dynamics.mob_doors.is_empty());
    assert_eq!(g.world.resident_block([6, 4, 5]).unwrap().data, 4);
    put(&mut g, [6, 4, 4], 0, 0);
    put(&mut g, [6, 4, 5], 64, 0);
    assert!(g.navigate_door(&mut e, [6, 4, 5]));
    put(&mut g, [6, 4, 5], 64, 5);
    for _ in 0..60 {
        g.tick_mob_doors();
    }
    assert_eq!(g.world.resident_block([6, 4, 5]).unwrap().data, 5);
}
#[test]
fn zombie_breaks_both_halves_only_on_hard_and_preserves_vetoed_progress() {
    let (_d, mut g, _s) = setup();
    door(&mut g, [6, 4, 5], 64);
    let id = mob(&mut g, 32, [5.5, 4.0, 5.5]);
    let mut e = g.dynamics.entities[&id].clone();
    for _ in 0..250 {
        assert!(!g.navigate_door(&mut e, [6, 4, 5]));
    }
    assert!(e.mob.as_ref().is_none_or(|m| m.door_break.is_none()));
    g.admin.difficulty.insert(g.active_realm.clone(), 3);
    for n in 1..240 {
        assert!(!g.navigate_door(&mut e, [6, 4, 5]));
        assert_eq!(e.mob.as_ref().unwrap().door_break.unwrap().ticks, n);
    }
    let restored = Dynamics::load({
        g.dynamics.entities.insert(id, e.clone());
        g.dynamics.snapshot()
    })
    .unwrap();
    assert_eq!(restored.entities[&id].mob, e.mob);
    g.events
        .agriculture
        .register(PluginId(991), 0, false, |e| {
            if e.cause == Cause::MobDoor {
                e.cancelled = true;
            }
            Ok(())
        })
        .unwrap();
    assert!(!g.navigate_door(&mut e, [6, 4, 5]));
    assert_eq!(g.world.resident_block([6, 5, 5]).unwrap().id, 64);
    g.events.agriculture.remove_owner(PluginId(991));
    assert!(g.navigate_door(&mut e, [6, 4, 5]));
    assert_eq!(g.world.resident_block([6, 4, 5]).unwrap().id, 0);
    assert_eq!(g.world.resident_block([6, 5, 5]).unwrap().id, 0);
    door(&mut g, [6, 4, 5], 71);
    assert!(!g.mob_can_use_door(11));
    assert!(!g.mob_navigation_space(&e, [6.5, 4.0, 5.5], 0.6, 1.8));
}
#[test]
fn navigation_opens_only_authorized_doors_and_does_not_walk_through_walls() {
    let (_d, mut g, _s) = setup();
    // Corredor de três blocos de altura; porta é a única travessia.
    for z in 1..10 {
        for y in 4..8 {
            put(&mut g, [6, y, z], 1, 0);
        }
    }
    put(&mut g, [6, 4, 5], 0, 0);
    put(&mut g, [6, 5, 5], 0, 0);
    door(&mut g, [6, 4, 5], 64);
    let id = mob(&mut g, 15, [5.5, 4.0, 5.5]);
    let mut e = g.dynamics.entities[&id].clone();
    g.tick += 1;
    let (v, _) = g.navigate_mob(&mut e, [4.0, 0.0]);
    assert!(v[0] > 0.0);
    assert_eq!(g.world.resident_block([6, 4, 5]).unwrap().data, 4);
    put(&mut g, [6, 4, 5], 64, 0);
    g.dynamics.paths.clear();
    g.events
        .agriculture
        .register(PluginId(992), 0, false, |e| {
            e.cancelled = true;
            Ok(())
        })
        .unwrap();
    assert_eq!(g.navigate_mob(&mut e, [4.0, 0.0]).0, [0.0; 2]);
    assert_eq!(g.world.resident_block([6, 4, 5]).unwrap().data, 0);
}
#[test]
fn houses_require_shelter_villagers_seek_home_at_night_and_abandon_destroyed_doors() {
    let (_d, mut g, _s) = setup();
    door(&mut g, [12, 4, 0], 64);
    assert!(g.village_house([12, 4, 0]).is_none());
    houses(&mut g, 3);
    let id = villager(&mut g, [15.5, 4.0, 0.5]);
    let mut e = g.dynamics.entities[&id].clone();
    e.age = 20;
    g.dynamics.time = 14000;
    let v = g.village_direction(&mut e).unwrap();
    assert!(v[0] < 0.0);
    put(&mut g, [12, 4, 0], 0, 0);
    g.tick += 20;
    g.discover_village_houses();
    e.age += 20;
    g.village_direction(&mut e);
    assert_ne!(
        e.mob.as_ref().unwrap().villager.as_ref().unwrap().home,
        Some([12, 4, 0])
    );
}
#[test]
fn villager_food_courtship_capacity_and_baby_growth_survive_checkpoint() {
    let (_d, mut g, _s) = setup();
    houses(&mut g, 9);
    let a = villager(&mut g, [10.5, 4.0, 3.5]);
    let b = villager(&mut g, [10.5, 4.0, 4.5]);
    let mut e = g.dynamics.entities[&a].clone();
    for _ in 0..15 {
        g.tick += 20;
        e.age += 20;
        g.village_direction(&mut e);
        g.dynamics.entities.insert(a, e.clone());
    }
    let children: Vec<_> = g
        .dynamics
        .entities
        .values()
        .filter(|m| m.kind == 15 && is_baby(m))
        .cloned()
        .collect();
    assert_eq!(children.len(), 1);
    assert_eq!(e.mob.as_ref().unwrap().villager.as_ref().unwrap().food, 0);
    assert_eq!(
        g.dynamics.entities[&b]
            .mob
            .as_ref()
            .unwrap()
            .villager
            .as_ref()
            .unwrap()
            .food,
        0
    );
    let snapshot = g.dynamics.snapshot();
    assert!(snapshot.valid());
    assert_eq!(
        Dynamics::load(snapshot.clone()).unwrap().snapshot(),
        snapshot
    );
    let mut child = children[0].clone();
    child
        .mob
        .as_mut()
        .unwrap()
        .villager
        .as_mut()
        .unwrap()
        .growth_ticks = 1;
    g.tick += 1;
    g.village_direction(&mut child);
    assert!(!is_baby(&child));
    assert_eq!(
        g.dynamics
            .entities
            .values()
            .filter(|m| m.kind == 15)
            .count(),
        3
    );
}
#[test]
fn village_birth_veto_keeps_food_and_produces_no_child() {
    let (_d, mut g, _s) = setup();
    houses(&mut g, 9);
    let a = villager(&mut g, [10.5, 4.0, 3.5]);
    villager(&mut g, [10.5, 4.0, 4.5]);
    g.events
        .entity_breed
        .register(PluginId(993), 0, false, |e| {
            assert_eq!(e.kind, 15);
            e.cancelled = true;
            Ok(())
        })
        .unwrap();
    let mut e = g.dynamics.entities[&a].clone();
    for _ in 0..20 {
        g.tick += 20;
        e.age += 20;
        g.village_direction(&mut e);
        g.dynamics.entities.insert(a, e.clone());
    }
    assert_eq!(
        g.dynamics
            .entities
            .values()
            .filter(|m| m.kind == 15)
            .count(),
        2
    );
    assert_eq!(e.mob.as_ref().unwrap().villager.as_ref().unwrap().food, 12);
}
#[test]
fn villagers_collect_only_real_food_and_pickup_veto_preserves_the_stack() {
    let (_d, mut g, _s) = setup();
    let a = mob(&mut g, 15, [5.5, 4.0, 5.5]);
    let mut e = g.dynamics.entities[&a].clone();
    let food = g
        .spawn_item(
            ItemStack {
                id: 297,
                count: 4,
                ..Default::default()
            },
            position(e.position),
        )
        .unwrap();
    g.dynamics.entities.get_mut(&food).unwrap().delay = 0;
    e.age = 20;
    g.tick += 20;
    g.village_direction(&mut e);
    assert!(!g.dynamics.entities.contains_key(&food));
    assert_eq!(e.mob.as_ref().unwrap().villager.as_ref().unwrap().food, 16);
    let food = g
        .spawn_item(
            ItemStack {
                id: 391,
                count: 10,
                ..Default::default()
            },
            position(e.position),
        )
        .unwrap();
    g.dynamics.entities.get_mut(&food).unwrap().delay = 0;
    g.events
        .entity_item_pickup
        .register(PluginId(994), 0, false, |e| {
            e.cancelled = true;
            Ok(())
        })
        .unwrap();
    e.age += 20;
    g.tick += 20;
    g.village_direction(&mut e);
    assert_eq!(g.dynamics.entities[&food].item.count, 10);
}
#[test]
fn reputation_tracks_uuid_and_golems_defend_without_granting_permissions() {
    let (_d, mut g, _s) = setup();
    houses(&mut g, 2);
    let v = villager(&mut g, [10.5, 4.0, 0.5]);
    let golem = mob(&mut g, 20, [10.5, 4.0, 3.5]);
    let key = [1u8; 17];
    for _ in 0..15 {
        g.village_reputation([10.5, 4.0, 0.5], key, -1);
    }
    assert_eq!(
        g.dynamics.entities[&v]
            .mob
            .as_ref()
            .unwrap()
            .villager
            .as_ref()
            .unwrap()
            .reputation,
        vec![(key, -15)]
    );
    let mut e = g.dynamics.entities[&golem].clone();
    e.mob = None;
    e.age = 20;
    g.tick += 20;
    g.village_direction(&mut e);
    assert_eq!(e.mob.as_ref().unwrap().anger, Some(key));
    assert!(g.dynamics.snapshot().valid());
}
#[test]
fn creeper_blast_uses_resistance_chain_tnt_containers_and_atomic_veto() {
    let (_d, mut g, _s) = setup();
    let id = mob(&mut g, 33, [8.5, 7.0, 8.5]);
    let e = g.dynamics.entities[&id].clone();
    put(&mut g, [8, 7, 8], 46, 0);
    put(&mut g, [8, 6, 8], 7, 0);
    put(&mut g, [9, 7, 8], 20, 0);
    assert!(g.mob_explosion(&e, 3.0));
    assert_eq!(g.world.resident_block([8, 6, 8]).unwrap().id, 7);
    assert_eq!(g.world.resident_block([8, 7, 8]).unwrap().id, 0);
    assert!(
        g.dynamics
            .entities
            .values()
            .any(|m| m.kind == 65 && (10..=30).contains(&m.delay))
    );
    assert_eq!(g.dynamics.entities[&id].health, 20); // a explosão não aplica dano duas vezes ao próprio emissor
    g.tick += 1;
    put(&mut g, [8, 7, 8], 54, 0);
    g.add_container([8, 7, 8], aetheris_storage::ContainerKind::Chest);
    g.container_at_mut([8, 7, 8]).unwrap().items[0] = inventory::stored(ItemStack {
        id: 264,
        count: 7,
        ..Default::default()
    });
    g.events
        .world_inventory
        .register(PluginId(995), 0, false, |e| {
            e.cancelled = true;
            Ok(())
        })
        .unwrap();
    assert!(!g.mob_explosion(&e, 3.0));
    assert_eq!(g.container_at([8, 7, 8]).unwrap().items[0].count, 7);
    assert_eq!(g.world.resident_block([8, 7, 8]).unwrap().id, 54);
    g.events.world_inventory.remove_owner(PluginId(995));
    g.tick += 1;
    assert!(g.mob_explosion(&e, 3.0));
    assert!(g.container_at([8, 7, 8]).is_none());
    assert_eq!(
        g.dynamics
            .entities
            .values()
            .filter(|i| i.kind == 0 && i.item.id == 264)
            .map(|i| i.item.count as usize)
            .sum::<usize>(),
        7
    );
}
#[test]
fn explosion_quota_missing_chunks_and_plugin_veto_never_consume_creeper() {
    let (_d, mut g, _s) = setup();
    let id = mob(&mut g, 33, [8.5, 4.0, 8.5]);
    let mut e = g.dynamics.entities[&id].clone();
    let c = ConnectionId(999);
    joined(&mut g, c);
    let at = position([9.0, 4.0, 8.5]);
    g.events
        .explosion
        .register(PluginId(996), 0, false, |e| {
            e.cancelled = true;
            Ok(())
        })
        .unwrap();
    for _ in 0..30 {
        g.creeper_direction(&mut e, Some((c, at, 1.0)));
    }
    assert_eq!(e.health, 20);
    assert_eq!(e.mob.as_ref().unwrap().fuse_ticks, 29);
    assert!(!g.mob_explosion(
        &StoredEntity {
            health_debt: 0,
            position: [1000.0, 4.0, 1000.0],
            ..e.clone()
        },
        3.0
    ));
}
#[test]
fn village_spawns_one_defender_for_ten_residents_and_does_not_spawn_unbounded_golems() {
    let (_d, mut g, _s) = setup();
    houses(&mut g, 21);
    let mut ids = Vec::new();
    for z in 0..10 {
        ids.push(villager(&mut g, [9.5, 4.0, z as f32 + 0.5]));
    }
    g.config.gameplay.mob_spawning = true;
    let mut e = g.dynamics.entities[&ids[0]].clone();
    e.age = 200;
    g.tick += 200;
    g.village_direction(&mut e);
    assert_eq!(
        g.dynamics
            .entities
            .values()
            .filter(|e| e.kind == 20)
            .count(),
        1
    );
    e.age += 200;
    g.tick += 200;
    g.village_direction(&mut e);
    assert_eq!(
        g.dynamics
            .entities
            .values()
            .filter(|e| e.kind == 20)
            .count(),
        1
    );
}
#[test]
fn zombie_targets_villagers_infects_only_after_accepted_fatal_damage_and_respects_walls() {
    let (_d, mut g, _s) = setup();
    let v = villager(&mut g, [5.5, 4.0, 5.5]);
    let z = mob(&mut g, 32, [6.5, 4.0, 5.5]);
    g.admin.difficulty.insert(g.active_realm.clone(), 3);
    g.dynamics.entities.get_mut(&v).unwrap().health = 3;
    let mut e = g.dynamics.entities[&z].clone();
    for y in 4..7 {
        put(&mut g, [6, y, 5], 1, 0);
    }
    assert!(g.village_raid(&mut e, None).is_some());
    assert_eq!(g.dynamics.entities[&v].kind, 15);
    for y in 4..7 {
        put(&mut g, [6, y, 5], 0, 0);
    }
    g.events
        .damage
        .register(PluginId(997), 0, false, |e| {
            e.cancelled = true;
            Ok(())
        })
        .unwrap();
    e.delay = 0;
    g.village_raid(&mut e, None);
    assert_eq!(g.dynamics.entities[&v].kind, 15);
    g.events.damage.remove_owner(PluginId(997));
    e.delay = 0;
    g.village_raid(&mut e, None);
    assert_eq!(g.dynamics.entities[&v].kind, 44);
    assert!(
        g.dynamics.entities[&v]
            .mob
            .as_ref()
            .is_some_and(|m| m.villager.is_some())
    );
    assert!(g.dynamics.snapshot().valid());
}
#[test]
fn ghast_blast_has_native_strength_and_finite_vetoable_ignition() {
    let (_d, mut g, _s) = setup();
    let id = g
        .new_entity(85, [8.5, 4.0, 8.5], [0.0; 3], ItemStack::default(), 0)
        .unwrap();
    let e = g.dynamics.entities[&id].clone();
    put(&mut g, [8, 4, 8], 20, 0);
    put(&mut g, [10, 4, 8], 49, 0);
    assert!(g.fireball_impact(&e, None, None));
    assert_eq!(g.world.resident_block([10, 4, 8]).unwrap().id, 49);
    // Força um piso estável para verificar que o veto de fogo alcança toda tentativa.
    for x in 7..=9 {
        for z in 7..=9 {
            put(&mut g, [x, 3, z], 1, 0);
            put(&mut g, [x, 4, z], 0, 0);
        }
    }
    g.events
        .agriculture
        .register(PluginId(998), 0, false, |e| {
            if e.cause == Cause::Fire {
                e.cancelled = true;
            }
            Ok(())
        })
        .unwrap();
    for _ in 0..16 {
        g.ghast_ignite([8.5, 4.0, 8.5]);
    }
    for x in 7..=9 {
        for z in 7..=9 {
            assert_eq!(g.world.resident_block([x, 4, z]).unwrap().id, 0);
        }
    }
    g.events.agriculture.remove_owner(PluginId(998));
    for _ in 0..32 {
        g.ghast_ignite([8.5, 4.0, 8.5]);
    }
    let fires = (7..=9)
        .flat_map(|x| (7..=9).map(move |z| [x, 4, z]))
        .filter(|p| g.world.resident_block(*p).unwrap().id == 51)
        .count();
    assert!((1..=9).contains(&fires));
}
#[test]
fn ecology_budget_rotates_after_exhaustion_and_does_not_starve_later_entities() {
    let (_d, mut g, _s) = setup();
    let ids: Vec<_> = (0..140).map(|_| mob(&mut g, 15, [5.5, 4.0, 5.5])).collect();
    let mut seen = BTreeSet::new();
    for _ in 0..4 {
        g.tick += 20;
        for id in &ids {
            if g.ecology_work(*id, 2) {
                seen.insert(*id);
            }
        }
    }
    assert_eq!(seen.len(), ids.len());
    assert!(g.dynamics.ecology_budget <= 128);
}
#[test]
fn villagers_harvest_replant_and_craft_bread_from_real_wheat_without_infinite_food() {
    let (_d, mut g, _s) = setup();
    let id = mob(&mut g, 15, [5.5, 4.0, 5.5]);
    let mut e = g.dynamics.entities[&id].clone();
    let wheat = g
        .spawn_item(
            ItemStack {
                id: 296,
                count: 3,
                ..Default::default()
            },
            position(e.position),
        )
        .unwrap();
    g.dynamics.entities.get_mut(&wheat).unwrap().delay = 0;
    e.age = 20;
    g.tick += 20;
    g.village_direction(&mut e);
    assert!(!g.dynamics.entities.contains_key(&wheat));
    assert_eq!(e.mob.as_ref().unwrap().villager.as_ref().unwrap().food, 4);
    put(&mut g, [6, 3, 5], 60, 7);
    put(&mut g, [6, 4, 5], 244, 3);
    e.age += 20;
    g.tick += 20;
    g.village_direction(&mut e);
    assert_eq!(
        g.world.resident_block([6, 4, 5]),
        Some(Block { id: 244, data: 0 })
    );
    assert_eq!(e.mob.as_ref().unwrap().villager.as_ref().unwrap().food, 6);
    e.age += 20;
    g.tick += 20;
    g.village_direction(&mut e);
    assert_eq!(e.mob.as_ref().unwrap().villager.as_ref().unwrap().food, 6);
    put(&mut g, [6, 4, 5], 141, 7);
    g.events
        .agriculture
        .register(PluginId(9991), 0, false, |e| {
            e.cancelled = true;
            Ok(())
        })
        .unwrap();
    e.age += 20;
    g.tick += 20;
    g.village_direction(&mut e);
    assert_eq!(g.world.resident_block([6, 4, 5]).unwrap().data, 7);
    assert_eq!(e.mob.as_ref().unwrap().villager.as_ref().unwrap().food, 6);
}
#[test]
fn wasm_additive_causes_veto_transfer_doors_and_full_mob_explosion_before_mutation() {
    let (_d, mut g, _s) = setup();
    let mut plugins = PluginManager::new().unwrap();
    let manifest =
        toml::from_str(include_str!("../../../../plugins/hello-world/plugin.toml")).unwrap();
    let wasm = r#"(module(import "aetheris" "subscribe_event"(func $s(param i32 i32)(result i32)))
      (import "aetheris" "event_read"(func $r(param i32 i32)(result i32)))(memory(export "memory")1)
      (func(export "on_load"))(func(export "on_enable")i32.const 8 i32.const 0 call $s drop)
      (func(export "on_disable"))(func(export "on_unload"))(func(export "on_error"))
      (func(export "on_event")(param i32 i64)(result i32)i32.const 0 i32.const 4096 call $r drop
       i32.const 0 i32.load8_u i32.const 20 i32.ge_u i32.const 0 i32.load8_u i32.const 25 i32.le_u i32.and))"#;
    plugins.install(manifest, wasm.as_bytes()).unwrap();
    g.install_plugins(plugins).unwrap();
    let id = mob(&mut g, 38, [5.5, 4.0, 5.5]);
    let mut e = g.dynamics.entities[&id].clone();
    put(&mut g, [7, 4, 5], 12, 0);
    assert!(!g.enderman_transfer(&mut e, [7, 4, 5]));
    assert_eq!(g.world.resident_block([7, 4, 5]).unwrap().id, 12);
    e.mob = Some(MobState {
        carried: Some([12, 0]),
        ..Default::default()
    });
    assert!(!g.enderman_transfer(&mut e, [7, 4, 6]));
    assert_eq!(e.mob.as_ref().unwrap().carried, Some([12, 0]));
    door(&mut g, [6, 4, 7], 64);
    let v = mob(&mut g, 15, [5.5, 4.0, 7.5]);
    let mut v = g.dynamics.entities[&v].clone();
    assert!(!g.navigate_door(&mut v, [6, 4, 7]));
    assert_eq!(g.world.resident_block([6, 4, 7]).unwrap().data, 0);
    let c = mob(&mut g, 33, [8.5, 4.0, 8.5]);
    let c = g.dynamics.entities[&c].clone();
    assert!(!g.mob_explosion(&c, 3.0));
    assert_eq!(g.world.resident_block([8, 3, 8]).unwrap().id, 2);
    assert!(g.dynamics.mob_doors.is_empty());
}
#[test]
fn mob_explosion_measures_cover_before_removing_blocks_and_damages_only_exposed_players() {
    let (_d, mut g, _s) = setup();
    let shielded = ConnectionId(9981);
    let exposed = ConnectionId(9982);
    joined(&mut g, shielded);
    joined(&mut g, exposed);
    for (id, at) in [(shielded, [10.5, 4.0, 8.5]), (exposed, [8.5, 4.0, 10.5])] {
        let p = g.players.get_mut(&id).unwrap();
        p.position = position(at);
        p.survival = true;
    }
    for z in 5..12 {
        for y in 3..9 {
            put(&mut g, [9, y, z], 1, 0);
        }
    }
    g.tick += 20; // o período de imunidade inicial já terminou
    let eid = mob(&mut g, 33, [8.5, 4.0, 8.5]);
    let e = g.dynamics.entities[&eid].clone();
    assert!(g.mob_explosion(&e, 3.0));
    assert_eq!(g.players[&shielded].vitals.health, 20);
    assert!(g.players[&exposed].vitals.health < 20);
    assert_eq!(g.dynamics.entities[&eid].health, 20);
}
#[test]
fn mob_blast_uses_blast_protection_instead_of_projectile_protection() {
    let (_d, mut g, _s) = setup();
    let id = ConnectionId(9983);
    joined(&mut g, id);
    g.tick += 20;
    let p = g.players.get_mut(&id).unwrap();
    p.survival = true;
    p.armor[0] = ItemStack {
        id: 310,
        count: 1,
        ..Default::default()
    };
    let cause = DamageCause::MobExplosion { attacker: 1 << 63 };
    let normal = g.prepare_damage(id, 20, cause).unwrap();
    g.players.get_mut(&id).unwrap().armor[0].enchantments[3] = 4;
    let protected = g.prepare_damage(id, 20, cause).unwrap();
    assert!(protected < normal);
    g.players.get_mut(&id).unwrap().armor[0].enchantments[3] = 0;
    g.players.get_mut(&id).unwrap().armor[0].enchantments[4] = 4;
    assert_eq!(g.prepare_damage(id, 20, cause), Some(normal));
}
#[test]
fn full_simulation_crosses_last_door_cell_and_birth_does_not_stall_inside_door_geometry() {
    let (_d, mut g, _s) = setup();
    houses(&mut g, 9);
    g.dynamics.time = 14000;
    let a = villager(&mut g, [13.5, 4.0, 0.5]);
    let b = villager(&mut g, [11.5, 4.0, 1.5]);
    for id in [a, b] {
        g.dynamics
            .entities
            .get_mut(&id)
            .unwrap()
            .mob
            .as_mut()
            .unwrap()
            .villager
            .as_mut()
            .unwrap()
            .courtship_ticks = 280;
    }
    for _ in 0..500 {
        g.tick += 1;
        g.tick_entities();
    }
    assert!(
        g.dynamics.entities[&a].position[0] < 12.0,
        "aldeão preso no último nó da porta: {:?}",
        g.dynamics.entities[&a].position
    );
    assert_eq!(
        g.dynamics
            .entities
            .values()
            .filter(|e| e.kind == 15)
            .count(),
        3
    );
    assert_eq!(
        g.dynamics
            .entities
            .values()
            .filter(|e| e.kind == 15 && is_baby(e))
            .count(),
        1
    );
}
