use super::*;
use crate::tests::{joined, setup};
use aetheris_plugin_api::PluginId;
fn item(id: u16, count: u8, data: u16) -> aetheris_storage::StoredItem {
    aetheris_storage::StoredItem {
        properties: Default::default(),
        repair_cost: 0,
        name: [0; 32],
        enchantments: [0; 25],
        id,
        count,
        data,
    }
}
fn add(game: &mut Game, at: [i32; 3], kind: ContainerKind) {
    let block = match kind {
        ContainerKind::Chest => 54,
        ContainerKind::Furnace => 61,
        ContainerKind::Hopper => 154,
        ContainerKind::Dropper => 125,
        ContainerKind::Dispenser => 23,
        ContainerKind::Brewing => 117,
        ContainerKind::Anvil => 145,
        ContainerKind::Enchanting => 116,
        ContainerKind::ItemFrame => 199,
    };
    game.world
        .set_block(at[0], at[1] as u8, at[2], Block { id: block, data: 0 })
        .unwrap();
    game.add_container(at, kind);
}
#[test]
fn hopper_transfers_real_items_with_cooldown_and_native_veto_is_atomic() {
    let (_dir, mut game, _side) = setup();
    let top = [2, 5, 2];
    let hopper = [2, 4, 2];
    let bottom = [2, 3, 2];
    for (p, k) in [
        (top, ContainerKind::Chest),
        (hopper, ContainerKind::Hopper),
        (bottom, ContainerKind::Chest),
    ] {
        add(&mut game, p, k);
    }
    game.container_at_mut(top).unwrap().items[0] = item(264, 3, 0);
    game.events
        .world_inventory
        .register(PluginId(90), 0, false, |e| {
            assert_eq!(e.changes.len(), 2);
            e.cancelled = true;
            Ok(())
        })
        .unwrap();
    game.tick_containers();
    assert_eq!(game.container_at(top).unwrap().items[0].count, 3);
    assert_eq!(game.container_at(hopper).unwrap().items[0].id, 0);
    game.events.world_inventory.remove_owner(PluginId(90));
    for t in 1..45 {
        game.tick = t;
        game.tick_containers();
    }
    assert_eq!(game.container_at(top).unwrap().items[0].id, 0);
    assert_eq!(game.container_at(bottom).unwrap().items[0], item(264, 3, 0));
    assert!(
        game.container_at(hopper)
            .unwrap()
            .items
            .iter()
            .all(|i| i.id == 0)
    );
    game.shutdown().unwrap();
}
#[test]
fn brewing_requires_400_ticks_and_consumes_ingredient_once_for_three_bottles() {
    let (dir, mut game, _side) = setup();
    let at = [2, 4, 2];
    add(&mut game, at, ContainerKind::Brewing);
    for i in 0..3 {
        game.container_at_mut(at).unwrap().items[i] = item(373, 1, 4);
    }
    game.container_at_mut(at).unwrap().items[3] = item(353, 2, 0);
    for t in 1..400 {
        game.tick = t;
        game.tick_containers();
    }
    assert_eq!(game.container_at(at).unwrap().items[0].data, 4);
    assert_eq!(game.container_at(at).unwrap().cook, 399);
    game.tick_containers();
    assert!(
        game.container_at(at).unwrap().items[..3]
            .iter()
            .all(|i| i.id == 373 && i.data == 14)
    );
    assert_eq!(game.container_at(at).unwrap().items[3].count, 1);
    game.shutdown().unwrap();
    drop(game);
    let store = ChunkStore::open(&dir.path().join("world"), 0).unwrap();
    let state = store.load_containers(ChunkPos { x: 0, z: 0 }).unwrap();
    assert_eq!(state[0].items[0].data, 14);
}
#[test]
fn dispenser_activates_only_on_rising_edge_and_veto_keeps_inventory() {
    let (_dir, mut game, _side) = setup();
    let at = [3, 4, 3];
    add(&mut game, at, ContainerKind::Dispenser);
    game.container_at_mut(at).unwrap().items[0] = item(262, 3, 0);
    game.world
        .set_block(4, 4, 3, Block { id: 152, data: 0 })
        .unwrap();
    for _ in 0..4 {
        game.tick_containers();
    }
    assert_eq!(game.container_at(at).unwrap().items[0].count, 3);
    game.tick_containers();
    assert_eq!(game.container_at(at).unwrap().items[0].count, 2);
    game.tick_containers();
    assert_eq!(game.container_at(at).unwrap().items[0].count, 2);
    assert_eq!(
        game.dynamics
            .entities
            .values()
            .filter(|e| e.kind == 80)
            .count(),
        1
    );
    game.events
        .world_inventory
        .register(PluginId(91), 0, false, |e| {
            e.cancelled = true;
            Ok(())
        })
        .unwrap();
    assert!(!game.activate_dispenser(at));
    assert_eq!(game.container_at(at).unwrap().items[0].count, 2);
    game.shutdown().unwrap();
}
#[test]
fn enchant_and_anvil_charge_xp_only_after_all_listeners_allow_the_operation() {
    let (dir, mut game, _side) = setup();
    let id = ConnectionId(1201);
    joined(&mut game, id);
    game.players.get_mut(&id).unwrap().survival = true;
    game.grant_experience(id, 100);
    let at = [2, 4, 2];
    add(&mut game, at, ContainerKind::Enchanting);
    game.container_at_mut(at).unwrap().items[0] = item(267, 1, 0);
    game.container_at_mut(at).unwrap().items[1] = item(351, 2, 4);
    assert!(game.open_container(id, at));
    game.events
        .inventory
        .register(PluginId(92), 0, false, |e| {
            if e.action == InventoryAction::Crafting {
                e.cancelled = true;
            }
            Ok(())
        })
        .unwrap();
    game.tick_containers();
    let window = game.players[&id].container.as_ref().unwrap().window;
    let offers = game.players[&id]
        .container
        .as_ref()
        .unwrap()
        .offers
        .unwrap();
    let proposed = enchanting::result(offers.input, offers.choices[0]);
    let choice = game::ContainerSlot {
        window,
        slot: 0,
        hotbar_hint: 0,
        item: proposed,
    };
    game.select_enchantment(id, choice);
    assert_eq!(
        game.players[&id].station.as_ref().unwrap().items[0].enchantments,
        [0; 25]
    );
    assert_eq!(game.players[&id].experience, 100);
    game.events.inventory.remove_owner(PluginId(92));
    game.tick_containers();
    game.select_enchantment(id, choice);
    assert_eq!(
        game.players[&id].station.as_ref().unwrap().items[0].enchantments,
        proposed.enchantments
    );
    assert_eq!(
        game.players[&id].station.as_ref().unwrap().items[1].count,
        1
    );
    assert!(game.players[&id].experience < 100);
    let charged = game.players[&id].experience;
    game.tick_containers();
    assert_eq!(game.players[&id].experience, charged);
    let key = inventory::key(game.players[&id].identity.as_ref().unwrap());
    game.close_container(id, false);
    game.shutdown().unwrap();
    drop(game);
    let store = ChunkStore::open(&dir.path().join("world"), 0).unwrap();
    assert_eq!(
        store
            .load_inventory(key)
            .unwrap()
            .unwrap()
            .slots
            .iter()
            .find(|i| i.id == 267)
            .unwrap()
            .enchantments,
        proposed.enchantments
    );
    assert_eq!(
        store.load_simulation().unwrap().players[0].experience,
        charged
    );
}
#[test]
fn conservative_transfer_cannot_erase_or_forge_enchantments() {
    let (_dir, mut game, _side) = setup();
    let id = ConnectionId(1202);
    joined(&mut game, id);
    game.players.get_mut(&id).unwrap().survival = true;
    let mut original = inventory::item(item(267, 1, 0));
    original.enchantments[9] = 2;
    game.players.get_mut(&id).unwrap().inventory[0] = original;
    game.players.get_mut(&id).unwrap().inventory[1] = ItemStack::default();
    game.conservative_slot(
        id,
        game::ContainerSlot {
            window: 0,
            slot: 0,
            hotbar_hint: 65535,
            item: ItemStack::default(),
        },
    );
    game.conservative_slot(
        id,
        game::ContainerSlot {
            window: 0,
            slot: 1,
            hotbar_hint: 65535,
            item: inventory::item(item(267, 1, 0)),
        },
    );
    assert_eq!(game.players[&id].inventory[0], original);
    assert_eq!(game.players[&id].inventory[1], ItemStack::default());
    game.now += Duration::from_secs(2);
    game.tick_containers();
    assert_eq!(game.players[&id].inventory[0], original);
    game.shutdown().unwrap();
}

#[test]
fn hopper_furnace_routing_and_bucket_extraction_do_not_grant_player_xp() {
    let (_dir, mut game, _side) = setup();
    let id = ConnectionId(1803);
    joined(&mut game, id);
    game.players.get_mut(&id).unwrap().survival = true;
    let top = [2, 5, 2];
    let furnace = [2, 4, 2];
    let bottom = [2, 3, 2];
    let side = [3, 4, 2];
    add(&mut game, top, ContainerKind::Hopper);
    add(&mut game, furnace, ContainerKind::Furnace);
    add(&mut game, bottom, ContainerKind::Hopper);
    add(&mut game, side, ContainerKind::Hopper);
    game.world
        .set_block(3, 4, 2, Block { id: 154, data: 4 })
        .unwrap(); // points west
    game.container_at_mut(top).unwrap().items[0] = item(14, 2, 0);
    game.container_at_mut(side).unwrap().items[0] = item(263, 1, 0);
    for t in 1..=430 {
        game.tick = t;
        game.tick_containers();
    }
    assert_eq!(game.container_at(furnace).unwrap().items[0].id, 0);
    assert_eq!(game.container_at(top).unwrap().items[0].id, 0);
    assert_eq!(game.container_at(side).unwrap().items[0].id, 0);
    assert_eq!(game.container_at(bottom).unwrap().items[0], item(266, 2, 0));
    assert_eq!(game.players[&id].experience, 0);
    game.container_at_mut(furnace).unwrap().items[0] = item(14, 1, 0);
    game.container_at_mut(furnace).unwrap().items[1] = item(325, 1, 0);
    for t in 431..=450 {
        game.tick = t;
        game.tick_containers();
    }
    assert_eq!(game.container_at(furnace).unwrap().items[0], item(14, 1, 0)); // input cannot be extracted
    assert!(
        game.container_at(bottom)
            .unwrap()
            .items
            .contains(&item(325, 1, 0))
    );
    assert_eq!(game.players[&id].experience, 0);
    game.shutdown().unwrap();
}
