use super::*;
pub(super) fn mark(bits: &mut [u64; 512], i: usize, id: u8) {
    let bit = 1u64 << (i % 64);
    if matches!(id, 8..=11 | 51) {
        bits[i / 64] |= bit;
    } else {
        bits[i / 64] &= !bit;
    }
}
pub(super) fn index_chunk(c: &Chunk) -> Box<[u64; 512]> {
    let mut bits = Box::new([0; 512]);
    for (i, &id) in c.bytes[..BLOCKS].iter().enumerate() {
        mark(&mut bits, i, id);
    }
    bits
}
impl World {
    /// Bounded resident fluid/fire enumeration; source recovery never scans every voxel.
    pub fn fluid_cells(
        &self,
        pos: ChunkPos,
        from: usize,
        limit: usize,
    ) -> Vec<(usize, [i32; 3], Block)> {
        let mut out = Vec::new();
        if limit == 0 || from >= BLOCKS {
            return out;
        }
        let Some(c) = self.chunks.get(&pos) else {
            return out;
        };
        for word in from / 64..512 {
            let mut bits = c.fluids[word];
            if word == from / 64 {
                bits &= u64::MAX << (from % 64);
            }
            while bits != 0 {
                let bit = bits.trailing_zeros() as usize;
                bits &= bits - 1;
                let i = word * 64 + bit;
                let x = i64::from(pos.x) * 16 + (i >> 11) as i64;
                let z = i64::from(pos.z) * 16 + ((i >> 7) & 15) as i64;
                if let (Ok(x), Ok(z)) = (i32::try_from(x), i32::try_from(z)) {
                    let p = [x, (i & 127) as i32, z];
                    out.push((i, p, self.resident_block(p).unwrap()));
                    if out.len() == limit {
                        return out;
                    }
                }
            }
        }
        out
    }
}
