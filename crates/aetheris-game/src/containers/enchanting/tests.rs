use super::*;
use crate::tests::{joined, setup};
const POS: [i32; 3] = [2, 4, 2];
fn table(game: &mut Game) -> ConnectionId {
    let id = ConnectionId(1401);
    joined(game, id);
    game.players.get_mut(&id).unwrap().survival = true;
    game.grant_experience(id, 3000);
    game.world
        .set_block(2, 4, 2, Block { id: 116, data: 0 })
        .unwrap();
    game.add_container(POS, ContainerKind::Enchanting);
    game.container_at_mut(POS).unwrap().items[0] = inventory::stored(ItemStack {
        properties: Default::default(),
        repair_cost: 0,
        id: 267,
        count: 1,
        data: 100,
        name: [0; 32],
        enchantments: [0; 25],
    });
    game.container_at_mut(POS).unwrap().items[1] = inventory::stored(ItemStack {
        properties: Default::default(),
        repair_cost: 0,
        id: 351,
        count: 3,
        data: 4,
        name: [0; 32],
        enchantments: [0; 25],
    });
    let input = inventory::item(game.container_at(POS).unwrap().items[0]);
    game.players.get_mut(&id).unwrap().enchanting_seed = (1..10000)
        .find(|seed| {
            let c = choices(input, 0, *seed).unwrap();
            let r = c.map(|offer| result(input, offer));
            c.iter().all(|o| o.level > 0) && r[0] != r[1] && r[0] != r[2] && r[1] != r[2]
        })
        .unwrap();
    game.open_container(id, POS);
    id
}
fn select(game: &mut Game, id: ConnectionId, index: usize) -> ItemStack {
    let open = game.players[&id].container.as_ref().unwrap();
    let offers = open.offers.unwrap();
    let item = result(offers.input, offers.choices[index]);
    game.input(
        id,
        ClientPacket::ContainerSlot(game::ContainerSlot {
            window: open.window,
            slot: 0,
            hotbar_hint: 0,
            item,
        }),
    );
    item
}
#[test]
fn deposits_do_not_auto_enchant_and_selection_charges_only_the_selected_offer_once() {
    let (_dir, mut game, _side) = setup();
    let id = table(&mut game);
    let xp = game.players[&id].experience;
    game.tick_containers();
    assert_eq!(
        game.players[&id].station.as_ref().unwrap().items[0].enchantments,
        [0; 25]
    );
    assert_eq!(game.players[&id].experience, xp);
    let expected = select(&mut game, id, 2);
    assert_eq!(
        inventory::item(game.players[&id].station.as_ref().unwrap().items[0]),
        expected
    );
    assert_eq!(game.players[&id].station.as_ref().unwrap().items[1].id, 0);
    assert_eq!(
        game.players[&id].experience,
        stations::spend_levels(xp, 3).unwrap()
    );
    let charged = game.players[&id].experience;
    let window = game.players[&id].container.as_ref().unwrap().window;
    game.input(
        id,
        ClientPacket::ContainerSlot(game::ContainerSlot {
            window,
            slot: 0,
            hotbar_hint: 0,
            item: expected,
        }),
    );
    assert_eq!(game.players[&id].experience, charged);
    game.shutdown().unwrap();
}
#[test]
fn forged_enchantment_insufficient_lapis_and_owner_veto_do_not_charge_xp_or_items() {
    let (_dir, mut game, _side) = setup();
    let id = table(&mut game);
    let xp = game.players[&id].experience;
    let before = game.players[&id].station.as_ref().unwrap().items.clone();
    let window = game.players[&id].container.as_ref().unwrap().window;
    let mut forged = inventory::item(before[0]);
    forged.enchantments[9] = 5;
    game.input(
        id,
        ClientPacket::ContainerSlot(game::ContainerSlot {
            window,
            slot: 0,
            hotbar_hint: 0,
            item: forged,
        }),
    );
    assert_eq!(game.players[&id].station.as_ref().unwrap().items, before);
    game.players
        .get_mut(&id)
        .unwrap()
        .station
        .as_mut()
        .unwrap()
        .items[1]
        .count = 2;
    select(&mut game, id, 2);
    assert_eq!(
        game.players[&id].station.as_ref().unwrap().items[0],
        before[0]
    );
    game.players
        .get_mut(&id)
        .unwrap()
        .station
        .as_mut()
        .unwrap()
        .items[1]
        .count = 3;
    game.events
        .inventory
        .register(aetheris_plugin_api::PluginId(401), 0, false, |event| {
            event.cancelled = true;
            Ok(())
        })
        .unwrap();
    select(&mut game, id, 0);
    assert_eq!(game.players[&id].station.as_ref().unwrap().items, before);
    assert_eq!(game.players[&id].experience, xp);
    game.events
        .inventory
        .remove_owner(aetheris_plugin_api::PluginId(401));
    game.players.get_mut(&id).unwrap().experience = 0;
    select(&mut game, id, 0);
    assert_eq!(game.players[&id].station.as_ref().unwrap().items, before);
    game.shutdown().unwrap();
}
#[test]
fn bookshelf_changes_invalidate_old_offers_and_visible_shelves_are_capped_at_fifteen() {
    let (_dir, mut game, _side) = setup();
    let id = table(&mut game);
    let old = game.players[&id]
        .container
        .as_ref()
        .unwrap()
        .offers
        .unwrap();
    for dx in -2_i32..=2 {
        for dz in -2_i32..=2 {
            if dx.abs().max(dz.abs()) == 2 {
                for y in 4..=5 {
                    game.world
                        .set_block(2 + dx, y, 2 + dz, Block { id: 47, data: 0 })
                        .unwrap();
                }
            }
        }
    }
    assert_eq!(game.bookshelf_count(POS), 15);
    let window = game.players[&id].container.as_ref().unwrap().window;
    game.input(
        id,
        ClientPacket::ContainerSlot(game::ContainerSlot {
            window,
            slot: 0,
            hotbar_hint: 0,
            item: result(old.input, old.choices[0]),
        }),
    );
    assert_eq!(
        game.players[&id].station.as_ref().unwrap().items[0].enchantments,
        [0; 25]
    );
    let next = game.players[&id]
        .container
        .as_ref()
        .unwrap()
        .offers
        .unwrap();
    assert_eq!(next.choices[2].cost, 30);
    assert_eq!(next.shelves, 15);
    for dx in -1..=1 {
        for dz in -1..=1 {
            if dx != 0 || dz != 0 {
                game.world
                    .set_block(2 + dx, 4, 2 + dz, Block { id: 1, data: 0 })
                    .unwrap();
            }
        }
    }
    assert_eq!(game.bookshelf_count(POS), 0);
    game.shutdown().unwrap();
}

#[test]
fn offers_survive_reopen_and_restart_and_only_success_advances_the_seed() {
    let (dir, mut game, _side) = setup();
    let id = table(&mut game);
    let seed = game.players[&id].enchanting_seed;
    let original = game.players[&id]
        .container
        .as_ref()
        .unwrap()
        .offers
        .unwrap();
    game.refresh_enchantment_offers(id, true);
    assert_eq!(
        game.players[&id]
            .container
            .as_ref()
            .unwrap()
            .offers
            .unwrap(),
        original
    );
    game.close_container(id, false);
    game.open_container(id, POS);
    // Closing returns the item; compare deterministic offers directly for identical inputs.
    assert_eq!(
        choices(
            original.input,
            original.shelves,
            game.players[&id].enchanting_seed
        )
        .unwrap(),
        original.choices
    );
    game.checkpoint_extras();
    game.shutdown().unwrap();
    let store = aetheris_storage::ChunkStore::open(&dir.path().join("world"), 0).unwrap();
    assert_eq!(
        store.load_simulation().unwrap().players[0].enchanting_seed,
        seed
    );
}
#[test]
fn successful_selection_changes_seed_but_a_veto_does_not() {
    let (_dir, mut game, _side) = setup();
    let id = table(&mut game);
    let seed = game.players[&id].enchanting_seed;
    game.events
        .inventory
        .register(aetheris_plugin_api::PluginId(901), 0, false, |event| {
            event.cancelled = true;
            Ok(())
        })
        .unwrap();
    select(&mut game, id, 0);
    assert_eq!(game.players[&id].enchanting_seed, seed);
    game.events
        .inventory
        .remove_owner(aetheris_plugin_api::PluginId(901));
    select(&mut game, id, 0);
    assert_ne!(game.players[&id].enchanting_seed, seed);
    game.shutdown().unwrap();
}

#[test]
fn empty_low_power_options_do_not_hide_other_offers_or_allow_level_underflow() {
    let rod = ItemStack {
        id: 346,
        count: 1,
        ..Default::default()
    };
    let mut disabled = 0;
    let mut enabled = 0;
    for seed in 1..=1000 {
        let offers = choices(rod, 0, seed).unwrap();
        assert!(game::enchantment_offers(&offers).is_ok());
        for (index, offer) in offers.iter().enumerate() {
            if offer.level == 0 {
                assert_eq!(offer.cost, 0);
                disabled += 1;
            } else {
                assert!(offer.cost > index as u32);
                enabled += 1;
            }
        }
    }
    assert!(disabled > 0 && enabled > 0);
}

#[test]
fn knight_offset_shelves_use_the_diagonal_gap_and_not_an_unrelated_cardinal_gap() {
    let (_dir, mut game, _side) = setup();
    game.world
        .set_block(4, 4, 3, Block { id: 47, data: 0 })
        .unwrap();
    game.world
        .set_block(3, 4, 2, Block { id: 1, data: 0 })
        .unwrap();
    assert_eq!(game.bookshelf_count(POS), 1);
    game.world
        .set_block(3, 4, 3, Block { id: 1, data: 0 })
        .unwrap();
    assert_eq!(game.bookshelf_count(POS), 0);
    game.shutdown().unwrap();
}
