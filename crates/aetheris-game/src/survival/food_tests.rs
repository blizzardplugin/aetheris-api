use super::*;
use crate::tests::{joined, setup};
use aetheris_plugin_api::PluginId;
fn soup(game: &mut Game, id: ConnectionId, kind: u16) {
    joined(game, id);
    let p = game.players.get_mut(&id).unwrap();
    p.survival = true;
    p.inventory = [ItemStack {
        properties: Default::default(),
        repair_cost: 0,
        name: [0; 32],
        enchantments: [0; 25],
        id: 1,
        count: 64,
        data: 0,
    }; 36];
    p.inventory[0] = ItemStack {
        properties: Default::default(),
        repair_cost: 0,
        name: [0; 32],
        enchantments: [0; 25],
        id: kind,
        count: 1,
        data: 0,
    };
    p.vitals.food = 8;
    p.vitals.saturation = 0;
}
#[test]
fn all_soups_return_one_bowl_even_with_no_other_free_inventory_space() {
    for (kind, food, saturation) in [(282, 6, 720), (459, 6, 720), (413, 10, 1200)] {
        let (_dir, mut game, _side) = setup();
        let id = ConnectionId(920);
        soup(&mut game, id, kind);
        assert!(game.start_eating(id));
        game.now += EAT_TIME;
        game.finish_eating(id);
        let p = &game.players[&id];
        assert_eq!(
            p.inventory[0],
            ItemStack {
                properties: Default::default(),
                repair_cost: 0,
                name: [0; 32],
                enchantments: [0; 25],
                id: 281,
                count: 1,
                data: 0
            }
        );
        assert!(
            p.inventory[1..]
                .iter()
                .all(|item| item.id == 1 && item.count == 64)
        );
        assert_eq!(p.vitals.food, 8 + food);
        assert_eq!(p.vitals.saturation, saturation);
        let after = p.inventory;
        game.finish_eating(id);
        assert_eq!(game.players[&id].inventory, after);
        game.shutdown().unwrap();
    }
}
#[test]
fn consume_cancellation_time_selection_and_effectful_foods_do_not_grant_nutrition() {
    let (_dir, mut game, _side) = setup();
    let id = ConnectionId(921);
    soup(&mut game, id, 282);
    game.start_eating(id);
    game.now += EAT_TIME - Duration::from_millis(1);
    game.finish_eating(id);
    assert_eq!(game.players[&id].vitals.food, 8);
    game.start_eating(id);
    game.now += EAT_TIME;
    game.players.get_mut(&id).unwrap().selected = 1;
    game.finish_eating(id);
    assert_eq!(game.players[&id].inventory[0].id, 282);
    game.players.get_mut(&id).unwrap().selected = 0;
    game.events
        .inventory
        .register(PluginId(7), 0, false, |event| {
            assert_eq!(event.action, InventoryAction::Consume);
            event.cancelled = true;
            Ok(())
        })
        .unwrap();
    game.start_eating(id);
    game.now += EAT_TIME;
    game.finish_eating(id);
    assert_eq!(game.players[&id].vitals.food, 8);
    assert_eq!(game.players[&id].inventory[0].id, 282);
    for item in [
        ItemStack {
            properties: Default::default(),
            repair_cost: 0,
            name: [0; 32],
            enchantments: [0; 25],
            id: 349,
            count: 1,
            data: 3,
        },
        ItemStack {
            properties: Default::default(),
            repair_cost: 0,
            name: [0; 32],
            enchantments: [0; 25],
            id: 322,
            count: 1,
            data: 0,
        },
        ItemStack {
            properties: Default::default(),
            repair_cost: 0,
            name: [0; 32],
            enchantments: [0; 25],
            id: 375,
            count: 1,
            data: 0,
        },
    ] {
        assert!(food::value(item).is_some());
    }
    game.shutdown().unwrap();
}
#[test]
fn fish_variants_and_new_plain_food_have_distinct_validated_nutrition() {
    for (id, data, hunger, saturation) in [
        (349, 2, 1, 20),
        (350, 1, 6, 960),
        (350, 0, 5, 600),
        (396, 0, 6, 1440),
        (457, 0, 1, 120),
        (391, 0, 3, 480),
        (393, 0, 5, 720),
        (319, 0, 3, 60),
    ] {
        let food = food::value(ItemStack {
            properties: Default::default(),
            repair_cost: 0,
            name: [0; 32],
            enchantments: [0; 25],
            id,
            count: 1,
            data,
        })
        .unwrap();
        assert_eq!((food.hunger, food.saturation), (hunger, saturation));
    }
}
#[test]
fn corrected_drops_and_tool_wear_are_staged_without_damaging_held_armor() {
    let (_dir, mut game, _side) = setup();
    let id = ConnectionId(922);
    joined(&mut game, id);
    for (block, item, count) in [
        (47, 340, 3),
        (82, 337, 4),
        (89, 348, 2),
        (103, 360, 3),
        (60, 3, 1),
        (198, 3, 1),
    ] {
        let drop = drop_for(Block { id: block, data: 0 }, ItemStack::default()).unwrap();
        assert_eq!(drop.id, item);
        if block == 89 {
            assert!((2..=4).contains(&drop.count));
        } else if block == 103 {
            assert!((3..=7).contains(&drop.count));
        } else {
            assert_eq!(drop.count, count);
        }
    }
    let helmet = ItemStack {
        properties: Default::default(),
        repair_cost: 0,
        name: [0; 32],
        enchantments: [0; 25],
        id: 310,
        count: 1,
        data: 0,
    };
    let p = game.players.get_mut(&id).unwrap();
    p.survival = true;
    p.inventory = [ItemStack::default(); 36];
    p.inventory[0] = helmet;
    let block = Block { id: 3, data: 0 };
    game.world.set_block(1, 3, 0, block).unwrap();
    game.start_mining(id, [1, 3, 0]);
    game.now += Duration::from_secs(1);
    let next = game.prepare_break(id, [1, 3, 0], block).unwrap();
    assert_eq!(next[0], helmet);
    game.shutdown().unwrap();
}

#[test]
fn changing_equipment_away_and_back_cannot_keep_food_or_mining_progress() {
    let (_dir, mut game, _side) = setup();
    let id = ConnectionId(923);
    soup(&mut game, id, 282);
    game.start_eating(id);
    game.start_mining(id, [1, 3, 0]);
    game.input(
        id,
        ClientPacket::Equipment {
            entity: 0,
            item: ItemStack {
                properties: Default::default(),
                repair_cost: 0,
                name: [0; 32],
                enchantments: [0; 25],
                id: 1,
                count: 64,
                data: 0,
            },
            slot: 10,
            selected: 1,
        },
    );
    assert!(game.players[&id].eating.is_none());
    assert!(game.players[&id].mining.is_none());
    game.input(
        id,
        ClientPacket::Equipment {
            entity: 0,
            item: ItemStack {
                properties: Default::default(),
                repair_cost: 0,
                name: [0; 32],
                enchantments: [0; 25],
                id: 282,
                count: 1,
                data: 0,
            },
            slot: 9,
            selected: 0,
        },
    );
    game.now += EAT_TIME;
    game.finish_eating(id);
    assert_eq!(game.players[&id].inventory[0].id, 282);
    assert_eq!(game.players[&id].vitals.food, 8);
    game.shutdown().unwrap();
}
