#[derive(Debug)]
pub struct HostError;
#[path = "../sdk/rust/src/inventory.rs"]
mod inventory;
pub use inventory::*;
#[path = "../sdk/rust/src/world_inventory.rs"]
mod world_inventory;
pub use world_inventory::*;
#[test]
fn extended_inventory_keeps_action_and_tag_identity() {
    let mut bytes = [0u8; 64];
    bytes[0] = 7;
    bytes[1] = 129;
    bytes[2] = 0;
    bytes[3] = 1;
    bytes[34] = 11;
    bytes[35] = 1;
    bytes[36] = 1;
    bytes[39 + 9] = 3;
    let tx = InventoryTransaction::parse(&bytes).unwrap();
    assert_eq!(tx.action(), InventoryAction::Combat);
    assert_eq!(tx.changes().next().unwrap().after.enchantments[9], 3);
    bytes[39 + 9] = 6;
    assert!(InventoryTransaction::parse(&bytes).is_err());
}

#[test]
fn administrative_action_does_not_reuse_survival_transfer_id() {
    let mut bytes = [0u8; 14];
    bytes[0] = 11;
    bytes[1] = 1;
    bytes[9] = 1;
    bytes[11] = 1;
    assert_eq!(
        InventoryTransaction::parse(&bytes).unwrap().action(),
        InventoryAction::Administrative
    );
    bytes[0] = 4;
    assert_eq!(
        InventoryTransaction::parse(&bytes).unwrap().action(),
        InventoryAction::Transfer
    );
}
#[test]
fn animal_action_is_distinct_and_unknown_values_still_fail_closed() {
    let mut bytes = [0u8; 14];
    bytes[0] = 12;
    bytes[1] = 1;
    bytes[9] = 1;
    bytes[11] = 1;
    assert_eq!(
        InventoryTransaction::parse(&bytes).unwrap().action(),
        InventoryAction::Animal
    );
    bytes[0] = 13;
    assert_eq!(
        InventoryTransaction::parse(&bytes).unwrap().action(),
        InventoryAction::Vehicle
    );
    bytes[0] = 14;
    assert!(InventoryTransaction::parse(&bytes).is_err());
}

#[test]
fn named_inventory_and_world_records_preserve_names_and_reject_noncanonical_padding() {
    let mut bytes = [0u8; 128];
    bytes[0] = 2;
    bytes[1] = 193;
    bytes[66] = 11;
    bytes[67] = 1;
    bytes[68] = 1;
    bytes[96..102].copy_from_slice(b"Brasil");
    let tx = InventoryTransaction::parse(&bytes).unwrap();
    assert_eq!(&tx.changes().next().unwrap().after.name[..6], b"Brasil");
    bytes[96] = 0;
    assert!(InventoryTransaction::parse(&bytes).is_err());
    bytes[96] = b'B';
    bytes[1] = 65;
    assert!(InventoryTransaction::parse(&bytes).is_err());
    let mut world = [0u8; 138];
    world[0] = 193;
    world[5] = 4;
    world[76] = 11;
    world[77] = 1;
    world[78] = 1;
    world[106..112].copy_from_slice(b"Brasil");
    assert_eq!(
        &WorldTransaction::parse(&world)
            .unwrap()
            .changes()
            .next()
            .unwrap()
            .after
            .name[..6],
        b"Brasil"
    );
    world[106] = 0xff;
    assert!(WorldTransaction::parse(&world).is_err());
}

#[path = "../sdk/rust/src/agriculture.rs"]
mod agriculture;
#[test]
fn agricultural_records_reject_unknown_truncated_duplicated_and_invalid_metadata() {
    let mut b = vec![3, 1, 0];
    for n in [2i32, 4, 3] {
        b.extend_from_slice(&n.to_le_bytes());
    }
    b.extend_from_slice(&[59, 0, 59, 1]);
    let tx = agriculture::Agriculture::parse(&b).unwrap();
    assert_eq!(tx.cause(), 3);
    assert_eq!(tx.changes().next().unwrap().after, [59, 1]);
    assert!(agriculture::Agriculture::parse(&b[..18]).is_err());
    b[18] = 16;
    assert!(agriculture::Agriculture::parse(&b).is_err());
    b[18] = 1;
    let record = b[3..].to_vec();
    b[1] = 2;
    b.extend_from_slice(&record);
    assert!(agriculture::Agriculture::parse(&b).is_err());
}

#[path = "../sdk/rust/src/weather.rs"]
mod weather;
#[test]
fn weather_parser_validates_world_states_cause_and_duration() {
    let mut b = [0u8; 15];
    b[..8].copy_from_slice(&123u64.to_le_bytes());
    b[9] = 2;
    b[10] = 1;
    b[11..].copy_from_slice(&2400u32.to_le_bytes());
    let event = weather::WeatherChange::parse(&b).unwrap();
    assert_eq!(event.world, 123);
    assert_eq!(event.after, 2);
    assert_eq!(event.duration_ticks, 2400);
    assert!(weather::WeatherChange::parse(&b[..14]).is_err());
    for (at, value) in [(8, 4), (9, 4), (10, 0), (10, 4)] {
        let mut bad = b;
        bad[at] = value;
        assert!(weather::WeatherChange::parse(&bad).is_err());
    }
    let mut bad = b;
    bad[..8].fill(0);
    assert!(weather::WeatherChange::parse(&bad).is_err());
    for ticks in [0u32, 1_728_001] {
        let mut bad = b;
        bad[11..].copy_from_slice(&ticks.to_le_bytes());
        assert!(weather::WeatherChange::parse(&bad).is_err());
    }
}

#[test]
fn climate_block_causes_are_additive_and_unknown_values_remain_rejected() {
    let mut b = vec![10, 1, 0];
    for p in [2i32, 4, 3] {
        b.extend(p.to_le_bytes());
    }
    b.extend([0, 0, 78, 0]);
    for cause in [10, 11, 12, 19, 20, 21, 22, 23, 24, 25, 26, 27, 28, 29] {
        b[0] = cause;
        assert_eq!(agriculture::Agriculture::parse(&b).unwrap().cause(), cause);
    }
    b[0] = 30;
    assert!(agriculture::Agriculture::parse(&b).is_err());
}

#[test]
fn redstone_causes_preserve_existing_records_and_enforce_the_host_batch_limit() {
    let mut bytes = vec![13, 1, 0];
    for p in [2i32, 4, 3] {
        bytes.extend(p.to_le_bytes());
    }
    bytes.extend([33, 5, 33, 13]);
    for cause in 13..=18 {
        bytes[0] = cause;
        let parsed = agriculture::Agriculture::parse(&bytes).unwrap();
        assert_eq!(parsed.cause(), cause);
        assert_eq!(parsed.changes().next().unwrap().after, [33, 13]);
    }
    bytes[0] = 30;
    assert!(agriculture::Agriculture::parse(&bytes).is_err());
    let mut too_many = vec![13, 129, 0];
    for i in 0i32..129 {
        for p in [i, 4, 0] {
            too_many.extend(p.to_le_bytes());
        }
        too_many.extend([55, 0, 55, 1]);
    }
    assert!(agriculture::Agriculture::parse(&too_many).is_err());
}

#[test]
fn vehicle_payloads_validate_entity_domain_slots_and_exact_lengths() {
    let entity = 0x8000000000000123u64;
    for action in 1..=3 {
        let mut bytes = 1u64.to_le_bytes().to_vec();
        bytes.extend(entity.to_le_bytes());
        bytes.push(action);
        assert_eq!(VehicleInteraction::parse(&bytes).unwrap().action, action);
        bytes.push(0);
        assert!(VehicleInteraction::parse(&bytes).is_err());
    }
    let mut bytes = 1u64.to_le_bytes().to_vec();
    bytes.extend(entity.to_le_bytes());
    bytes.extend([4, 1, 2, 26, 0, 0, 0, 0, 0, 8, 1, 1, 0, 0]);
    let tx = VehicleTransaction::parse(&bytes).unwrap();
    assert_eq!(tx.entity(), entity);
    assert_eq!(tx.changes().next().unwrap().slot, 26);
    bytes[19] = 27;
    assert!(VehicleTransaction::parse(&bytes).is_err());
    bytes[19] = 26;
    bytes[..8].fill(0);
    assert!(VehicleTransaction::parse(&bytes).is_err());
}

#[path = "../sdk/rust/src/explosion.rs"]
mod explosion;
#[test]
fn explosion_snapshot_rejects_truncation_nonfinite_center_and_unbounded_strength() {
    let mut bytes = 1u64.to_le_bytes().to_vec();
    for v in [2.5f32, 4.5, 6.5, 4.0] {
        bytes.extend(v.to_le_bytes());
    }
    assert_eq!(
        explosion::Explosion::parse(&bytes).unwrap().center,
        [2.5, 4.5, 6.5]
    );
    for size in 0..24 {
        assert!(explosion::Explosion::parse(&bytes[..size]).is_err());
    }
    bytes[8..12].copy_from_slice(&f32::NAN.to_le_bytes());
    assert!(explosion::Explosion::parse(&bytes).is_err());
}

#[test]
fn prior_work_metadata_roundtrips_and_malformed_extensions_fail_closed() {
    let mut bytes = vec![2, 0xe1];
    bytes.extend([0, 0]);
    bytes.extend([0; 66]);
    let mut item = vec![0; 66];
    item[..5].copy_from_slice(&[11, 1, 1, 0, 0]);
    item[62..66].copy_from_slice(&31u32.to_le_bytes());
    bytes.extend(&item);
    let tx = InventoryTransaction::parse(&bytes).unwrap();
    assert_eq!(tx.changes().next().unwrap().after.repair_cost, 31);
    let mut world = vec![0xe1];
    for p in [2i32, 4, 3] {
        world.extend(p.to_le_bytes());
    }
    world.push(0);
    world.extend([0; 66]);
    world.extend(item);
    assert_eq!(
        WorldTransaction::parse(&world)
            .unwrap()
            .changes()
            .next()
            .unwrap()
            .after
            .repair_cost,
        31
    );
    for bad in [0x21, 0xa1, 0xf1] {
        bytes[1] = bad;
        assert!(InventoryTransaction::parse(&bytes).is_err());
    }
    bytes[1] = 0xe1;
    let n = bytes.len();
    bytes[n - 1] = 255;
    assert!(InventoryTransaction::parse(&bytes).is_err());
    world.pop();
    assert!(WorldTransaction::parse(&world).is_err());
}

#[path = "../sdk/rust/src/item_properties.rs"]
mod item_properties;
pub use item_properties::{
    ItemProperties, DOCUMENT_PROPERTY_BYTES, EXTENDED_PROPERTY_BYTES, PROPERTY_BYTES,
};
#[test]
fn item_property_records_preserve_full_identity_for_players_world_and_maximum_batches() {
    fn record(id: u16, p: ItemProperties) -> Vec<u8> {
        let mut b = vec![0; 66];
        b[..2].copy_from_slice(&id.to_le_bytes());
        b[2] = u8::from(id != 0);
        b.extend(p.to_bytes());
        b
    }
    assert_eq!(item_properties::block_id("minecraft:stone"), Some(1));
    let mut p = ItemProperties::default();
    assert!(p.set_lore("Brasil 🇧🇷\nAPI"));
    p.color = Some(0x123456);
    p.unbreakable = true;
    p.can_destroy = [1, 20, 0, 0, 0, 0, 0, 0];
    let before = record(0, Default::default());
    let after = record(299, p);
    let mut bytes = vec![11, 255, 0xe1, 0, 0];
    bytes.extend(&before);
    bytes.extend(&after);
    let tx = InventoryTransaction::parse(&bytes).unwrap();
    assert_eq!(tx.action(), InventoryAction::Administrative);
    assert_eq!(tx.changes().next().unwrap().after.properties, p);
    let mut bad = bytes.clone();
    bad[2] = 1;
    assert!(InventoryTransaction::parse(&bad).is_err());
    let mut bad = bytes.clone();
    bad[5 + before.len() + 66 + 276] = 2;
    assert!(InventoryTransaction::parse(&bad).is_err());
    for cut in [1, 2, 3, bytes.len() - 1] {
        assert!(InventoryTransaction::parse(&bytes[..cut]).is_err());
    }
    let mut world = vec![255, 0xe1];
    world.extend(2i32.to_le_bytes());
    world.extend(4i32.to_le_bytes());
    world.extend(2i32.to_le_bytes());
    world.push(0);
    world.extend(&before);
    world.extend(&after);
    assert_eq!(
        WorldTransaction::parse(&world)
            .unwrap()
            .changes()
            .next()
            .unwrap()
            .after
            .properties,
        p
    );
    world[2 + 13 + before.len() + 66 + 276] = 2;
    assert!(WorldTransaction::parse(&world).is_err());
    let mut batch = vec![11, 255, 0xf0];
    for slot in 0..16 {
        batch.extend([0, slot]);
        batch.extend(&before);
        batch.extend(&after);
    }
    assert!(batch.len() <= 16384);
    assert_eq!(
        InventoryTransaction::parse(&batch)
            .unwrap()
            .changes()
            .count(),
        16
    );
}

#[test]
fn opaque_inventory_and_world_extensions_conserve_bytes_and_reject_downgrades() {
    let nbt = b"\x0a\0\0\x08\x06\0Plugin\x03\0abc\0";
    let mut p = ItemProperties::default();
    assert!(p.set_opaque(nbt));
    let record = |id: u16, properties: ItemProperties| {
        let mut out = vec![0; 66];
        out[..2].copy_from_slice(&id.to_le_bytes());
        out[2] = u8::from(id != 0);
        out.extend(properties.to_extended_bytes());
        out
    };
    let empty = record(0, Default::default());
    let full = record(267, p);
    let mut bytes = vec![11, 254, 0xe1, 0, 0];
    bytes.extend(&empty);
    bytes.extend(&full);
    assert_eq!(
        InventoryTransaction::parse(&bytes)
            .unwrap()
            .changes()
            .next()
            .unwrap()
            .after
            .properties
            .opaque_bytes(),
        nbt
    );
    let mut world = vec![254, 0xe1];
    for p in [2i32, 4, 3] {
        world.extend(p.to_le_bytes());
    }
    world.push(0);
    world.extend(&empty);
    world.extend(&full);
    assert_eq!(
        WorldTransaction::parse(&world)
            .unwrap()
            .changes()
            .next()
            .unwrap()
            .after
            .properties,
        p
    );
    bytes[1] = 255;
    assert!(InventoryTransaction::parse(&bytes).is_err());
    bytes[1] = 254;
    bytes.pop();
    assert!(InventoryTransaction::parse(&bytes).is_err());
    world.pop();
    assert!(WorldTransaction::parse(&world).is_err());
}

#[test]
fn external_item_documents_roundtrip_player_and_world_events_without_truncation() {
    let mut properties = ItemProperties::default();
    properties.external_nbt = [7; 16];
    let record = |id: u16, p: ItemProperties| {
        let mut b = vec![0; 66];
        b[..2].copy_from_slice(&id.to_le_bytes());
        b[2] = u8::from(id != 0);
        b.extend(p.to_document_bytes());
        b
    };
    let empty = record(0, Default::default());
    let full = record(267, properties);
    let mut inventory = vec![11, 253, 0xe1, 0, 0];
    inventory.extend(&empty);
    inventory.extend(&full);
    assert_eq!(
        InventoryTransaction::parse(&inventory)
            .unwrap()
            .changes()
            .next()
            .unwrap()
            .after
            .properties
            .external_nbt,
        [7; 16]
    );
    let mut world = vec![253, 0xe1];
    for coordinate in [2i32, 4, 3] {
        world.extend(coordinate.to_le_bytes());
    }
    world.push(0);
    world.extend(empty);
    world.extend(full);
    assert_eq!(
        WorldTransaction::parse(&world)
            .unwrap()
            .changes()
            .next()
            .unwrap()
            .after
            .properties,
        properties
    );
    inventory[1] = 254;
    assert!(InventoryTransaction::parse(&inventory).is_err());
    world[0] = 254;
    assert!(WorldTransaction::parse(&world).is_err());
}

#[path = "../sdk/rust/src/native_events.rs"]
mod native_events;
#[test]
fn native_damage_and_sign_events_keep_world_and_reject_truncation_and_suffixes() {
    let mut damage = 2u64.to_le_bytes().to_vec();
    damage.extend(7u64.to_le_bytes());
    damage.extend(3.0f32.to_le_bytes());
    damage.push(12);
    damage.extend(9u64.to_le_bytes());
    let (world, event) = native_events::NativeEvent::parse(15, &damage).unwrap();
    assert_eq!(world, 2);
    assert!(matches!(
        event,
        native_events::NativeEvent::Damage {
            entity: 7,
            amount: 3.0,
            cause: 12,
            source: 9
        }
    ));
    for end in 0..damage.len() {
        assert!(native_events::NativeEvent::parse(15, &damage[..end]).is_err());
    }
    damage.push(0);
    assert!(native_events::NativeEvent::parse(15, &damage).is_err());
    let mut sign = 2u64.to_le_bytes().to_vec();
    for n in [1i32, 4, 2] {
        sign.extend(n.to_le_bytes());
    }
    for line in ["Brasil", "", "", "Engenharia"] {
        sign.extend((line.len() as u16).to_le_bytes());
        sign.extend(line.as_bytes());
    }
    assert!(matches!(
        native_events::NativeEvent::parse(20, &sign).unwrap().1,
        native_events::NativeEvent::Sign {
            position: [1, 4, 2],
            lines: ["Brasil", "", "", "Engenharia"]
        }
    ));
    sign.push(0);
    assert!(native_events::NativeEvent::parse(20, &sign).is_err());
}
#[test]
fn dimensional_event_uses_both_worlds_and_rejects_truncation_invalid_geometry_or_alias() {
    let mut b = 11u64.to_le_bytes().to_vec();
    b.extend(12u64.to_le_bytes());
    b.extend(0u64.to_le_bytes());
    b.extend([0, 1]);
    for v in [8f32, 4.0, 8.0, 1.0, 4.0, 1.0] {
        b.extend(v.to_le_bytes());
    }
    assert_eq!(b.len(), 50);
    let (world, event) = native_events::NativeEvent::parse(21, &b).unwrap();
    assert_eq!(world, 11);
    assert!(matches!(
        event,
        native_events::NativeEvent::DimensionTravel {
            target: 12,
            entity: 0,
            dimensions: [0, 1],
            ..
        }
    ));
    for end in 0..50 {
        assert!(native_events::NativeEvent::parse(21, &b[..end]).is_err());
    }
    let mut bad = b.clone();
    bad[8..16].copy_from_slice(&11u64.to_le_bytes());
    assert!(native_events::NativeEvent::parse(21, &bad).is_err());
    let mut bad = b.clone();
    bad[26..30].copy_from_slice(&f32::NAN.to_le_bytes());
    assert!(native_events::NativeEvent::parse(21, &bad).is_err());
    b[16..24].copy_from_slice(&(1u64 << 63).to_le_bytes());
    assert!(native_events::NativeEvent::parse(21, &b).is_ok());
}
