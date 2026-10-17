//! Prazos históricos de fluido/fogo que excedem os temporizadores curtos do motor.
use serde::{Deserialize, Serialize};
/// Um tick importado conserva seu prazo e o bloco ao qual pertence.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ScheduledBlockTick {
    /// Coordenada global, inclusive altura zero.
    pub position: [i32; 3],
    /// ID histórico de água, lava ou fogo.
    pub block: u8,
    /// Tempo restante em ticks residentes, limitado a um dia de simulação.
    pub ticks: u32,
}
impl ScheduledBlockTick {
    /// Validação independente de terreno; o importador também verifica o bloco salvo.
    pub fn valid(self) -> bool {
        matches!(self.block, 8..=11 | 51)
            && self.ticks <= 1_728_000
            && (0..128).contains(&self.position[1])
            && self.position[0].unsigned_abs() <= 30_000_000
            && self.position[2].unsigned_abs() <= 30_000_000
    }
}

/// Texto de uma placa histórica; não contém Creator nem concede autorização.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StoredSign {
    /// Coordenada global do bloco de placa.
    pub position: [i32; 3],
    /// 63=placa de chão; 68=placa de parede.
    pub block: u8,
    /// Quatro linhas UTF-8, até 256 bytes cada.
    pub lines: [String; 4],
}
impl StoredSign {
    /// Limites de disco e protocolo, sem identidade histórica confiável.
    pub fn valid(&self) -> bool {
        matches!(self.block, 63 | 68)
            && (1..128).contains(&self.position[1])
            && self.position[0].unsigned_abs() <= 30_000_000
            && self.position[2].unsigned_abs() <= 30_000_000
            && self
                .lines
                .iter()
                .all(|s| s.len() <= 256 && !s.chars().any(char::is_control))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::SimulationSnapshot;
    #[test]
    fn long_timers_and_signs_use_v10_read_private_v9_and_refuse_crc_valid_downgrades() {
        let state = SimulationSnapshot {
            scheduled_ticks: vec![ScheduledBlockTick {
                position: [0, 4, 0],
                block: 8,
                ticks: 1000,
            }],
            signs: vec![StoredSign {
                position: [2, 4, 2],
                block: 63,
                lines: ["Brasil".into(), "".into(), "".into(), "".into()],
            }],
            ..Default::default()
        };
        let bytes = state.encode().unwrap();
        assert_eq!(&bytes[..8], b"AESM0010");
        let mut legacy = bytes.clone();
        legacy[..8].copy_from_slice(b"AESM0009");
        let n = legacy.len() - 4;
        let crc = crc32fast::hash(&legacy[..n]);
        legacy[n..].copy_from_slice(&crc.to_be_bytes());
        assert_eq!(SimulationSnapshot::decode(&legacy).unwrap(), state);
        assert_eq!(SimulationSnapshot::decode(&bytes).unwrap(), state);
        for version in b'1'..=b'8' {
            let mut old = bytes.clone();
            old[..8].copy_from_slice(b"AESM0001");
            old[7] = version;
            let n = old.len() - 4;
            let crc = crc32fast::hash(&old[..n]);
            old[n..].copy_from_slice(&crc.to_be_bytes());
            assert!(SimulationSnapshot::decode(&old).is_err());
        }
        let mut dup = state.clone();
        dup.scheduled_ticks.push(dup.scheduled_ticks[0]);
        assert!(!dup.valid());
        let mut bad = state;
        bad.signs[0].lines[0] = "x".repeat(257);
        assert!(!bad.valid());
    }
}
