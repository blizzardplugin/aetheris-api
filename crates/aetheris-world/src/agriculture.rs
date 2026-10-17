//! Índice finito de blocos agrícolas e consultas de luz sobre chunks residentes.
use super::*;
use std::collections::{BTreeMap, VecDeque};
/// Blocos que recebem manutenção agrícola; metadados permanecem no chunk/journal.
pub fn tracked(id: u8) -> bool {
    matches!(
        id,
        31 | 32 | 37..=40 | 59 | 60 | 81 | 83 | 104 | 105 | 115 | 127 | 141 | 142 | 244
    )
}
pub(super) fn mark(bits: &mut [u64; 512], i: usize, id: u8) {
    let bit = 1u64 << (i % 64);
    if tracked(id) {
        bits[i / 64] |= bit;
    } else {
        bits[i / 64] &= !bit;
    }
}
pub(super) fn index_chunk(chunk: &Chunk) -> Box<[u64; 512]> {
    let mut bits = Box::new([0; 512]);
    for (i, &id) in chunk.bytes[..BLOCKS].iter().enumerate() {
        mark(&mut bits, i, id);
    }
    bits
}
impl World {
    /// Varredura circular do índice: no máximo limit células, sem carregar chunks ou duplicar células.
    pub fn agriculture_cells(&mut self, limit: usize) -> Vec<[i32; 3]> {
        self.indexed_cells(limit, 0)
    }
    pub(super) fn indexed_cells(&mut self, limit: usize, kind: u8) -> Vec<[i32; 3]> {
        let mut result = Vec::new();
        let cursor = match kind {
            1 => self.winter_cursor,
            2 => self.redstone_cursor,
            3 => self.wire_cursor,
            4 => self.mob_cursor,
            _ => self.farm_cursor,
        };
        let positions: Vec<_> = self.chunks.keys().copied().collect();
        for pass in 0..2 {
            for &pos in &positions {
                if cursor.is_none() && pass == 1 {
                    break;
                }
                if let Some((c, _)) = cursor
                    && ((pass == 0 && pos < c) || (pass == 1 && pos > c))
                {
                    continue;
                }
                let bits = match kind {
                    1 => &self.chunks[&pos].winter,
                    2..=4 => &self.chunks[&pos].redstone,
                    _ => &self.chunks[&pos].farm,
                };
                for (word, &bits) in bits.iter().enumerate() {
                    let mut bits = bits;
                    if let Some((c, i)) = cursor
                        && pos == c
                    {
                        if (pass == 0 && word < i / 64) || (pass == 1 && word > i / 64) {
                            continue;
                        }
                        if word == i / 64 {
                            let lower = if i % 64 == 63 {
                                u64::MAX
                            } else {
                                (1u64 << (i % 64 + 1)) - 1
                            };
                            bits &= if pass == 0 { !lower } else { lower };
                        }
                    }
                    while bits != 0 {
                        let bit = bits.trailing_zeros() as usize;
                        bits &= bits - 1;
                        let i = word * 64 + bit;
                        if kind == 3 && self.chunks[&pos].chunk.bytes[i] != 55 {
                            continue;
                        }
                        let key = (pos, i);
                        let after = cursor.is_none_or(|c| key > c);
                        if after != (pass == 0) {
                            continue;
                        }
                        if result.len() >= limit {
                            return result;
                        }
                        let x = i64::from(pos.x) * 16 + (i >> 11) as i64;
                        let z = i64::from(pos.z) * 16 + ((i >> 7) & 15) as i64;
                        if let (Ok(x), Ok(z)) = (i32::try_from(x), i32::try_from(z)) {
                            result.push([x, (i & 127) as i32, z]);
                            match kind {
                                1 => self.winter_cursor = Some(key),
                                2 => self.redstone_cursor = Some(key),
                                3 => self.wire_cursor = Some(key),
                                4 => self.mob_cursor = Some(key),
                                _ => self.farm_cursor = Some(key),
                            }
                        }
                    }
                }
            }
        }
        result
    }
    /// Leitura sem geração ou promoção no LRU; ausências são explícitas nas regras de borda.
    pub fn resident_block(&self, p: [i32; 3]) -> Option<Block> {
        if !(0..128).contains(&p[1]) {
            return None;
        }
        let pos = ChunkPos::from_block(p[0], p[2]);
        let (x, z) = ChunkPos::local(p[0], p[2]);
        self.chunks.get(&pos)?.chunk.block(x, p[1] as u8, z).ok()
    }
    /// Recebe chuva do proprietário/provedor de clima; o estado é isolado com o próprio mundo.
    pub fn set_raining(&mut self, raining: bool) {
        self.raining = raining;
    }
    /// Chuva alcança a coluna sem cobertura; transparência de vidro não permite atravessar o teto.
    pub fn rain_reaches(&self, p: [i32; 3]) -> bool {
        self.precipitation_at(p) == Some(crate::climate::Precipitation::Rain)
    }
    /// Visão direta do céu, independente do horário; cultivos expostos sobrevivem à noite.
    pub fn agriculture_sky(&self, p: [i32; 3]) -> bool {
        if !(0..128).contains(&p[1]) {
            return false;
        }
        let Some(c) = self.chunks.get(&ChunkPos::from_block(p[0], p[2])) else {
            return false;
        };
        let (x, z) = ChunkPos::local(p[0], p[2]);
        let Ok(i) = index(x, p[1] as u8, z) else {
            return false;
        };
        nibble(&c.chunk.bytes, SKY, i) == 15
    }
    /// Luz para cultivo: céu com escurecimento do relógio e propagação local de fontes emissivas.
    /// Busca limitada a 15-minimum passos; atravessa somente blocos transmissores residentes.
    pub fn agriculture_light(&self, p: [i32; 3], minimum: u8, darken: u8) -> bool {
        self.local_light(p, minimum, darken, true)
    }
    /// Fontes emissivas atuais; exclui luz solar, com busca local finita.
    pub fn artificial_light(&self, p: [i32; 3], minimum: u8) -> bool {
        self.local_light(p, minimum, 15, false)
    }
    fn local_light(&self, p: [i32; 3], minimum: u8, darken: u8, include_sky: bool) -> bool {
        if !(1..=15).contains(&minimum) {
            return false;
        }
        let mut queue = VecDeque::from([(p, 0u8)]);
        let mut distances = BTreeMap::from([(p, 0u8)]);
        while let Some((at, cost)) = queue.pop_front() {
            let Some(block) = self.resident_block(at) else {
                continue;
            };
            let (x, z) = ChunkPos::local(at[0], at[2]);
            let chunk = &self.chunks[&ChunkPos::from_block(at[0], at[2])].chunk;
            let sky = nibble(
                &chunk.bytes,
                SKY,
                index(x, at[1] as u8, z).expect("posição residente"),
            )
            .saturating_sub(darken);
            let emitted = match block.id {
                10 | 11 | 51 | 89 | 91 | 124 | 138 | 169 => 15,
                50 => 14,
                62 => 13,
                74 => 9,
                76 => 7,
                _ => 0,
            };
            if (if include_sky { sky } else { 0 }).max(emitted) >= minimum + cost {
                return true;
            }
            if cost >= 15 - minimum || (at != p && blocks::sky_opacity(block.id) >= 15) {
                continue;
            }
            for d in [
                [1, 0, 0],
                [-1, 0, 0],
                [0, 1, 0],
                [0, -1, 0],
                [0, 0, 1],
                [0, 0, -1],
            ] {
                let Some(next) = offset(at, d) else {
                    continue;
                };
                let next_cost = cost + blocks::sky_opacity(block.id).max(1);
                if next_cost <= 15 - minimum && distances.get(&next).is_none_or(|v| *v > next_cost)
                {
                    distances.insert(next, next_cost);
                    queue.push_back((next, next_cost));
                }
            }
        }
        false
    }
}
/// Adição verificada para coordenadas recebidas de chunks e jogadores.
pub fn offset(p: [i32; 3], d: [i32; 3]) -> Option<[i32; 3]> {
    Some([
        p[0].checked_add(d[0])?,
        p[1].checked_add(d[1])?,
        p[2].checked_add(d[2])?,
    ])
}

impl World {
    /// Aplica lote pequeno somente após validar todos os blocos/revisões, sem commit parcial.
    pub fn apply_blocks(&mut self, changes: &[([i32; 3], Block, Block)]) -> Result<(), WorldError> {
        self.apply_checked_blocks(changes, 128)
    }
    /// Atomic bounded terrain plan; hosts must authorize every public event batch first.
    /// Standard TNT ray geometry fits this bound; the ABI batch remains 128 cells.
    pub fn apply_bulk_blocks(
        &mut self,
        changes: &[([i32; 3], Block, Block)],
    ) -> Result<(), WorldError> {
        self.apply_checked_blocks(changes, 4096)
    }
    fn apply_checked_blocks(
        &mut self,
        changes: &[([i32; 3], Block, Block)],
        limit: usize,
    ) -> Result<(), WorldError> {
        if changes.is_empty() || changes.len() > limit {
            return Err(WorldError::Capacity);
        }
        let mut counts = BTreeMap::<ChunkPos, u64>::new();
        let mut seen = std::collections::BTreeSet::new();
        for (p, before, after) in changes {
            if after.data > 15 || !seen.insert(*p) || self.resident_block(*p) != Some(*before) {
                return Err(WorldError::Invalid);
            }
            *counts.entry(ChunkPos::from_block(p[0], p[2])).or_default() += 1;
        }
        for (pos, count) in counts {
            self.revision(pos)?
                .checked_add(count)
                .ok_or(WorldError::Capacity)?;
        }
        for (p, _, after) in changes {
            self.set_block(p[0], p[1] as u8, p[2], *after)?;
        }
        Ok(())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn index_is_bounded_fair_and_follows_load_mutation_and_eviction() {
        let mut w = World::new(CACHE_ENTRY_BYTES * 2).unwrap();
        let pos = ChunkPos { x: -1, z: -1 };
        let mut c = Chunk::flat(pos);
        c.set_block(15, 4, 15, Block { id: 59, data: 0 }).unwrap();
        w.insert(c, &[]).unwrap();
        w.set_block(-2, 4, -1, Block { id: 60, data: 7 }).unwrap();
        let first = w.agriculture_cells(1);
        let second = w.agriculture_cells(1);
        assert_ne!(first, second);
        assert_eq!(w.agriculture_cells(1), first);
        assert_eq!(w.agriculture_cells(100).len(), 2);
        w.set_block(-1, 4, -1, Block::default()).unwrap();
        assert_eq!(w.agriculture_cells(100), vec![[-2, 4, -1]]);
        let revision = w.revision(pos).unwrap();
        w.mark_saved(pos, revision);
        w.insert(Chunk::flat(ChunkPos { x: 0, z: 0 }), &[]).unwrap();
        w.insert(Chunk::flat(ChunkPos { x: 1, z: 0 }), &[]).unwrap();
        assert!(w.agriculture_cells(100).is_empty());
    }
    #[test]
    fn invalid_late_record_never_partially_applies_a_batch() {
        let mut w = World::new(CACHE_ENTRY_BYTES).unwrap();
        w.insert(Chunk::flat(ChunkPos { x: 0, z: 0 }), &[]).unwrap();
        let before = w.resident_block([1, 3, 1]).unwrap();
        assert!(
            w.apply_blocks(&[
                ([1, 3, 1], before, Block { id: 60, data: 0 }),
                ([20, 3, 1], before, Block { id: 60, data: 0 })
            ])
            .is_err()
        );
        assert_eq!(w.resident_block([1, 3, 1]), Some(before));
        assert!(w.dirty().is_empty());
    }
    #[test]
    fn torch_light_does_not_pass_through_a_sealed_wall() {
        let mut w = World::new(CACHE_ENTRY_BYTES).unwrap();
        let mut c = Chunk::flat(ChunkPos { x: 0, z: 0 });
        for x in 0..16 {
            for z in 0..16 {
                for y in 4..=12 {
                    c.set_block(x, y, z, Block { id: 1, data: 0 }).unwrap();
                }
            }
        }
        for x in 2..=8 {
            c.set_block(x, 5, 5, Block::default()).unwrap();
        }
        c.set_block(7, 5, 5, Block { id: 50, data: 0 }).unwrap();
        w.insert(c, &[]).unwrap();
        assert!(w.agriculture_light([2, 5, 5], 9, 11));
        w.set_block(4, 5, 5, Block { id: 1, data: 0 }).unwrap();
        assert!(!w.agriculture_light([2, 5, 5], 9, 11));
    }
}

#[cfg(test)]
mod budget_tests {
    use super::*;
    #[test]
    fn circular_budget_eventually_covers_a_dense_chunk_without_duplicate_work() {
        let mut w = World::new(CACHE_ENTRY_BYTES).unwrap();
        let mut c = Chunk::flat(ChunkPos { x: 0, z: 0 });
        for x in 0..16 {
            for z in 0..16 {
                c.set_block(x, 4, z, Block { id: 59, data: 0 }).unwrap();
                c.set_block(x, 3, z, Block { id: 60, data: 7 }).unwrap();
            }
        }
        w.insert(c, &[]).unwrap();
        let mut all = std::collections::BTreeSet::new();
        for _ in 0..4 {
            let batch = w.agriculture_cells(128);
            assert_eq!(batch.len(), 128);
            for p in batch {
                assert!(all.insert(p));
            }
        }
        assert_eq!(all.len(), 512);
    }
}
