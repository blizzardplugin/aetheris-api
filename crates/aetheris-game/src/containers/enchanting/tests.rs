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
        id: 267,
        count: 1,
        data: 100,
        name: [0; 32],
        enchantments: [0; 25],
    });
    game.container_at_mut(POS).unwrap().items[1] = inventory::stored(ItemStack {
        id: 351,
        count: 3,
        data: 4,
        name: [0; 32],
        enchantments: [0; 25],
    });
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
    let old_level = stations::level(xp);
    assert_eq!(
        game.players[&id].experience,
        xp - (stations::xp_at(old_level) - stations::xp_at(old_level - 3))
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
