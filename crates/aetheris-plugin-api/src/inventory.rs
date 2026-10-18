//! Snapshots de inventário independentes dos IDs de janela do protocolo de rede.
use crate::GameplayEventError;
/// Máximo de diferenças por lote, dentro do teto ABI de 4096 bytes.
pub const MAX_INVENTORY_CHANGES: usize = 16;
/// Origem da transação; não é uma capacidade que permita ao guest criar itens.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum InventoryAction {
    /// Proposta autorizável do catálogo criativo.
    Creative = 1,
    /// Consumo/resultado de uma receita verificada.
    Crafting = 2,
    /// Coleta de fonte que muda o balde selecionado.
    Bucket = 3,
    /// Transferência conservativa entre mochila, armadura e recipiente.
    Transfer = 4,
    /// Consumo/coleta durante colocação ou mineração survival.
    Block = 5,
    /// Consumo de alimento.
    Consume = 6,
    /// Desgaste de arma/armadura durante ataque melee confirmado.
    Combat = 7,
    /// Descarte de pilha autoritativa para uma entidade persistente.
    Drop = 8,
    /// Coleta de entidade de item, antes do commit.
    Pickup = 9,
    /// Consumo de projétil ou ovo validado.
    Projectile = 10,
    /// Alteração autorizada por comando administrativo, como give/clear.
    Administrative = 11,
    /// Alimentação, ordenha ou coleta em animal, antes de alterar slots e entidade.
    Animal = 12,
    /// Colocação ou manutenção de veículo validado pelo host.
    Vehicle = 13,
}
/// Área lógica, sem acoplar plugins às janelas 0x78/0x7a da rede.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum InventoryArea {
    /// Slots 0..35.
    Backpack = 0,
    /// Capacete/peitoral/calças/botas, slots 0..3.
    Armor = 1,
    /// Recipiente aberto, até 54 slots.
    Container = 2,
}
/// Item somente leitura, com nome e encantamentos tipados.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ItemSnapshot {
    /// Propriedades de apresentação, restrições e referências persistentes.
    pub properties: aetheris_items::ItemProperties,
    /// Penalidade de trabalhos anteriores, autoritativa; zero em itens sem trabalho.
    pub repair_cost: u32,
    /// Nome UTF-8 de até 32 bytes, preenchido com zeros; vazio usa o nome padrão.
    pub name: [u8; 32],
    /// Níveis dos encantamentos legados 0..24; zero indica ausência.
    pub enchantments: [u8; 25],
    /// ID legado.
    pub id: u16,
    /// Quantidade; air exige zero.
    pub count: u8,
    /// Metadata/damage.
    pub data: u16,
}
impl ItemSnapshot {
    /// Snapshot completo: id/count/data, encantamentos, nome, custo e propriedades.
    pub fn snapshot_bytes(self) -> Vec<u8> {
        let mut out = Vec::new();
        self.write(&mut out, [true; 6]);
        out
    }
    /// Valida o item canônico sem acesso ao mundo ou documentos.
    pub fn valid(self) -> bool {
        if self.id == 0 {
            self == Self::default()
        } else {
            self.properties.valid_for(self.id, self.count)
                && self.id <= 511
                && self.repair_cost <= i32::MAX as u32
                && valid_name(&self.name)
                && (1..=64).contains(&self.count)
                && self.enchantments.iter().all(|level| *level <= 5)
        }
    }
    fn write(self, bytes: &mut Vec<u8>, extensions: [bool; 6]) {
        let [extended, named, worked, properties, opaque, document] = extensions;
        bytes.extend(self.id.to_le_bytes());
        bytes.push(self.count);
        bytes.extend(self.data.to_le_bytes());
        if extended {
            bytes.extend(self.enchantments);
        }
        if named {
            bytes.extend(self.name);
        }
        if worked {
            bytes.extend(self.repair_cost.to_le_bytes());
        }
        if properties {
            if document {
                bytes.extend(self.properties.to_document_bytes());
            } else if opaque {
                bytes.extend(self.properties.to_extended_bytes());
            } else {
                bytes.extend(self.properties.to_bytes());
            }
        }
    }
}
/// Uma diferença confirmável de slot; modificar o snapshot guest não altera o engine.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct InventoryChange {
    /// Área lógica.
    pub area: InventoryArea,
    /// Slot real da área.
    pub slot: u8,
    /// Estado anterior autoritativo.
    pub before: ItemSnapshot,
    /// Estado proposto, já validado pela simulação.
    pub after: ItemSnapshot,
}
pub(super) fn payload(
    action: InventoryAction,
    changes: &[InventoryChange],
) -> Result<Vec<u8>, GameplayEventError> {
    if changes.is_empty() || changes.len() > MAX_INVENTORY_CHANGES {
        return Err(GameplayEventError);
    }
    let document = changes.iter().any(|c| {
        c.before.properties.external_nbt != [0; 16] || c.after.properties.external_nbt != [0; 16]
    });
    let opaque = changes
        .iter()
        .any(|c| c.before.properties.opaque_len > 0 || c.after.properties.opaque_len > 0);
    let properties = changes.iter().any(|c| {
        c.before.properties != Default::default() || c.after.properties != Default::default()
    });
    let worked = properties
        || changes
            .iter()
            .any(|c| c.before.repair_cost > 0 || c.after.repair_cost > 0);
    let named = worked
        || changes
            .iter()
            .any(|c| c.before.name != [0; 32] || c.after.name != [0; 32]);
    let extended = named
        || changes
            .iter()
            .any(|c| c.before.enchantments != [0; 25] || c.after.enchantments != [0; 25]);
    let mut seen = [[false; 54]; 3];
    let mut bytes = Vec::with_capacity(2 + changes.len() * 12);
    bytes.extend([
        action as u8,
        changes.len() as u8
            | if extended { 128 } else { 0 }
            | if named { 64 } else { 0 }
            | if worked { 32 } else { 0 },
    ]);
    if properties {
        bytes.insert(
            1,
            if document {
                253
            } else if opaque {
                254
            } else {
                255
            },
        );
    }
    for change in changes {
        let limit = match change.area {
            InventoryArea::Backpack => 36,
            InventoryArea::Armor => 4,
            InventoryArea::Container => 54,
        };
        if change.slot >= limit
            || !change.before.valid()
            || !change.after.valid()
            || change.before == change.after
            || std::mem::replace(&mut seen[change.area as usize][change.slot as usize], true)
        {
            return Err(GameplayEventError);
        }
        bytes.extend([change.area as u8, change.slot]);
        change.before.write(
            &mut bytes,
            [extended, named, worked, properties, opaque, document],
        );
        change.after.write(
            &mut bytes,
            [extended, named, worked, properties, opaque, document],
        );
    }
    Ok(bytes)
}

fn valid_name(name: &[u8; 32]) -> bool {
    let end = name.iter().position(|b| *b == 0).unwrap_or(name.len());
    name[end..].iter().all(|b| *b == 0)
        && core::str::from_utf8(&name[..end]).is_ok_and(|s| !s.chars().any(char::is_control))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn container_slots_and_new_actions_keep_the_existing_bounded_encoding() {
        let change = InventoryChange {
            area: InventoryArea::Container,
            slot: 53,
            before: ItemSnapshot::default(),
            after: ItemSnapshot {
                properties: Default::default(),
                repair_cost: 0,
                name: [0; 32],
                enchantments: [0; 25],
                id: 264,
                count: 1,
                data: 0,
            },
        };
        let bytes = payload(InventoryAction::Transfer, &[change]).unwrap();
        assert_eq!(&bytes[..4], &[4, 1, 2, 53]);
        assert_eq!(bytes.len(), 14);
        assert!(
            payload(
                InventoryAction::Transfer,
                &[InventoryChange { slot: 54, ..change }]
            )
            .is_err()
        );
        assert!(payload(InventoryAction::Block, &[change]).is_ok());
        assert!(payload(InventoryAction::Consume, &[change]).is_ok());
    }
    #[test]
    fn wire_fixture_and_duplicate_slots_limits_canonical_air_are_strict() {
        let change = InventoryChange {
            area: InventoryArea::Backpack,
            slot: 2,
            before: ItemSnapshot {
                properties: Default::default(),
                repair_cost: 0,
                name: [0; 32],
                enchantments: [0; 25],
                id: 17,
                count: 1,
                data: 0,
            },
            after: ItemSnapshot {
                properties: Default::default(),
                repair_cost: 0,
                name: [0; 32],
                enchantments: [0; 25],
                id: 5,
                count: 4,
                data: 0,
            },
        };
        assert_eq!(
            payload(InventoryAction::Crafting, &[change]).unwrap(),
            [2, 1, 0, 2, 17, 0, 1, 0, 0, 5, 0, 4, 0, 0]
        );
        assert!(payload(InventoryAction::Crafting, &[change, change]).is_err());
        assert!(payload(InventoryAction::Crafting, &[]).is_err());
        assert!(
            payload(
                InventoryAction::Crafting,
                &[InventoryChange { slot: 36, ..change }]
            )
            .is_err()
        );
        assert!(
            payload(
                InventoryAction::Crafting,
                &[InventoryChange {
                    area: InventoryArea::Armor,
                    slot: 4,
                    ..change
                }]
            )
            .is_err()
        );
        assert!(
            payload(
                InventoryAction::Crafting,
                &[InventoryChange {
                    after: ItemSnapshot {
                        properties: Default::default(),
                        repair_cost: 0,
                        name: [0; 32],
                        enchantments: [0; 25],
                        id: 0,
                        count: 1,
                        data: 0
                    },
                    ..change
                }]
            )
            .is_err()
        );
        let changes: Vec<_> = (0..16)
            .map(|slot| InventoryChange { slot, ..change })
            .collect();
        assert_eq!(
            payload(InventoryAction::Crafting, &changes).unwrap().len(),
            194
        );
        assert!(payload(InventoryAction::Crafting, &[change; 17]).is_err());
    }
}
