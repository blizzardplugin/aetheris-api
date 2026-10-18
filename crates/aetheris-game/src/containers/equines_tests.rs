//! Operações reais de GUI, custódia, persistência e veto; não conceder itens por proposta.
use super::*;
use crate::tests::{joined, setup};
use aetheris_plugin_api::PluginId;
use aetheris_storage::{CompanionState, MobState};
fn stack(id: u16, count: u8) -> ItemStack {
    ItemStack {
        id,
        count,
        ..Default::default()
    }
}
fn actor(g: &mut Game) -> ConnectionId {
    let id = ConnectionId(3801);
    joined(g, id);
    let p = g.players.get_mut(&id).unwrap();
    p.survival = true;
    p.inventory = [ItemStack::default(); 36];
    p.position = Position {
        x: 1.5,
        y: 4.0,
        z: 1.5,
    };
    g.config.gameplay.mob_spawning = false;
    id
}
fn horse(g: &mut Game, id: ConnectionId, kind: u8) -> u64 {
    let eid = g
        .spawn_mob(
            kind,
            Position {
                x: 2.5,
                y: 4.0,
                z: 2.5,
            },
        )
        .unwrap();
    let owner = inventory::key(g.players[&id].identity.as_ref().unwrap());
    g.dynamics.entities.get_mut(&eid).unwrap().mob = Some(MobState {
        companion: Some(CompanionState {
            owner,
            sitting: false,
            collar: 14,
            cat_type: 0,
        }),
        ..Default::default()
    });
    g.dynamics.dirty = true;
    g.tick_entities();
    eid
}
fn use_item(g: &mut Game, id: ConnectionId, eid: u64, item: ItemStack) {
    g.players.get_mut(&id).unwrap().inventory[0] = item;
    g.now += Duration::from_millis(250);
    g.input(
        id,
        ClientPacket::Interact {
            action: 1,
            target: eid,
        },
    );
}
fn propose(g: &mut Game, id: ConnectionId, window: u8, index: u16, item: ItemStack) {
    g.input(
        id,
        ClientPacket::ContainerSlot(game::ContainerSlot {
            window,
            slot: index,
            hotbar_hint: 65535,
            item,
        }),
    );
}
fn window(g: &mut Game, id: ConnectionId, eid: u64) -> u8 {
    g.now += Duration::from_millis(250);
    g.open_equine(id, eid);
    g.players[&id].container.as_ref().unwrap().window
}

#[test]
fn upstream_boat_and_animal_seats_are_exclusive_and_exit_packet_routes_to_both() {
    let (_dir, mut g, _side) = setup();
    let id = actor(&mut g);
    let eid = horse(&mut g, id, 23);
    use_item(&mut g, id, eid, stack(329, 1));
    use_item(&mut g, id, eid, ItemStack::default());
    assert_eq!(g.ridden_entity(id), Some(eid));
    let boat = g
        .new_entity(90, [3.0, 4.0, 2.5], [0.0; 3], ItemStack::default(), 0)
        .unwrap();
    g.players.get_mut(&id).unwrap().seen_entities.insert(boat);
    g.now += Duration::from_millis(250);
    g.input(
        id,
        ClientPacket::Interact {
            action: 1,
            target: boat,
        },
    );
    assert_eq!(g.ridden_entity(id), Some(eid));
    assert_eq!(g.players[&id].riding, None);
    g.input(
        id,
        ClientPacket::Interact {
            action: 3,
            target: eid,
        },
    );
    assert_eq!(g.ridden_entity(id), None);
    g.players.get_mut(&id).unwrap().position = Position {
        x: 2.0,
        y: 4.0,
        z: 2.5,
    };
    g.now += Duration::from_millis(250);
    g.input(
        id,
        ClientPacket::Interact {
            action: 1,
            target: boat,
        },
    );
    assert_eq!(g.players[&id].riding, Some(boat));
    use_item(&mut g, id, eid, ItemStack::default());
    assert_eq!(g.ridden_entity(id), None);
    assert_eq!(g.players[&id].riding, Some(boat));
    g.input(
        id,
        ClientPacket::Interact {
            action: 3,
            target: boat,
        },
    );
    assert_eq!(g.players[&id].riding, None);
    assert_eq!(g.players[&id].flags & game::ENTITY_FLAG_RIDING, 0);
    g.shutdown().unwrap();
}

#[test]
fn cart_and_equine_windows_discard_cross_window_proposals_without_item_loss() {
    let (_dir, mut g, _side) = setup();
    let id = actor(&mut g);
    let eid = horse(&mut g, id, 23);
    let cart = g
        .new_entity(98, [2.5, 4.0, 1.5], [0.0; 3], ItemStack::default(), 0)
        .unwrap();
    let mut named = stack(329, 1);
    named.name[..4].copy_from_slice(b"Sela");
    named.enchantments[17] = 1;
    g.dynamics
        .entities
        .get_mut(&cart)
        .unwrap()
        .vehicle
        .as_mut()
        .unwrap()
        .items[0] = inventory::stored(named);
    g.players.get_mut(&id).unwrap().seen_entities.insert(cart);
    g.now += Duration::from_millis(250);
    g.input(
        id,
        ClientPacket::Interact {
            action: 1,
            target: cart,
        },
    );
    let cart_window = g.players[&id].container.as_ref().unwrap().window;
    assert_eq!(
        g.players[&id].container.as_ref().unwrap().vehicle,
        Some(cart)
    );
    // Encantamento num slot de entidade não seleciona oferta de mesa nem acessa positions[0].
    propose(&mut g, id, cart_window, 0, named);
    propose(&mut g, id, cart_window, 0, ItemStack::default());
    assert!(g.players[&id].transfer.is_some());
    let equine_window = window(&mut g, id, eid);
    assert!(g.players[&id].transfer.is_none());
    propose(&mut g, id, cart_window, 0, ItemStack::default());
    assert_eq!(
        g.players[&id].container.as_ref().unwrap().window,
        equine_window
    );
    assert_eq!(
        g.dynamics.entities[&cart].vehicle.as_ref().unwrap().items[0],
        inventory::stored(named)
    );
    assert_eq!(equines::equipment(&g.dynamics.entities[&eid]).saddle.id, 0);
    assert!(g.players[&id].inventory.iter().all(|i| i.id == 0));
    g.shutdown().unwrap();
}

#[test]
fn upstream_tnt_damage_respects_equine_armor_without_using_humanoid_slots() {
    let (_dir, mut g, _side) = setup();
    // A explosão exige terreno residente em todo o raio, inclusive além do chunk inicial.
    for x in -1..=1 {
        for z in -1..=1 {
            let pos = ChunkPos { x, z };
            if !g.world.contains(pos) {
                g.world
                    .insert(aetheris_world::Chunk::flat(pos), &[])
                    .unwrap();
            }
        }
    }
    let id = actor(&mut g);
    let eid = horse(&mut g, id, 23);
    use_item(&mut g, id, eid, stack(419, 1));
    g.events
        .damage
        .register(PluginId(902), 0, false, move |event| {
            if event.entity == eid {
                event.amount = 10;
            }
            Ok(())
        })
        .unwrap();
    let before = g.dynamics.entities[&eid].precise_health();
    assert!(g.rs_explode([3.5, 4.5, 2.5]));
    assert!((g.dynamics.entities[&eid].precise_health() - (before - 5.6)).abs() < 0.0001);
    assert_eq!(equines::equipment(&g.dynamics.entities[&eid]).armor.id, 419);
    assert!(g.dynamics.entities[&eid].armor.iter().all(|i| i.id == 0));
    g.shutdown().unwrap();
}
#[test]
fn saddle_metadata_armor_swaps_and_direct_equipment_preserve_custody() {
    let (_dir, mut g, _side) = setup();
    let id = actor(&mut g);
    let eid = horse(&mut g, id, 23);
    use_item(&mut g, id, eid, stack(329, 1));
    assert_eq!(g.players[&id].inventory[0], ItemStack::default());
    assert_eq!(
        equines::equipment(&g.dynamics.entities[&eid]).saddle.id,
        329
    );
    use_item(&mut g, id, eid, stack(417, 1));
    assert_eq!(equines::equipment(&g.dynamics.entities[&eid]).armor.id, 417);
    use_item(&mut g, id, eid, stack(419, 1));
    assert!(g.players[&id].inventory.iter().any(|i| i.id == 417));
    assert_eq!(equines::equipment(&g.dynamics.entities[&eid]).armor.id, 419);
    let packets: Vec<_> = g
        .output
        .iter()
        .filter_map(|command| match command {
            NetworkCommand::Send { id: to, packet } if *to == id => Some(packet.as_ref()),
            _ => None,
        })
        .collect();
    assert!(
        packets
            .iter()
            .any(|p| p.first() == Some(&0x22) && p.get(9) == Some(&0x50))
    );
    assert!(g.dynamics.snapshot().valid());
}
#[test]
fn entity_window_and_balanced_transfer_equip_and_remove_without_duplication() {
    let (_dir, mut g, _side) = setup();
    let id = actor(&mut g);
    let eid = horse(&mut g, id, 23);
    g.players.get_mut(&id).unwrap().inventory[9] = stack(329, 1);
    let win = window(&mut g, id, eid);
    propose(&mut g, id, 0, 9, ItemStack::default());
    assert_eq!(g.players[&id].inventory[9].id, 329);
    propose(&mut g, id, win, 0, stack(329, 1));
    assert_eq!(g.players[&id].inventory[9].id, 0);
    assert_eq!(
        equines::equipment(&g.dynamics.entities[&eid]).saddle.id,
        329
    );
    propose(&mut g, id, win, 0, ItemStack::default());
    propose(&mut g, id, 0, 9, stack(329, 1));
    assert_eq!(g.players[&id].inventory[9].id, 329);
    assert_eq!(equines::equipment(&g.dynamics.entities[&eid]).saddle.id, 0);
    assert_eq!(
        g.dynamics.entities[&eid].mob.as_ref().unwrap().saddled,
        None
    );
    propose(&mut g, id, win, 0, stack(329, 1));
    assert_eq!(equines::equipment(&g.dynamics.entities[&eid]).saddle.id, 0);
    g.now += Duration::from_secs(2);
    g.tick_containers();
    assert!(g.players[&id].transfer.is_none());
    assert_eq!(g.players[&id].inventory[9].id, 329);
}
#[test]
fn forged_slots_foreign_owner_unseen_and_babies_never_open_or_equip() {
    let (_dir, mut g, _side) = setup();
    let id = actor(&mut g);
    let eid = horse(&mut g, id, 24);
    use_item(&mut g, id, eid, stack(419, 1));
    assert_eq!(g.players[&id].inventory[0].id, 419);
    assert_eq!(equines::equipment(&g.dynamics.entities[&eid]).armor.id, 0);
    let win = window(&mut g, id, eid);
    propose(&mut g, id, win, 1, stack(419, 1));
    assert!(g.players[&id].transfer.is_none());
    propose(&mut g, id, win, 2, stack(264, 1));
    assert!(g.players[&id].transfer.is_none());
    g.close_container(id, false);
    g.players
        .get_mut(&id)
        .unwrap()
        .identity
        .as_mut()
        .unwrap()
        .uuid = uuid::Uuid::from_u128(55);
    g.open_equine(id, eid);
    assert!(g.players[&id].container.is_none());
    let id2 = ConnectionId(3802);
    joined(&mut g, id2);
    g.players.get_mut(&id2).unwrap().position = Position {
        x: 1.5,
        y: 4.0,
        z: 1.5,
    };
    g.tick_entities();
    g.dynamics.entities.get_mut(&eid).unwrap().animal = Some(aetheris_storage::AnimalState {
        growth_ticks: 100,
        ..Default::default()
    });
    g.open_equine(id2, eid);
    assert!(g.players[&id2].container.is_none());
}
#[test]
fn native_equipment_and_transfer_veto_preserve_both_inventories() {
    let (_dir, mut g, _side) = setup();
    let id = actor(&mut g);
    let eid = horse(&mut g, id, 23);
    g.events
        .entity_interact
        .register(PluginId(810), 0, false, |e| {
            e.cancelled = true;
            Ok(())
        })
        .unwrap();
    use_item(&mut g, id, eid, stack(419, 1));
    assert_eq!(g.players[&id].inventory[0].id, 419);
    assert!(
        g.dynamics.entities[&eid]
            .mob
            .as_ref()
            .unwrap()
            .equipment
            .is_none()
    );
    g.events.entity_interact.remove_owner(PluginId(810));
    let win = window(&mut g, id, eid);
    g.events
        .inventory
        .register(PluginId(811), 0, false, |e| {
            e.cancelled = true;
            Ok(())
        })
        .unwrap();
    propose(&mut g, id, 0, 0, ItemStack::default());
    propose(&mut g, id, win, 1, stack(419, 1));
    assert_eq!(g.players[&id].inventory[0].id, 419);
    assert_eq!(equines::equipment(&g.dynamics.entities[&eid]).armor.id, 0);
}
#[test]
fn donkey_chest_has_fifteen_real_cargo_slots_and_mule_accepts_same_layout() {
    for kind in [24, 25] {
        let (_dir, mut g, _side) = setup();
        let id = actor(&mut g);
        let eid = horse(&mut g, id, kind);
        use_item(&mut g, id, eid, stack(54, 2));
        assert_eq!(g.players[&id].inventory[0].count, 1);
        let eq = equines::equipment(&g.dynamics.entities[&eid]);
        assert!(eq.chested);
        assert_eq!(eq.items().len(), 17);
        g.now += Duration::from_millis(250);
        g.equip_equine_item(id, eid);
        assert_eq!(g.players[&id].inventory[0].count, 1);
        g.players.get_mut(&id).unwrap().inventory[9] = stack(264, 5);
        let win = window(&mut g, id, eid);
        propose(&mut g, id, 0, 9, stack(264, 2));
        propose(&mut g, id, win, 16, stack(264, 3));
        assert_eq!(g.players[&id].inventory[9].count, 2);
        assert_eq!(
            equines::equipment(&g.dynamics.entities[&eid]).cargo[14].count,
            3
        );
        g.close_container(id, false);
        assert_eq!(
            equines::equipment(&g.dynamics.entities[&eid]).cargo[14].count,
            3
        );
    }
}
#[test]
fn closing_disconnecting_and_out_of_range_cancel_unbalanced_proposals() {
    for reason in 0..4 {
        let (_dir, mut g, _side) = setup();
        let id = actor(&mut g);
        let eid = horse(&mut g, id, 23);
        g.players.get_mut(&id).unwrap().inventory[9] = stack(329, 1);
        let win = window(&mut g, id, eid);
        propose(&mut g, id, 0, 9, ItemStack::default());
        match reason {
            0 => g.input(id, ClientPacket::ContainerClose(win)),
            1 => g.cleanup(id),
            2 => {
                g.players.get_mut(&id).unwrap().position.x = 12.0;
                g.tick_containers();
            }
            _ => g.remove_world_entity(eid),
        }
        assert!(
            g.players
                .get(&id)
                .is_none_or(|p| p.transfer.is_none() && p.container.is_none())
        );
        if let Some(p) = g.players.get(&id) {
            assert_eq!(p.inventory[9].id, 329);
        }
    }
}
#[test]
fn equipment_and_inventory_restart_together_without_open_window() {
    let (dir, mut g, _side) = setup();
    let id = actor(&mut g);
    let eid = horse(&mut g, id, 23);
    let key = inventory::key(g.players[&id].identity.as_ref().unwrap());
    g.players.get_mut(&id).unwrap().inventory[9] = stack(419, 1);
    let win = window(&mut g, id, eid);
    propose(&mut g, id, win, 1, stack(419, 1));
    propose(&mut g, id, 0, 9, ItemStack::default());
    g.shutdown().unwrap();
    drop(g);
    let store = ChunkStore::open(&dir.path().join("world"), 0).unwrap();
    let saved = store.load_simulation().unwrap();
    assert_eq!(
        saved
            .entities
            .iter()
            .find(|e| e.id == eid)
            .unwrap()
            .mob
            .as_ref()
            .unwrap()
            .equipment
            .as_ref()
            .unwrap()
            .armor
            .id,
        419
    );
    assert_eq!(store.load_inventory(key).unwrap().unwrap().slots[9].id, 0);
    assert_eq!(
        &std::fs::read(dir.path().join("world/simulation.aesm")).unwrap()[..8],
        b"AESM0007"
    );
}
#[test]
fn saddle_cannot_be_removed_during_ride_and_death_releases_all_equipment_once() {
    let (_dir, mut g, _side) = setup();
    let id = actor(&mut g);
    let eid = horse(&mut g, id, 23);
    use_item(&mut g, id, eid, stack(329, 1));
    use_item(&mut g, id, eid, ItemStack::default());
    assert_eq!(g.ridden_entity(id), Some(eid));
    let win = window(&mut g, id, eid);
    propose(&mut g, id, win, 0, ItemStack::default());
    assert!(g.players[&id].transfer.is_none());
    g.players.get_mut(&id).unwrap().inventory[9] = stack(419, 1);
    propose(&mut g, id, 0, 9, ItemStack::default());
    propose(&mut g, id, win, 1, stack(419, 1));
    let mut dead = g.dynamics.entities[&eid].clone();
    dead.health = 0;
    g.kill_mob(dead);
    assert!(g.players[&id].container.is_none());
    assert_eq!(g.ridden_entity(id), None);
    for item in [329, 419] {
        assert_eq!(
            g.dynamics
                .entities
                .values()
                .filter(|e| e.kind == 0 && e.item.id == item)
                .map(|e| u32::from(e.item.count))
                .sum::<u32>(),
            1
        );
    }
}
#[test]
fn armor_changes_real_damage_and_never_shares_player_armor_slots() {
    let (_dir, mut g, _side) = setup();
    let id = actor(&mut g);
    let eid = horse(&mut g, id, 23);
    let before = g.players[&id].armor;
    use_item(&mut g, id, eid, stack(419, 1));
    let e = &g.dynamics.entities[&eid];
    assert_eq!(Game::mob_armor_damage(e, 10), 6);
    assert_eq!(g.players[&id].armor, before);
    g.players.get_mut(&id).unwrap().inventory[0] = stack(276, 1);
    g.now += Duration::from_secs(1);
    g.attack_mob(id, eid);
    assert!(g.dynamics.entities[&eid].health > 20);
}
#[test]
fn horse_window_does_not_accept_enchanting_proposals_or_crash_on_enchanted_saddles() {
    let (_dir, mut g, _side) = setup();
    let id = actor(&mut g);
    let eid = horse(&mut g, id, 23);
    let win = window(&mut g, id, eid);
    let mut named = stack(329, 1);
    named.enchantments[0] = 1;
    propose(&mut g, id, win, 0, named);
    assert_eq!(equines::equipment(&g.dynamics.entities[&eid]).saddle.id, 0);
    g.now += Duration::from_secs(2);
    g.tick_containers();
    assert!(g.players[&id].transfer.is_none());
}

#[test]
fn equipment_mirrors_cannot_grant_horse_armor_or_replace_slot_transactions() {
    let (_dir, mut g, _side) = setup();
    let id = actor(&mut g);
    let eid = horse(&mut g, id, 23);
    window(&mut g, id, eid);
    let before = g.players[&id].inventory;
    g.input(
        id,
        ClientPacket::ArmorEquipment {
            entity: eid,
            slots: [stack(419, 1); 4],
        },
    );
    g.input(
        id,
        ClientPacket::Equipment {
            entity: eid,
            item: stack(329, 1),
            slot: 0,
            selected: 0,
        },
    );
    assert!(g.players.contains_key(&id));
    assert_eq!(g.players[&id].inventory, before);
    assert_eq!(equines::equipment(&g.dynamics.entities[&eid]).armor.id, 0);
    assert_eq!(equines::equipment(&g.dynamics.entities[&eid]).saddle.id, 0);
}
#[test]
fn cargo_and_named_chest_drop_in_full_once() {
    let (_dir, mut g, _side) = setup();
    let id = actor(&mut g);
    let eid = horse(&mut g, id, 24);
    let mut chest = stack(54, 1);
    chest.name[..4].copy_from_slice(b"Baul");
    use_item(&mut g, id, eid, chest);
    g.players.get_mut(&id).unwrap().inventory[9] = stack(264, 3);
    let win = window(&mut g, id, eid);
    propose(&mut g, id, 0, 9, ItemStack::default());
    propose(&mut g, id, win, 2, stack(264, 3));
    let mut dead = g.dynamics.entities[&eid].clone();
    dead.health = 0;
    g.kill_mob(dead);
    assert!(!g.dynamics.entities.contains_key(&eid));
    let drops: Vec<_> = g
        .dynamics
        .entities
        .values()
        .filter(|e| e.kind == 0)
        .collect();
    assert_eq!(
        drops
            .iter()
            .filter(|e| e.item.id == 264)
            .map(|e| e.item.count)
            .sum::<u8>(),
        3
    );
    let dropped = drops.iter().find(|e| e.item.id == 54).unwrap();
    assert_eq!(&dropped.item.name[..4], b"Baul");
    assert_eq!(drops.iter().filter(|e| e.item.id == 54).count(), 1);
}

#[test]
fn exhausted_drop_capacity_retains_equipment_until_an_atomic_death_is_possible() {
    let (_dir, mut g, _side) = setup();
    let id = actor(&mut g);
    let eid = horse(&mut g, id, 24);
    use_item(&mut g, id, eid, stack(54, 1));
    let mut fillers = Vec::new();
    while g.dynamics.entities.len() < aetheris_storage::MAX_ENTITIES - 1 {
        fillers.push(
            g.new_entity(0, [3.5, 4.0, 3.5], [0.0; 3], stack(264, 1), 0)
                .unwrap(),
        );
    }
    let state = equines::equipment(&g.dynamics.entities[&eid]);
    let mut dead = g.dynamics.entities[&eid].clone();
    dead.health = 0;
    g.kill_mob(dead);
    assert!(g.dynamics.entities.contains_key(&eid));
    assert_eq!(equines::equipment(&g.dynamics.entities[&eid]), state);
    assert!(
        !g.dynamics
            .entities
            .values()
            .any(|e| e.kind == 0 && e.item.id == 54)
    );
    for filler in fillers {
        g.remove_world_entity(filler);
    }
    let mut dead = g.dynamics.entities[&eid].clone();
    dead.health = 0;
    g.kill_mob(dead);
    assert!(!g.dynamics.entities.contains_key(&eid));
    assert_eq!(
        g.dynamics
            .entities
            .values()
            .filter(|e| e.kind == 0 && e.item.id == 54)
            .count(),
        1
    );
}

#[test]
fn leaving_vehicle_closes_equipment_and_discards_an_unbalanced_pending_proposal() {
    let (_dir, mut g, _side) = setup();
    let id = actor(&mut g);
    let eid = horse(&mut g, id, 23);
    use_item(&mut g, id, eid, stack(329, 1));
    use_item(&mut g, id, eid, ItemStack::default());
    let win = window(&mut g, id, eid);
    g.players.get_mut(&id).unwrap().inventory[9] = stack(419, 1);
    propose(&mut g, id, 0, 9, ItemStack::default());
    g.input(
        id,
        ClientPacket::Interact {
            action: 3,
            target: eid,
        },
    );
    assert!(g.players[&id].container.is_none());
    assert!(g.players[&id].transfer.is_none());
    assert_eq!(g.ridden_entity(id), None);
    assert_eq!(g.players[&id].inventory[9].id, 419);
    assert_eq!(equines::equipment(&g.dynamics.entities[&eid]).armor.id, 0);
    propose(&mut g, id, win, 1, stack(419, 1));
    assert_eq!(equines::equipment(&g.dynamics.entities[&eid]).armor.id, 0);
}

#[test]
fn feeding_while_mounted_keeps_existing_healing_and_does_not_open_equipment() {
    let (_dir, mut g, _side) = setup();
    let id = actor(&mut g);
    let eid = horse(&mut g, id, 23);
    use_item(&mut g, id, eid, stack(329, 1));
    use_item(&mut g, id, eid, ItemStack::default());
    g.dynamics.entities.get_mut(&eid).unwrap().health = 10;
    use_item(&mut g, id, eid, stack(260, 1));
    assert!(g.players[&id].container.is_none());
    assert_eq!(g.players[&id].inventory[0].id, 0);
    assert_eq!(g.dynamics.entities[&eid].health, 14);
    assert_eq!(g.ridden_entity(id), Some(eid));
}
