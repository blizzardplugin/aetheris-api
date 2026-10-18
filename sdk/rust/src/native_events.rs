//! Parser sem alocação dos eventos nativos aditivos 13..21; todos começam com world:u64 LE.
use crate::HostError;
/// Corpo de um evento nativo, com referências válidas apenas durante o callback.
#[derive(Debug)]
pub enum NativeEvent<'a> {
    /// Portal/respawn dimensional antes de mover qualquer custódia.
    DimensionTravel {
        /// Mundo de destino.
        target: u64,
        /// EID nativo ou zero para o jogador de on_event.
        entity: u64,
        /// IDs de rede [origem,destino].
        dimensions: [u8; 2],
        /// Pés na origem e no destino.
        positions: [[f32; 3]; 2],
    },
    /// Nome do jogador que entrou; o handle vem de on_event.
    Join(&'a str),
    /// Saída confirmada, não cancelável.
    Quit,
    /// Dano candidato: EID, quantidade, causa e fonte autoritativos.
    Damage {
        /// Entidade alvo.
        entity: u64,
        /// Quantidade finita e não negativa.
        amount: f32,
        /// Causa 1..12 do contrato.
        cause: u8,
        /// Agressor ou zero ambiental; efeito usa seu ID legado.
        source: u64,
    },
    /// Morte confirmada, não cancelável.
    Death,
    /// Interação: EID e ação definidos pelo host.
    Interact {
        /// EID no mundo do cabeçalho.
        entity: u64,
        /// Ação estável de interação.
        action: u8,
    },
    /// Reprodução antes do nascimento.
    Breed {
        /// EIDs crescentes dos pais.
        parents: [u64; 2],
        /// Tipo legado do filhote.
        kind: u8,
    },
    /// Transferência física de pilha para criatura.
    Pickup {
        /// EID do coletor.
        collector: u64,
        /// EID da pilha.
        item: u64,
        /// Quantidade candidata.
        count: u8,
    },
    /// Texto proposto da placa, cancelável antes da persistência.
    Sign {
        /// Coordenadas globais.
        position: [i32; 3],
        /// Quatro linhas UTF-8 validadas.
        lines: [&'a str; 4],
    },
}
fn u64_at(b: &[u8], at: usize) -> Result<u64, HostError> {
    Ok(u64::from_le_bytes(
        b.get(at..at + 8)
            .ok_or(HostError)?
            .try_into()
            .map_err(|_| HostError)?,
    ))
}
impl<'a> NativeEvent<'a> {
    /// Retorna mundo e corpo; rejeita truncamento, excesso, valores inválidos e tipos desconhecidos.
    pub fn parse(kind: i32, bytes: &'a [u8]) -> Result<(u64, Self), HostError> {
        let world = u64_at(bytes, 0)?;
        if world == 0 {
            return Err(HostError);
        }
        let b = &bytes[8..];
        let event = match kind {
            21 if b.len() == 42 => {
                let target = u64_at(b, 0)?;
                let entity = u64_at(b, 8)?;
                let dimensions = [b[16], b[17]];
                let mut positions = [[0f32; 3]; 2];
                for (i, p) in positions.iter_mut().flatten().enumerate() {
                    *p = f32::from_le_bytes(
                        b[18 + i * 4..22 + i * 4]
                            .try_into()
                            .map_err(|_| HostError)?,
                    );
                }
                if target == 0
                    || target == world
                    || (entity != 0 && entity < 1 << 63)
                    || dimensions[0] > 1
                    || dimensions[1] > 1
                    || dimensions[0] == dimensions[1]
                    || positions.iter().flatten().any(|p| !p.is_finite())
                {
                    return Err(HostError);
                }
                Self::DimensionTravel {
                    target,
                    entity,
                    dimensions,
                    positions,
                }
            }
            13 if !b.is_empty() && b.len() <= 64 => {
                let name = core::str::from_utf8(b).map_err(|_| HostError)?;
                if name.chars().any(char::is_control) {
                    return Err(HostError);
                }
                Self::Join(name)
            }
            14 if b.is_empty() => Self::Quit,
            16 if b.is_empty() => Self::Death,
            15 if b.len() == 21 => {
                let entity = u64_at(b, 0)?;
                let amount = f32::from_le_bytes(b[8..12].try_into().map_err(|_| HostError)?);
                let cause = b[12];
                let source = u64_at(b, 13)?;
                if entity == 0
                    || !amount.is_finite()
                    || !(0.0..=1_000_000.0).contains(&amount)
                    || !(1..=12).contains(&cause)
                {
                    return Err(HostError);
                }
                Self::Damage {
                    entity,
                    amount,
                    cause,
                    source,
                }
            }
            17 if b.len() == 9 => {
                let entity = u64_at(b, 0)?;
                let action = b[8];
                if entity == 0 || !(1..=17).contains(&action) {
                    return Err(HostError);
                }
                Self::Interact { entity, action }
            }
            18 if b.len() == 17 => {
                let parents = [u64_at(b, 0)?, u64_at(b, 8)?];
                if parents[0] == 0 || parents[0] >= parents[1] {
                    return Err(HostError);
                }
                Self::Breed {
                    parents,
                    kind: b[16],
                }
            }
            19 if b.len() == 17 => {
                let collector = u64_at(b, 0)?;
                let item = u64_at(b, 8)?;
                let count = b[16];
                if collector == 0 || item == 0 || !(1..=64).contains(&count) {
                    return Err(HostError);
                }
                Self::Pickup {
                    collector,
                    item,
                    count,
                }
            }
            20 if b.len() >= 20 => {
                let mut position = [0; 3];
                for (i, p) in position.iter_mut().enumerate() {
                    *p = i32::from_le_bytes(b[i * 4..i * 4 + 4].try_into().map_err(|_| HostError)?);
                }
                if !(0..128).contains(&position[1]) {
                    return Err(HostError);
                }
                let mut at = 12;
                let mut lines = [""; 4];
                for line in &mut lines {
                    let size = u16::from_le_bytes(
                        b.get(at..at + 2)
                            .ok_or(HostError)?
                            .try_into()
                            .map_err(|_| HostError)?,
                    ) as usize;
                    at += 2;
                    if size > 384 {
                        return Err(HostError);
                    }
                    *line = core::str::from_utf8(b.get(at..at + size).ok_or(HostError)?)
                        .map_err(|_| HostError)?;
                    if line.chars().any(char::is_control) {
                        return Err(HostError);
                    }
                    at += size;
                }
                if at != b.len() {
                    return Err(HostError);
                }
                Self::Sign { position, lines }
            }
            _ => return Err(HostError),
        };
        Ok((world, event))
    }
}
