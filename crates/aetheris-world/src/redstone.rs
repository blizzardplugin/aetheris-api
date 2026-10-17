//! IDs e índice de componentes MCPE 0.15; nenhuma geração/I/O na simulação.
use super::*;
/// Componentes ativos e receptores históricos.
pub fn tracked(id: u8) -> bool {
    matches!(id, 23 | 25 | 27..=29 | 33 | 34 | 46 | 55 | 64 | 66 | 69..=72 | 75..=77 | 93 | 94 | 96 | 107 | 123..=126 | 131 | 132 | 143 | 146 | 147..=150 | 151 | 152 | 154 | 167 | 178 | 183..=187|193..=197)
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
    /// Varredura circular limitada a componentes residentes.
    pub fn redstone_cells(&mut self, limit: usize) -> Vec<[i32; 3]> {
        self.indexed_cells(limit, 2)
    }
    /// Varredura independente para IA; não rouba o cursor de circuitos/fios.
    pub fn mob_component_cells(&mut self, limit: usize) -> Vec<[i32; 3]> {
        self.indexed_cells(limit, 4)
    }
    /// Independent fair wire scan; shares the component bitmap without extra chunk memory.
    pub fn wire_cells(&mut self, limit: usize) -> Vec<[i32; 3]> {
        self.indexed_cells(limit, 3)
    }
}
/// Frente por metadata de pistão/dispenser: baixo, cima, norte, sul, oeste, leste.
pub fn facing(data: u8) -> [i32; 3] {
    match data & 7 {
        0 => [0, -1, 0],
        1 => [0, 1, 0],
        2 => [0, 0, -1],
        3 => [0, 0, 1],
        4 => [-1, 0, 0],
        _ => [1, 0, 0],
    }
}
/// Frente de repetidores/comparadores legados: sul, oeste, norte, leste.
pub fn horizontal(data: u8) -> [i32; 3] {
    [[0, 0, 1], [-1, 0, 0], [0, 0, -1], [1, 0, 0]][(data & 3) as usize]
}
/// Cubos condutores; vidro, folhas, meios blocos e block entities não conduzem.
pub fn conductor(block: Block) -> bool {
    blocks::sky_opacity(block.id) == 15
        && !matches!(block.id, 23 | 25 | 27..=30 | 33..=36 | 44 | 54 | 60..=62 | 64 | 67 | 71 | 79 | 81 | 85 | 88 | 92..=94 | 96 | 101 | 107..=109 | 113 | 114 | 116..=118 | 120 | 125 | 126 | 128 | 134..=136 | 138 | 139 | 144..=146 | 151 | 154 | 156 | 158 | 163 | 164 | 167 | 171 | 178 | 180 | 182..=198 | 250)
}

impl World {
    /// Collision-only view: upper doors inherit orientation/open state from their lower half.
    pub fn collision_block(&self, p: [i32; 3]) -> Option<Block> {
        if !(0..128).contains(&p[1]) {
            return None;
        }
        let (x, z) = ChunkPos::local(p[0], p[2]);
        self.chunks
            .get(&ChunkPos::from_block(p[0], p[2]))?
            .chunk
            .collision_block(x, p[1] as u8, z)
            .ok()
    }
}
impl World {
    /// Limited tile stream within one resident chunk, independent of simulation's scan cursor.
    pub fn piston_tiles(
        &self,
        pos: ChunkPos,
        from: usize,
        limit: usize,
    ) -> Vec<(usize, [i32; 3], Block)> {
        if limit == 0 {
            return vec![];
        }
        let Some(c) = self.chunks.get(&pos) else {
            return vec![];
        };
        let mut out = vec![];
        for word in from / 64..512 {
            let mut bits = c.redstone[word];
            if word == from / 64 {
                bits &= u64::MAX << (from % 64);
            }
            while bits != 0 {
                let bit = bits.trailing_zeros() as usize;
                bits &= bits - 1;
                let i = word * 64 + bit;
                let x = i64::from(pos.x) * 16 + (i >> 11) as i64;
                let z = i64::from(pos.z) * 16 + ((i >> 7) & 15) as i64;
                let (Ok(x), Ok(z)) = (i32::try_from(x), i32::try_from(z)) else {
                    continue;
                };
                let p = [x, (i & 127) as i32, z];
                let Some(b) = self.resident_block(p) else {
                    continue;
                };
                if matches!(b.id, 29 | 33) {
                    out.push((i, p, b));
                    if out.len() >= limit {
                        return out;
                    }
                }
            }
        }
        out
    }
}
impl Chunk {
    /// Collision-only door shape, combining both halves and hinge orientation.
    pub fn collision_block(&self, x: u8, y: u8, z: u8) -> Result<Block, WorldError> {
        let b = self.block(x, y, z)?;
        if !matches!(b.id, 64 | 71 | 193..=197) {
            return Ok(b);
        }
        let ly = if b.data & 8 != 0 {
            y.checked_sub(1).ok_or(WorldError::Invalid)?
        } else {
            y
        };
        let mut low = self.block(x, ly, z)?;
        if low.id != b.id || low.data & 8 != 0 {
            return Ok(b);
        }
        if ly < 127
            && self
                .block(x, ly + 1, z)
                .is_ok_and(|top| top.id == b.id && top.data & 9 == 9)
            && low.data & 4 != 0
        {
            low.data = (low.data & !3) | ((low.data + 2) & 3);
        }
        Ok(low)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn redstone_index_is_fair_updates_after_batch_and_does_not_generate_missing_chunks() {
        let mut world = World::new(CACHE_ENTRY_BYTES * 2).unwrap();
        let pos = ChunkPos { x: -1, z: 0 };
        let mut c = Chunk::flat(pos);
        c.set_block(15, 4, 2, Block { id: 55, data: 0 }).unwrap();
        c.set_block(14, 4, 2, Block { id: 33, data: 5 }).unwrap();
        world.insert(c, &[]).unwrap();
        assert!(world.piston_tiles(pos, 0, 0).is_empty());
        assert!((188..=192).all(|id| !tracked(id)));
        let a = world.redstone_cells(1);
        let b = world.redstone_cells(1);
        assert_ne!(a, b);
        assert_eq!(world.redstone_cells(1), a);
        world.set_block(-1, 4, 2, Block::default()).unwrap();
        assert_eq!(world.redstone_cells(9), vec![[-2, 4, 2]]);
        assert!(world.resident_block([0, 4, 2]).is_none());
        assert_eq!(world.loaded(), 1);
        let tiles = world.piston_tiles(pos, 0, 1);
        assert_eq!(tiles[0].1, [-2, 4, 2]);
        assert!(world.piston_tiles(pos, tiles[0].0 + 1, 1).is_empty());
    }
}

#[cfg(test)]
mod wire_cursor_tests {
    use super::*;
    #[test]
    fn wire_cursor_is_independent_fair_and_tracks_mutation_without_an_extra_bitmap() {
        let mut w = World::new(CACHE_ENTRY_BYTES * 2).unwrap();
        let p = ChunkPos { x: -1, z: 0 };
        let mut c = Chunk::flat(p);
        for x in 0..16 {
            c.set_block(x, 4, 2, Block { id: 55, data: 0 }).unwrap();
        }
        c.set_block(0, 5, 2, Block { id: 152, data: 0 }).unwrap();
        w.insert(c, &[]).unwrap();
        assert!(w.wire_cells(0).is_empty());
        let mut seen = std::collections::BTreeSet::new();
        for _ in 0..16 {
            // The other subsystem may scan freely without stealing wire work.
            w.redstone_cells(3);
            let p = w.wire_cells(1)[0];
            assert_eq!(p[1], 4);
            assert!(seen.insert(p));
        }
        assert_eq!(w.wire_cells(1), vec![[-16, 4, 2]]);
        w.set_block(-15, 4, 2, Block::default()).unwrap();
        assert_eq!(w.wire_cells(1), vec![[-14, 4, 2]]);
        assert_eq!(w.loaded(), 1);
    }
}
#[cfg(test)]
mod mob_index_tests {
    use super::*;
    #[test]
    fn mob_scan_does_not_consume_redstone_or_wire_cursors() {
        fn fixture() -> World {
            let mut w = World::new(CACHE_ENTRY_BYTES * 2).unwrap();
            w.insert(Chunk::flat(ChunkPos { x: 0, z: 0 }), &[]).unwrap();
            for (p, id) in [
                ([1, 4, 1], 55),
                ([2, 4, 2], 64),
                ([3, 4, 3], 69),
                ([4, 4, 4], 55),
            ] {
                w.set_block(p[0], p[1] as u8, p[2], Block { id, data: 0 })
                    .unwrap();
            }
            w
        }
        let mut a = fixture();
        let mut b = fixture();
        for _ in 0..12 {
            assert_eq!(a.redstone_cells(1), b.redstone_cells(1));
            assert_eq!(a.wire_cells(1), b.wire_cells(1));
            assert_eq!(a.mob_component_cells(1).len(), 1);
        }
        assert_eq!(a.mob_component_cells(64).len(), 4);
    }
}
