use super::*;
use crate::tests::{joined, setup};

fn item(id: u16, count: u8) -> ItemStack {
    ItemStack {
        id,
        count,
        ..Default::default()
    }
}
fn actor(game: &mut Game) -> ConnectionId {
    let id = ConnectionId(1301);
    joined(game, id);
    let p = game.players.get_mut(&id).unwrap();
    p.survival = true;
    p.inventory = [ItemStack::default(); 36];
    game.config.gameplay.mob_spawning = false;
    id
}
fn spawn(game: &mut Game, kind: u8, x: f32) -> u64 {
    let eid = game
        .spawn_mob(kind, Position { x, y: 4.0, z: 0.5 })
        .unwrap();
    game.sync_entities();
    eid
}
fn interact(game: &mut Game, id: ConnectionId, eid: u64) {
    game.now += Duration::from_millis(100);
    game.input(
        id,
        ClientPacket::Interact {
            action: 1,
            target: eid,
        },
    );
}
fn step(game: &mut Game) {
    game.tick += 1;
    game.now += Duration::from_millis(50);
    game.tick_entities();
}
#[test]
fn breeding_is_species_specific_atomic_single_birth_and_persistent() {
    for (kind, food_id) in [
        (10, 295),
        (11, 296),
        (12, 391),
        (13, 296),
        (16, 296),
        (18, 391),
    ] {
        let (_dir, mut game, _side) = setup();
        let id = actor(&mut game);
        let a = spawn(&mut game, kind, 1.5);
        let b = spawn(&mut game, kind, 2.5);
        game.players.get_mut(&id).unwrap().inventory[0] = item(food_id, 3);
        interact(&mut game, id, a);
        interact(&mut game, id, b);
        assert_eq!(game.players[&id].inventory[0].count, 1);
        step(&mut game);
        assert_eq!(game.dynamics.entities.len(), 3);
        let baby_id = *game.dynamics.entities.keys().max().unwrap();
        assert!(baby(&game.dynamics.entities[&baby_id]));
        assert_eq!(game.dynamics.entities[&a].animal.unwrap().love_ticks, 0);
        assert!(game.dynamics.entities[&b].animal.unwrap().breed_ticks > 0);
        interact(&mut game, id, a);
        assert_eq!(game.players[&id].inventory[0].count, 1);
        step(&mut game);
        assert_eq!(game.dynamics.entities.len(), 3);
        let snapshot = game.dynamics.snapshot();
        let restored = Dynamics::load(snapshot.clone()).unwrap();
        assert_eq!(restored.snapshot(), snapshot);
        assert_eq!(
            dimensions(&restored.entities[&baby_id]).unwrap().0,
            mobs::definition(kind).unwrap().width / 2.0
        );
        game.shutdown().unwrap();
    }
}
#[test]
fn wrong_food_unseen_out_of_reach_and_native_or_inventory_veto_preserve_both_states() {
    let (_dir, mut game, _side) = setup();
    let id = actor(&mut game);
    let eid = spawn(&mut game, 11, 1.5);
    game.players.get_mut(&id).unwrap().inventory[0] = item(391, 2);
    interact(&mut game, id, eid);
    assert!(game.dynamics.entities[&eid].animal.is_none());
    game.players.get_mut(&id).unwrap().inventory[0] = item(296, 2);
    game.players.get_mut(&id).unwrap().seen_entities.clear();
    interact(&mut game, id, eid);
    assert!(game.dynamics.entities[&eid].animal.is_none());
    game.sync_entities();
    game.events
        .entity_interact
        .register(aetheris_plugin_api::PluginId(301), 0, false, |event| {
            event.cancelled = true;
            Ok(())
        })
        .unwrap();
    interact(&mut game, id, eid);
    assert!(game.dynamics.entities[&eid].animal.is_none());
    game.events
        .entity_interact
        .remove_owner(aetheris_plugin_api::PluginId(301));
    game.events
        .inventory
        .register(aetheris_plugin_api::PluginId(302), 0, false, |event| {
            assert_eq!(event.action, InventoryAction::Animal);
            event.cancelled = true;
            Ok(())
        })
        .unwrap();
    interact(&mut game, id, eid);
    assert!(game.dynamics.entities[&eid].animal.is_none());
    assert_eq!(game.players[&id].inventory[0], item(296, 2));
    game.events
        .inventory
        .remove_owner(aetheris_plugin_api::PluginId(302));
    game.players.get_mut(&id).unwrap().position.x = 8.0;
    interact(&mut game, id, eid);
    assert!(game.dynamics.entities[&eid].animal.is_none());
    game.shutdown().unwrap();
}
#[test]
fn breeding_veto_cannot_mutate_parents_and_has_bounded_retry_backoff() {
    let (_dir, mut game, _side) = setup();
    let id = actor(&mut game);
    let a = spawn(&mut game, 11, 1.5);
    let b = spawn(&mut game, 11, 2.5);
    game.players.get_mut(&id).unwrap().inventory[0] = item(296, 2);
    interact(&mut game, id, a);
    interact(&mut game, id, b);
    game.events
        .entity_breed
        .register(aetheris_plugin_api::PluginId(303), 0, false, |_| {
            Err("veto do teste".into())
        })
        .unwrap();
    step(&mut game);
    assert_eq!(game.dynamics.entities.len(), 2);
    assert_eq!(game.dynamics.entities[&a].delay, 20);
    assert!(game.dynamics.entities[&a].animal.unwrap().love_ticks > 0);
    assert_eq!(game.dynamics.entities[&b].animal.unwrap().breed_ticks, 0);
    game.shutdown().unwrap();
}
#[test]
fn milking_and_stew_handle_full_inventory_without_losing_bowls_or_buckets() {
    let (_dir, mut game, _side) = setup();
    let id = actor(&mut game);
    let cow = spawn(&mut game, 11, 1.5);
    let mushroom = spawn(&mut game, 16, 2.5);
    game.players.get_mut(&id).unwrap().inventory[0] = item(325, 1);
    interact(&mut game, id, cow);
    assert_eq!(
        game.players[&id].inventory[0],
        ItemStack {
            data: 1,
            ..item(325, 1)
        }
    );
    game.players.get_mut(&id).unwrap().inventory = [item(1, 64); 36];
    game.players.get_mut(&id).unwrap().inventory[0] = item(281, 2);
    interact(&mut game, id, mushroom);
    assert_eq!(game.players[&id].inventory[0], item(281, 2));
    game.players.get_mut(&id).unwrap().inventory[1] = ItemStack::default();
    interact(&mut game, id, mushroom);
    assert_eq!(game.players[&id].inventory[0], item(281, 1));
    assert_eq!(game.players[&id].inventory[1], item(282, 1));
    game.shutdown().unwrap();
}
#[test]
fn babies_grow_on_loaded_ticks_feed_faster_and_do_not_drop_loot_or_xp() {
    let (_dir, mut game, _side) = setup();
    let id = actor(&mut game);
    let eid = spawn(&mut game, 11, 1.5);
    game.dynamics.entities.get_mut(&eid).unwrap().animal = Some(AnimalState {
        growth_ticks: 100,
        ..Default::default()
    });
    game.players.get_mut(&id).unwrap().inventory[0] = item(296, 2);
    interact(&mut game, id, eid);
    assert_eq!(
        game.dynamics.entities[&eid].animal.unwrap().growth_ticks,
        90
    );
    game.dynamics
        .entities
        .get_mut(&eid)
        .unwrap()
        .animal
        .as_mut()
        .unwrap()
        .growth_ticks = 1;
    step(&mut game);
    assert!(!baby(&game.dynamics.entities[&eid]));
    let mut e = game.dynamics.entities.remove(&eid).unwrap();
    e.animal.as_mut().unwrap().growth_ticks = 20;
    game.kill_mob(e);
    assert!(game.dynamics.entities.is_empty());
    game.shutdown().unwrap();
}
#[test]
fn chickens_lay_one_physical_egg_and_reset_persistent_timer() {
    let (_dir, mut game, _side) = setup();
    actor(&mut game);
    let eid = spawn(&mut game, 10, 2.5);
    game.dynamics.entities.get_mut(&eid).unwrap().animal = Some(AnimalState {
        egg_ticks: 1,
        ..Default::default()
    });
    step(&mut game);
    assert_eq!(
        game.dynamics
            .entities
            .values()
            .filter(|e| e.kind == 0 && e.item.id == 344)
            .count(),
        1
    );
    assert!((6000..=12000).contains(&game.dynamics.entities[&eid].animal.unwrap().egg_ticks));
    step(&mut game);
    assert_eq!(game.dynamics.entities.len(), 2);
    game.shutdown().unwrap();
}

#[test]
fn wall_and_entity_capacity_prevent_birth_without_spending_parent_cooldowns() {
    let (_dir, mut game, _side) = setup();
    actor(&mut game);
    let a = spawn(&mut game, 11, 1.5);
    let b = spawn(&mut game, 11, 3.5);
    for eid in [a, b] {
        game.dynamics.entities.get_mut(&eid).unwrap().animal = Some(AnimalState {
            love_ticks: 600,
            ..Default::default()
        });
    }
    for y in 4..7 {
        game.world
            .set_block(2, y, 0, Block { id: 1, data: 0 })
            .unwrap();
    }
    let mut first = game.dynamics.entities[&a].clone();
    game.tick_animal(&mut first);
    assert_eq!(game.dynamics.entities.len(), 2);
    assert_eq!(first.animal.unwrap().breed_ticks, 0);
    for y in 4..7 {
        game.world.set_block(2, y, 0, Block::default()).unwrap();
    }
    while game.dynamics.entities.len() < MAX_ENTITIES {
        game.new_entity(0, [4.5, 4.0, 0.5], [0.0; 3], item(264, 1), 0)
            .unwrap();
    }
    first.delay = 0;
    game.tick_animal(&mut first);
    assert_eq!(first.animal.unwrap().breed_ticks, 0);
    assert_eq!(game.dynamics.entities[&b].animal.unwrap().breed_ticks, 0);
    assert_eq!(game.dynamics.entities.len(), MAX_ENTITIES);
    first.animal = Some(AnimalState {
        growth_ticks: 20,
        ..Default::default()
    });
    game.dynamics.entities.insert(a, first.clone());
    game.kill_mob(first);
    assert!(!game.dynamics.entities.contains_key(&a));
    assert_eq!(game.dynamics.entities.len(), MAX_ENTITIES - 1);
    game.shutdown().unwrap();
}

#[test]
fn unloaded_animal_timers_are_frozen_and_food_attracts_only_the_right_species() {
    let (_dir, mut game, _side) = setup();
    let id = actor(&mut game);
    let eid = spawn(&mut game, 11, 2.5);
    let e = game.dynamics.entities[&eid].clone();
    game.players.get_mut(&id).unwrap().inventory[0] = item(391, 1);
    assert!(game.animal_direction(&e).is_none());
    game.players.get_mut(&id).unwrap().inventory[0] = item(296, 1);
    assert!(game.animal_direction(&e).unwrap()[0] < 0.0);
    let e = game.dynamics.entities.get_mut(&eid).unwrap();
    e.position[0] = 100.5;
    e.animal = Some(AnimalState {
        growth_ticks: 100,
        breed_ticks: 50,
        ..Default::default()
    });
    let before = e.clone();
    step(&mut game);
    assert_eq!(game.dynamics.entities[&eid], before);
    game.shutdown().unwrap();
}
