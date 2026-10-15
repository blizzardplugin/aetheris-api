//! Block entities próprias, limitadas por chunk; itens não transportam NBT arbitrário.
use super::{ChunkStore, StorageError, StoredItem, atomic_write};
use aetheris_world::ChunkPos;
use std::{fs::File, io::Read};

/// Cota de block entities residentes/persistentes por chunk.
pub const MAX_CONTAINERS: usize = 32;
/// Recipiente suportado pelo engine, distinto do tipo numérico da interface.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ContainerKind {
    /// Baú individual com 27 slots.
    Chest,
    /// Fornalha com entrada, combustível e saída.
    Furnace,
}
impl ContainerKind {
    /// Quantidade autoritativa de slots.
    pub fn slots(self) -> usize {
        match self {
            Self::Chest => 27,
            Self::Furnace => 3,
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
    let mut bytes = b"AECT0001".to_vec();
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
            || container.cook >= 200
            || container.burn > container.burn_total
            || container.burn_total > 20000
            || (container.kind == ContainerKind::Chest
                && (container.burn != 0 || container.burn_total != 0 || container.cook != 0))
            || !container.items.iter().all(|i| i.valid())
        {
            return Err(StorageError::Container);
        }
        for coordinate in [x, y, z] {
            bytes.extend(coordinate.to_be_bytes());
        }
        bytes.push(u8::from(container.kind == ContainerKind::Furnace));
        for counter in [container.burn, container.burn_total, container.cook] {
            bytes.extend(counter.to_be_bytes());
        }
        for item in &container.items {
            bytes.extend(item.id.to_be_bytes());
            bytes.push(item.count);
            bytes.extend(item.data.to_be_bytes());
        }
    }
    bytes.extend(crc32fast::hash(&bytes).to_be_bytes());
    Ok(bytes)
}
pub(super) fn decode(pos: ChunkPos, bytes: &[u8]) -> Result<Vec<BlockContainer>, StorageError> {
    if bytes.len() < 21
        || bytes.len() > 6000
        || &bytes[..8] != b"AECT0001"
        || bytes[8..12] != pos.x.to_be_bytes()
        || bytes[12..16] != pos.z.to_be_bytes()
        || crc32fast::hash(&bytes[..bytes.len() - 4])
            != u32::from_be_bytes(bytes[bytes.len() - 4..].try_into().expect("CRC"))
        || bytes[16] as usize > MAX_CONTAINERS
    {
        return Err(StorageError::Container);
    }
    let mut at = 17;
    let mut result = Vec::new();
    for _ in 0..bytes[16] {
        let header = bytes.get(at..at + 19).ok_or(StorageError::Container)?;
        at += 19;
        let kind = match header[12] {
            0 => ContainerKind::Chest,
            1 => ContainerKind::Furnace,
            _ => return Err(StorageError::Container),
        };
        let position = std::array::from_fn(|i| {
            i32::from_be_bytes(header[i * 4..i * 4 + 4].try_into().expect("coordenada"))
        });
        let fields: [u16; 3] =
            std::array::from_fn(|i| u16::from_be_bytes([header[13 + i * 2], header[14 + i * 2]]));
        let items = bytes
            .get(at..at + kind.slots() * 5)
            .ok_or(StorageError::Container)?
            .as_chunks::<5>()
            .0
            .iter()
            .map(|i| StoredItem {
                id: u16::from_be_bytes([i[0], i[1]]),
                count: i[2],
                data: u16::from_be_bytes([i[3], i[4]]),
            })
            .collect();
        at += kind.slots() * 5;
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
        file.take(6001).read_to_end(&mut bytes)?;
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
