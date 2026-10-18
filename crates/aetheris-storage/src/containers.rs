//! Block entities próprias, limitadas por chunk; itens não transportam NBT arbitrário.
use super::{ChunkStore, StorageError, StoredItem, atomic_write};
use aetheris_world::ChunkPos;
use std::{fs::File, io::Read};

/// Cota de block entities residentes/persistentes por chunk.
pub const MAX_CONTAINERS: usize = 32;
/// Recipiente suportado pelo engine, distinto do tipo numérico da interface.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum ContainerKind {
    /// Baú individual com 27 slots.
    Chest,
    /// Fornalha com entrada, combustível e saída.
    Furnace,
    /// Funil, cinco slots.
    Hopper,
    /// Dropper, nove slots.
    Dropper,
    /// Dispenser, nove slots.
    Dispenser,
    /// Alquimia histórica: três frascos e ingrediente, sem combustível moderno.
    Brewing,
    /// Bigorna com duas entradas e resultado.
    Anvil,
    /// Encantamento com item e lápis.
    Enchanting,
    /// Moldura histórica; um item, burn guarda a rotação 0..7. Não abre janela.
    ItemFrame,
}
impl ContainerKind {
    /// Tipo de bloco legado para layouts persistentes.
    pub fn from_block(id: u8) -> Option<Self> {
        Some(match id {
            54 | 146 => Self::Chest,
            61 | 62 => Self::Furnace,
            154 => Self::Hopper,
            125 => Self::Dropper,
            23 => Self::Dispenser,
            117 => Self::Brewing,
            145 => Self::Anvil,
            116 => Self::Enchanting,
            199 => Self::ItemFrame,
            _ => return None,
        })
    }
    /// Tipo de janela do protocolo 84.
    pub fn window(self) -> u8 {
        match self {
            Self::Chest | Self::ItemFrame => 0,
            Self::Furnace => 2,
            Self::Enchanting => 3,
            Self::Brewing => 4,
            Self::Anvil => 5,
            Self::Dispenser => 6,
            Self::Dropper => 7,
            Self::Hopper => 8,
        }
    }
    /// Nome NBT histórico da tile.
    pub fn tile(self) -> &'static str {
        match self {
            Self::Chest => "Chest",
            Self::Furnace => "Furnace",
            Self::Hopper => "Hopper",
            Self::Dropper => "Dropper",
            Self::Dispenser => "Dispenser",
            Self::Brewing => "BrewingStand",
            Self::Anvil => "Anvil",
            Self::Enchanting => "EnchantTable",
            Self::ItemFrame => "ItemFrame",
        }
    }
    /// Quantidade autoritativa de slots.
    pub fn slots(self) -> usize {
        match self {
            Self::Chest => 27,
            Self::Furnace | Self::Anvil => 3,
            Self::Hopper => 5,
            Self::Dropper | Self::Dispenser => 9,
            Self::Brewing => 4,
            Self::Enchanting => 2,
            Self::ItemFrame => 1,
        }
    }
}
/// Snapshot de um bloco, incluindo progresso de fundição em ticks de simulação.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BlockContainer {
    /// Coordenadas globais; y entre 1 e 127.
    pub position: [i32; 3],
    /// Layout persistente.
    pub kind: ContainerKind,
    /// Slots no tamanho exato do layout.
    pub items: Vec<StoredItem>,
    /// Combustível restante; não avança enquanto o chunk está descarregado.
    pub burn: u16,
    /// Duração inicial do combustível atual, usada pela interface.
    pub burn_total: u16,
    /// Progresso da receita atual, menor que 200 ticks.
    pub cook: u16,
}
impl BlockContainer {
    /// Recipiente vazio, ainda sujeito à validação antes de persistir.
    pub fn empty(position: [i32; 3], kind: ContainerKind) -> Self {
        Self {
            position,
            kind,
            items: vec![StoredItem::default(); kind.slots()],
            burn: 0,
            burn_total: 0,
            cook: 0,
        }
    }
}
pub(super) fn encode(
    pos: ChunkPos,
    containers: &[BlockContainer],
) -> Result<Vec<u8>, StorageError> {
    if containers.len() > MAX_CONTAINERS {
        return Err(StorageError::Container);
    }
    let properties = containers
        .iter()
        .any(|c| c.items.iter().any(|i| i.properties != Default::default()));
    let worked = properties
        || containers
            .iter()
            .any(|c| c.items.iter().any(|i| i.repair_cost > 0));
    let named = worked
        || containers
            .iter()
            .any(|c| c.items.iter().any(|i| i.name != [0; 32]));
    let opaque = containers
        .iter()
        .flat_map(|c| &c.items)
        .any(|i| i.properties.opaque_len > 0);
    let document = containers
        .iter()
        .flat_map(|c| &c.items)
        .any(|i| i.properties.external_nbt != [0; 16]);
    let mut bytes = if document {
        b"AECT0007".to_vec()
    } else if opaque {
        b"AECT0006".to_vec()
    } else if properties {
        b"AECT0005".to_vec()
    } else if worked {
        b"AECT0004".to_vec()
    } else if named {
        b"AECT0003".to_vec()
    } else if containers
        .iter()
        .any(|c| c.kind as u8 > 1 || c.items.iter().any(|i| i.enchantments != [0; 25]))
    {
        b"AECT0002".to_vec()
    } else {
        b"AECT0001".to_vec()
    };
    let extended = named || &bytes[..8] == b"AECT0002";
    bytes.extend(pos.x.to_be_bytes());
    bytes.extend(pos.z.to_be_bytes());
    bytes.push(containers.len() as u8);
    let mut seen = std::collections::BTreeSet::new();
    for container in containers {
        let [x, y, z] = container.position;
        if !(1..128).contains(&y)
            || ChunkPos::from_block(x, z) != pos
            || !seen.insert(container.position)
            || container.items.len() != container.kind.slots()
            || container.cook
                >= if container.kind == ContainerKind::Brewing {
                    400
                } else {
                    200
                }
            || (container.kind == ContainerKind::Furnace && container.burn > container.burn_total)
            || container.burn_total > 20000
            || (matches!(
                container.kind,
                ContainerKind::Hopper | ContainerKind::Dropper | ContainerKind::Dispenser
            ) && container.burn > 20)
            || (!matches!(
                container.kind,
                ContainerKind::Furnace
                    | ContainerKind::Brewing
                    | ContainerKind::Hopper
                    | ContainerKind::Dispenser
                    | ContainerKind::Dropper
                    | ContainerKind::ItemFrame
            ) && (container.burn != 0 || container.burn_total != 0 || container.cook != 0))
            || (container.kind == ContainerKind::ItemFrame
                && (container.burn > 7
                    || container.burn_total != 0
                    || container.cook != 0
                    || container.items.iter().any(|i| i.count > 1)))
            || !container.items.iter().all(|i| i.valid())
        {
            return Err(StorageError::Container);
        }
        for coordinate in [x, y, z] {
            bytes.extend(coordinate.to_be_bytes());
        }
        bytes.push(container.kind as u8);
        for counter in [container.burn, container.burn_total, container.cook] {
            bytes.extend(counter.to_be_bytes());
        }
        for item in &container.items {
            bytes.extend(item.id.to_be_bytes());
            bytes.push(item.count);
            bytes.extend(item.data.to_be_bytes());
            if extended {
                bytes.extend(item.enchantments);
            }
            if named {
                bytes.extend(item.name);
            }
            if worked {
                bytes.extend(item.repair_cost.to_be_bytes());
            }
            if properties {
                if document {
                    bytes.extend(item.properties.to_document_bytes());
                } else if opaque {
                    bytes.extend(item.properties.to_extended_bytes());
                } else {
                    bytes.extend(item.properties.to_bytes());
                }
            }
        }
    }
    bytes.extend(crc32fast::hash(&bytes).to_be_bytes());
    Ok(bytes)
}
pub(super) fn decode(pos: ChunkPos, bytes: &[u8]) -> Result<Vec<BlockContainer>, StorageError> {
    if bytes.len() < 21
        || bytes.len() > 1048576
        || (&bytes[..8] != b"AECT0001"
            && &bytes[..8] != b"AECT0002"
            && &bytes[..8] != b"AECT0003"
            && &bytes[..8] != b"AECT0004"
            && &bytes[..8] != b"AECT0005"
            && &bytes[..8] != b"AECT0006"
            && &bytes[..8] != b"AECT0007")
        || bytes[8..12] != pos.x.to_be_bytes()
        || bytes[12..16] != pos.z.to_be_bytes()
        || crc32fast::hash(&bytes[..bytes.len() - 4])
            != u32::from_be_bytes(bytes[bytes.len() - 4..].try_into().expect("CRC"))
        || bytes[16] as usize > MAX_CONTAINERS
    {
        return Err(StorageError::Container);
    }
    let document = &bytes[..8] == b"AECT0007";
    let opaque = document || &bytes[..8] == b"AECT0006";
    let properties = opaque || &bytes[..8] == b"AECT0005";
    let worked = properties || &bytes[..8] == b"AECT0004";
    let named = worked || &bytes[..8] == b"AECT0003";
    let extended = named || &bytes[..8] == b"AECT0002";
    let stride = if document {
        66 + aetheris_items::DOCUMENT_PROPERTY_BYTES
    } else if opaque {
        66 + aetheris_items::EXTENDED_PROPERTY_BYTES
    } else if properties {
        66 + aetheris_items::PROPERTY_BYTES
    } else if worked {
        66
    } else if named {
        62
    } else if extended {
        30
    } else {
        5
    };
    let mut at = 17;
    let mut result = Vec::new();
    for _ in 0..bytes[16] {
        let header = bytes.get(at..at + 19).ok_or(StorageError::Container)?;
        at += 19;
        let kind = match header[12] {
            0 => ContainerKind::Chest,
            1 => ContainerKind::Furnace,
            2 => ContainerKind::Hopper,
            3 => ContainerKind::Dropper,
            4 => ContainerKind::Dispenser,
            5 => ContainerKind::Brewing,
            6 => ContainerKind::Anvil,
            7 => ContainerKind::Enchanting,
            8 => ContainerKind::ItemFrame,
            _ => return Err(StorageError::Container),
        };
        let position = std::array::from_fn(|i| {
            i32::from_be_bytes(header[i * 4..i * 4 + 4].try_into().expect("coordenada"))
        });
        let fields: [u16; 3] =
            std::array::from_fn(|i| u16::from_be_bytes([header[13 + i * 2], header[14 + i * 2]]));
        let items = bytes
            .get(at..at + kind.slots() * stride)
            .ok_or(StorageError::Container)?
            .chunks_exact(stride)
            .map(|i| {
                Ok(StoredItem {
                    properties: if properties {
                        aetheris_items::ItemProperties::from_bytes(&i[66..])
                            .ok_or(StorageError::Container)?
                    } else {
                        Default::default()
                    },
                    repair_cost: if worked {
                        u32::from_be_bytes(i[62..66].try_into().expect("work"))
                    } else {
                        0
                    },
                    name: if named {
                        i[30..62].try_into().expect("nome")
                    } else {
                        [0; 32]
                    },
                    id: u16::from_be_bytes([i[0], i[1]]),
                    count: i[2],
                    data: u16::from_be_bytes([i[3], i[4]]),
                    enchantments: if extended {
                        i[5..30].try_into().expect("níveis")
                    } else {
                        [0; 25]
                    },
                })
            })
            .collect::<Result<Vec<_>, StorageError>>()?;
        at += kind.slots() * stride;
        result.push(BlockContainer {
            position,
            kind,
            items,
            burn: fields[0],
            burn_total: fields[1],
            cook: fields[2],
        });
    }
    if at + 4 != bytes.len() || encode(pos, &result)? != bytes {
        return Err(StorageError::Container);
    }
    Ok(result)
}
impl ChunkStore {
    /// Distinguishes a persisted empty tombstone from a never-generated chunk.
    /// Used only off the tick, before materializing terrain and initial loot.
    pub fn has_container_record(&self, pos: ChunkPos) -> Result<bool, StorageError> {
        match std::fs::symlink_metadata(
            self.root
                .join(format!("containers_{}_{}.aect", pos.x, pos.z)),
        ) {
            Ok(_) => Ok(true),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
            Err(e) => Err(e.into()),
        }
    }
    /// Carrega recipientes; ausência significa lista vazia, corrupção é erro explícito.
    pub fn load_containers(&self, pos: ChunkPos) -> Result<Vec<BlockContainer>, StorageError> {
        let file = match File::open(
            self.root
                .join(format!("containers_{}_{}.aect", pos.x, pos.z)),
        ) {
            Ok(file) => file,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(e) => return Err(e.into()),
        };
        let mut bytes = Vec::new();
        file.take(1048577).read_to_end(&mut bytes)?;
        decode(pos, &bytes)
    }
    pub(super) fn save_containers(
        &self,
        pos: ChunkPos,
        state: &[BlockContainer],
    ) -> Result<(), StorageError> {
        atomic_write(
            &self.root,
            &self
                .root
                .join(format!("containers_{}_{}.aect", pos.x, pos.z)),
            &encode(pos, state)?,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn container_crc_bounds_coordinates_and_duplicate_positions_are_validated() {
        let pos = ChunkPos { x: -1, z: 0 };
        let state = vec![BlockContainer::empty([-1, 4, 2], ContainerKind::Chest)];
        let bytes = encode(pos, &state).unwrap();
        assert_eq!(decode(pos, &bytes).unwrap(), state);
        assert!(decode(ChunkPos { x: 0, z: 0 }, &bytes).is_err());
        let mut corrupt = bytes.clone();
        corrupt[30] ^= 1;
        assert!(decode(pos, &corrupt).is_err());
        assert!(decode(pos, &bytes[..bytes.len() - 1]).is_err());
        assert!(encode(pos, &vec![state[0].clone(); 33]).is_err());
        assert!(encode(pos, &[state[0].clone(), state[0].clone()]).is_err());
        let mut invalid = state[0].clone();
        invalid.burn = 1;
        assert!(encode(pos, &[invalid]).is_err());
    }
}
