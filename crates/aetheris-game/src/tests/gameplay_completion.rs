//! Regressões das diferenças concretas de combate, persistência, colocação e física.
use super::*;
use aetheris_plugin_api::PluginId;
fn stack(id: u16) -> ItemStack {
    ItemStack {
        id,
        count: 1,
        ..Default::default()
    }
}
#[test]
fn fractional_sharpness_armor_absorption_mob_and_journal_restart() {
    let (dir, mut g, _) = setup();
    let a = ConnectionId(6101);
    let b = ConnectionId(6102);
    joined(&mut g, a);
    joined(&mut g, b);
    g.config.gameplay.pvp = true;
    g.tick = 100;
    {
        let p = g.players.get_mut(&a).unwrap();
        p.survival = true;
        p.position = Position {
            x: 0.5,
            y: 4.0,
            z: 0.5,
        };
        p.last_ground = true;
        p.inventory[0] = stack(268);
        p.inventory[0].enchantments[9] = 1;
        p.hotbar[0] = Some(0);
        p.selected = 0;
        let p = g.players.get_mut(&b).unwrap();
        p.survival = true;
        p.position = Position {
            x: 2.5,
            y: 4.0,
            z: 0.5,
        };
        p.identity.as_mut().unwrap().uuid = uuid::Uuid::from_u128(6102);
        p.armor = [stack(310), stack(311), stack(312), stack(313)];
    }
    g.attack_player(a, b);
    assert_eq!(g.players[&b].vitals.precise_health(), 18.75);
    assert!(g.apply_effect(b, 22, 400, 0));
    g.commit_damage(b, 0.375);
    assert_eq!(
        aetheris_items::health::value(g.players[&b].absorption, g.players[&b].absorption_debt),
        3.625
    );
    let mob = g
        .spawn_mob(
            11,
            Position {
                x: 5.5,
                y: 4.0,
                z: 0.5,
            },
        )
        .unwrap();
    assert!(g.dynamics.entities.get_mut(&mob).unwrap().set_health(9.125));
    g.dynamics.dirty = true;
    let key = inventory::key(g.players[&b].identity.as_ref().unwrap());
    g.shutdown().unwrap();
    drop(g);
    let store = aetheris_storage::ChunkStore::open_existing(&dir.path().join("world")).unwrap();
    assert_eq!(
        store
            .load_inventory(key)
            .unwrap()
            .unwrap()
            .vitals
            .unwrap()
            .precise_health(),
        18.75
    );
    let saved = store.load_simulation().unwrap();
    assert_eq!(
        saved
            .entities
            .iter()
            .find(|e| e.id == mob)
            .unwrap()
            .precise_health(),
        9.125
    );
    let p = saved.players.iter().find(|p| p.key == key).unwrap();
    assert_eq!(
        aetheris_items::health::value(p.absorption, p.absorption_debt),
        3.625
    );
}
#[test]
fn fractional_health_does_not_make_poison_lethal_and_invalid_damage_has_no_side_effect() {
    let (_dir, mut g, _) = setup();
    let id = ConnectionId(6103);
    joined(&mut g, id);
    g.tick = 100;
    let p = g.players.get_mut(&id).unwrap();
    p.survival = true;
    assert!(p.vitals.set_health(1.125));
    let last = p.last_hurt;
    g.commit_damage(id, f32::NAN);
    assert_eq!(g.players[&id].last_hurt, last);
    g.hurt(id, 1, DamageCause::Effect { effect: 19 });
    assert_eq!(g.players[&id].vitals.precise_health(), 1.0);
    g.tick += 10;
    g.hurt(id, 1, DamageCause::Effect { effect: 20 });
    assert_eq!(g.players[&id].vitals.precise_health(), 0.0);
    assert_eq!(g.players[&id].vitals.health_debt, 0);
}
#[test]
fn legacy_damage_modification_and_veto_remain_authoritative() {
    let (_dir, mut g, _) = setup();
    let id = ConnectionId(6104);
    joined(&mut g, id);
    g.tick = 100;
    g.players.get_mut(&id).unwrap().survival = true;
    g.events
        .damage
        .register(PluginId(6104), 0, false, |e| {
            e.amount = 1;
            Ok(())
        })
        .unwrap();
    let damage = g
        .prepare_damage_precise(id, 1.25, DamageCause::Fall)
        .unwrap();
    assert_eq!(damage, 1.0);
    g.commit_damage(id, damage);
    assert_eq!(g.players[&id].vitals.precise_health(), 19.0);
    g.events
        .damage
        .register(PluginId(6105), 1, false, |e| {
            e.cancelled = true;
            Ok(())
        })
        .unwrap();
    g.tick += 10;
    assert!(
        g.prepare_damage_precise(id, 0.125, DamageCause::Fall)
            .is_none()
    );
    assert_eq!(g.players[&id].vitals.precise_health(), 19.0);
}
#[test]
fn critical_hits_exclude_water_ladders_blindness_and_do_not_multiply_sharpness() {
    let (_dir, mut g, _) = setup();
    let id = ConnectionId(6106);
    joined(&mut g, id);
    let p = g.players.get_mut(&id).unwrap();
    p.survival = true;
    p.inventory[0] = stack(268);
    p.inventory[0].enchantments[9] = 1;
    p.hotbar[0] = Some(0);
    p.position = Position {
        x: 2.5,
        y: 5.0,
        z: 2.5,
    };
    p.fall_peak = 7.0;
    p.last_ground = false;
    assert_eq!(g.melee_power(id, None), 8.75);
    g.world
        .set_block(2, 5, 2, Block { id: 8, data: 0 })
        .unwrap();
    assert_eq!(g.melee_power(id, None), 6.25);
    g.world
        .set_block(2, 5, 2, Block { id: 65, data: 2 })
        .unwrap();
    assert_eq!(g.melee_power(id, None), 6.25);
    g.world
        .set_block(2, 5, 2, Block { id: 0, data: 0 })
        .unwrap();
    g.apply_effect(id, 15, 200, 0);
    assert_eq!(g.melee_power(id, None), 6.25);
}
#[test]
fn lateral_click_and_slab_merge_conserve_placement_and_metadata() {
    let (_dir, mut g, _) = setup();
    let id = ConnectionId(6107);
    joined(&mut g, id);
    let p = g.players.get_mut(&id).unwrap();
    p.position = Position {
        x: 0.5,
        y: 4.0,
        z: 0.5,
    };
    p.inventory[0] = stack(44);
    p.hotbar[0] = Some(0);
    p.selected = 0;
    g.world
        .set_block(3, 4, 0, Block { id: 1, data: 0 })
        .unwrap();
    g.place_block(
        id,
        game::BlockUse {
            x: 3,
            y: 4,
            z: 0,
            face: 4,
            hit: [0.0, 0.75, 0.5],
            item: stack(44),
            slot: 0,
        },
    );
    assert_eq!(g.world.block(2, 4, 0).unwrap(), Block { id: 44, data: 8 });
    g.world
        .set_block(2, 4, 0, Block { id: 44, data: 0 })
        .unwrap();
    g.now += Duration::from_secs(1);
    g.place_block(
        id,
        game::BlockUse {
            x: 2,
            y: 4,
            z: 0,
            face: 1,
            hit: [0.5, 1.0, 0.5],
            item: stack(44),
            slot: 0,
        },
    );
    assert_eq!(g.world.block(2, 4, 0).unwrap(), Block { id: 43, data: 0 });
}
#[test]
fn ladders_allow_bounded_climbing_beyond_the_jump_base() {
    let (_dir, mut g, _) = setup();
    let id = ConnectionId(6108);
    joined(&mut g, id);
    let p = g.players.get_mut(&id).unwrap();
    p.survival = true;
    p.jump_base = 4.0;
    p.position = Position {
        x: 2.5,
        y: 5.5,
        z: 2.5,
    };
    let to = Position {
        x: 2.5,
        y: 5.7,
        z: 2.5,
    };
    assert!(!g.survival_movement_allowed(id, to));
    g.world
        .set_block(2, 5, 2, Block { id: 65, data: 2 })
        .unwrap();
    assert!(g.survival_movement_allowed(id, to));
}
#[test]
fn chicken_fall_and_flying_gravity_are_distinct_and_bounded() {
    let (_dir, mut g, _) = setup();
    let chicken = g
        .spawn_mob(
            10,
            Position {
                x: 3.5,
                y: 30.0,
                z: 3.5,
            },
        )
        .unwrap();
    let cow = g
        .spawn_mob(
            11,
            Position {
                x: 5.5,
                y: 30.0,
                z: 3.5,
            },
        )
        .unwrap();
    let bat = g
        .spawn_mob(
            19,
            Position {
                x: 7.5,
                y: 30.0,
                z: 3.5,
            },
        )
        .unwrap();
    let mut c = g.dynamics.entities[&chicken].clone();
    let mut heavy = g.dynamics.entities[&cow].clone();
    let mut flying = g.dynamics.entities[&bat].clone();
    for _ in 0..10 {
        g.integrate_entity(&mut c, 0.4, 0.7);
        g.integrate_entity(&mut heavy, 0.9, 1.4);
        g.integrate_entity(&mut flying, 0.5, 0.9);
    }
    assert!(c.motion[1] >= -0.125);
    assert!(heavy.motion[1] < c.motion[1]);
    assert_eq!(flying.position[1], 30.0);
}

#[test]
fn starvation_tick_respects_difficulty_with_fractional_health() {
    let (_dir, mut g, _) = setup();
    let id = ConnectionId(6110);
    joined(&mut g, id);
    for (difficulty, initial, expected) in [(1, 10.125, 10.0), (2, 1.125, 1.0), (3, 0.625, 0.0)] {
        g.admin
            .difficulty
            .insert(g.active_realm.clone(), difficulty);
        let p = g.players.get_mut(&id).unwrap();
        p.survival = true;
        p.vitals.set_health(initial);
        p.vitals.food = 0;
        p.last_hurt = 0;
        g.tick = 160;
        g.tick_survival();
        assert_eq!(g.players[&id].vitals.precise_health(), expected);
    }
}
