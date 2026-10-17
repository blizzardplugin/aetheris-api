//! Decodificação sem alocador do snapshot síncrono de inventário.

fn valid_name(name: &[u8; 32]) -> bool {
    let end = name.iter().position(|b| *b == 0).unwrap_or(name.len());
    name[end..].iter().all(|b| *b == 0)
        && core::str::from_utf8(&name[..end]).is_ok_and(|s| !s.chars().any(char::is_control))
}

use crate::HostError;
/// Origem do lote, estabelecida pelo servidor.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InventoryAction {
    /// Proposta criativa.
    Creative,
    /// Consumo e resultado de crafting.
    Crafting,
    /// Coleta de água com balde.
    Bucket,
    /// Transferência entre áreas.
    Transfer,
    /// Mineração/colocação survival.
    Block,
    /// Consumo de alimento.
    Consume,
    /// Desgaste de equipamentos no combate.
    Combat,
    /// Descarte de item.
    Drop,
    /// Coleta de entidade de item.
    Pickup,
    /// Uso de projétil/ovo.
    Projectile,
    /// Comando administrativo autorizado pelo host.
    Administrative,
    /// Interação autorizável com animal.
    Animal,
    /// Vehicle placement/maintenance.
    Vehicle,
}
/// Área lógica que não depende das janelas do protocolo.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InventoryArea {
    /// Slots 0..35.
    Backpack,
    /// Slots 0..3.
    Armor,
    /// Recipiente aberto, até 54 slots.
    Container,
}
/// Item do snapshot, com nome e encantamentos tipados.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct InventoryItem {
    /// Propriedades de apresentação, restrições e referências persistentes.
    pub properties: crate::ItemProperties,
    /// Penalidade de trabalhos anteriores, autoritativa; zero em itens sem trabalho.
    pub repair_cost: u32,
    /// Nome UTF-8 de até 32 bytes, preenchido com zeros; vazio usa o nome padrão.
    pub name: [u8; 32],
    /// Níveis dos encantamentos legados 0..24; zero indica ausência.
    pub enchantments: [u8; 25],
    /// ID legado.
    pub id: u16,
    /// Quantidade, zero exclusivamente para ar.
    pub count: u8,
    /// Metadata/damage.
    pub data: u16,
}
/// Diferença de slot copiada; não é uma referência aos slots do engine.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct InventoryChange {
    /// Área lógica.
    pub area: InventoryArea,
    /// Índice real da área.
    pub slot: u8,
    /// Estado anterior.
    pub before: InventoryItem,
    /// Estado proposto.
    pub after: InventoryItem,
}
pub(crate) fn item(bytes: &[u8]) -> InventoryItem {
    InventoryItem {
        properties: if [
            66 + crate::PROPERTY_BYTES,
            66 + crate::EXTENDED_PROPERTY_BYTES,
            66 + crate::DOCUMENT_PROPERTY_BYTES,
        ]
        .contains(&bytes.len())
        {
            crate::ItemProperties::from_bytes(&bytes[66..]).unwrap_or_default()
        } else {
            Default::default()
        },
        repair_cost: if bytes.len() >= 66 {
            u32::from_le_bytes(bytes[62..66].try_into().expect("work"))
        } else {
            0
        },
        name: if bytes.len() >= 62 {
            bytes[30..62].try_into().expect("name")
        } else {
            [0; 32]
        },
        enchantments: if bytes.len() >= 30 {
            bytes[5..30].try_into().expect("25 levels")
        } else {
            [0; 25]
        },
        id: u16::from_le_bytes([bytes[0], bytes[1]]),
        count: bytes[2],
        data: u16::from_le_bytes([bytes[3], bytes[4]]),
    }
}
fn change(bytes: &[u8]) -> InventoryChange {
    InventoryChange {
        area: match bytes[0] {
            0 => InventoryArea::Backpack,
            1 => InventoryArea::Armor,
            _ => InventoryArea::Container,
        },
        slot: bytes[1],
        before: item(&bytes[2..2 + (bytes.len() - 2) / 2]),
        after: item(&bytes[2 + (bytes.len() - 2) / 2..]),
    }
}
pub(crate) fn valid(item: InventoryItem) -> bool {
    if item.id == 0 {
        item == InventoryItem::default()
    } else {
        item.properties.valid_for(item.id, item.count)
            && item.id <= 511
            && item.repair_cost <= i32::MAX as u32
            && valid_name(&item.name)
            && (1..=64).contains(&item.count)
            && item.enchantments.iter().all(|level| *level <= 5)
    }
}
/// Visão emprestada do buffer guest durante on_event; máximo dezesseis mudanças.
pub struct InventoryTransaction<'a> {
    bytes: &'a [u8],
    action: InventoryAction,
    stride: usize,
}
impl<'a> InventoryTransaction<'a> {
    /// Confere tamanho, origem, áreas, slots exclusivos e itens canônicos.
    pub fn parse(bytes: &'a [u8]) -> Result<Self, HostError> {
        let original_action = *bytes.first().ok_or(HostError)?;
        let document = bytes.get(1) == Some(&253);
        let opaque = document || bytes.get(1) == Some(&254);
        let properties = opaque || bytes.get(1) == Some(&255);
        let property_bytes = if document {
            crate::DOCUMENT_PROPERTY_BYTES
        } else if opaque {
            crate::EXTENDED_PROPERTY_BYTES
        } else {
            crate::PROPERTY_BYTES
        };
        let bytes = if properties {
            bytes.get(1..).ok_or(HostError)?
        } else {
            bytes
        };
        if bytes.len() < 2 {
            return Err(HostError);
        }
        let named = bytes.get(1).is_some_and(|b| b & 64 != 0);
        if named && bytes[1] & 128 == 0 {
            return Err(HostError);
        }
        let worked = bytes.get(1).is_some_and(|b| b & 32 != 0);
        if worked && !named {
            return Err(HostError);
        }
        if properties && bytes[1] & 224 != 224 {
            return Err(HostError);
        }
        let stride = if properties {
            134 + 2 * property_bytes
        } else if worked {
            134
        } else if named {
            126
        } else if bytes.get(1).is_some_and(|b| b & 128 != 0) {
            62
        } else {
            12
        };
        if bytes.len() < 2
            || !(1..=16).contains(&(bytes[1] & 31))
            || bytes.len() != 2 + usize::from(bytes[1] & 31) * stride
        {
            return Err(HostError);
        }
        let action = match if properties {
            original_action
        } else {
            bytes[0]
        } {
            1 => InventoryAction::Creative,
            2 => InventoryAction::Crafting,
            3 => InventoryAction::Bucket,
            4 => InventoryAction::Transfer,
            5 => InventoryAction::Block,
            6 => InventoryAction::Consume,
            7 => InventoryAction::Combat,
            8 => InventoryAction::Drop,
            9 => InventoryAction::Pickup,
            10 => InventoryAction::Projectile,
            11 => InventoryAction::Administrative,
            12 => InventoryAction::Animal,
            13 => InventoryAction::Vehicle,
            _ => return Err(HostError),
        };
        let mut seen = [[false; 54]; 3];
        for record in bytes[2..].chunks_exact(stride) {
            if record[0] > 2
                || record[1]
                    >= match record[0] {
                        0 => 36,
                        1 => 4,
                        _ => 54,
                    }
            {
                return Err(HostError);
            }
            if properties {
                for offset in [68, 134 + property_bytes] {
                    if crate::ItemProperties::from_bytes(&record[offset..offset + property_bytes])
                        .is_none()
                    {
                        return Err(HostError);
                    }
                }
            }
            let change = change(record);
            if change.before == change.after
                || !valid(change.before)
                || !valid(change.after)
                || core::mem::replace(&mut seen[record[0] as usize][record[1] as usize], true)
            {
                return Err(HostError);
            }
        }
        Ok(Self {
            bytes,
            action,
            stride,
        })
    }
    /// Origem autoritativa desta operação.
    pub fn action(&self) -> InventoryAction {
        self.action
    }
    /// Itera as diferenças sem heap e sem imports adicionais.
    pub fn changes(&self) -> impl Iterator<Item = InventoryChange> + '_ {
        self.bytes[2..].chunks_exact(self.stride).map(change)
    }
}

/// Inventário de veículo: mundo, EID persistente e transação limitada existente.
pub struct VehicleTransaction<'a> {
    world: u64,
    entity: u64,
    transaction: InventoryTransaction<'a>,
}
impl<'a> VehicleTransaction<'a> {
    /// Valida EID, origem Transfer e somente os slots reais de contêiner 0..26.
    pub fn parse(bytes: &'a [u8]) -> Result<Self, HostError> {
        let entity = u64::from_le_bytes(
            bytes
                .get(8..16)
                .ok_or(HostError)?
                .try_into()
                .map_err(|_| HostError)?,
        );
        let world = u64::from_le_bytes(bytes[..8].try_into().map_err(|_| HostError)?);
        if world == 0 || entity < 1u64 << 63 {
            return Err(HostError);
        }
        let transaction = InventoryTransaction::parse(&bytes[16..])?;
        if transaction.action() != InventoryAction::Transfer
            || transaction
                .changes()
                .any(|c| c.area != InventoryArea::Container || c.slot >= 27)
        {
            return Err(HostError);
        }
        Ok(Self {
            world,
            entity,
            transaction,
        })
    }
    /// Mundo que contém o veículo.
    pub fn world(&self) -> u64 {
        self.world
    }
    /// Identidade do veículo; o ator opcional vem do contexto do evento.
    pub fn entity(&self) -> u64 {
        self.entity
    }
    /// Diferenças propostas, sem alocação.
    pub fn changes(&self) -> impl Iterator<Item = InventoryChange> + '_ {
        self.transaction.changes()
    }
}
/// Interação com veículo, com ID e ação validados sem heap.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct VehicleInteraction {
    /// Mundo que contém o veículo.
    pub world: u64,
    /// EID persistente do veículo.
    pub entity: u64,
    /// 1=embarcar, 2=abrir inventário, 3=desembarcar.
    pub action: u8,
}
impl VehicleInteraction {
    /// Decodifica o payload exato do evento VehicleInteract.
    pub fn parse(bytes: &[u8]) -> Result<Self, HostError> {
        if bytes.len() != 17 || !(1..=3).contains(&bytes[16]) {
            return Err(HostError);
        }
        let entity = u64::from_le_bytes(bytes[8..16].try_into().map_err(|_| HostError)?);
        let world = u64::from_le_bytes(bytes[..8].try_into().map_err(|_| HostError)?);
        if world == 0 || entity < 1u64 << 63 {
            return Err(HostError);
        }
        Ok(Self {
            world,
            entity,
            action: bytes[16],
        })
    }
}
