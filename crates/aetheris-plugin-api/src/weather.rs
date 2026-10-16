//! Estados climáticos históricos e motivos estáveis do ABI v1.
/// Limite de um período: 24 horas a 20 TPS.
pub const MAX_WEATHER_TICKS: u32 = 1_728_000;
/// Discriminantes compatíveis com a referência histórica (não são IDs de pacote).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum WeatherKind {
    /// Céu limpo.
    Clear = 0,
    /// Chuva sem trovões.
    Rain = 1,
    /// Chuva e trovões.
    Storm = 2,
    /// Trovões sem precipitação.
    Thunder = 3,
}
impl WeatherKind {
    /// Rejeita estados desconhecidos.
    pub fn from_id(id: u8) -> Option<Self> {
        Some(match id {
            0 => Self::Clear,
            1 => Self::Rain,
            2 => Self::Storm,
            3 => Self::Thunder,
            _ => return None,
        })
    }
    /// Chuva que pode hidratar terreno exposto.
    pub fn raining(self) -> bool {
        matches!(self, Self::Rain | Self::Storm)
    }
    /// Efeito de tempestade/trovões no cliente.
    pub fn thundering(self) -> bool {
        matches!(self, Self::Storm | Self::Thunder)
    }
}
/// Origem de uma proposta de clima; sempre sem jogador fictício.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum WeatherCause {
    /// Expiração natural do período.
    Cycle = 1,
    /// Comando autorizado pelo registro público.
    Command = 2,
    /// Chamada pública do host/plugin nativo.
    Api = 3,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{GameplayEvent, WorldHandle};
    #[test]
    fn weather_event_has_explicit_world_no_actor_and_validated_duration() {
        let world = WorldHandle(std::num::NonZeroU64::new(123).unwrap());
        let event = GameplayEvent::WeatherChange {
            world,
            before: WeatherKind::Clear,
            after: WeatherKind::Storm,
            duration_ticks: 2400,
            cause: WeatherCause::Cycle,
        };
        assert!(event.player().is_none());
        assert_eq!(event.kind() as i32, 9);
        let mut expected = 123u64.to_le_bytes().to_vec();
        expected.extend([0, 2, 1]);
        expected.extend(2400u32.to_le_bytes());
        assert_eq!(event.payload().unwrap(), expected);
        assert!(
            GameplayEvent::WeatherChange {
                world,
                before: WeatherKind::Rain,
                after: WeatherKind::Thunder,
                duration_ticks: 0,
                cause: WeatherCause::Api
            }
            .payload()
            .is_err()
        );
        assert!(!WeatherKind::Thunder.raining());
        assert!(WeatherKind::Thunder.thundering());
        assert!(WeatherKind::from_id(4).is_none());
    }
}
