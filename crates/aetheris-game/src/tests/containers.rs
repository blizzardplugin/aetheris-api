//! Decisões reais do owner, com múltiplos jogadores e rollback antes do commit.
use super::*;
use aetheris_storage::{ContainerKind, StoredItem};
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
fn add(game: &mut Game, position: [i32; 3], kind: ContainerKind) {
    game.world
        .set_block(
            position[0],
            position[1] as u8,
            position[2],
            Block {
                id: if kind == ContainerKind::Chest { 54 } else { 61 },
                data: 2,
            },
        )
        .unwrap();
    game.add_container(position, kind);
}
fn proposal(game: &mut Game, id: ConnectionId, window: u8, slot: u16, item: ItemStack) {
    game.input(
        id,
        ClientPacket::ContainerSlot(game::ContainerSlot {
            window,
            slot,
            hotbar_hint: 0,
            item,
        }),
    );
}
fn chest_item(game: &Game, position: [i32; 3], slot: usize) -> ItemStack {
    inventory::item(
        game.containers[&ChunkPos::from_block(position[0], position[2])]
            .iter()
            .find(|c| c.position == position)
            .unwrap()
            .items[slot],
    )
}
#[test]
fn chest_split_merge_swaps_multiplayer_stale_and_timeout_never_create_items() {
    let (_dir, mut game, _side) = setup();
    let id = ConnectionId(701);
    joined(&mut game, id);
    let other = ConnectionId(702);
    joined(&mut game, other);
    game.players
        .get_mut(&other)
        .unwrap()
        .identity
        .as_mut()
        .unwrap()
        .uuid = uuid::Uuid::from_u128(702);
    game.players.get_mut(&id).unwrap().inventory[0] = item(264, 10);
    game.players.get_mut(&other).unwrap().inventory = [ItemStack::default(); 36];
    let pos = [2, 4, 2];
    add(&mut game, pos, ContainerKind::Chest);
    assert!(game.open_container(id, pos));
    assert!(game.open_container(other, pos));
    let window = game.players[&id].container.as_ref().unwrap().window;
    let other_window = game.players[&other].container.as_ref().unwrap().window;
    proposal(&mut game, id, window, 0, item(264, 6)); // destination first; still no mutation
    assert_eq!(chest_item(&game, pos, 0), ItemStack::default());
    proposal(&mut game, id, 0, 0, item(264, 4));
    assert_eq!(chest_item(&game, pos, 0), item(264, 6));
    assert_eq!(game.players[&id].inventory[0], item(264, 4));
    proposal(&mut game, other, 0, 0, item(264, 6)); // stale snapshot claims the entire stack
    proposal(&mut game, id, window, 0, item(264, 2));
    proposal(&mut game, id, 0, 0, item(264, 8));
    proposal(&mut game, other, other_window, 0, ItemStack::default()); // current source is only two
    game.now += Duration::from_secs(2);
    game.tick_containers();
    assert_eq!(game.players[&other].inventory[0], ItemStack::default());
    assert_eq!(chest_item(&game, pos, 0), item(264, 2));
    proposal(&mut game, other, other_window, 0, ItemStack::default());
    proposal(&mut game, other, 0, 0, item(264, 2));
    assert_eq!(game.players[&other].inventory[0], item(264, 2));
    assert_eq!(chest_item(&game, pos, 0), ItemStack::default());
    assert_eq!(
        game.players[&id].inventory[0].count + game.players[&other].inventory[0].count,
        10
    );
    game.shutdown().unwrap();
}
#[test]
fn inventory_listener_cancels_entire_transfer_and_close_discards_pending_proposals() {
    let (_dir, mut game, _side) = setup();
    let id = ConnectionId(711);
    joined(&mut game, id);
    game.players.get_mut(&id).unwrap().inventory[0] = item(264, 10);
    let pos = [2, 4, 2];
    add(&mut game, pos, ContainerKind::Chest);
    game.open_container(id, pos);
    let window = game.players[&id].container.as_ref().unwrap().window;
    game.events
        .inventory
        .register(PluginId(55), 0, false, |event| {
            event.cancelled = true;
            Ok(())
        })
        .unwrap();
    proposal(&mut game, id, 0, 0, ItemStack::default());
    proposal(&mut game, id, window, 0, item(264, 10));
    assert_eq!(game.players[&id].inventory[0], item(264, 10));
    assert_eq!(chest_item(&game, pos, 0), ItemStack::default());
    proposal(&mut game, id, 0, 0, ItemStack::default());
    game.close_container(id, true);
    assert!(game.players[&id].transfer.is_none());
    assert_eq!(game.players[&id].inventory[0], item(264, 10));
    game.shutdown().unwrap();
}
#[test]
fn double_chest_maps_second_half_and_breaking_one_half_closes_both_viewers() {
    let (_dir, mut game, _side) = setup();
    let id = ConnectionId(721);
    joined(&mut game, id);
    let left = [2, 4, 2];
    let right = [3, 4, 2];
    add(&mut game, left, ContainerKind::Chest);
    add(&mut game, right, ContainerKind::Chest);
    assert!(!game.chest_placement_valid([4, 4, 2], 54));
    assert!(game.open_container(id, right));
    assert_eq!(
        game.players[&id].container.as_ref().unwrap().positions,
        vec![left, right]
    );
    let window = game.players[&id].container.as_ref().unwrap().window;
    let original = game.players[&id].inventory[0];
    proposal(&mut game, id, window, 53, original);
    proposal(&mut game, id, 0, 0, ItemStack::default());
    assert_eq!(chest_item(&game, right, 26), original);
    game.break_block(id, 3, 4, 2);
    assert!(game.players[&id].container.is_none());
    assert_eq!(game.players[&id].inventory[0], ItemStack::default());
    assert!(
        game.entity_snapshots()
            .iter()
            .any(|e| e.kind == 0 && inventory::item(e.item) == original)
    );
    assert_eq!(game.containers[&ChunkPos { x: 0, z: 0 }].len(), 1);
    game.shutdown().unwrap();
}
#[test]
fn furnace_output_rejects_insertion_and_full_inventory_keeps_contents_as_world_items() {
    let (_dir, mut game, _side) = setup();
    let id = ConnectionId(731);
    joined(&mut game, id);
    let pos = [2, 4, 2];
    add(&mut game, pos, ContainerKind::Furnace);
    game.open_container(id, pos);
    let window = game.players[&id].container.as_ref().unwrap().window;
    proposal(&mut game, id, window, 2, item(1, 64));
    assert_eq!(chest_item(&game, pos, 2), ItemStack::default());
    game.containers.get_mut(&ChunkPos { x: 0, z: 0 }).unwrap()[0].items[0] = StoredItem {
        properties: Default::default(),
        repair_cost: 0,
        name: [0; 32],
        enchantments: [0; 25],
        id: 15,
        count: 1,
        data: 0,
    };
    game.players.get_mut(&id).unwrap().inventory = [item(264, 64); 36];
    game.break_block(id, 2, 4, 2);
    assert_eq!(game.world.block(2, 4, 2).unwrap().id, 0);
    assert!(
        game.entity_snapshots()
            .iter()
            .any(|e| e.kind == 0 && inventory::item(e.item) == item(15, 1))
    );
    assert_eq!(game.players[&id].inventory, [item(264, 64); 36]);
    game.shutdown().unwrap();
}
#[test]
fn survival_mining_consumption_durability_and_denied_creative_proposals() {
    let (_dir, mut game, _side) = setup();
    let id = ConnectionId(741);
    joined(&mut game, id);
    let p = game.players.get_mut(&id).unwrap();
    p.survival = true;
    p.inventory = [ItemStack::default(); 36];
    p.inventory[0] = item(270, 1);
    proposal(&mut game, id, 0, 1, item(264, 64));
    game.now += Duration::from_secs(2);
    game.tick_containers();
    assert_eq!(game.players[&id].inventory[1], ItemStack::default());
    game.world
        .set_block(2, 4, 2, Block { id: 1, data: 0 })
        .unwrap();
    game.break_block(id, 2, 4, 2);
    assert_eq!(game.world.block(2, 4, 2).unwrap().id, 1);
    game.start_mining(id, [2, 4, 2]);
    game.now += Duration::from_secs(3);
    game.break_block(id, 2, 4, 2);
    assert_eq!(game.world.block(2, 4, 2).unwrap().id, 0);
    assert_eq!(
        game.players[&id].inventory[0],
        ItemStack {
            properties: Default::default(),
            repair_cost: 0,
            name: [0; 32],
            enchantments: [0; 25],
            id: 270,
            count: 1,
            data: 1
        }
    );
    assert_eq!(game.players[&id].inventory[1], ItemStack::default());
    assert!(
        game.entity_snapshots()
            .iter()
            .any(|e| inventory::item(e.item) == item(4, 1))
    );
    game.players.get_mut(&id).unwrap().inventory[0] = item(5, 2);
    game.place_block(
        id,
        game::BlockUse {
            hit: [0.5; 3],
            x: 2,
            y: 3,
            z: 2,
            face: 1,
            item: item(5, 2),
            slot: 0,
        },
    );
    assert_eq!(game.world.block(2, 4, 2).unwrap().id, 5);
    assert_eq!(game.players[&id].inventory[0], item(5, 1));
    game.shutdown().unwrap();
}
#[test]
fn survival_armor_transfer_preserves_items_and_cannot_duplicate_damage_values() {
    let (_dir, mut game, _side) = setup();
    let id = ConnectionId(751);
    joined(&mut game, id);
    let p = game.players.get_mut(&id).unwrap();
    p.survival = true;
    p.inventory = [ItemStack::default(); 36];
    p.inventory[0] = item(310, 1);
    proposal(&mut game, id, 0x78, 0, item(310, 1));
    proposal(&mut game, id, 0, 0, ItemStack::default());
    assert_eq!(game.players[&id].armor[0], item(310, 1));
    assert_eq!(game.players[&id].inventory[0], ItemStack::default());
    proposal(
        &mut game,
        id,
        0,
        0,
        ItemStack {
            properties: Default::default(),
            repair_cost: 0,
            name: [0; 32],
            enchantments: [0; 25],
            id: 310,
            count: 1,
            data: 1,
        },
    );
    proposal(&mut game, id, 0x78, 0, ItemStack::default());
    game.now += Duration::from_secs(2);
    game.tick_containers();
    assert_eq!(game.players[&id].armor[0], item(310, 1));
    assert_eq!(game.players[&id].inventory[0], ItemStack::default());
    game.shutdown().unwrap();
}

#[test]
fn delayed_close_cannot_close_new_window_and_pairing_reopens_the_correct_layout() {
    let (_dir, mut game, _side) = setup();
    let id = ConnectionId(761);
    joined(&mut game, id);
    let left = [2, 4, 2];
    let right = [3, 4, 2];
    add(&mut game, left, ContainerKind::Chest);
    game.open_container(id, left);
    let old = game.players[&id].container.as_ref().unwrap().window;
    game.open_container(id, left);
    let new = game.players[&id].container.as_ref().unwrap().window;
    assert_ne!(old, new);
    game.input(id, ClientPacket::ContainerClose(old));
    assert_eq!(game.players[&id].container.as_ref().unwrap().window, new);
    add(&mut game, right, ContainerKind::Chest);
    assert!(game.players[&id].container.is_none());
    game.open_container(id, right);
    assert_eq!(
        game.players[&id]
            .container
            .as_ref()
            .unwrap()
            .positions
            .len(),
        2
    );
    game.shutdown().unwrap();
}

#[test]
fn missing_or_orphaned_block_entities_are_rejected_instead_of_becoming_empty_chests() {
    let (_dir, mut game, _side) = setup();
    let pos = ChunkPos { x: 0, z: 0 };
    game.world
        .set_block(2, 4, 2, Block { id: 54, data: 2 })
        .unwrap();
    assert!(!crate::containers::validate_chunk(
        &mut game.world,
        pos,
        &[]
    ));
    let state = vec![aetheris_storage::BlockContainer::empty(
        [2, 4, 2],
        ContainerKind::Chest,
    )];
    assert!(crate::containers::validate_chunk(
        &mut game.world,
        pos,
        &state
    ));
    game.world.set_block(2, 4, 2, Block::default()).unwrap();
    assert!(!crate::containers::validate_chunk(
        &mut game.world,
        pos,
        &state
    ));
    game.shutdown().unwrap();
}

#[test]
fn furnace_partial_collection_grants_xp_once_after_approval_and_persists_with_items() {
    let (dir, mut game, _side) = setup();
    let id = ConnectionId(1802);
    joined(&mut game, id);
    let p = game.players.get_mut(&id).unwrap();
    p.survival = true;
    p.inventory = [ItemStack::default(); 36];
    let pos = [2, 4, 2];
    add(&mut game, pos, ContainerKind::Furnace);
    game.container_at_mut(pos).unwrap().items[2] = inventory::stored(item(266, 3));
    assert!(game.open_container(id, pos));
    let window = game.players[&id].container.as_ref().unwrap().window;
    proposal(&mut game, id, window, 2, item(266, 1));
    assert_eq!(game.players[&id].experience, 0); // incomplete proposal cannot grant XP
    proposal(&mut game, id, 0, 0, item(266, 2));
    assert_eq!(game.players[&id].experience, 2);
    assert_eq!(chest_item(&game, pos, 2), item(266, 1));
    proposal(&mut game, id, window, 2, item(266, 1));
    proposal(&mut game, id, 0, 0, item(266, 2));
    assert_eq!(game.players[&id].experience, 2); // repeated final state is not another extraction
    game.events
        .inventory
        .register(PluginId(1802), 0, false, |event| {
            event.cancelled = true;
            Ok(())
        })
        .unwrap();
    proposal(&mut game, id, window, 2, ItemStack::default());
    proposal(&mut game, id, 0, 0, item(266, 3));
    assert_eq!(game.players[&id].experience, 2);
    assert_eq!(chest_item(&game, pos, 2), item(266, 1));
    game.events.inventory.remove_owner(PluginId(1802));
    proposal(&mut game, id, window, 2, ItemStack::default());
    proposal(&mut game, id, 0, 0, item(266, 3));
    assert_eq!(game.players[&id].experience, 3);
    assert_eq!(chest_item(&game, pos, 2), ItemStack::default());
    // Re-inserting an ingot into the output cannot manufacture another XP withdrawal.
    proposal(&mut game, id, 0, 0, item(266, 2));
    proposal(&mut game, id, window, 2, item(266, 1));
    game.now += Duration::from_secs(2);
    game.tick_containers();
    assert_eq!(game.players[&id].inventory[0], item(266, 3));
    assert_eq!(game.players[&id].experience, 3);
    game.close_container(id, false);
    let chest = [3, 4, 2];
    add(&mut game, chest, ContainerKind::Chest);
    game.container_at_mut(chest).unwrap().items[0] = inventory::stored(item(266, 2));
    assert!(game.open_container(id, chest));
    let window = game.players[&id].container.as_ref().unwrap().window;
    proposal(&mut game, id, window, 0, ItemStack::default());
    proposal(&mut game, id, 0, 0, item(266, 5));
    assert_eq!(game.players[&id].experience, 3); // ordinary transfers have no furnace reward
    game.close_container(id, false);
    let key = inventory::key(game.players[&id].identity.as_ref().unwrap());
    game.shutdown().unwrap();
    drop(game);
    let store = ChunkStore::open(&dir.path().join("world"), 0).unwrap();
    assert_eq!(store.load_simulation().unwrap().players[0].experience, 3);
    assert_eq!(
        store.load_inventory(key).unwrap().unwrap().slots[0],
        inventory::stored(item(266, 5))
    );
    assert_eq!(
        store
            .load_containers(ChunkPos { x: 0, z: 0 })
            .unwrap()
            .iter()
            .find(|c| c.position == pos)
            .unwrap()
            .items[2]
            .id,
        0
    );
}
