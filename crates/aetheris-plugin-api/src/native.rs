//! Extensão binária de eventos já executados pela simulação Rust.
use crate::{GameplayEventError, GameplayEventKind as K, PlayerHandle};
/// Payloads LE; notificações de join/quit/death não podem desfazer fatos confirmados.
#[derive(Clone, Copy, Debug)]
pub enum NativeEvent<'a> {
    /// Viagem antes da transferência durável; cancelamento preserva a origem.
    DimensionTravel {
        /// Conexão, quando o viajante é um jogador.
        player: Option<PlayerHandle>,
        /// EID nativo ou zero para jogador.
        entity: u64,
        /// Mundo de destino, diferente do mundo no cabeçalho.
        target: crate::WorldHandle,
        /// IDs de rede históricos [origem, destino].
        dimensions: [u8; 2],
        /// Pés na origem e no destino.
        positions: [[f32; 3]; 2],
    },
    /// Entrada confirmada com nome UTF-8.
    Join {
        /// Handle da conexão corrente.
        player: PlayerHandle,
        /// Nome validado pelo login.
        name: &'a str,
    },
    /// Saída confirmada.
    Quit {
        /// Handle da conexão corrente.
        player: PlayerHandle,
    },
    /// Dano candidato; cause é o discriminante documentado e source o agressor/zero.
    Damage {
        /// EID autoritativo no mundo corrente.
        entity: u64,
        /// Dano candidato finito.
        amount: f32,
        /// Causa estável documentada.
        cause: u8,
        /// Agressor ou zero ambiental.
        source: u64,
    },
    /// Morte confirmada.
    Death {
        /// Handle da conexão corrente.
        player: PlayerHandle,
    },
    /// Interação validada pelo host.
    Interact {
        /// Handle da conexão corrente.
        player: PlayerHandle,
        /// EID autoritativo no mundo corrente.
        entity: u64,
        /// Discriminante da interação.
        action: u8,
    },
    /// Reprodução, antes de criar EID.
    Breed {
        /// EIDs ordenados dos pais.
        parents: [u64; 2],
        /// Tipo legado do filhote.
        kind: u8,
    },
    /// Coleta por mob, antes de consumir a pilha.
    Pickup {
        /// EID do coletor.
        collector: u64,
        /// EID da pilha.
        item: u64,
        /// Quantidade a transferir.
        count: u8,
    },
    /// Texto proposto revalidado pelo host.
    Sign {
        /// Handle da conexão corrente.
        player: PlayerHandle,
        /// Coordenadas da placa.
        position: [i32; 3],
        /// Texto proposto e revalidado.
        lines: &'a [String; 4],
    },
}
impl NativeEvent<'_> {
    /// Discriminante estável da extensão.
    pub fn kind(&self) -> K {
        match self {
            Self::DimensionTravel { .. } => K::DimensionTravel,
            Self::Join { .. } => K::Join,
            Self::Quit { .. } => K::Quit,
            Self::Damage { .. } => K::Damage,
            Self::Death { .. } => K::Death,
            Self::Interact { .. } => K::EntityInteract,
            Self::Breed { .. } => K::EntityBreed,
            Self::Pickup { .. } => K::EntityPickup,
            Self::Sign { .. } => K::SignChange,
        }
    }
    /// Jogador associado, quando realmente existe.
    pub fn player(&self) -> Option<PlayerHandle> {
        match self {
            Self::DimensionTravel { player, .. } => *player,
            Self::Join { player, .. }
            | Self::Quit { player }
            | Self::Death { player }
            | Self::Interact { player, .. }
            | Self::Sign { player, .. } => Some(*player),
            Self::Damage { entity, .. } if *entity < 1 << 63 => PlayerHandle::new(*entity),
            _ => None,
        }
    }
    /// Serialização limitada, independente do protocolo de rede.
    pub fn payload(&self) -> Result<Vec<u8>, GameplayEventError> {
        let mut out = Vec::new();
        match self {
            Self::DimensionTravel {
                player,
                entity,
                target,
                dimensions,
                positions,
            } => {
                if player.is_some() != (*entity == 0)
                    || (player.is_none() && *entity < 1 << 63)
                    || dimensions.iter().any(|d| *d > 1)
                    || dimensions[0] == dimensions[1]
                    || positions.iter().flatten().any(|p| !p.is_finite())
                {
                    return Err(GameplayEventError);
                }
                out.extend(target.0.get().to_le_bytes());
                out.extend(entity.to_le_bytes());
                out.extend(dimensions);
                for p in positions.iter().flatten() {
                    out.extend(p.to_le_bytes());
                }
            }
            Self::Join { name, .. } => {
                if name.is_empty() || name.len() > 64 || name.chars().any(char::is_control) {
                    return Err(GameplayEventError);
                }
                out.extend(name.as_bytes());
            }
            Self::Quit { .. } | Self::Death { .. } => {}
            Self::Damage {
                entity,
                amount,
                cause,
                source,
            } => {
                if *entity == 0
                    || !amount.is_finite()
                    || *amount < 0.0
                    || *amount > 1_000_000.0
                    || !(1..=12).contains(cause)
                {
                    return Err(GameplayEventError);
                }
                out.extend(entity.to_le_bytes());
                out.extend(amount.to_le_bytes());
                out.push(*cause);
                out.extend(source.to_le_bytes());
            }
            Self::Interact { entity, action, .. } => {
                if *entity == 0 || !(1..=17).contains(action) {
                    return Err(GameplayEventError);
                }
                out.extend(entity.to_le_bytes());
                out.push(*action);
            }
            Self::Breed { parents, kind } => {
                if parents[0] == 0 || parents[0] >= parents[1] {
                    return Err(GameplayEventError);
                }
                for id in parents {
                    out.extend(id.to_le_bytes());
                }
                out.push(*kind);
            }
            Self::Pickup {
                collector,
                item,
                count,
            } => {
                if *collector == 0 || *item == 0 || !(1..=64).contains(count) {
                    return Err(GameplayEventError);
                }
                out.extend(collector.to_le_bytes());
                out.extend(item.to_le_bytes());
                out.push(*count);
            }
            Self::Sign {
                position, lines, ..
            } => {
                if !(0..128).contains(&position[1]) {
                    return Err(GameplayEventError);
                }
                for p in position {
                    out.extend(p.to_le_bytes());
                }
                for l in *lines {
                    if l.len() > 384 || l.chars().any(char::is_control) {
                        return Err(GameplayEventError);
                    }
                    out.extend((l.len() as u16).to_le_bytes());
                    out.extend(l.as_bytes());
                }
            }
        }
        Ok(out)
    }
}
