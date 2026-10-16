//! Validação de gameplay precede listeners; a decisão é consultada antes do commit inteiro.
use super::*;
use aetheris_plugin_api::{InventoryAction, InventoryArea, InventoryChange, ItemSnapshot};
pub(super) fn item(value: ItemStack) -> ItemSnapshot {
    ItemSnapshot {
        enchantments: value.enchantments,
        id: value.id,
        count: value.count,
        data: value.data,
    }
}
pub(super) fn differences(
    before: &[ItemStack; 36],
    after: &[ItemStack; 36],
) -> Vec<InventoryChange> {
    before
        .iter()
        .zip(after)
        .enumerate()
        .filter(|(_, (a, b))| a != b)
        .map(|(slot, (before, after))| InventoryChange {
            area: InventoryArea::Backpack,
            slot: slot as u8,
            before: item(*before),
            after: item(*after),
        })
        .collect()
}
impl Game {
    pub(super) fn authorize_inventory(
        &mut self,
        id: ConnectionId,
        action: InventoryAction,
        changes: &[InventoryChange],
    ) -> bool {
        if changes.is_empty() {
            return true;
        }
        let event = GameplayEvent::InventoryTransaction {
            player: PlayerHandle::new(id.0).expect("ConnectionId válido"),
            action,
            changes,
        };
        if event.payload().is_err() {
            return false;
        }
        let mut native = InventoryTransactionEvent::new(id.0, action, changes.to_vec());
        let report = self.events.inventory.dispatch(&mut native);
        native.cancelled |= !report.failures.is_empty();
        self.report(report);
        !self.wasm_cancelled(&event, native.cancelled)
    }
    pub(super) fn authorize_slot(&mut self, id: ConnectionId, slot: game::ContainerSlot) -> bool {
        let player = &self.players[&id];
        let (area, before) = match (slot.window, slot.slot) {
            (0, 0..=35) if catalog::allowed(slot.item) => (
                InventoryArea::Backpack,
                player.inventory[slot.slot as usize],
            ),
            (0x78, 0..=3)
                if slot.item == ItemStack::default()
                    || (catalog::allowed(slot.item)
                        && catalog::armor_slot(slot.item.id) == Some(slot.slot as usize)) =>
            {
                (InventoryArea::Armor, player.armor[slot.slot as usize])
            }
            // A validação original continua responsável por espelhos, janelas e valores inválidos.
            _ => return true,
        };
        if before == slot.item {
            return true;
        }
        self.authorize_inventory(
            id,
            InventoryAction::Creative,
            &[InventoryChange {
                area,
                slot: slot.slot as u8,
                before: item(before),
                after: item(slot.item),
            }],
        )
    }
}
