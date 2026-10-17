//! Snapshot de automação: on_event kind 7 tem ator zero, sem falso handle de jogador.
use crate::{HostError, InventoryItem};
/// Alteração de slot de recipiente do mundo.
#[derive(Clone, Copy, Debug)]
pub struct WorldInventoryChange {
    /// Coordenadas globais xyz.
    pub position: [i32; 3],
    /// Slot real do recipiente.
    pub slot: u8,
    /// Valor anterior.
    pub before: InventoryItem,
    /// Valor proposto.
    pub after: InventoryItem,
}
/// Visão validada sem alocação do lote atual.
pub struct WorldTransaction<'a> {
    bytes: &'a [u8],
    stride: usize,
}
fn record(bytes: &[u8]) -> WorldInventoryChange {
    let size = (bytes.len() - 13) / 2;
    WorldInventoryChange {
        position: core::array::from_fn(|i| {
            i32::from_le_bytes(bytes[i * 4..i * 4 + 4].try_into().expect("xyz"))
        }),
        slot: bytes[12],
        before: crate::inventory::item(&bytes[13..13 + size]),
        after: crate::inventory::item(&bytes[13 + size..]),
    }
}
impl<'a> WorldTransaction<'a> {
    /// Aceita somente contagem/slots/itens válidos e posições únicas por slot.
    pub fn parse(bytes: &'a [u8]) -> Result<Self, HostError> {
        let document = bytes.first() == Some(&253);
        let opaque = document || bytes.first() == Some(&254);
        let properties = opaque || bytes.first() == Some(&255);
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
        let Some(header) = bytes.first() else {
            return Err(HostError);
        };
        let count = usize::from(header & 31);
        if header & 64 != 0 && header & 128 == 0 {
            return Err(HostError);
        }
        if header & 32 != 0 && header & 64 == 0 {
            return Err(HostError);
        }
        if properties && *header & 224 != 224 {
            return Err(HostError);
        }
        let stride = if properties {
            145 + 2 * property_bytes
        } else if header & 32 != 0 {
            145
        } else if header & 64 != 0 {
            137
        } else if header & 128 != 0 {
            73
        } else {
            23
        };
        if !(1..=16).contains(&count) || bytes.len() != 1 + count * stride || bytes.len() > 32768 {
            return Err(HostError);
        }
        let mut seen = [([0; 3], 0u8); 16];
        for (index, b) in bytes[1..].chunks_exact(stride).enumerate() {
            if properties {
                for offset in [79, 145 + property_bytes] {
                    if crate::ItemProperties::from_bytes(&b[offset..offset + property_bytes])
                        .is_none()
                    {
                        return Err(HostError);
                    }
                }
            }
            let c = record(b);
            if !(1..128).contains(&c.position[1])
                || c.slot >= 54
                || c.before == c.after
                || !crate::inventory::valid(c.before)
                || !crate::inventory::valid(c.after)
                || seen[..index].contains(&(c.position, c.slot))
            {
                return Err(HostError);
            }
            seen[index] = (c.position, c.slot);
        }
        Ok(Self { bytes, stride })
    }
    /// Diferenças somente leitura, válidas apenas durante on_event.
    pub fn changes(&self) -> impl Iterator<Item = WorldInventoryChange> + '_ {
        self.bytes[1..].chunks_exact(self.stride).map(record)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn world_transaction_rejects_bad_size_or_duplicate_slots() {
        let mut b = [0u8; 24];
        b[0] = 1;
        b[5] = 4;
        b[13] = 0;
        b[14] = 8;
        b[16] = 1;
        assert!(WorldTransaction::parse(&b).is_ok());
        assert!(WorldTransaction::parse(&b[..23]).is_err());
        b[13] = 54;
        assert!(WorldTransaction::parse(&b).is_err());
    }
}
