//! Escritas diferidas: formato binário comum, capacidade e contexto revalidados pelo host.
use crate::{Capabilities, EngineSnapshot, access::WorldSnapshot};
use serde::{Deserialize, Serialize};
/// Limite por callback e por lote de inventário.
pub const MAX_MUTATIONS: usize = 16;
/// Tamanho canônico de ItemSnapshot.
pub const ITEM_BYTES: usize = 66 + aetheris_items::DOCUMENT_PROPERTY_BYTES;
/// Limite de um pedido, incluindo dezesseis pares de itens completos.
pub const MAX_MUTATION_BYTES: usize = 32768;
/// Pedido imutável. O retorno de admissão não é confirmação de persistência.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Mutation {
    /// 1 saúde, 2 fome, 3 modo, 4 teleporte, 5 impulso, 6 efeito, 7 limpar efeitos;
    /// 8 saúde de entidade, 9 movimento, 10 teleporte, 11 remoção;
    /// 12 lote de slots CAS, 13 bloco CAS, 14 tempo, 15 clima, 16 mensagem.
    pub code: u8,
    /// Mundo capturado; nunca é inferido do mundo ativo ao aplicar.
    pub world: u64,
    /// Jogador corrente, entidade da janela ou zero para escrita de mundo.
    pub target: u64,
    /// Corpo binário LE, sem ponteiros nem JSON arbitrário de plugins.
    #[serde(with = "crate::wire_bytes")]
    pub data: Vec<u8>,
}
impl Mutation {
    /// Cabeçalho code:u8, world:u64, target:u64 seguido do corpo.
    pub fn decode(bytes: &[u8]) -> Option<Self> {
        if !(17..=MAX_MUTATION_BYTES).contains(&bytes.len()) {
            return None;
        }
        Some(Self {
            code: bytes[0],
            world: u64::from_le_bytes(bytes[1..9].try_into().ok()?),
            target: u64::from_le_bytes(bytes[9..17].try_into().ok()?),
            data: bytes[17..].to_vec(),
        })
    }
    /// Valida forma, valores, capacidade e escopo na fronteira dos dois runtimes.
    pub fn authorized(
        &self,
        caps: &Capabilities,
        player: Option<&EngineSnapshot>,
        world: Option<&WorldSnapshot>,
    ) -> bool {
        if player.is_some_and(|p| !p.valid_for(Some(p.player.handle)))
            || world.is_some_and(|w| {
                !w.valid() || player.is_some_and(|p| p.player.world.0.get() != w.world)
            })
        {
            return false;
        }
        if self.world == 0 || self.data.len() + 17 > MAX_MUTATION_BYTES {
            return false;
        }
        let current = player
            .map(|p| p.player.world.0.get())
            .or_else(|| world.map(|w| w.world));
        if current != Some(self.world) {
            return false;
        }
        let player_target = player.is_some_and(|p| p.player.handle.get() == self.target);
        let entity_target = player
            .map(|p| &p.access)
            .or_else(|| world.map(|w| &w.access))
            .is_some_and(|a| {
                a.entities
                    .iter()
                    .any(|e| e.id == self.target && e.world == self.world)
            });
        let vector = |limit: f32| {
            self.data.len() == 12
                && self.data.as_chunks::<4>().0.iter().all(|b| {
                    let v = f32::from_le_bytes(*b);
                    v.is_finite() && v.abs() <= limit
                })
        };
        let d = &self.data;
        match self.code {
            1 => {
                caps.players_write && player_target && self.health_value().is_some_and(|v| v <= 40.)
            }
            2 => caps.players_write && player_target && d.len() == 1 && d[0] <= 20,
            3 => caps.players_write && player_target && d.len() == 1 && d[0] <= 1,
            4 => caps.players_write && player_target && vector(30_000_000.),
            5 => caps.players_write && player_target && vector(4.),
            6 => {
                caps.players_write
                    && player_target
                    && d.len() == 6
                    && (1..=23).contains(&d[0])
                    && d[1] <= 4
                    && (1..=72000)
                        .contains(&u32::from_le_bytes(d[2..6].try_into().expect("duração")))
            }
            7 => caps.players_write && player_target && d.is_empty(),
            8 => {
                caps.entities_write
                    && entity_target
                    && self.health_value().is_some_and(|v| v > 0. && v <= 200.)
            }
            9 => caps.entities_write && entity_target && vector(4.),
            10 => caps.entities_write && entity_target && vector(30_000_000.),
            11 => caps.entities_write && entity_target && d.is_empty(),
            12 => {
                caps.inventory_write
                    && player_target
                    && self.inventory_slots().is_some_and(|slots| {
                        player.is_some_and(|p| {
                            slots.iter().all(|(area, slot, before, _)| {
                                p.access.inventory.iter().any(|s| {
                                    s.area == *area && s.slot == *slot && s.item == *before
                                })
                            })
                        })
                    })
            }
            13 => {
                caps.world_write
                    && self.target == 0
                    && d.len() == 16
                    && d[13] < 16
                    && d[15] < 16
                    && {
                        let pos = self.block_position();
                        player
                            .map(|p| p.blocks.as_slice())
                            .or_else(|| world.map(|w| w.blocks.as_slice()))
                            .is_some_and(|blocks| {
                                blocks
                                    .iter()
                                    .any(|b| b.position == pos && [b.id, b.data] == d[12..14])
                            })
                    }
            }
            14 => {
                caps.world_write
                    && self.target == 0
                    && d.len() == 4
                    && u32::from_le_bytes(d[..].try_into().expect("tempo")) < 24000
            }
            15 => {
                caps.world_write
                    && self.target == 0
                    && d.len() == 5
                    && d[0] <= 3
                    && (1..=crate::weather::MAX_WEATHER_TICKS)
                        .contains(&u32::from_le_bytes(d[1..].try_into().expect("clima")))
            }
            16 => {
                caps.players_write
                    && player_target
                    && !d.is_empty()
                    && d.len() <= 256
                    && std::str::from_utf8(d).is_ok_and(|s| !s.chars().any(char::is_control))
            }
            17 => {
                caps.entities_write
                    && self.target == 0
                    && d.len() == 13
                    && d[1..].as_chunks::<4>().0.iter().all(|b| {
                        let n = f32::from_le_bytes(*b);
                        n.is_finite() && n.abs() <= 29_999_999.
                    })
            }
            18 => {
                caps.world_write && player_target && self.sign_lines().is_some() && {
                    let pos = self.block_position();
                    player.is_some_and(|p| {
                        p.blocks
                            .iter()
                            .any(|b| b.position == pos && matches!(b.id, 63 | 68))
                    })
                }
            }
            19 => {
                caps.entities_write
                    && entity_target
                    && d.len() == 6
                    && (1..=23).contains(&d[0])
                    && d[1] <= 4
                    && (1..=72000).contains(&u32::from_le_bytes(d[2..].try_into().unwrap()))
            }
            20 => caps.entities_write && entity_target && d.is_empty(),
            _ => false,
        }
    }
    /// Posição de um pedido de bloco previamente autorizado.
    pub fn block_position(&self) -> [i32; 3] {
        std::array::from_fn(|i| {
            i32::from_le_bytes(
                self.data[i * 4..i * 4 + 4]
                    .try_into()
                    .expect("posição validada"),
            )
        })
    }
    /// Saúde canônica em 1/10000 de ponto; aceita também o corpo inteiro anterior.
    pub fn health_value(&self) -> Option<f32> {
        let value = match self.data.as_slice() {
            [n] => f32::from(*n),
            bytes if bytes.len() == 4 => f32::from_le_bytes(bytes.try_into().ok()?),
            _ => return None,
        };
        let units = aetheris_items::health::quantize(value)?;
        Some(units as f32 / aetheris_items::health::SCALE as f32)
    }
    /// Quatro linhas UTF-8 limitadas; posição xyz seguida de len:u16 + bytes por linha.
    pub fn sign_lines(&self) -> Option<[String; 4]> {
        let mut rest = self.data.get(12..)?;
        let mut lines = Vec::new();
        for _ in 0..4 {
            let len = u16::from_le_bytes(rest.get(..2)?.try_into().ok()?) as usize;
            let text = std::str::from_utf8(rest.get(2..2 + len)?).ok()?;
            if len > 96 || text.chars().any(char::is_control) {
                return None;
            }
            lines.push(text.to_owned());
            rest = rest.get(2 + len..)?;
        }
        if !rest.is_empty() {
            return None;
        }
        lines.try_into().ok()
    }
    /// Lote CAS: count:u8 seguido de area:u8,slot:u8,before:Item,after:Item.
    pub fn inventory_slots(&self) -> Option<Vec<SlotWrite<'_>>> {
        let n = usize::from(*self.data.first()?);
        let size = 66 + aetheris_items::DOCUMENT_PROPERTY_BYTES;
        if !(1..=16).contains(&n) || self.data.len() != 1 + n * (2 + size * 2) {
            return None;
        }
        let mut seen = std::collections::BTreeSet::new();
        let mut out = Vec::with_capacity(n);
        for b in self.data[1..].chunks_exact(2 + size * 2) {
            if b[0] > 1 || b[1] >= if b[0] == 0 { 36 } else { 4 } || !seen.insert((b[0], b[1])) {
                return None;
            }
            out.push((b[0], b[1], &b[2..2 + size], &b[2 + size..]));
        }
        Some(out)
    }
}
/// Área, índice, estado esperado e substituição de um slot.
pub type SlotWrite<'a> = (u8, u8, &'a [u8], &'a [u8]);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        PlayerHandle, PlayerSnapshot, WorldHandle,
        access::{AccessSnapshot, EntitySnapshot, SlotSnapshot},
    };
    fn snapshot() -> EngineSnapshot {
        EngineSnapshot {
            player: PlayerSnapshot {
                handle: PlayerHandle::new(7).unwrap(),
                name: "Brasil".into(),
                position: [0., 4., 0.],
                world: WorldHandle(std::num::NonZeroU64::new(2).unwrap()),
            },
            blocks: vec![crate::BlockSnapshot {
                position: [0, 3, 0],
                id: 1,
                data: 0,
            }],
            access: AccessSnapshot {
                entities: vec![EntitySnapshot {
                    id: u64::MAX,
                    world: 2,
                    kind: 10,
                    position: [0., 4., 0.],
                    velocity: [0.; 3],
                    health: 4.,
                }],
                inventory: vec![SlotSnapshot {
                    area: 0,
                    slot: 0,
                    item: crate::ItemSnapshot::default().snapshot_bytes(),
                }],
                sender: None,
            },
        }
    }
    #[test]
    fn writes_require_exact_capability_current_world_and_target() {
        let s = snapshot();
        let m = Mutation {
            code: 1,
            world: 2,
            target: 7,
            data: vec![10],
        };
        assert!(!m.authorized(&Capabilities::default(), Some(&s), None));
        let caps = Capabilities {
            players_write: true,
            ..Default::default()
        };
        assert!(m.authorized(&caps, Some(&s), None));
        assert!(
            !Mutation {
                target: 8,
                ..m.clone()
            }
            .authorized(&caps, Some(&s), None)
        );
        assert!(
            !Mutation {
                world: 3,
                ..m.clone()
            }
            .authorized(&caps, Some(&s), None)
        );
        assert!(!m.authorized(&caps, None, None));
        assert!(
            !Mutation {
                code: 8,
                target: u64::MAX,
                ..m
            }
            .authorized(&caps, Some(&s), None)
        );
        assert!(
            Mutation {
                code: 9,
                world: 2,
                target: u64::MAX,
                data: [1f32, 0., 0.]
                    .into_iter()
                    .flat_map(f32::to_le_bytes)
                    .collect()
            }
            .authorized(
                &Capabilities {
                    entities_write: true,
                    ..Default::default()
                },
                Some(&s),
                None
            )
        );
    }
    #[test]
    fn binary_shapes_non_finite_vectors_and_out_of_window_blocks_fail_closed() {
        assert!(Mutation::decode(&[0; 16]).is_none());
        assert!(Mutation::decode(&vec![0; MAX_MUTATION_BYTES + 1]).is_none());
        let s = snapshot();
        let caps = Capabilities {
            world_write: true,
            players_write: true,
            ..Default::default()
        };
        for n in [f32::NAN, f32::INFINITY, 30_000_100.] {
            assert!(
                !Mutation {
                    code: 4,
                    world: 2,
                    target: 7,
                    data: [n, 4., 0.].into_iter().flat_map(f32::to_le_bytes).collect()
                }
                .authorized(&caps, Some(&s), None)
            );
        }
        for n in [f32::NAN, f32::INFINITY, -1., 40.1] {
            assert!(
                !Mutation {
                    code: 1,
                    world: 2,
                    target: 7,
                    data: n.to_le_bytes().to_vec()
                }
                .authorized(&caps, Some(&s), None)
            );
        }
        assert!(
            Mutation {
                code: 1,
                world: 2,
                target: 7,
                data: 14.25f32.to_le_bytes().to_vec()
            }
            .authorized(&caps, Some(&s), None)
        );
        let mut data: Vec<_> = [0i32, 3, 0]
            .into_iter()
            .flat_map(i32::to_le_bytes)
            .collect();
        data.extend([1, 0, 2, 0]);
        let mut m = Mutation {
            code: 13,
            world: 2,
            target: 0,
            data,
        };
        assert!(m.authorized(&caps, Some(&s), None));
        m.data[0] = 1;
        assert!(!m.authorized(&caps, Some(&s), None));
    }
    #[test]
    fn inventory_batches_reject_duplicates_foreign_slots_and_stale_preconditions() {
        let s = snapshot();
        let caps = Capabilities {
            inventory_write: true,
            ..Default::default()
        };
        let mut data = vec![1, 0, 0];
        data.extend(crate::ItemSnapshot::default().snapshot_bytes());
        data.extend(
            crate::ItemSnapshot {
                id: 264,
                count: 1,
                ..Default::default()
            }
            .snapshot_bytes(),
        );
        let m = Mutation {
            code: 12,
            world: 2,
            target: 7,
            data,
        };
        assert!(m.authorized(&caps, Some(&s), None));
        let mut duplicate = m.clone();
        duplicate.data[0] = 2;
        duplicate.data.extend(&m.data[1..]);
        assert!(!duplicate.authorized(&caps, Some(&s), None));
        let mut stale = m.clone();
        stale.data[3] = 1;
        assert!(!stale.authorized(&caps, Some(&s), None));
        let mut foreign = m;
        foreign.data[2] = 1;
        assert!(!foreign.authorized(&caps, Some(&s), None));
    }
}
