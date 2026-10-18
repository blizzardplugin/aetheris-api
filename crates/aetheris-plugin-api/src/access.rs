//! Leituras de snapshots: sem I/O, geração ou referência mutável ao servidor.
use serde::{Deserialize, Serialize};
/// Entidade residente; EID é um identificador opaco escopado ao mundo.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct EntitySnapshot {
    /// EID autoritativo.
    pub id: u64,
    /// Mundo autoritativo.
    pub world: u64,
    /// Tipo legado.
    pub kind: u8,
    /// Posição dos pés.
    pub position: [f32; 3],
    /// Velocidade por passo.
    pub velocity: [f32; 3],
    /// Saúde autoritativa.
    pub health: f32,
}
impl EntitySnapshot {
    /// Layout estável: id:u64, world:u64, kind:u8, xyz/vxyz/health:f32 LE (45 bytes).
    pub fn bytes(&self) -> Vec<u8> {
        let mut out = self.id.to_le_bytes().to_vec();
        out.extend(self.world.to_le_bytes());
        out.push(self.kind);
        for v in self
            .position
            .iter()
            .chain(&self.velocity)
            .chain(std::iter::once(&self.health))
        {
            out.extend(v.to_le_bytes());
        }
        out
    }
}
/// Slot somente leitura; item contém o layout completo ItemSnapshot (66 + propriedades).
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SlotSnapshot {
    /// 0 mochila, 1 armadura, 2 recipiente aberto.
    pub area: u8,
    /// Índice lógico.
    pub slot: u8,
    /// Payload de transação, interpretável pelo parser SDK existente.
    #[serde(with = "crate::wire_bytes")]
    pub item: Vec<u8>,
}
/// Sender fornecido pelo executor após autorização, nunca fabricado pelo plugin.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct SenderSnapshot {
    /// Zero representa console local; outro valor representa conexão corrente.
    pub player: u64,
    /// Nome público limitado.
    pub name: String,
    /// Nós efetivamente concedidos pelo host, não solicitações do manifesto.
    pub permissions: Vec<String>,
}
/// Janela limitada compartilhada entre WASM e Lua; não concede capacidades por si só.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct AccessSnapshot {
    /// No máximo 32 entidades residentes próximas ao jogador.
    pub entities: Vec<EntitySnapshot>,
    /// Mochila, armadura e recipiente aberto; no máximo 96 slots.
    pub inventory: Vec<SlotSnapshot>,
    /// Disponível em comandos e eventos com jogador, conforme política do host.
    pub sender: Option<SenderSnapshot>,
}
impl AccessSnapshot {
    /// Rejeita snapshots inválidos antes de enviar dados a qualquer runtime.
    pub fn valid(&self) -> bool {
        let mut ids = std::collections::BTreeSet::new();
        let mut slots = std::collections::BTreeSet::new();
        self.entities.len() <= 32
            && self.inventory.len() <= 96
            && self.entities.iter().all(|e| {
                e.id != 0
                    && e.world != 0
                    && ids.insert(e.id)
                    && e.position
                        .iter()
                        .chain(&e.velocity)
                        .chain(std::iter::once(&e.health))
                        .all(|n| n.is_finite())
            })
            && self.inventory.iter().all(|s| {
                s.area <= 2
                    && s.slot
                        < match s.area {
                            0 => 36,
                            1 => 4,
                            _ => 54,
                        }
                    && slots.insert((s.area, s.slot))
                    && s.item.len() == 66 + aetheris_items::DOCUMENT_PROPERTY_BYTES
            })
            && self.sender.as_ref().is_none_or(|s| {
                !s.name.is_empty()
                    && s.name.len() <= 64
                    && !s.name.chars().any(char::is_control)
                    && s.permissions.len() <= 128
                    && s.permissions.iter().all(|p| {
                        !p.is_empty() && p.len() <= 128 && !p.chars().any(char::is_control)
                    })
            })
    }
}

/// Janela do mundo para decisões sem jogador, incluindo automação e criaturas.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct WorldSnapshot {
    /// Handle autoritativo do mundo ativo.
    pub world: u64,
    /// Blocos residentes explicitamente selecionados, no máximo 32.
    pub blocks: Vec<crate::BlockSnapshot>,
    /// Entidades limitadas e identidade opcional do executor.
    pub access: AccessSnapshot,
}
impl WorldSnapshot {
    /// Validação de domínio antes de qualquer callback.
    pub fn valid(&self) -> bool {
        self.world != 0
            && self.blocks.len() <= 32
            && self
                .blocks
                .iter()
                .all(|b| (0..128).contains(&b.position[1]) && b.data < 16)
            && self.access.valid()
            && self.access.entities.iter().all(|e| e.world == self.world)
    }
}
