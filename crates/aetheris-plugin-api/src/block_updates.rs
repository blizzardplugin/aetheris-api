//! Contrato público de lotes agrícolas, sem acesso mutável ao mundo.
use crate::GameplayEventError;
/// Cota de alterações por decisão, abaixo do teto de 4096 bytes do ABI.
pub const MAX_BLOCK_CHANGES: usize = 128;
/// Origem da alteração agrícola; discriminantes aditivos estáveis.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum BlockUpdateCause {
    /// Colocação de semente ou planta.
    Plant = 1,
    /// Uso da enxada.
    Till = 2,
    /// Crescimento ou frutificação natural.
    Grow = 3,
    /// Fertilizante consumido pelo jogador.
    Fertilize = 4,
    /// Água restaura umidade do solo.
    Hydrate = 5,
    /// Solo seca ou vira terra.
    Dry = 6,
    /// Planta perde o suporte.
    Support = 7,
    /// Queda comprime a terra arada.
    Trample = 8,
    /// Água remove uma planta e produz seus drops.
    Wash = 9,
    /// Deposição/empilhamento de neve.
    Snow = 10,
    /// Água fonte congela.
    Freeze = 11,
    /// Neve ou gelo derrete.
    Melt = 12,
    /// Alteração de circuito/receptor.
    Redstone = 13,
    /// Movimento atômico de pistão.
    Piston = 14,
    /// Ação especial de dispenser.
    Dispense = 15,
    /// Explosão: todos os lotes são autorizados antes de alterar o terreno.
    Explosion = 16,
    /// Escoamento e solidificação de lava.
    Lava = 17,
    /// Ignição, combustão e extinção de fogo.
    Fire = 18,
    /// Pastagem de criatura que remove grama e restaura lã.
    Graze = 19,
    /// Terreno atingido pela explosão completa de creeper/ghast.
    MobExplosion = 20,
    /// Desgaste confirmado de bigorna, com itens/XP na mesma decisão.
    Anvil = 21,
    /// Inserção, rotação ou retirada de item em moldura.
    ItemFrame = 22,
    /// Enderman transfere um bloco do terreno para custódia persistente.
    EndermanPickup = 23,
    /// Enderman repõe o bloco de sua custódia, depois do preflight de colisão.
    EndermanPlace = 24,
    /// Abertura, fechamento e quebra de portas por navegação de criaturas.
    MobDoor = 25,
    /// Conteúdo, cor ou nível de caldeirão.
    Cauldron = 26,
    /// Edição de texto de placa sem alterar seu bloco.
    SignEdit = 27,
    /// Ignição, criação ou desativação de portal Nether.
    Portal = 28,
    /// Escrita CAS solicitada por plugin com capacidade world_write.
    Plugin = 29,
}
/// Estado anterior/posterior imutável; ambos usam IDs/metadata históricos.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BlockChange {
    /// Coordenadas globais.
    pub position: [i32; 3],
    /// [ID, metadata] observado pelo host.
    pub before: [u8; 2],
    /// [ID, metadata] proposto pelo host.
    pub after: [u8; 2],
}
pub(crate) fn payload(
    cause: BlockUpdateCause,
    changes: &[BlockChange],
) -> Result<Vec<u8>, GameplayEventError> {
    if changes.is_empty() || changes.len() > MAX_BLOCK_CHANGES {
        return Err(GameplayEventError);
    }
    let mut seen = std::collections::BTreeSet::new();
    let mut out = vec![cause as u8];
    out.extend_from_slice(&(changes.len() as u16).to_le_bytes());
    for c in changes {
        if !(0..128).contains(&c.position[1])
            || c.before[1] > 15
            || c.after[1] > 15
            || !seen.insert(c.position)
        {
            return Err(GameplayEventError);
        }
        for p in c.position {
            out.extend_from_slice(&p.to_le_bytes());
        }
        out.extend_from_slice(&c.before);
        out.extend_from_slice(&c.after);
    }
    Ok(out)
}

#[cfg(test)]
mod integration_contract_tests {
    use super::*;
    #[test]
    fn published_redstone_causes_keep_their_wire_ids_when_mob_causes_are_added() {
        let change = BlockChange {
            position: [1, 4, 3],
            before: [2, 0],
            after: [3, 0],
        };
        for (cause, id) in [
            (BlockUpdateCause::Redstone, 13),
            (BlockUpdateCause::Piston, 14),
            (BlockUpdateCause::Dispense, 15),
            (BlockUpdateCause::Explosion, 16),
            (BlockUpdateCause::Lava, 17),
            (BlockUpdateCause::Fire, 18),
            (BlockUpdateCause::Graze, 19),
            (BlockUpdateCause::MobExplosion, 20),
            (BlockUpdateCause::Anvil, 21),
            (BlockUpdateCause::ItemFrame, 22),
            (BlockUpdateCause::EndermanPickup, 23),
            (BlockUpdateCause::EndermanPlace, 24),
            (BlockUpdateCause::MobDoor, 25),
        ] {
            assert_eq!(payload(cause, &[change]).unwrap()[0], id);
        }
    }
}
