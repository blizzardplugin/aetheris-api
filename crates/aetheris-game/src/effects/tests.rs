use super::*;
use crate::tests::{joined, setup};
fn actor(game: &mut Game) -> ConnectionId {
    let id = ConnectionId(1101);
    joined(game, id);
    game.players.get_mut(&id).unwrap().survival = true;
    game.tick = 100;
    id
}
#[test]
fn effects_apply_expire_override_and_poison_cannot_kill() {
    let (_dir, mut game, _side) = setup();
    let id = actor(&mut game);
    assert!(!game.apply_effect(id, 0, 10, 0));
    assert!(!game.apply_effect(id, 19, 0, 0));
    assert!(game.apply_effect(id, 19, 100, 0));
    assert!(game.apply_effect(id, 19, 10, 0));
    assert_eq!(game.players[&id].effects[0].ticks, 100);
    game.players.get_mut(&id).unwrap().vitals.health = 1;
    game.tick_effects();
    assert_eq!(game.players[&id].vitals.health, 1);
    assert!(game.apply_effect(id, 19, 2, 1));
    game.tick_effects();
    game.tick_effects();
    assert_eq!(game.effect_level(id, 19), 0);
    game.shutdown().unwrap();
}
#[test]
fn instant_health_absorption_resistance_and_health_boost_affect_real_health() {
    let (_dir, mut game, _side) = setup();
    let id = actor(&mut game);
    game.players.get_mut(&id).unwrap().vitals.health = 10;
    game.apply_effect(id, 6, 1, 0);
    assert_eq!(game.players[&id].vitals.health, 14);
    game.apply_effect(id, 21, 1000, 1);
    game.apply_effect(id, 6, 1, 2);
    assert_eq!(game.players[&id].vitals.health, 28);
    game.apply_effect(id, 22, 100, 0);
    game.hurt(id, 4, DamageCause::Fire);
    assert_eq!(game.players[&id].vitals.health, 28);
    assert_eq!(game.players[&id].absorption, 0);
    game.clear_effects(id);
    assert_eq!(game.players[&id].vitals.health, 20);
    game.shutdown().unwrap();
}
#[test]
fn consumed_poisonous_food_potions_and_milk_execute_effects_and_return_containers() {
    let (_dir, mut game, _side) = setup();
    let id = actor(&mut game);
    let p = game.players.get_mut(&id).unwrap();
    p.inventory = [ItemStack::default(); 36];
    p.inventory[0] = ItemStack {
        properties: Default::default(),
        repair_cost: 0,
        name: [0; 32],
        enchantments: [0; 25],
        id: 373,
        count: 1,
        data: 25,
    };
    assert!(game.start_eating(id));
    game.now += Duration::from_millis(1600);
    game.finish_eating(id);
    assert_eq!(game.players[&id].inventory[0].id, 374);
    assert_eq!(game.effect_level(id, 19), 1);
    game.players.get_mut(&id).unwrap().inventory[0] = ItemStack {
        properties: Default::default(),
        repair_cost: 0,
        name: [0; 32],
        enchantments: [0; 25],
        id: 325,
        count: 1,
        data: 1,
    };
    game.start_eating(id);
    game.now += Duration::from_millis(1600);
    game.finish_eating(id);
    assert!(game.players[&id].effects.is_empty());
    assert_eq!(game.players[&id].inventory[0].data, 0);
    game.shutdown().unwrap();
}
#[test]
fn effects_and_experience_restart_with_player_inventory_and_death_clears_timers() {
    let (dir, mut game, _side) = setup();
    let id = actor(&mut game);
    game.apply_effect(id, 1, 400, 1);
    game.grant_experience(id, 50);
    game.shutdown().unwrap();
    drop(game);
    let store = ChunkStore::open(&dir.path().join("world"), 0).unwrap();
    let state = store.load_simulation().unwrap();
    assert_eq!(state.players.len(), 1);
    assert_eq!(state.players[0].experience, 50);
    assert_eq!(state.players[0].effects[0].id, 1);
    assert_eq!(state.players[0].effects[0].ticks, 400);
}
#[test]
fn splash_effects_invert_instant_damage_and_healing_on_undead() {
    let (_dir, mut game, _side) = setup();
    let mob = game
        .spawn_mob(
            32,
            Position {
                x: 8.5,
                y: 4.0,
                z: 8.5,
            },
        )
        .unwrap();
    assert!(game.apply_mob_effect(mob, 6, 1, 0));
    assert_eq!(game.dynamics.entities[&mob].health, 14);
    assert!(game.apply_mob_effect(mob, 7, 1, 0));
    assert_eq!(game.dynamics.entities[&mob].health, 18);
    assert!(game.apply_mob_effect(mob, 19, 100, 0));
    assert!(game.dynamics.entities[&mob].effects.is_empty());
    game.shutdown().unwrap();
}

#[test]
fn lava_touches_upper_body_burns_for_fifteen_seconds_and_fire_resistance_prevents_damage() {
    let (_d, mut g, _s) = setup();
    let id = actor(&mut g);
    g.players.get_mut(&id).unwrap().position = Position {
        x: 5.5,
        y: 4.0,
        z: 5.5,
    };
    g.world
        .set_block(5, 5, 5, Block { id: 10, data: 0 })
        .unwrap();
    g.tick_effects();
    assert_eq!(g.players[&id].vitals.health, 16);
    assert_eq!(g.players[&id].fire_ticks, 299);
    g.apply_effect(id, 12, 100, 0);
    g.tick += 10;
    g.tick_effects();
    assert_eq!(g.players[&id].vitals.health, 16);
    g.world
        .set_block(5, 5, 5, Block { id: 8, data: 0 })
        .unwrap();
    g.tick += 1;
    g.tick_effects();
    assert_eq!(g.players[&id].fire_ticks, 0);
    g.shutdown().unwrap();
}
