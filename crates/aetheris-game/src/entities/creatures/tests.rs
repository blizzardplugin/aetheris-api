use super::*;
use crate::tests::{joined, setup};
use aetheris_plugin_api::PluginId;
use aetheris_storage::FleeceState;
fn stack(id: u16, count: u8, data: u16) -> ItemStack {
    ItemStack {
        id,
        count,
        data,
        ..Default::default()
    }
}
fn actor(game: &mut Game) -> ConnectionId {
    let id = ConnectionId(1701);
    joined(game, id);
    let p = game.players.get_mut(&id).unwrap();
    p.survival = true;
    p.inventory = [ItemStack::default(); 36];
    game.config.gameplay.mob_spawning = false;
    id
}
fn spawn(game: &mut Game, kind: u8, x: f32) -> u64 {
    let eid = game
        .spawn_mob(
            kind,
            Position {
                x,
                y: 4.0,
                z: if matches!(kind, 20 | 23..=25 | 35) {
                    1.5
                } else {
                    0.5
                },
            },
        )
        .unwrap();
    game.sync_entities();
    eid
}
fn interact(game: &mut Game, id: ConnectionId, eid: u64) {
    game.now += Duration::from_millis(150);
    game.input(
        id,
        ClientPacket::Interact {
            action: 1,
            target: eid,
        },
    );
}
fn tame(game: &mut Game, id: ConnectionId, eid: u64, item: u16) {
    game.players.get_mut(&id).unwrap().inventory[0] = stack(item, 64, 0);
    for _ in 0..64 {
        interact(game, id, eid);
        if game.dynamics.entities[&eid]
            .mob
            .as_ref()
            .is_some_and(|s| s.companion.is_some())
        {
            return;
        }
    }
    panic!("domesticação não produziu resultado no limite de teste");
}
#[test]
fn taming_wolves_cats_and_horses_persists_owner_not_connection_id() {
    for (kind, food) in [(14, 352), (22, 349), (23, 0), (24, 0), (25, 0)] {
        let (dir, mut g, _side) = setup();
        let id = actor(&mut g);
        let eid = spawn(&mut g, kind, 1.5);
        if food == 0 {
            for _ in 0..64 {
                interact(&mut g, id, eid);
                for _ in 0..40 {
                    g.tick += 1;
                    g.tick_entities();
                }
                if g.dynamics.entities[&eid]
                    .mob
                    .as_ref()
                    .is_some_and(|s| s.companion.is_some())
                {
                    break;
                }
            }
        } else {
            tame(&mut g, id, eid, food);
        }
        let e = g.dynamics.entities[&eid].clone();
        let c = e.mob.as_ref().unwrap().companion.unwrap();
        assert_eq!(
            c.owner,
            inventory::key(g.players[&id].identity.as_ref().unwrap())
        );
        assert_eq!(
            maximum_health(&e),
            if kind == 14 {
                20
            } else {
                mobs::definition(kind).unwrap().health
            }
        );
        let inv = g.players[&id].inventory;
        g.shutdown().unwrap();
        drop(g);
        let store = ChunkStore::open(&dir.path().join("world"), 0).unwrap();
        let saved = store.load_simulation().unwrap();
        assert_eq!(saved.entities, vec![e]);
        assert_eq!(
            store.load_inventory(c.owner).unwrap().unwrap().slots[0],
            inventory::stored(inv[0])
        );
        assert_eq!(
            &std::fs::read(dir.path().join("world/simulation.aesm")).unwrap()[..8],
            b"AESM0007"
        );
    }
}
#[test]
fn owner_commands_healing_and_collar_cannot_be_taken_over_by_reused_connection() {
    let (_dir, mut g, _side) = setup();
    let id = actor(&mut g);
    let eid = spawn(&mut g, 14, 1.5);
    tame(&mut g, id, eid, 352);
    g.players.get_mut(&id).unwrap().inventory[0] = ItemStack::default();
    interact(&mut g, id, eid);
    assert!(
        g.dynamics.entities[&eid]
            .mob
            .as_ref()
            .unwrap()
            .companion
            .unwrap()
            .sitting
    );
    let before = g.dynamics.entities[&eid].clone();
    g.players
        .get_mut(&id)
        .unwrap()
        .identity
        .as_mut()
        .unwrap()
        .uuid = uuid::Uuid::from_u128(42);
    interact(&mut g, id, eid);
    assert_eq!(g.dynamics.entities[&eid], before);
    g.players
        .get_mut(&id)
        .unwrap()
        .identity
        .as_mut()
        .unwrap()
        .uuid = uuid::Uuid::parse_str("00112233-4455-4677-8899-aabbccddeeff").unwrap();
    g.dynamics.entities.get_mut(&eid).unwrap().health = 12;
    g.players.get_mut(&id).unwrap().inventory[0] = stack(363, 2, 0);
    interact(&mut g, id, eid);
    assert_eq!(g.dynamics.entities[&eid].health, 16);
    assert_eq!(g.players[&id].inventory[0].count, 1);
    g.players.get_mut(&id).unwrap().inventory[0] = stack(351, 2, 4);
    interact(&mut g, id, eid);
    assert_eq!(
        g.dynamics.entities[&eid]
            .mob
            .as_ref()
            .unwrap()
            .companion
            .unwrap()
            .collar,
        11
    );
    assert_eq!(g.players[&id].inventory[0].count, 1);
    interact(&mut g, id, eid);
    assert_eq!(g.players[&id].inventory[0].count, 1);
    g.shutdown().unwrap();
}
#[test]
fn companions_wait_for_owner_and_do_not_walk_or_jump_when_sitting() {
    let (_dir, mut g, _side) = setup();
    let id = actor(&mut g);
    let eid = spawn(&mut g, 14, 3.5);
    tame(&mut g, id, eid, 352);
    let mut e = g.dynamics.entities[&eid].clone();
    assert!(g.companion_direction(&e).unwrap()[0] < 0.0);
    e.mob.as_mut().unwrap().companion.as_mut().unwrap().sitting = true;
    let x = e.position[0];
    g.step_mob(&mut e);
    assert_eq!(e.position[0], x);
    assert!(e.motion[1] <= 0.0);
    e.mob.as_mut().unwrap().companion.as_mut().unwrap().sitting = false;
    g.players.remove(&id);
    assert_eq!(g.companion_direction(&e), Some([0.0; 2]));
    g.shutdown().unwrap();
}
#[test]
fn native_and_inventory_veto_preserve_bones_wool_tool_and_tame_attempts() {
    for native in [true, false] {
        let (_dir, mut g, _side) = setup();
        let id = actor(&mut g);
        let wolf = spawn(&mut g, 14, 1.5);
        let sheep = spawn(&mut g, 13, 2.5);
        if native {
            g.events
                .entity_interact
                .register(PluginId(707), 0, false, |e| {
                    e.cancelled = true;
                    Ok(())
                })
                .unwrap();
        } else {
            g.events
                .inventory
                .register(PluginId(707), 0, false, |e| {
                    e.cancelled = true;
                    Ok(())
                })
                .unwrap();
        }
        g.players.get_mut(&id).unwrap().inventory[0] = stack(352, 4, 0);
        interact(&mut g, id, wolf);
        assert!(g.dynamics.entities[&wolf].mob.is_none());
        assert_eq!(g.players[&id].inventory[0], stack(352, 4, 0));
        g.players.get_mut(&id).unwrap().inventory[0] = stack(359, 1, 0);
        interact(&mut g, id, sheep);
        assert!(g.dynamics.entities[&sheep].mob.is_none());
        assert_eq!(g.dynamics.entities.len(), 2);
        assert_eq!(g.players[&id].inventory[0], stack(359, 1, 0));
        g.shutdown().unwrap();
    }
}
#[test]
fn dye_and_shears_produce_one_colored_drop_and_repeat_tosa_does_not_duplicate() {
    let (_dir, mut g, _side) = setup();
    let id = actor(&mut g);
    let eid = spawn(&mut g, 13, 1.5);
    g.players.get_mut(&id).unwrap().inventory[0] = stack(351, 2, 4);
    interact(&mut g, id, eid);
    assert_eq!(
        g.dynamics.entities[&eid]
            .mob
            .as_ref()
            .unwrap()
            .fleece
            .unwrap()
            .color,
        11
    );
    g.players.get_mut(&id).unwrap().inventory[0] = stack(359, 1, 0);
    interact(&mut g, id, eid);
    assert_eq!(g.players[&id].inventory[0], stack(359, 1, 1));
    let drops: Vec<_> = g
        .dynamics
        .entities
        .values()
        .filter(|e| e.kind == 0)
        .collect();
    assert_eq!(drops.len(), 1);
    assert_eq!(drops[0].item.data, 11);
    assert!((1..=3).contains(&drops[0].item.count));
    interact(&mut g, id, eid);
    assert_eq!(g.dynamics.entities.len(), 2);
    assert_eq!(g.players[&id].inventory[0].data, 1);
    let mut e = g.dynamics.entities[&eid].clone();
    e.health = 0;
    g.kill_mob(e);
    assert_eq!(
        g.dynamics
            .entities
            .values()
            .filter(|e| e.kind == 0 && e.item.id == 35)
            .count(),
        1
    );
    g.shutdown().unwrap();
}
#[test]
fn full_entity_quota_refuses_shearing_before_durability_or_fleece_changes() {
    let (_dir, mut g, _side) = setup();
    let id = actor(&mut g);
    let eid = spawn(&mut g, 13, 1.5);
    while g.dynamics.entities.len() < MAX_ENTITIES {
        g.new_entity(0, [5.5, 4.0, 0.5], [0.0; 3], stack(264, 1, 0), 0)
            .unwrap();
    }
    g.players.get_mut(&id).unwrap().inventory[0] = stack(359, 1, 0);
    interact(&mut g, id, eid);
    assert!(g.dynamics.entities[&eid].mob.is_none());
    assert_eq!(g.players[&id].inventory[0].data, 0);
    g.shutdown().unwrap();
}
#[test]
fn mushroom_shearing_converts_to_cow_once_and_babies_cannot_be_sheared() {
    let (_dir, mut g, _side) = setup();
    let id = actor(&mut g);
    let eid = spawn(&mut g, 16, 1.5);
    g.players.get_mut(&id).unwrap().inventory[0] = stack(359, 1, 0);
    g.dynamics.entities.get_mut(&eid).unwrap().animal = Some(aetheris_storage::AnimalState {
        growth_ticks: 100,
        ..Default::default()
    });
    interact(&mut g, id, eid);
    assert_eq!(g.dynamics.entities[&eid].kind, 16);
    assert_eq!(g.players[&id].inventory[0].data, 0);
    g.dynamics.entities.get_mut(&eid).unwrap().animal = None;
    interact(&mut g, id, eid);
    assert_eq!(g.dynamics.entities[&eid].kind, 11);
    let drop = g.dynamics.entities.values().find(|e| e.kind == 0).unwrap();
    assert_eq!(drop.item, inventory::stored(stack(40, 5, 0)));
    interact(&mut g, id, eid);
    assert_eq!(g.dynamics.entities.len(), 2);
    assert_eq!(g.players[&id].inventory[0].data, 1);
    g.shutdown().unwrap();
}
#[test]
fn grazing_veto_preserves_grass_and_sheared_state_then_regrows_once() {
    let (_dir, mut g, _side) = setup();
    actor(&mut g);
    let eid = spawn(&mut g, 13, 1.5);
    let mut e = g.dynamics.entities[&eid].clone();
    e.age = 200;
    e.mob = Some(MobState {
        fleece: Some(FleeceState {
            color: 7,
            sheared: true,
        }),
        ..Default::default()
    });
    g.events
        .agriculture
        .register(PluginId(708), 0, false, |e| {
            e.cancelled = true;
            Ok(())
        })
        .unwrap();
    g.tick_species(&mut e);
    assert!(e.mob.as_ref().unwrap().fleece.unwrap().sheared);
    assert_eq!(g.world.block(1, 3, 0).unwrap().id, 2);
    g.events.agriculture.remove_owner(PluginId(708));
    g.tick_species(&mut e);
    assert!(!e.mob.as_ref().unwrap().fleece.unwrap().sheared);
    assert_eq!(g.world.block(1, 3, 0).unwrap().id, 3);
    g.shutdown().unwrap();
}
#[test]
fn unseen_far_and_solid_wall_targets_cannot_be_tamed() {
    let (_dir, mut g, _side) = setup();
    let id = actor(&mut g);
    let eid = spawn(&mut g, 14, 3.5);
    g.players.get_mut(&id).unwrap().inventory[0] = stack(352, 4, 0);
    g.players.get_mut(&id).unwrap().seen_entities.clear();
    interact(&mut g, id, eid);
    assert!(g.dynamics.entities[&eid].mob.is_none());
    g.sync_entities();
    for y in 4..7 {
        g.world
            .set_block(2, y, 0, Block { id: 1, data: 0 })
            .unwrap();
    }
    interact(&mut g, id, eid);
    assert!(g.dynamics.entities[&eid].mob.is_none());
    assert_eq!(g.players[&id].inventory[0].count, 4);
    g.shutdown().unwrap();
}
#[test]
fn loaded_ticks_advance_fuse_and_anger_but_unloaded_ticks_do_not() {
    let (_dir, mut g, _side) = setup();
    let id = actor(&mut g);
    let eid = spawn(&mut g, 14, 1.5);
    let key = inventory::key(g.players[&id].identity.as_ref().unwrap());
    let e = g.dynamics.entities.get_mut(&eid).unwrap();
    e.position[0] = 100.5;
    e.mob = Some(MobState {
        anger: Some(key),
        anger_ticks: 3,
        ..Default::default()
    });
    let before = e.clone();
    g.tick_entities();
    assert_eq!(g.dynamics.entities[&eid], before);
    let mut e = before;
    e.position[0] = 1.5;
    assert_eq!(g.neutral_target(&e), Some(id));
    for _ in 0..3 {
        g.tick_species(&mut e);
    }
    assert_eq!(g.neutral_target(&e), None);
    assert!(e.mob.as_ref().unwrap().anger.is_none());
    g.shutdown().unwrap();
}
#[test]
fn creeper_has_real_fuse_cats_reset_it_and_explosion_has_no_gunpowder_loot() {
    let (_dir, mut g, _side) = setup();
    for x in -1..=1 {
        for z in -1..=1 {
            let pos = ChunkPos { x, z };
            if !g.world.contains(pos) {
                g.world
                    .insert(aetheris_world::Chunk::flat(pos), &[])
                    .unwrap();
            }
        }
    }
    let id = actor(&mut g);
    let eid = spawn(&mut g, 33, 1.5);
    let mut e = g.dynamics.entities[&eid].clone();
    let at = g.players[&id].position;
    for _ in 0..29 {
        g.creeper_direction(&mut e, Some((id, at, 1.0)));
    }
    assert_eq!(e.health, 20);
    let cat = spawn(&mut g, 22, 2.5);
    g.creeper_direction(&mut e, Some((id, at, 1.0)));
    assert_eq!(e.mob.as_ref().unwrap().fuse_ticks, 0);
    g.remove_world_entity(cat);
    for _ in 0..30 {
        g.creeper_direction(&mut e, Some((id, at, 1.0)));
    }
    assert_eq!(e.health, 0);
    g.kill_mob(e);
    assert!(
        g.dynamics
            .entities
            .values()
            .all(|e| e.kind != 69 && !(e.kind == 0 && e.item.id == 289))
    );
    g.shutdown().unwrap();
}
#[test]
fn cancelled_cave_spider_attack_cannot_poison_player() {
    let (_dir, mut g, _side) = setup();
    let id = actor(&mut g);
    let eid = spawn(&mut g, 40, 1.5);
    g.tick = 100;
    g.events
        .damage
        .register(PluginId(709), 0, false, |e| {
            e.cancelled = true;
            Ok(())
        })
        .unwrap();
    let mut e = g.dynamics.entities[&eid].clone();
    g.step_mob(&mut e);
    assert_eq!(g.players[&id].vitals.health, 20);
    assert!(g.players[&id].effects.is_empty());
    g.shutdown().unwrap();
}
#[test]
fn neutral_species_do_not_attack_until_actual_aggression() {
    for kind in [14, 20, 36, 38] {
        let (_dir, mut g, _side) = setup();
        let id = actor(&mut g);
        let eid = spawn(&mut g, kind, 1.5);
        g.tick = 100;
        let mut e = g.dynamics.entities[&eid].clone();
        g.step_mob(&mut e);
        assert_eq!(g.players[&id].vitals.health, 20);
        g.now += Duration::from_secs(1);
        g.attack_mob(id, eid);
        assert_eq!(g.neutral_target(&g.dynamics.entities[&eid]), Some(id));
        g.shutdown().unwrap();
    }
}
#[test]
fn snowball_damage_is_only_applied_to_blazes() {
    // A confirmação de colisão segue o mesmo evento de dano do projétil; dano zero não tira vida.
    let (_dir, mut g, _side) = setup();
    actor(&mut g);
    let eid = spawn(&mut g, 43, 3.5);
    let snow = g
        .new_entity(81, [3.5, 4.8, 0.5], [0.0; 3], ItemStack::default(), 1 << 63)
        .unwrap();
    let mut projectile = g.dynamics.entities[&snow].clone();
    assert!(!g.step_projectile(&mut projectile));
    assert_eq!(g.dynamics.entities[&eid].health, 17);
    g.shutdown().unwrap();
}

#[test]
fn tamed_parents_produce_owned_baby_and_sheep_inherit_a_parent_color() {
    for (kind, food) in [(14, 363), (22, 349), (23, 396), (13, 296)] {
        let (_dir, mut g, _side) = setup();
        let id = actor(&mut g);
        let a = spawn(&mut g, kind, 1.5);
        let b = spawn(&mut g, kind, 2.5);
        let key = inventory::key(g.players[&id].identity.as_ref().unwrap());
        for eid in [a, b] {
            let e = g.dynamics.entities.get_mut(&eid).unwrap();
            e.mob = Some(if kind == 13 {
                MobState {
                    fleece: Some(FleeceState {
                        color: if eid == a { 4 } else { 11 },
                        sheared: false,
                    }),
                    ..Default::default()
                }
            } else {
                MobState {
                    companion: Some(CompanionState {
                        owner: key,
                        sitting: false,
                        collar: 14,
                        cat_type: if kind == 22 { 2 } else { 0 },
                    }),
                    ..Default::default()
                }
            });
            e.health = maximum_health(e);
        }
        g.players.get_mut(&id).unwrap().inventory[0] = stack(food, 2, 0);
        interact(&mut g, id, a);
        interact(&mut g, id, b);
        let mut e = g.dynamics.entities[&a].clone();
        g.tick_animal(&mut e);
        let child = g
            .dynamics
            .entities
            .values()
            .find(|e| e.id != a && e.id != b)
            .unwrap();
        assert!(animals::baby(child));
        if kind == 13 {
            assert!([4, 11].contains(&child.mob.as_ref().unwrap().fleece.unwrap().color));
        } else {
            assert_eq!(child.mob.as_ref().unwrap().companion.unwrap().owner, key);
        }
        assert!(child.valid());
        assert_eq!(g.players[&id].inventory[0], ItemStack::default());
        g.shutdown().unwrap();
    }
}
#[test]
fn sheep_and_companion_state_roundtrip_does_not_mutate_on_vetoed_retry_or_overflow() {
    let (_dir, mut g, _side) = setup();
    let id = actor(&mut g);
    let eid = spawn(&mut g, 14, 1.5);
    g.dynamics.entities.get_mut(&eid).unwrap().mob = Some(MobState {
        tame_attempts: u16::MAX,
        ..Default::default()
    });
    g.players.get_mut(&id).unwrap().inventory[0] = stack(352, 4, 0);
    interact(&mut g, id, eid);
    assert_eq!(g.players[&id].inventory[0].count, 4);
    g.dynamics.entities.get_mut(&eid).unwrap().mob = None;
    g.events
        .entity_interact
        .register(PluginId(710), 0, false, |_| Err("falha isolada".into()))
        .unwrap();
    interact(&mut g, id, eid);
    assert!(g.dynamics.entities[&eid].mob.is_none());
    assert_eq!(g.players[&id].inventory[0].count, 4);
    g.shutdown().unwrap();
}
#[test]
fn wolves_defend_only_recent_owner_threats_and_sitting_prevents_defense() {
    let (_dir, mut g, _side) = setup();
    let id = actor(&mut g);
    let wolf = spawn(&mut g, 14, 1.5);
    tame(&mut g, id, wolf, 352);
    let zombie = spawn(&mut g, 32, 3.5);
    let mut e = g.dynamics.entities[&wolf].clone();
    assert!(g.guardian_direction(&mut e).is_none());
    g.remember_mob_threat(id, zombie);
    assert!(g.guardian_direction(&mut e).is_some());
    assert!(g.dynamics.entities[&zombie].health < 20);
    e.mob.as_mut().unwrap().companion.as_mut().unwrap().sitting = true;
    assert!(g.guardian_direction(&mut e).is_none());
    e.mob.as_mut().unwrap().companion.as_mut().unwrap().sitting = false;
    g.tick += 201;
    assert!(g.guardian_direction(&mut e).is_none());
    g.shutdown().unwrap();
}
#[test]
fn slime_splits_are_bounded_and_small_slime_drops_do_not_split_again() {
    let (_dir, mut g, _side) = setup();
    actor(&mut g);
    let eid = spawn(&mut g, 37, 1.5);
    let mut e = g.dynamics.entities[&eid].clone();
    e.health = 0;
    g.kill_mob(e);
    let children: Vec<_> = g
        .dynamics
        .entities
        .values()
        .filter(|e| e.kind == 37)
        .cloned()
        .collect();
    assert!((2..=4).contains(&children.len()));
    assert!(!g.dynamics.entities.contains_key(&eid));
    assert!(
        children
            .iter()
            .all(|e| e.mob.as_ref().unwrap().slime_size == Some(1) && e.health == 1)
    );
    let child = &children[0];
    assert_eq!(animals::dimensions(child), Some((0.3, 0.3)));
    let mut small = child.clone();
    small.health = 0;
    g.kill_mob(small);
    assert_eq!(
        g.dynamics
            .entities
            .values()
            .filter(|e| e.kind == 37)
            .count(),
        children.len() - 1
    );
    let balls: u16 = g
        .dynamics
        .entities
        .values()
        .filter(|e| e.kind == 0 && e.item.id == 341)
        .map(|e| u16::from(e.item.count))
        .sum();
    assert!(
        balls <= 2,
        "slime pequeno não duplica loot ou cria nova divisão"
    );
    g.shutdown().unwrap();
}
#[test]
fn squid_suffocates_on_land_while_nether_species_are_fire_immune() {
    let (_dir, mut g, _side) = setup();
    actor(&mut g);
    let eid = spawn(&mut g, 17, 1.5);
    let mut e = g.dynamics.entities[&eid].clone();
    e.age = 20;
    g.tick_species(&mut e);
    assert_eq!(e.health, 9);
    e.health = 10;
    e.hurt_ticks = 0;
    g.world
        .set_block(1, 4, 0, Block { id: 9, data: 0 })
        .unwrap();
    g.tick_species(&mut e);
    assert_eq!(e.health, 10);
    e.kind = 43;
    e.fire_ticks = 100;
    g.tick_species(&mut e);
    assert_eq!(e.fire_ticks, 0);
    g.shutdown().unwrap();
}
#[test]
fn daylight_spiders_stay_neutral_and_witches_throw_real_potions() {
    let (_dir, mut g, _side) = setup();
    let id = actor(&mut g);
    let spider = spawn(&mut g, 35, 1.5);
    g.tick = 100;
    g.dynamics.time = 6000;
    let mut e = g.dynamics.entities[&spider].clone();
    g.step_mob(&mut e);
    assert_eq!(g.players[&id].vitals.health, 20);
    g.dynamics.time = 14000;
    e.delay = 0;
    g.step_mob(&mut e);
    assert!(g.players[&id].vitals.health < 20);
    let witch = spawn(&mut g, 45, 5.5);
    let mut e = g.dynamics.entities[&witch].clone();
    g.step_mob(&mut e);
    assert!(
        g.dynamics
            .entities
            .values()
            .any(|p| p.kind == 86 && p.owner == witch && p.item.id == 438)
    );
    g.shutdown().unwrap();
}
#[test]
fn explosion_world_veto_preserves_blocks_and_does_not_bypass_damage_veto() {
    let (_dir, mut g, _side) = setup();
    let id = actor(&mut g);
    let eid = spawn(&mut g, 33, 1.5);
    g.events
        .agriculture
        .register(PluginId(711), 0, false, |e| {
            e.cancelled = true;
            Ok(())
        })
        .unwrap();
    g.events
        .damage
        .register(PluginId(711), 0, false, |e| {
            e.cancelled = true;
            Ok(())
        })
        .unwrap();
    let mut e = g.dynamics.entities[&eid].clone();
    let at = g.players[&id].position;
    for _ in 0..30 {
        g.creeper_direction(&mut e, Some((id, at, 1.0)));
    }
    assert_eq!(e.health, 20);
    assert_eq!(e.mob.as_ref().unwrap().fuse_ticks, 29);
    assert_eq!(g.world.block(1, 3, 0).unwrap().id, 2);
    assert_eq!(g.players[&id].vitals.health, 20);
    g.shutdown().unwrap();
}

#[test]
fn mules_can_be_healed_but_are_sterile_and_never_consume_breeding_food_at_full_health() {
    let (_dir, mut g, _side) = setup();
    let id = actor(&mut g);
    let eid = spawn(&mut g, 25, 1.5);
    let key = inventory::key(g.players[&id].identity.as_ref().unwrap());
    g.dynamics.entities.get_mut(&eid).unwrap().mob = Some(MobState {
        companion: Some(CompanionState {
            owner: key,
            sitting: false,
            collar: 14,
            cat_type: 0,
        }),
        ..Default::default()
    });
    g.players.get_mut(&id).unwrap().inventory[0] = stack(396, 2, 0);
    interact(&mut g, id, eid);
    assert_eq!(g.players[&id].inventory[0].count, 2);
    assert!(g.dynamics.entities[&eid].animal.is_none());
    g.dynamics.entities.get_mut(&eid).unwrap().health = 20;
    interact(&mut g, id, eid);
    assert_eq!(g.dynamics.entities[&eid].health, 24);
    assert_eq!(g.players[&id].inventory[0].count, 1);
    let mut snapshot = g.dynamics.snapshot();
    snapshot.entities[0].animal = Some(aetheris_storage::AnimalState {
        love_ticks: 600,
        ..Default::default()
    });
    assert!(!snapshot.valid());
    g.shutdown().unwrap();
}
