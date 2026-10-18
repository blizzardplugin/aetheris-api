use super::*;
use crate::tests::{joined, setup};
use aetheris_plugin_api::PluginId;
fn item(id: u16, count: u8) -> ItemStack {
    ItemStack {
        properties: Default::default(),
        repair_cost: 0,
        name: [0; 32],
        enchantments: [0; 25],
        id,
        count,
        data: 0,
    }
}
fn actor(game: &mut Game) -> ConnectionId {
    let id = ConnectionId(1001);
    joined(game, id);
    let p = game.players.get_mut(&id).unwrap();
    p.survival = true;
    p.inventory = [ItemStack::default(); 36];
    game.config.gameplay.mob_spawning = false;
    id
}
fn advance(game: &mut Game, count: u64) {
    for _ in 0..count {
        game.tick += 1;
        game.now += Duration::from_millis(50);
        game.tick_entities();
    }
}
#[test]
fn physical_drop_pickup_veto_full_inventory_and_single_collection() {
    let (_dir, mut game, _side) = setup();
    let id = actor(&mut game);
    let at = game.players[&id].position;
    let entity = game.spawn_item(item(264, 2), at).unwrap();
    game.events
        .inventory
        .register(PluginId(80), 0, false, |e| {
            assert_eq!(e.action, InventoryAction::Pickup);
            e.cancelled = true;
            Ok(())
        })
        .unwrap();
    advance(&mut game, 11);
    assert!(game.dynamics.entities.contains_key(&entity));
    assert_eq!(game.players[&id].inventory[0].id, 0);
    game.events.inventory.remove_owner(PluginId(80));
    game.players.get_mut(&id).unwrap().inventory = [item(1, 64); 36];
    advance(&mut game, 2);
    assert!(game.dynamics.entities.contains_key(&entity));
    game.players.get_mut(&id).unwrap().inventory[0] = ItemStack::default();
    advance(&mut game, 1);
    assert!(!game.dynamics.entities.contains_key(&entity));
    assert_eq!(game.players[&id].inventory[0], item(264, 2));
    advance(&mut game, 2);
    assert_eq!(game.players[&id].inventory[0].count, 2);
    game.shutdown().unwrap();
}
#[test]
fn drop_packet_cannot_forge_count_identity_or_enchantments_and_veto_is_atomic() {
    let (_dir, mut game, _side) = setup();
    let id = actor(&mut game);
    game.players.get_mut(&id).unwrap().inventory[0] = item(264, 3);
    game.drop_held_item(id, item(264, 4));
    game.drop_held_item(id, item(1, 3));
    assert!(game.dynamics.entities.is_empty());
    game.events
        .inventory
        .register(PluginId(81), 0, false, |e| {
            if e.action == InventoryAction::Drop {
                e.cancelled = true;
            }
            Ok(())
        })
        .unwrap();
    game.drop_held_item(id, item(264, 1));
    assert_eq!(game.players[&id].inventory[0].count, 3);
    assert!(game.dynamics.entities.is_empty());
    game.events.inventory.remove_owner(PluginId(81));
    game.drop_held_item(id, item(264, 1));
    assert_eq!(game.players[&id].inventory[0].count, 2);
    assert_eq!(
        game.dynamics.entities.values().next().unwrap().item.count,
        1
    );
    game.shutdown().unwrap();
}
#[test]
fn item_gravity_merging_tag_identity_and_unloaded_freeze_preserve_counts() {
    let (_dir, mut game, _side) = setup();
    actor(&mut game);
    let at = Position {
        x: 8.5,
        y: 6.0,
        z: 8.5,
    };
    let a = game.spawn_item(item(264, 3), at).unwrap();
    let b = game.spawn_item(item(264, 2), at).unwrap();
    advance(&mut game, 80);
    let entries: Vec<_> = game
        .dynamics
        .entities
        .values()
        .filter(|e| e.kind == 0)
        .collect();
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].item.count, 5);
    assert!(entries[0].position[1] >= 3.99 && entries[0].position[1] <= 4.1);
    assert!(game.dynamics.entities.contains_key(&a) || game.dynamics.entities.contains_key(&b));
    let id = *game.dynamics.entities.keys().next().unwrap();
    game.dynamics.entities.get_mut(&id).unwrap().position[0] = 10000.0;
    let age = game.dynamics.entities[&id].age;
    advance(&mut game, 20);
    assert_eq!(game.dynamics.entities[&id].age, age);
    game.shutdown().unwrap();
}
#[test]
fn item_and_both_player_inventories_restart_together() {
    let (dir, mut game, _side) = setup();
    let id = actor(&mut game);
    game.players.get_mut(&id).unwrap().inventory[0] = item(264, 3);
    game.drop_held_item(id, item(264, 2));
    let entity = game.entity_snapshots()[0].clone();
    game.shutdown().unwrap();
    drop(game);
    let store = ChunkStore::open(&dir.path().join("world"), 0).unwrap();
    let saved = store.load_simulation().unwrap();
    assert_eq!(saved.entities, vec![entity]);
    let mut key = [0; 17];
    key[1..].copy_from_slice(
        uuid::Uuid::parse_str("00112233-4455-4677-8899-aabbccddeeff")
            .unwrap()
            .as_bytes(),
    );
    assert_eq!(
        store.load_inventory(key).unwrap().unwrap().slots[0].count,
        1
    );
}
#[test]
fn all_supported_mobs_spawn_and_dead_mob_emits_actual_loot_and_xp() {
    let (_dir, mut game, _side) = setup();
    actor(&mut game);
    for kind in (10..=48).filter(|kind| mobs::definition(*kind).is_some()) {
        let mob = game
            .spawn_mob(
                kind,
                Position {
                    x: 8.5,
                    y: 4.0,
                    z: 8.5,
                },
            )
            .unwrap();
        assert_eq!(game.dynamics.entities[&mob].kind, kind);
    }
    let cow = game
        .dynamics
        .entities
        .values()
        .find(|e| e.kind == 11)
        .unwrap()
        .id;
    game.dynamics.entities.get_mut(&cow).unwrap().health = 0;
    advance(&mut game, 1);
    assert!(!game.dynamics.entities.contains_key(&cow));
    assert!(
        game.dynamics
            .entities
            .values()
            .any(|e| e.kind == 0 && e.item.id == 363)
    );
    assert!(game.dynamics.entities.values().any(|e| e.kind == 69));
    game.shutdown().unwrap();
}
#[test]
fn damage_listener_protects_mobs_and_prevents_weapon_wear() {
    let (_dir, mut game, _side) = setup();
    let id = actor(&mut game);
    game.players.get_mut(&id).unwrap().inventory[0] = item(268, 1);
    let mob = game
        .spawn_mob(
            11,
            Position {
                x: 2.0,
                y: 4.0,
                z: 0.5,
            },
        )
        .unwrap();
    game.players.get_mut(&id).unwrap().seen_entities.insert(mob);
    game.events
        .damage
        .register(PluginId(82), 0, false, |e| {
            e.cancelled = true;
            Ok(())
        })
        .unwrap();
    game.attack_mob(id, mob);
    assert_eq!(game.dynamics.entities[&mob].health, 10);
    assert_eq!(game.players[&id].inventory[0].data, 0);
    game.events.damage.remove_owner(PluginId(82));
    game.attack_mob(id, mob);
    assert_eq!(game.dynamics.entities[&mob].health, 5);
    assert_eq!(game.players[&id].inventory[0].data, 1);
    game.shutdown().unwrap();
}
#[test]
fn bow_consumes_one_arrow_once_and_short_charge_or_veto_cannot_create_projectiles() {
    let (_dir, mut game, _side) = setup();
    let id = actor(&mut game);
    game.players.get_mut(&id).unwrap().inventory[0] = item(261, 1);
    game.players.get_mut(&id).unwrap().inventory[1] = item(262, 2);
    assert!(game.start_projectile(id));
    game.release_projectile(id);
    assert!(game.dynamics.entities.is_empty());
    assert_eq!(game.players[&id].inventory[1].count, 2);
    game.start_projectile(id);
    game.now += Duration::from_secs(1);
    game.release_projectile(id);
    assert_eq!(game.players[&id].inventory[1].count, 1);
    assert_eq!(game.players[&id].inventory[0].data, 1);
    assert_eq!(
        game.dynamics
            .entities
            .values()
            .filter(|e| e.kind == 80)
            .count(),
        1
    );
    game.release_projectile(id);
    assert_eq!(game.players[&id].inventory[1].count, 1);
    game.shutdown().unwrap();
}
#[test]
fn death_drops_full_inventory_atomically_and_keep_inventory_policy_is_explicit() {
    let (_dir, mut game, _side) = setup();
    let id = actor(&mut game);
    game.players.get_mut(&id).unwrap().inventory = [item(1, 64); 36];
    game.tick = 100;
    game.hurt(id, 20, DamageCause::Fire);
    assert_eq!(game.players[&id].vitals.health, 0);
    assert!(game.players[&id].inventory.iter().all(|i| i.id == 0));
    assert_eq!(
        game.dynamics
            .entities
            .values()
            .filter(|e| e.kind == 0)
            .count(),
        36
    );
    game.shutdown().unwrap();
    let (_dir, mut game, _side) = setup();
    let id = actor(&mut game);
    game.config.gameplay.keep_inventory = true;
    game.players.get_mut(&id).unwrap().inventory[0] = item(264, 1);
    game.tick = 100;
    game.hurt(id, 20, DamageCause::Fire);
    assert_eq!(game.players[&id].inventory[0], item(264, 1));
    assert!(game.dynamics.entities.is_empty());
    game.shutdown().unwrap();
}

#[test]
fn persisted_projectile_owner_does_not_authorize_a_different_identity_reusing_connection_id() {
    let (_dir, mut game, _side) = setup();
    let attacker = actor(&mut game);
    let target = ConnectionId(1002);
    joined(&mut game, target);
    game.players
        .get_mut(&target)
        .unwrap()
        .identity
        .as_mut()
        .unwrap()
        .uuid = uuid::Uuid::from_u128(1002);
    game.players.get_mut(&target).unwrap().survival = true;
    game.config.gameplay.pvp = true;
    game.tick = 100;
    let key = inventory::key(game.players[&attacker].identity.as_ref().unwrap());
    game.players
        .get_mut(&attacker)
        .unwrap()
        .identity
        .as_mut()
        .unwrap()
        .uuid = uuid::Uuid::from_u128(999);
    game.projectile_damage_player(target, 5, attacker.0, Some(key), [0.0; 3]);
    assert_eq!(game.players[&target].vitals.health, 20);
    game.projectile_damage_player(target, 5, 0, Some(key), [0.; 3]);
    assert_eq!(game.players[&target].vitals.health, 20);
    let eid = game
        .new_entity(80, [10.5, 10., 0.5], [0.; 3], item(262, 1), 0)
        .unwrap();
    let mut projectile = game.dynamics.entities[&eid].clone();
    projectile.owner_key = Some(key);
    game.step_projectile(&mut projectile);
    assert_eq!(
        projectile.owner, 0,
        "offline identity is never a guessed session ID"
    );
    game.players
        .get_mut(&attacker)
        .unwrap()
        .identity
        .as_mut()
        .unwrap()
        .uuid = uuid::Uuid::from_slice(&key[1..]).unwrap();
    game.step_projectile(&mut projectile);
    assert_eq!(projectile.owner, attacker.0);
    game.shutdown().unwrap();
}

#[test]
fn death_with_full_output_queue_is_contained_and_cannot_duplicate_inventory() {
    let (_dir, mut game, _side) = setup();
    let id = actor(&mut game);
    game.players.get_mut(&id).unwrap().inventory[0] = item(264, 1);
    for _ in 0..OUTPUT_MESSAGES {
        game.output.push_back(NetworkCommand::Send {
            id,
            packet: Arc::from([1u8]),
        });
    }
    game.tick = 100;
    game.hurt(id, 20, DamageCause::Fire);
    assert!(game.players.get(&id).is_none_or(|p| p.vitals.health == 0));
    assert_eq!(
        game.dynamics
            .entities
            .values()
            .filter(|e| e.kind == 0 && e.item.id == 264)
            .map(|e| u32::from(e.item.count))
            .sum::<u32>(),
        1
    );
    game.shutdown().unwrap();
}

#[test]
fn charged_bow_uses_pitch_not_body_yaw() {
    let (_dir, mut game, _side) = setup();
    let id = actor(&mut game);
    let p = game.players.get_mut(&id).unwrap();
    p.inventory[0] = item(261, 1);
    p.inventory[1] = item(262, 2);
    p.rotation = [90.0, 90.0, 30.0];
    game.start_projectile(id);
    game.now += Duration::from_secs(1);
    game.release_projectile(id);
    let shot = game
        .dynamics
        .entities
        .values()
        .find(|e| e.kind == 80)
        .unwrap();
    assert!((shot.motion[1] + 1.5).abs() < 0.001);
    assert!((shot.motion[0] + 2.598076).abs() < 0.001);
    game.shutdown().unwrap();
}

#[test]
fn world_clock_pauses_offline_and_configuration_and_survives_snapshot() {
    let (_dir, mut game, _side) = setup();
    let before = game.dynamics.time;
    advance(&mut game, 2);
    assert_eq!(game.dynamics.time, before);
    actor(&mut game);
    advance(&mut game, 3);
    assert_eq!(game.dynamics.time, (before + 3) % 24000);
    game.config.gameplay.daylight_cycle = false;
    advance(&mut game, 3);
    assert_eq!(game.dynamics.time, (before + 3) % 24000);
    let resumed = Dynamics::load(game.dynamics.snapshot()).unwrap();
    assert_eq!(resumed.time, game.dynamics.time);
    game.shutdown().unwrap();
}
