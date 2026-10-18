use super::*;
use crate::tests::{joined, setup};
use aetheris_plugin_api::PluginId;
fn duel(game: &mut Game) -> (ConnectionId, ConnectionId) {
    let a = ConnectionId(930);
    let t = ConnectionId(931);
    joined(game, a);
    joined(game, t);
    game.config.gameplay.pvp = true;
    game.tick = 100;
    let p = game.players.get_mut(&a).unwrap();
    p.survival = true;
    p.position = Position {
        x: 0.5,
        y: 4.0,
        z: 0.5,
    };
    p.inventory = [ItemStack::default(); 36];
    p.inventory[0] = ItemStack {
        properties: Default::default(),
        repair_cost: 0,
        name: [0; 32],
        enchantments: [0; 25],
        id: 268,
        count: 1,
        data: 0,
    };
    let p = game.players.get_mut(&t).unwrap();
    p.survival = true;
    p.position = Position {
        x: 2.5,
        y: 4.0,
        z: 0.5,
    };
    p.identity.as_mut().unwrap().uuid = uuid::Uuid::from_u128(931);
    (a, t)
}
fn hit(game: &mut Game, a: ConnectionId, t: ConnectionId) {
    game.input(
        a,
        ClientPacket::Interact {
            action: 2,
            target: t.0,
        },
    );
}
#[test]
fn melee_uses_server_weapon_and_rate_limit_and_does_not_accept_creative_or_dead_targets() {
    let (_dir, mut game, _side) = setup();
    let (a, t) = duel(&mut game);
    hit(&mut game, a, t);
    assert_eq!(game.players[&t].vitals.health, 15);
    assert_eq!(game.players[&a].inventory[0].data, 1);
    assert_eq!(game.players[&a].vitals.exhaustion, 30);
    hit(&mut game, a, t);
    assert_eq!(game.players[&t].vitals.health, 15);
    assert_eq!(game.players[&a].inventory[0].data, 1);
    game.now += Duration::from_millis(501);
    game.tick += 10;
    hit(&mut game, a, t);
    assert_eq!(game.players[&t].vitals.health, 10);
    game.players.get_mut(&t).unwrap().survival = false;
    game.now += Duration::from_secs(1);
    game.tick += 20;
    hit(&mut game, a, t);
    assert_eq!(game.players[&t].vitals.health, 10);
    game.players.get_mut(&t).unwrap().survival = true;
    game.players.get_mut(&t).unwrap().vitals.health = 0;
    hit(&mut game, a, t);
    assert_eq!(game.players[&a].inventory[0].data, 2);
    game.shutdown().unwrap();
}
#[test]
fn pvp_opt_in_range_visibility_wall_and_self_validation_precede_damage_and_wear() {
    let (_dir, mut game, _side) = setup();
    let (a, t) = duel(&mut game);
    game.config.gameplay.pvp = false;
    hit(&mut game, a, t);
    game.config.gameplay.pvp = true;
    hit(&mut game, a, a);
    hit(&mut game, a, ConnectionId(u64::MAX));
    game.players.get_mut(&t).unwrap().position.x = 8.0;
    hit(&mut game, a, t);
    game.players.get_mut(&t).unwrap().position.x = 2.5;
    game.world
        .set_block(1, 5, 0, Block { id: 1, data: 0 })
        .unwrap();
    hit(&mut game, a, t);
    game.world.set_block(1, 5, 0, Block::default()).unwrap();
    game.players.get_mut(&a).unwrap().sent.clear();
    hit(&mut game, a, t);
    assert_eq!(game.players[&t].vitals.health, 20);
    assert_eq!(game.players[&a].inventory[0].data, 0);
    assert!(game.players[&a].last_attack.is_none());
    game.shutdown().unwrap();
}
#[test]
fn native_damage_and_second_inventory_veto_leave_both_inventories_and_health_unchanged() {
    let (_dir, mut game, _side) = setup();
    let (a, t) = duel(&mut game);
    game.players.get_mut(&t).unwrap().armor[0] = ItemStack {
        properties: Default::default(),
        repair_cost: 0,
        name: [0; 32],
        enchantments: [0; 25],
        id: 310,
        count: 1,
        data: 0,
    };
    game.events
        .damage
        .register(PluginId(1), 0, false, move |event| {
            assert_eq!(event.cause, DamageCause::PlayerAttack { attacker: a.0 });
            event.cancelled = true;
            Ok(())
        })
        .unwrap();
    hit(&mut game, a, t);
    assert_eq!(game.players[&t].vitals.health, 20);
    assert_eq!(game.players[&a].inventory[0].data, 0);
    game.events.damage.remove_owner(PluginId(1));
    game.now += Duration::from_secs(1);
    game.events
        .inventory
        .register(PluginId(2), 0, false, move |event| {
            assert_eq!(event.action, InventoryAction::Combat);
            if event.player == t.0 {
                event.cancelled = true;
            }
            Ok(())
        })
        .unwrap();
    hit(&mut game, a, t);
    assert_eq!(game.players[&t].vitals.health, 20);
    assert_eq!(game.players[&t].armor[0].data, 0);
    assert_eq!(game.players[&a].inventory[0].data, 0);
    game.shutdown().unwrap();
}
#[test]
fn armor_reduces_damage_before_break_and_all_combat_changes_survive_joint_shutdown() {
    let (dir, mut game, _side) = setup();
    let (a, t) = duel(&mut game);
    game.players.get_mut(&a).unwrap().inventory[0] = ItemStack {
        properties: Default::default(),
        repair_cost: 0,
        name: [0; 32],
        enchantments: [0; 25],
        id: 276,
        count: 1,
        data: 1561,
    };
    game.players.get_mut(&t).unwrap().armor = [
        ItemStack {
            properties: Default::default(),
            repair_cost: 0,
            name: [0; 32],
            enchantments: [0; 25],
            id: 310,
            count: 1,
            data: 363,
        },
        ItemStack {
            properties: Default::default(),
            repair_cost: 0,
            name: [0; 32],
            enchantments: [0; 25],
            id: 311,
            count: 1,
            data: 528,
        },
        ItemStack {
            properties: Default::default(),
            repair_cost: 0,
            name: [0; 32],
            enchantments: [0; 25],
            id: 312,
            count: 1,
            data: 495,
        },
        ItemStack {
            properties: Default::default(),
            repair_cost: 0,
            name: [0; 32],
            enchantments: [0; 25],
            id: 313,
            count: 1,
            data: 429,
        },
    ];
    hit(&mut game, a, t);
    assert!((game.players[&t].vitals.precise_health() - 18.4).abs() < 0.0001);
    assert_eq!(game.players[&t].armor, [ItemStack::default(); 4]);
    assert_eq!(game.players[&a].inventory[0], ItemStack::default());
    game.shutdown().unwrap();
    drop(game);
    let store = aetheris_storage::ChunkStore::open(&dir.path().join("world"), 0).unwrap();
    let mut key = [0; 17];
    key[1..].copy_from_slice(uuid::Uuid::from_u128(931).as_bytes());
    let saved = store.load_inventory(key).unwrap().unwrap();
    assert!((saved.vitals.unwrap().precise_health() - 18.4).abs() < 0.0001);
    assert!(saved.armor.iter().all(|item| item.id == 0));
}
