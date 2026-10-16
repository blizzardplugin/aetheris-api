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
