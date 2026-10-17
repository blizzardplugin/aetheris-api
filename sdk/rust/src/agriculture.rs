//! Decoder sem heap do evento agrícola kind 8. Não concede setters de mundo.
use crate::HostError;
/// Registro somente leitura.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BlockChange {
    /// Coordenadas globais.
    pub position: [i32; 3],
    /// ID/metadata anterior.
    pub before: [u8; 2],
    /// ID/metadata posterior.
    pub after: [u8; 2],
}
/// Causa 1..25 e lote validado integralmente antes da iteração.
pub struct Agriculture<'a> {
    bytes: &'a [u8],
}
impl<'a> Agriculture<'a> {
    /// Rejeita causas desconhecidas, truncamentos, duplicações e metadata inválida.
    pub fn parse(bytes: &'a [u8]) -> Result<Self, HostError> {
        if bytes.len() < 3 || !(1..=25).contains(&bytes[0]) {
            return Err(HostError);
        }
        let n = u16::from_le_bytes([bytes[1], bytes[2]]) as usize;
        if !(1..=128).contains(&n) || bytes.len() != 3 + 16 * n {
            return Err(HostError);
        }
        let tx = Self { bytes };
        for (i, c) in tx.changes().enumerate() {
            if !(0..128).contains(&c.position[1])
                || c.before[1] > 15
                || c.after[1] > 15
                || tx.changes().take(i).any(|v| v.position == c.position)
            {
                return Err(HostError);
            }
        }
        Ok(tx)
    }
    /// Origem numérica estável: Plant/Till/Grow/Fertilize/Hydrate/Dry/Support/Trample/Wash/Snow/Freeze/Melt/Redstone/Piston/Dispense/Explosion/Lava/Fire/Graze/MobExplosion/Anvil/ItemFrame/EndermanPickup/EndermanPlace/MobDoor.
    pub fn cause(&self) -> u8 {
        self.bytes[0]
    }
    /// Itera registros sem alocação e sem reinterpretar memória do host.
    pub fn changes(&self) -> impl Iterator<Item = BlockChange> + '_ {
        self.bytes[3..].as_chunks::<16>().0.iter().map(|b| {
            let coordinate =
                |at| i32::from_le_bytes(b[at..at + 4].try_into().expect("registro validado"));
            BlockChange {
                position: [coordinate(0), coordinate(4), coordinate(8)],
                before: [b[12], b[13]],
                after: [b[14], b[15]],
            }
        })
    }
}
