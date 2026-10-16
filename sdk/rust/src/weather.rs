//! Decoder sem heap da proposta climática kind 9, ator escalar zero.
use crate::HostError;
/// Snapshot somente leitura, com discriminantes históricos 0..3.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WeatherChange {
    /// Handle opaco do mundo.
    pub world: u64,
    /// Estado anterior.
    pub before: u8,
    /// Estado proposto.
    pub after: u8,
    /// 1=ciclo, 2=comando, 3=API.
    pub cause: u8,
    /// Duração a 20 TPS; offline não avança.
    pub duration_ticks: u32,
}
impl WeatherChange {
    /// Valida comprimento, mundo, estados, causa e duração.
    pub fn parse(bytes: &[u8]) -> Result<Self, HostError> {
        if bytes.len() != 15 {
            return Err(HostError);
        }
        let value = Self {
            world: u64::from_le_bytes(bytes[..8].try_into().map_err(|_| HostError)?),
            before: bytes[8],
            after: bytes[9],
            cause: bytes[10],
            duration_ticks: u32::from_le_bytes(bytes[11..].try_into().map_err(|_| HostError)?),
        };
        if value.world == 0
            || value.before > 3
            || value.after > 3
            || !(1..=3).contains(&value.cause)
            || !(1..=1_728_000).contains(&value.duration_ticks)
        {
            return Err(HostError);
        }
        Ok(value)
    }
}
