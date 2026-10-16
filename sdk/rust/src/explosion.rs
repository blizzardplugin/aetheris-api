//! Snapshot sem heap da decisão global de explosão, evento kind 12.
use crate::HostError;
/// Dados autoritativos antes de qualquer efeito no mundo.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Explosion {
    /// Mundo da decisão, inclusive quando não há jogador.
    pub world: u64,
    /// Centro em coordenadas globais.
    pub center: [f32; 3],
    /// Força máxima de TNT, quatro.
    pub strength: f32,
}
impl Explosion {
    /// Valida payload exato de quatro floats little-endian e limites do host.
    pub fn parse(bytes: &[u8]) -> Result<Self, HostError> {
        if bytes.len() != 24 {
            return Err(HostError);
        }
        let center = core::array::from_fn(|i| {
            f32::from_le_bytes(
                bytes[8 + i * 4..8 + i * 4 + 4]
                    .try_into()
                    .expect("four bytes"),
            )
        });
        let strength = f32::from_le_bytes(bytes[20..24].try_into().expect("four bytes"));
        let world = u64::from_le_bytes(bytes[..8].try_into().map_err(|_| HostError)?);
        if world == 0
            || center
                .iter()
                .any(|v| !v.is_finite() || v.abs() > 30_000_000.0)
            || !strength.is_finite()
            || !(0.1..=4.0).contains(&strength)
        {
            return Err(HostError);
        }
        Ok(Self {
            world,
            center,
            strength,
        })
    }
}
