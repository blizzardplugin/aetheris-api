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
