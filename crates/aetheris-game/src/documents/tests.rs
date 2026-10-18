use super::*;
use crate::tests::{joined, setup};
use aetheris_plugin_api::PluginId;
fn hold(g: &mut Game, item: ItemStack) {
    let p = g.players.get_mut(&ConnectionId(1)).unwrap();
    p.inventory[0] = item;
    p.hotbar[0] = Some(0);
    p.selected = 0;
}
#[test]
fn books_split_conservatively_edit_by_uuid_seal_and_limit_copy_generations() {
    let (_d, mut g, _n) = setup();
    let id = ConnectionId(1);
    joined(&mut g, id);
    g.players.get_mut(&id).unwrap().inventory = [ItemStack::default(); 36];
    hold(&mut g, plain(340, 2));
    let first = g.create_book(id).unwrap();
    assert_eq!(
        g.players[&id]
            .inventory
            .iter()
            .map(|i| u32::from(i.count))
            .sum::<u32>(),
        2
    );
    g.edit_book(id, 1, BookEdit::Page(0, "Engenharia brasileira 🇧🇷".into()))
        .unwrap();
    let before = g.players[&id].inventory;
    assert!(
        g.edit_book(id, 1, BookEdit::Sign("Obsoleto".into()))
            .is_err()
    );
    assert_eq!(g.players[&id].inventory, before);
    let owner = g.players[&id].identity.as_ref().unwrap().uuid;
    g.players
        .get_mut(&id)
        .unwrap()
        .identity
        .as_mut()
        .unwrap()
        .uuid = uuid::Uuid::from_u128(9);
    assert!(
        g.edit_book(id, 2, BookEdit::Sign("Outra pessoa".into()))
            .is_err()
    );
    g.players
        .get_mut(&id)
        .unwrap()
        .identity
        .as_mut()
        .unwrap()
        .uuid = owner;
    assert!(
        g.edit_book(id, 2, BookEdit::Page(0, "x".repeat(1025)))
            .is_err()
    );
    g.edit_book(id, 2, BookEdit::Add("Segunda página".into()))
        .unwrap();
    g.edit_book(id, 3, BookEdit::Sign("Caderno BR".into()))
        .unwrap();
    assert!(
        g.edit_book(id, 4, BookEdit::Append("forjado".into()))
            .is_err()
    );
    let copy = g.copy_book(id).unwrap();
    assert_ne!(first, copy);
    assert_eq!(g.dynamics.documents.books[1].generation, 1);
    let copy_item = g.players[&id]
        .inventory
        .iter()
        .find(|i| i.properties.book_id == copy)
        .copied()
        .unwrap();
    hold(&mut g, copy_item);
    g.players.get_mut(&id).unwrap().inventory[2] = plain(340, 1);
    let second = g.copy_book(id).unwrap();
    let item = g.players[&id]
        .inventory
        .iter()
        .find(|i| i.properties.book_id == second)
        .copied()
        .unwrap();
    hold(&mut g, item);
    g.players.get_mut(&id).unwrap().inventory[3] = plain(340, 1);
    assert!(g.copy_book(id).is_err());
    assert_eq!(
        g.read_book(id).unwrap().pages[0],
        "Engenharia brasileira 🇧🇷"
    );
    assert!(g.dynamics.snapshot().valid());
}
#[test]
fn book_creation_edits_and_map_creation_roll_back_on_inventory_veto() {
    let (_d, mut g, _n) = setup();
    let id = ConnectionId(1);
    joined(&mut g, id);
    g.players.get_mut(&id).unwrap().inventory = [ItemStack::default(); 36];
    hold(&mut g, plain(340, 1));
    g.events
        .inventory
        .register(PluginId(901), 0, false, |e| {
            e.cancelled = true;
            Ok(())
        })
        .unwrap();
    assert!(g.create_book(id).is_err());
    assert!(g.dynamics.documents.is_empty());
    assert_eq!(g.players[&id].held_item(), plain(340, 1));
    g.events.inventory.remove_owner(PluginId(901));
    g.create_book(id).unwrap();
    let before = g.dynamics.documents.clone();
    let inv = g.players[&id].inventory;
    g.events
        .inventory
        .register(PluginId(902), 0, false, |e| {
            e.cancelled = true;
            Ok(())
        })
        .unwrap();
    assert!(
        g.edit_book(id, 1, BookEdit::Page(0, "vetado".into()))
            .is_err()
    );
    assert_eq!(g.dynamics.documents, before);
    assert_eq!(g.players[&id].inventory, inv);
    hold(&mut g, plain(395, 1));
    assert!(g.create_map(id).is_err());
    assert!(g.dynamics.documents.maps.is_empty());
}
#[test]
fn full_inventory_does_not_lose_books_or_maps_when_separating_a_stack() {
    let (_d, mut g, _n) = setup();
    let id = ConnectionId(1);
    joined(&mut g, id);
    g.players.get_mut(&id).unwrap().inventory = [ItemStack::default(); 36];
    g.players.get_mut(&id).unwrap().inventory = [plain(1, 64); 36];
    hold(&mut g, plain(340, 2));
    let before = g.players[&id].inventory;
    assert!(g.create_book(id).is_err());
    assert_eq!(g.players[&id].inventory, before);
    assert!(g.dynamics.documents.is_empty());
    hold(&mut g, plain(395, 2));
    let before = g.players[&id].inventory;
    assert!(g.create_map(id).is_err());
    assert_eq!(g.players[&id].inventory, before);
    assert!(g.dynamics.documents.is_empty());
}
#[test]
fn maps_render_only_visible_resident_surface_and_preserve_copies_when_zooming() {
    let (_d, mut g, _n) = setup();
    let id = ConnectionId(1);
    joined(&mut g, id);
    g.players.get_mut(&id).unwrap().inventory = [ItemStack::default(); 36];
    hold(&mut g, plain(395, 2));
    let map = g.create_map(id).unwrap();
    let chunks = g.world.loaded();
    for t in 1..=20 {
        g.tick = t;
        g.tick_documents();
    }
    assert_eq!(g.world.loaded(), chunks);
    let old = g.read_map(id).unwrap();
    let colored = old.pixels.iter().filter(|p| **p != 0).count();
    assert!(colored > 0 && colored <= 256, "{colored}");
    assert!(g.output.iter().any(
        |c| matches!(c,NetworkCommand::Send{packet,..}if packet[0]==0x3b&&packet.len()<=4140)
    ));
    g.copy_map(id).unwrap();
    assert_eq!(
        g.players[&id]
            .inventory
            .iter()
            .filter(|i| i.properties.map_id == map)
            .count(),
        2
    );
    g.players.get_mut(&id).unwrap().inventory[3] = plain(339, 8);
    let new = g.zoom_map(id).unwrap();
    assert_ne!(new, map);
    assert_eq!(g.read_map(id).unwrap().scale, 1);
    assert!(
        g.dynamics
            .documents
            .maps
            .iter()
            .any(|m| m.id == map && m.pixels.iter().filter(|p| **p != 0).count() == colored)
    );
    assert_eq!(g.players[&id].inventory[3], Default::default());
    assert_eq!(
        g.players[&id]
            .inventory
            .iter()
            .filter(|i| i.properties.map_id == map)
            .count(),
        1
    );
    g.dynamics.map_requests.clear();
    g.request_map(id, u64::MAX);
    assert!(g.dynamics.map_requests.is_empty());
}
#[test]
fn creative_proposals_cannot_forge_document_references_or_unbreakable_properties() {
    let (_d, mut g, _n) = setup();
    let id = ConnectionId(1);
    joined(&mut g, id);
    g.players.get_mut(&id).unwrap().inventory = [ItemStack::default(); 36];
    let mut item = plain(276, 1);
    item.properties.unbreakable = true;
    g.container_slot(
        id,
        game::ContainerSlot {
            window: 0,
            slot: 0,
            hotbar_hint: 65535,
            item,
        },
        true,
    );
    assert_eq!(g.players[&id].inventory[0], Default::default());
    let mut map = plain(358, 1);
    map.properties.map_id = 99;
    g.container_slot(
        id,
        game::ContainerSlot {
            window: 0,
            slot: 0,
            hotbar_hint: 65535,
            item: map,
        },
        true,
    );
    assert_eq!(g.players[&id].inventory[0], Default::default());
}
#[test]
fn lore_dye_and_unbreakable_are_authoritative_and_do_not_change_plain_items() {
    let (_d, mut g, _n) = setup();
    let id = ConnectionId(1);
    joined(&mut g, id);
    g.players.get_mut(&id).unwrap().inventory = [ItemStack::default(); 36];
    hold(&mut g, plain(299, 1));
    g.item_property(id, &["color".into(), "123456".into()])
        .unwrap();
    g.item_property(id, &["lore".into(), "Brasil\\nAPI 84".into()])
        .unwrap();
    g.item_property(id, &["unbreakable".into(), "true".into()])
        .unwrap();
    let mut item = g.players[&id].held_item();
    crate::survival::combat::wear(&mut item, 1000);
    assert_eq!(item.data, 0);
    assert_eq!(item.properties.color, Some(0x123456));
    assert_eq!(item.properties.lore_text(), Some("Brasil\nAPI 84"));
    let round = inventory::item(inventory::stored(item));
    assert_eq!(round, item);
    assert_eq!(transactions::item(item).properties, item.properties);
    hold(&mut g, plain(1, 1));
    assert!(
        g.item_property(id, &["color".into(), "ffffff".into()])
            .is_err()
    );
    assert_eq!(g.players[&id].held_item(), plain(1, 1));
}
#[test]
fn frames_transfer_complete_item_rotate_drop_and_require_possession_for_map_requests() {
    let (_d, mut g, _n) = setup();
    let id = ConnectionId(1);
    joined(&mut g, id);
    g.players.get_mut(&id).unwrap().inventory = [ItemStack::default(); 36];
    hold(&mut g, plain(395, 1));
    let map = g.create_map(id).unwrap();
    let item = g.players[&id].held_item();
    let pos = [2, 4, 2];
    g.world
        .set_block(2, 4, 1, Block { id: 1, data: 0 })
        .unwrap();
    g.world
        .set_block(2, 4, 2, Block { id: 199, data: 0 })
        .unwrap();
    g.add_container(pos, aetheris_storage::ContainerKind::ItemFrame);
    let use_item = game::BlockUse {
        hit: [0.5; 3],
        x: 2,
        y: 4,
        z: 2,
        face: 3,
        slot: 0,
        item,
    };
    assert!(g.use_item_frame(id, use_item));
    assert_eq!(g.players[&id].held_item(), Default::default());
    assert_eq!(
        g.container_at(pos).unwrap().items[0],
        inventory::stored(item)
    );
    let now = g.players[&id].held_item();
    assert!(g.use_item_frame(
        id,
        game::BlockUse {
            item: now,
            ..use_item
        }
    ));
    assert_eq!(g.container_at(pos).unwrap().burn, 1);
    assert!(!g.open_container(id, pos));
    g.dynamics.map_requests.clear();
    g.dynamics.map_cooldowns.clear();
    g.request_map(id, map);
    assert!(!g.dynamics.map_requests.is_empty());
    let packets = g.tile_packet(pos).unwrap();
    assert!(packets.windows(8).any(|s| s == b"map_uuid"));
    g.drop_frame_item(id, pos, plain(264, 1));
    assert_eq!(
        g.container_at(pos).unwrap().items[0],
        inventory::stored(item)
    );
    g.drop_frame_item(id, pos, item);
    assert_eq!(g.container_at(pos).unwrap().items[0], Default::default());
    assert!(
        g.dynamics
            .entities
            .values()
            .any(|e| e.item == inventory::stored(item))
    );
    g.dynamics.map_requests.clear();
    g.dynamics.map_cooldowns.clear();
    g.request_map(id, map);
    assert!(g.dynamics.map_requests.is_empty());
}
#[test]
fn frame_veto_and_lost_support_preserve_or_drop_exactly_the_displayed_item() {
    let (_d, mut g, _n) = setup();
    let id = ConnectionId(1);
    joined(&mut g, id);
    g.players.get_mut(&id).unwrap().inventory = [ItemStack::default(); 36];
    let mut item = plain(276, 1);
    item.properties.unbreakable = true;
    hold(&mut g, item);
    let pos = [2, 4, 2];
    g.world
        .set_block(2, 4, 1, Block { id: 1, data: 0 })
        .unwrap();
    let b = Block { id: 199, data: 0 };
    g.world.set_block(2, 4, 2, b).unwrap();
    g.add_container(pos, aetheris_storage::ContainerKind::ItemFrame);
    let use_item = game::BlockUse {
        hit: [0.5; 3],
        x: 2,
        y: 4,
        z: 2,
        face: 3,
        slot: 0,
        item,
    };
    g.events
        .world_inventory
        .register(PluginId(903), 0, false, |e| {
            e.cancelled = true;
            Ok(())
        })
        .unwrap();
    g.use_item_frame(id, use_item);
    assert_eq!(g.players[&id].held_item(), item);
    assert_eq!(g.container_at(pos).unwrap().items[0], Default::default());
    g.events.world_inventory.remove_owner(PluginId(903));
    g.use_item_frame(id, use_item);
    g.world.set_block(2, 4, 1, Block::default()).unwrap();
    g.update_item_frame(pos, b);
    assert!(g.container_at(pos).is_none());
    assert_eq!(g.world.resident_block(pos), Some(Block::default()));
    assert_eq!(
        g.dynamics
            .entities
            .values()
            .filter(|e| e.item == inventory::stored(item))
            .count(),
        1
    );
    assert_eq!(
        g.dynamics
            .entities
            .values()
            .filter(|e| e.item.id == 389)
            .count(),
        1
    );
}
#[test]
fn map_requests_during_streaming_and_multiple_ids_are_queued_without_starvation() {
    let (_d, mut g, _n) = setup();
    let id = ConnectionId(1);
    joined(&mut g, id);
    g.players.get_mut(&id).unwrap().inventory = [ItemStack::default(); 36];
    hold(&mut g, plain(395, 1));
    let first = g.create_map(id).unwrap();
    g.players.get_mut(&id).unwrap().inventory[1] = g.players[&id].inventory[0];
    hold(&mut g, plain(395, 1));
    let second = g.create_map(id).unwrap();
    g.dynamics.map_requests.clear();
    g.dynamics.map_cooldowns.clear();
    g.players.get_mut(&id).unwrap().phase = Phase::Streaming;
    g.input(id, ClientPacket::MapInfo(0));
    assert!(g.dynamics.map_requests.is_empty());
    g.input(id, ClientPacket::MapInfo(first));
    g.input(id, ClientPacket::MapInfo(second));
    assert_eq!(g.dynamics.map_requests[&id].len(), 2);
    g.output.clear();
    g.output_bytes = 0;
    g.tick_documents();
    g.tick_documents();
    let ids = g
        .output
        .iter()
        .filter_map(|c| match c {
            NetworkCommand::Send { packet, .. } if packet[0] == 0x3b => {
                Some(u64::from_be_bytes(packet[1..9].try_into().unwrap()))
            }
            _ => None,
        })
        .collect::<BTreeSet<_>>();
    assert_eq!(ids, BTreeSet::from([first, second]));
}
#[test]
fn independent_worlds_do_not_reuse_client_texture_ids_and_reject_foreign_document_items() {
    let (_da, mut a, _na) = setup();
    let (_db, mut b, _nb) = setup();
    let id = ConnectionId(1);
    joined(&mut a, id);
    joined(&mut b, id);
    a.players.get_mut(&id).unwrap().inventory = [ItemStack::default(); 36];
    b.players.get_mut(&id).unwrap().inventory = [ItemStack::default(); 36];
    hold(&mut a, plain(395, 1));
    hold(&mut b, plain(395, 1));
    let a_map = a.create_map(id).unwrap();
    let b_map = b.create_map(id).unwrap();
    assert_ne!(a_map, b_map);
    let foreign = a.players[&id].held_item();
    assert!(
        b.spawn_item(
            foreign,
            Position {
                x: 0.5,
                y: 4.0,
                z: 0.5
            }
        )
        .is_none()
    );
    assert!(b.dynamics.entities.is_empty());
    assert!(
        a.spawn_item(
            foreign,
            Position {
                x: 0.5,
                y: 4.0,
                z: 0.5
            }
        )
        .is_some()
    );
}

#[test]
fn imported_foreign_dimension_maps_keep_pixels_without_wrong_markers_or_zoom_costs() {
    let (_d, mut g, _n) = setup();
    let id = ConnectionId(1);
    joined(&mut g, id);
    g.players.get_mut(&id).unwrap().inventory = [Default::default(); 36];
    hold(&mut g, plain(395, 1));
    let map = g.create_map(id).unwrap();
    let doc = g
        .dynamics
        .documents
        .maps
        .iter_mut()
        .find(|m| m.id == map)
        .unwrap();
    doc.locked = true;
    doc.pixels.fill(0x123456ff);
    g.players.get_mut(&id).unwrap().inventory[3] = plain(339, 8);
    let inventory = g.players[&id].inventory;
    g.output.clear();
    for tick in 1..=20 {
        g.tick = tick;
        g.tick_documents();
    }
    assert!(
        g.read_map(id)
            .unwrap()
            .pixels
            .iter()
            .all(|p| *p == 0x123456ff)
    );
    let packets: Vec<_> = g
        .output
        .iter()
        .filter_map(|c| {
            if let NetworkCommand::Send { packet, .. } = c {
                (packet[0] == 0x3b).then_some(packet)
            } else {
                None
            }
        })
        .collect();
    assert!(!packets.is_empty());
    assert!(packets.iter().all(|p| p[14..18] == [0; 4]));
    assert!(g.zoom_map(id).is_err());
    assert_eq!(g.players[&id].inventory, inventory);
    assert!(g.dynamics.snapshot().valid());
    g.shutdown().unwrap();
}
