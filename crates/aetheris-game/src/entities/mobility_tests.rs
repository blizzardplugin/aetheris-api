//! Regressões de ocupação, autoridade, navegação e ciclos de ataques reais.
use super::*;
use crate::tests::{joined, setup};
use aetheris_plugin_api::PluginId;
use aetheris_storage::{CompanionState, MobState};
fn item(id: u16) -> ItemStack {
    ItemStack {
        id,
        count: 1,
        ..Default::default()
    }
}
fn actor(g: &mut Game) -> ConnectionId {
    let id = ConnectionId(2701);
    joined(g, id);
    let p = g.players.get_mut(&id).unwrap();
    p.survival = true;
    p.inventory = [ItemStack::default(); 36];
    p.position = Position {
        x: 1.5,
        y: 4.0,
        z: 1.5,
    };
    g.config.gameplay.mob_spawning = false;
    g.config.gameplay.daylight_cycle = false;
    id
}
fn spawn(g: &mut Game, kind: u8, at: [f32; 3]) -> u64 {
    let eid = g.spawn_mob(kind, position(at)).unwrap();
    g.sync_entities();
    eid
}
fn interact(g: &mut Game, id: ConnectionId, eid: u64) {
    g.now += Duration::from_millis(200);
    g.input(
        id,
        ClientPacket::Interact {
            action: 1,
            target: eid,
        },
    );
}
fn horse(g: &mut Game, id: ConnectionId) -> u64 {
    let eid = spawn(g, 23, [2.5, 4.0, 2.5]);
    let owner = inventory::key(g.players[&id].identity.as_ref().unwrap());
    g.dynamics.entities.get_mut(&eid).unwrap().mob = Some(MobState {
        companion: Some(CompanionState {
            owner,
            sitting: false,
            collar: 14,
            cat_type: 0,
        }),
        ..Default::default()
    });
    g.players.get_mut(&id).unwrap().inventory[0] = item(329);
    interact(g, id, eid);
    assert_eq!(
        g.dynamics.entities[&eid].mob.as_ref().unwrap().saddled,
        Some(true)
    );
    assert_eq!(g.players[&id].inventory[0], ItemStack::default());
    interact(g, id, eid);
    assert!(g.dynamics.rides.contains_key(&id));
    eid
}
fn input(g: &mut Game, id: ConnectionId, x: f32, z: f32, jump: bool) {
    g.riding_input(
        id,
        game::PlayerInput {
            motion_x: x,
            motion_y: z,
            jumping: jump,
            sneaking: false,
            reserved_flags: 0,
        },
    );
}
fn step(g: &mut Game, eid: u64) -> StoredEntity {
    g.tick += 1;
    let mut e = g.dynamics.entities[&eid].clone();
    e.age += 1;
    e.delay = e.delay.saturating_sub(1);
    e.hurt_ticks = e.hurt_ticks.saturating_sub(1);
    g.step_mob(&mut e);
    g.dynamics.entities.insert(eid, e.clone());
    e
}
#[test]
fn mounted_movement_is_server_owned_speed_limited_and_expires_without_input() {
    let (_dir, mut g, _side) = setup();
    let id = actor(&mut g);
    let eid = horse(&mut g, id);
    let before = g.players[&id].position;
    input(&mut g, id, 32.0, 32.0, false);
    let e = step(&mut g, eid);
    assert!((e.position[0] - 2.5).hypot(e.position[2] - 2.5) <= 0.221);
    assert!(g.players[&id].position.distance_squared(before) > 0.01);
    let expected = g.players[&id].position;
    g.move_player(
        id,
        Movement {
            entity: 0,
            position: Position {
                x: 100.0,
                y: 80.0,
                z: 100.0,
            },
            yaw: 0.0,
            body_yaw: 0.0,
            pitch: 0.0,
            mode: 0,
            on_ground: false,
        },
    );
    assert_eq!(g.players[&id].position, expected);
    g.tick += 11;
    let stopped = step(&mut g, eid).position;
    assert_eq!(step(&mut g, eid).position, stopped);
}
#[test]
fn saddling_and_mounting_veto_preserve_inventory_and_occupancy() {
    let (_dir, mut g, _side) = setup();
    let id = actor(&mut g);
    let eid = spawn(&mut g, 12, [2.5, 4.0, 2.5]);
    g.players.get_mut(&id).unwrap().inventory[0] = item(329);
    g.events
        .entity_interact
        .register(PluginId(701), 0, false, |e| {
            e.cancelled = true;
            Ok(())
        })
        .unwrap();
    interact(&mut g, id, eid);
    assert_eq!(g.players[&id].inventory[0], item(329));
    assert!(g.dynamics.entities[&eid].mob.is_none());
    assert!(g.dynamics.rides.is_empty());
    g.events.entity_interact.remove_owner(PluginId(701));
    interact(&mut g, id, eid);
    assert_eq!(
        g.dynamics.entities[&eid].mob.as_ref().unwrap().saddled,
        Some(true)
    );
    g.events
        .entity_interact
        .register(PluginId(702), 0, false, |e| {
            assert_eq!(e.interaction, AnimalInteraction::Mount);
            e.cancelled = true;
            Ok(())
        })
        .unwrap();
    interact(&mut g, id, eid);
    assert!(g.dynamics.rides.is_empty());
}
#[test]
fn ownership_and_single_seat_reject_another_rider_and_wrong_vehicle_inputs() {
    let (_dir, mut g, _side) = setup();
    let id = actor(&mut g);
    let eid = horse(&mut g, id);
    let other = ConnectionId(2702);
    joined(&mut g, other);
    let p = g.players.get_mut(&other).unwrap();
    p.position = Position {
        x: 1.5,
        y: 4.0,
        z: 1.5,
    };
    p.inventory = [ItemStack::default(); 36];
    p.identity.as_mut().unwrap().uuid = uuid::Uuid::from_u128(13);
    g.sync_entities();
    interact(&mut g, other, eid);
    assert_eq!(g.dynamics.rides.len(), 1);
    let at = g.dynamics.entities[&eid].position;
    g.riding_vehicle_input(other, eid, position([at[0] + 0.2, at[1], at[2]]), 0.0);
    assert_eq!(step(&mut g, eid).position, at);
    g.riding_vehicle_input(id, eid + 1, position([at[0] + 0.2, at[1], at[2]]), 0.0);
    assert_eq!(step(&mut g, eid).position, at);
}
#[test]
fn jump_has_ground_gate_and_holding_jump_cannot_fly() {
    let (_dir, mut g, _side) = setup();
    let id = actor(&mut g);
    let eid = horse(&mut g, id);
    input(&mut g, id, 0.0, 0.0, true);
    let first = step(&mut g, eid);
    assert!(first.position[1] > 4.3);
    let mut maximum = first.position[1];
    for _ in 0..60 {
        input(&mut g, id, 0.0, 0.0, true);
        let e = step(&mut g, eid);
        maximum = maximum.max(e.position[1]);
    }
    assert!(maximum < 7.0);
    assert!((g.dynamics.entities[&eid].position[1] - 4.0).abs() < 0.05);
}
#[test]
fn mounted_collision_and_move_event_veto_prevent_both_passenger_and_vehicle_motion() {
    let (_dir, mut g, _side) = setup();
    let id = actor(&mut g);
    let eid = horse(&mut g, id);
    for y in 4..8 {
        g.world
            .set_block(4, y, 2, Block { id: 1, data: 0 })
            .unwrap();
    }
    for _ in 0..20 {
        input(&mut g, id, 1.0, 0.0, false);
        step(&mut g, eid);
    }
    assert!(g.dynamics.entities[&eid].position[0] < 3.31);
    let before = g.dynamics.entities[&eid].position;
    let rider = g.players[&id].position;
    g.events
        .movement
        .register(PluginId(703), 0, false, |e| {
            e.cancelled = true;
            Ok(())
        })
        .unwrap();
    input(&mut g, id, 0.0, 1.0, false);
    assert_eq!(step(&mut g, eid).position, before);
    assert_eq!(g.players[&id].position, rider);
}
#[test]
fn leave_death_disconnect_entity_removal_and_teleport_release_the_seat() {
    for reason in 0..5 {
        let (_dir, mut g, _side) = setup();
        let id = actor(&mut g);
        let eid = horse(&mut g, id);
        match reason {
            0 => g.input(
                id,
                ClientPacket::Interact {
                    action: 3,
                    target: 0,
                },
            ),
            1 => g.commit_damage(id, 100.0),
            2 => g.cleanup(id),
            3 => g.remove_world_entity(eid),
            _ => {
                g.teleport(
                    id,
                    Position {
                        x: 1.5,
                        y: 4.0,
                        z: 1.5,
                    },
                )
                .unwrap();
            }
        }
        assert!(g.dynamics.rides.is_empty());
    }
}
#[test]
fn pig_requires_carrot_on_a_stick_and_saddle_drops_once_on_death() {
    let (_dir, mut g, _side) = setup();
    let id = actor(&mut g);
    let eid = spawn(&mut g, 12, [2.5, 4.0, 2.5]);
    g.players.get_mut(&id).unwrap().inventory[0] = item(329);
    interact(&mut g, id, eid);
    interact(&mut g, id, eid);
    assert!(g.dynamics.rides.contains_key(&id));
    input(&mut g, id, 0.0, 1.0, false);
    let before = g.dynamics.entities[&eid].position;
    assert_eq!(step(&mut g, eid).position, before);
    g.players.get_mut(&id).unwrap().inventory[0] = item(398);
    input(&mut g, id, 0.0, 1.0, false);
    assert!(step(&mut g, eid).position[2] > before[2]);
    let mut dead = g.dynamics.entities[&eid].clone();
    dead.health = 0;
    g.kill_mob(dead);
    assert!(g.dynamics.rides.is_empty());
    assert!(!g.dynamics.entities.contains_key(&eid));
    assert_eq!(
        g.dynamics
            .entities
            .values()
            .filter(|e| e.kind == 0 && e.item.id == 329)
            .count(),
        1
    );
}
#[test]
fn saddle_journal_persists_but_rider_and_input_do_not_survive_restart() {
    let (dir, mut g, _side) = setup();
    let id = actor(&mut g);
    let eid = horse(&mut g, id);
    g.shutdown().unwrap();
    drop(g);
    let store = ChunkStore::open(&dir.path().join("world"), 0).unwrap();
    let snapshot = store.load_simulation().unwrap();
    assert_eq!(
        &std::fs::read(dir.path().join("world/simulation.aesm")).unwrap()[..8],
        b"AESM0007"
    );
    let restored = Dynamics::load(snapshot).unwrap();
    assert!(restored.rides.is_empty());
    assert!(restored.paths.is_empty());
    assert_eq!(
        restored.entities[&eid].mob.as_ref().unwrap().saddled,
        Some(true)
    );
}
#[test]
fn ground_navigation_goes_around_a_wall_without_entering_unloaded_chunks() {
    let (_dir, mut g, _side) = setup();
    let id = actor(&mut g);
    g.players.get_mut(&id).unwrap().position = Position {
        x: 8.5,
        y: 4.0,
        z: 3.5,
    };
    for z in 1..7 {
        for y in 4..7 {
            g.world
                .set_block(4, y, z, Block { id: 1, data: 0 })
                .unwrap();
        }
    }
    let eid = spawn(&mut g, 32, [2.5, 4.0, 3.5]);
    let mut crossed = false;
    for _ in 0..400 {
        let e = step(&mut g, eid);
        assert!(g.entity_free(e.position, 0.6, 1.8));
        if e.position[0] > 5.0 {
            crossed = true;
            break;
        }
    }
    assert!(
        crossed,
        "mobs precisam contornar em vez de perseguir através da parede"
    );
    assert!(!g.world.contains(ChunkPos { x: -1, z: 0 }));
}
#[test]
fn navigation_avoids_lava_missing_chunks_and_exhaustion_is_bounded() {
    let (_dir, mut g, _side) = setup();
    actor(&mut g);
    let eid = spawn(&mut g, 32, [14.5, 4.0, 2.5]);
    let e = g.dynamics.entities[&eid].clone();
    for z in 0..16 {
        g.world
            .set_block(15, 3, z, Block { id: 10, data: 0 })
            .unwrap();
    }
    g.tick += 1;
    for _ in 0..64 {
        g.navigate_mob(&mut e.clone(), [10.0, 0.0]);
    }
    assert!(g.dynamics.navigation_budget <= 2048);
    assert!(g.dynamics.paths.len() <= MAX_ENTITIES);
    if let Some(path) = g.dynamics.paths.get(&eid) {
        assert!(path.points.iter().all(|p| p[0] < 15));
        assert!(path.points.len() <= 128);
    }
    assert!(!g.world.contains(ChunkPos { x: 1, z: 0 }));
}
#[test]
fn new_obstacles_invalidate_cached_path_before_motion() {
    let (_dir, mut g, _side) = setup();
    actor(&mut g);
    let eid = spawn(&mut g, 32, [2.5, 4.0, 2.5]);
    let e = g.dynamics.entities[&eid].clone();
    g.tick += 1;
    g.navigate_mob(&mut e.clone(), [5.0, 0.0]);
    let next = *g.dynamics.paths[&eid].points.front().unwrap();
    g.world
        .set_block(next[0], next[1] as u8, next[2], Block { id: 1, data: 0 })
        .unwrap();
    assert_eq!(g.navigate_mob(&mut e.clone(), [5.0, 0.0]).0, [0.0; 2]);
    assert!(!g.dynamics.paths.contains_key(&eid));
}
#[test]
fn ghast_charge_and_blaze_burst_obey_cooldowns_and_line_of_sight() {
    for (kind, shots) in [(41, 1), (43, 3)] {
        let (_dir, mut g, _side) = setup();
        let id = actor(&mut g);
        g.players.get_mut(&id).unwrap().position = Position {
            x: 9.5,
            y: 4.0,
            z: 3.5,
        };
        let eid = spawn(&mut g, kind, [3.5, 4.0, 3.5]);
        let mut e = g.dynamics.entities[&eid].clone();
        let target = Some((id, g.players[&id].position, 6.0));
        assert!(g.ranged_attack(&mut e, target));
        assert!(e.delay > 0);
        assert_eq!(g.dynamics.entities.len(), 1);
        for _ in 0..if kind == 41 { 20 } else { 72 } {
            e.delay = e.delay.saturating_sub(1);
            g.ranged_attack(&mut e, target);
        }
        assert_eq!(
            g.dynamics
                .entities
                .values()
                .filter(|p| matches!(p.kind, 85 | 94))
                .count(),
            shots
        );
        assert_eq!(e.mob.as_ref().unwrap().attack.unwrap().phase, 0);
        assert!(e.delay >= 40);
        let previous = e.delay;
        e.delay = 0;
        g.ranged_attack(&mut e, None);
        assert_eq!(e.mob.as_ref().unwrap().attack.unwrap().phase, 0);
        e.delay = previous;
    }
}
#[test]
fn witch_drinks_before_attack_and_chooses_damage_after_poison() {
    let (_dir, mut g, _side) = setup();
    let id = actor(&mut g);
    let eid = spawn(&mut g, 45, [4.5, 4.0, 2.5]);
    let mut e = g.dynamics.entities[&eid].clone();
    e.health = 10;
    e.fire_ticks = 100;
    g.ranged_attack(&mut e, None);
    assert_eq!(e.mob.as_ref().unwrap().attack.unwrap().drink, 12);
    for _ in 0..32 {
        e.delay = e.delay.saturating_sub(1);
        g.ranged_attack(&mut e, None);
    }
    assert!(e.effects.iter().any(|v| v.id == 12));
    assert_eq!(e.health, 10);
    e.fire_ticks = 0;
    e.delay = 0;
    g.ranged_attack(&mut e, None);
    for _ in 0..32 {
        e.delay = e.delay.saturating_sub(1);
        g.ranged_attack(&mut e, None);
    }
    assert_eq!(e.health, 14);
    e.health = 26;
    e.delay = 0;
    e.mob.as_mut().unwrap().attack = None;
    g.players
        .get_mut(&id)
        .unwrap()
        .effects
        .push(aetheris_storage::StoredEffect {
            id: 19,
            ticks: 100,
            amplifier: 0,
        });
    g.step_mob(&mut e);
    assert!(
        g.dynamics
            .entities
            .values()
            .any(|p| p.kind == 86 && p.item.data == 23)
    );
}
#[test]
fn fireball_damage_fire_immunity_veto_and_reflection_are_authoritative() {
    let (_dir, mut g, _side) = setup();
    let id = actor(&mut g);
    let eid = g
        .new_entity(
            85,
            [2.5, 5.0, 1.5],
            [-0.5, 0.0, 0.0],
            ItemStack::default(),
            1 << 63,
        )
        .unwrap();
    g.sync_entities();
    assert!(g.deflect_fireball(id, eid));
    assert_eq!(g.dynamics.entities[&eid].owner, id.0);
    assert!(g.dynamics.entities[&eid].owner_key.is_some());
    let fire = g
        .new_entity(94, [1.5, 4.5, 1.5], [0.0; 3], ItemStack::default(), 1 << 63)
        .unwrap();
    let e = g.dynamics.entities[&fire].clone();
    g.events
        .damage
        .register(PluginId(704), 0, false, |e| {
            e.cancelled = true;
            Ok(())
        })
        .unwrap();
    g.fireball_impact(&e, Some(id), None);
    assert_eq!(g.players[&id].vitals.health, 20);
    assert_eq!(g.players[&id].fire_ticks, 0);
    g.events.damage.remove_owner(PluginId(704));
    g.tick += 20;
    g.fireball_impact(&e, Some(id), None);
    assert!(g.players[&id].vitals.health < 20);
    assert_eq!(g.players[&id].fire_ticks, 100);
    let blaze = spawn(&mut g, 43, [5.5, 4.0, 2.5]);
    g.fireball_impact(&e, None, Some(blaze));
    assert_eq!(g.dynamics.entities[&blaze].health, 20);
}
#[test]
fn reflected_fireball_respects_pvp_policy_and_can_hurt_a_ghast() {
    let (_dir, mut g, _side) = setup();
    let id = actor(&mut g);
    let other = ConnectionId(2702);
    joined(&mut g, other);
    g.players.get_mut(&other).unwrap().survival = true;
    g.config.gameplay.pvp = false;
    let fire = g
        .new_entity(85, [2.0, 4.0, 1.5], [0.0; 3], ItemStack::default(), id.0)
        .unwrap();
    let e = g.dynamics.entities[&fire].clone();
    g.mob_explosion(&e, 1.0);
    assert_eq!(g.players[&other].vitals.health, 20);
    let ghast = spawn(&mut g, 41, [3.5, 4.0, 3.5]);
    let mut reflected = e;
    reflected.position = [3.5, 4.0, 3.5];
    g.mob_explosion(&reflected, 1.0);
    assert_eq!(g.dynamics.entities[&ghast].health, 0);
}
#[test]
fn projectile_quota_is_shared_by_players_and_mob_attackers() {
    let (_dir, mut g, _side) = setup();
    actor(&mut g);
    for _ in 0..64 {
        assert!(
            g.new_entity(94, [3.5, 5.0, 3.5], [0.0; 3], ItemStack::default(), 0)
                .is_some()
        );
    }
    assert!(
        g.new_entity(85, [3.5, 5.0, 3.5], [0.0; 3], ItemStack::default(), 0)
            .is_none()
    );
    assert!(g.spawn_mob(11, position([2.5, 4.0, 2.5])).is_some());
}

#[test]
fn enderman_gaze_and_projectile_evasion_require_a_real_visible_player_and_safe_ground() {
    let (_dir, mut g, _side) = setup();
    let id = actor(&mut g);
    let eid = spawn(&mut g, 38, [1.5, 4.0, 5.5]);
    let pitch = -(0.88f32 / 4.0).atan().to_degrees();
    g.players.get_mut(&id).unwrap().rotation = [0.0, 0.0, pitch];
    let mut e = g.dynamics.entities[&eid].clone();
    g.tick_species(&mut e);
    assert!(e.mob.as_ref().is_some_and(|m| m.anger_ticks == 1200));
    g.players.get_mut(&id).unwrap().armor[0] = item(86);
    e.mob = None;
    g.tick_species(&mut e);
    assert!(e.mob.is_none());
    let old = e.position;
    assert!(g.enderman_evade(&mut e));
    assert_ne!(old, e.position);
    assert!(g.entity_free(e.position, 0.6, 2.9));
    let arrow = g
        .new_entity(
            80,
            [e.position[0] - 0.4, e.position[1] + 1.0, e.position[2]],
            [0.5, 0.0, 0.0],
            item(262),
            id.0,
        )
        .unwrap();
    g.dynamics.entities.insert(eid, e.clone());
    let mut projectile = g.dynamics.entities[&arrow].clone();
    projectile.health = 4;
    assert!(!g.step_projectile(&mut projectile));
    assert_eq!(g.dynamics.entities[&eid].health, e.health);
    assert_ne!(g.dynamics.entities[&eid].position, e.position);
}
#[test]
fn aquatic_paths_and_flying_steering_never_require_loading_a_neighbor() {
    let (_dir, mut g, _side) = setup();
    actor(&mut g);
    for x in 2..7 {
        for z in 2..7 {
            for y in 4..7 {
                g.world
                    .set_block(x, y, z, Block { id: 9, data: 0 })
                    .unwrap();
            }
        }
    }
    let squid = spawn(&mut g, 17, [3.5, 4.0, 3.5]);
    let e = g.dynamics.entities[&squid].clone();
    g.tick += 1;
    let (v, _) = g.navigate_mob(&mut e.clone(), [2.0, 0.0]);
    assert!(v[0] > 0.0);
    assert!(g.dynamics.paths[&squid].points.iter().all(|c| {
        g.world
            .resident_block(*c)
            .is_some_and(|b| matches!(b.id, 8 | 9))
    }));
    let bat = spawn(&mut g, 19, [9.5, 5.0, 3.5]);
    let e = g.dynamics.entities[&bat].clone();
    for z in 2..6 {
        for y in 4..8 {
            g.world
                .set_block(10, y, z, Block { id: 1, data: 0 })
                .unwrap();
        }
    }
    let (v, dy) = g.navigate_flying(&e, [5.0, 0.0], None);
    assert!(dy.is_finite());
    assert!(v[0] < 0.9 || v[1].abs() > 0.1);
    assert!(!g.world.contains(ChunkPos { x: 1, z: 0 }));
}
#[test]
fn navigation_has_a_shared_tick_budget_not_a_budget_per_mob() {
    let (_dir, mut g, _side) = setup();
    actor(&mut g);
    for z in 0..16 {
        for y in 4..8 {
            g.world
                .set_block(8, y, z, Block { id: 1, data: 0 })
                .unwrap();
        }
    }
    let mut mobs = Vec::new();
    for _ in 0..32 {
        let id = spawn(&mut g, 32, [6.5, 4.0, 6.5]);
        mobs.push(g.dynamics.entities[&id].clone());
    }
    g.tick += 1;
    for e in &mut mobs {
        g.navigate_mob(e, [6.0, 0.0]);
    }
    assert_eq!(g.dynamics.navigation_budget, 0);
    assert!(g.dynamics.paths.len() <= 32);
    let before = g.dynamics.paths.len();
    let e = mobs.last_mut().unwrap();
    g.navigate_mob(e, [6.0, 0.0]);
    assert_eq!(g.dynamics.paths.len(), before);
}
#[test]
fn mob_attack_phase_and_unfinished_drink_survive_joint_persistence() {
    let (dir, mut g, _side) = setup();
    actor(&mut g);
    let eid = spawn(&mut g, 43, [3.5, 4.0, 3.5]);
    let e = g.dynamics.entities.get_mut(&eid).unwrap();
    e.delay = 6;
    e.mob = Some(MobState {
        attack: Some(aetheris_storage::MobAttackState { phase: 2, drink: 0 }),
        ..Default::default()
    });
    let witch = spawn(&mut g, 45, [6.5, 4.0, 3.5]);
    let e = g.dynamics.entities.get_mut(&witch).unwrap();
    e.delay = 17;
    e.mob = Some(MobState {
        attack: Some(aetheris_storage::MobAttackState {
            phase: 0,
            drink: 21,
        }),
        ..Default::default()
    });
    g.dynamics.dirty = true;
    g.shutdown().unwrap();
    drop(g);
    let store = ChunkStore::open(&dir.path().join("world"), 0).unwrap();
    let snapshot = store.load_simulation().unwrap();
    let e = snapshot.entities.iter().find(|e| e.id == eid).unwrap();
    assert_eq!(e.delay, 6);
    assert_eq!(e.mob.as_ref().unwrap().attack.unwrap().phase, 2);
    let e = snapshot.entities.iter().find(|e| e.id == witch).unwrap();
    assert_eq!(e.delay, 17);
    assert_eq!(e.mob.as_ref().unwrap().attack.unwrap().drink, 21);
}

#[test]
fn ballistic_aim_matches_discrete_projectile_drag_and_gravity() {
    for (speed, gravity, end) in [(0.8, 0.05, [10.0, 5.0, 2.5]), (0.55, 0.03, [8.0, 4.8, 3.5])] {
        let start = [2.5, 5.4, 2.5];
        let mut p = start;
        let mut v = ranged::ballistic(start, end, speed, gravity).unwrap();
        let mut closest = f32::INFINITY;
        assert!(v.iter().map(|v| v * v).sum::<f32>() <= speed * speed);
        for _ in 0..80 {
            for i in 0..3 {
                p[i] += v[i];
                v[i] *= 0.99;
            }
            v[1] -= gravity;
            closest = closest.min(distance(p, end));
        }
        assert!(
            closest < 0.02,
            "a trajetória precisa alcançar o alvo, erro={closest}"
        );
    }
    assert!(ranged::ballistic([0.0; 3], [100.0, 50.0, 0.0], 0.55, 0.03).is_none());
}
#[test]
fn tame_attempt_while_mounted_can_be_vetoed_without_changing_temper_or_owner() {
    let (_dir, mut g, _side) = setup();
    let id = actor(&mut g);
    let eid = spawn(&mut g, 23, [2.5, 4.0, 2.5]);
    g.events
        .entity_interact
        .register(PluginId(705), 0, false, |e| {
            if e.interaction == AnimalInteraction::Tame {
                e.cancelled = true;
            }
            Ok(())
        })
        .unwrap();
    interact(&mut g, id, eid);
    assert!(g.dynamics.rides.contains_key(&id));
    for _ in 0..45 {
        step(&mut g, eid);
    }
    assert!(g.dynamics.entities[&eid].mob.is_none());
    g.events.entity_interact.remove_owner(PluginId(705));
    for _ in 0..40 {
        step(&mut g, eid);
    }
    assert!(g.dynamics.rides.is_empty());
    assert_eq!(g.dynamics.entities[&eid].mob.as_ref().unwrap().temper, 5);
}
