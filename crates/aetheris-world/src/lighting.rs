//! Bounded relaxation of both historical light nibbles, including removal and chunk seams.
use crate::{BLOCKS, Block, Chunk, ChunkPos, SKY, World, index, nibble, set_nibble};
use std::collections::{BTreeSet, VecDeque};
const BLOCK_LIGHT: usize = SKY + BLOCKS / 2;
/// Hard ceiling on light-cell work per simulation pass.
pub const WORK_PER_TICK: usize = 4096;
const QUEUE_CAPACITY: usize = 65536;
const SIDES: [[i32; 3]; 6] = [
    [1, 0, 0],
    [-1, 0, 0],
    [0, 1, 0],
    [0, -1, 0],
    [0, 0, 1],
    [0, 0, -1],
];
/// Emission levels used by the original protocol-era blocks.
pub fn emission(b: Block) -> u8 {
    match b.id {
        10 | 11 | 51 | 89 | 91 | 124 | 138 | 169 => 15,
        50 => 15,
        62 => 13,
        90 => 11,
        74 => 9,
        76 => 7,
        39 => 1,
        _ => 0,
    }
}
/// Opacity for propagation; partial shapes transmit light, fluids attenuate it.
pub fn opacity(b: Block) -> u8 {
    match b.id {
        26
        | 29
        | 33
        | 34
        | 44
        | 53
        | 54
        | 60
        | 64
        | 67
        | 71
        | 81
        | 85
        | 92
        | 108
        | 109
        | 113
        | 114
        | 116..=118
        | 120
        | 128
        | 134..=136
        | 139
        | 144..=146
        | 151
        | 154
        | 156
        | 158
        | 163
        | 164
        | 178
        | 180
        | 182 => 0,
        _ => crate::blocks::sky_opacity(b.id),
    }
}
pub(super) fn direct_sky(c: &Chunk) -> Box<[u8; BLOCKS / 2]> {
    let mut bytes = Box::new([0; BLOCKS / 2]);
    for x in 0..16 {
        for z in 0..16 {
            let mut sky = 15u8;
            for y in (0..128).rev() {
                let i = index(x, y, z).unwrap();
                sky = sky.saturating_sub(opacity(c.block(x, y, z).unwrap()));
                set_nibble(&mut *bytes, 0, i, sky);
            }
        }
    }
    bytes
}
#[derive(Default)]
pub(crate) struct LightQueue {
    cells: VecDeque<[i32; 3]>,
    seen: BTreeSet<[i32; 3]>,
    overflow: bool,
    cursor: Option<ChunkPos>,
}
impl World {
    fn queue_light(&mut self, p: [i32; 3]) {
        if !(0..128).contains(&p[1])
            || !self.contains(ChunkPos::from_block(p[0], p[2]))
            || self.lighting.seen.contains(&p)
        {
            return;
        }
        if self.lighting.cells.len() >= QUEUE_CAPACITY {
            self.lighting.overflow = true;
            return;
        }
        self.lighting.seen.insert(p);
        self.lighting.cells.push_back(p);
    }
    pub(super) fn light_chunk_loaded(&mut self, pos: ChunkPos) {
        // Revisit resident neighbours to remove stale imported light and stitch seams.
        for (p, c) in &mut self.chunks {
            if (i64::from(p.x) - i64::from(pos.x)).abs() + (i64::from(p.z) - i64::from(pos.z)).abs()
                <= 1
            {
                c.light_scan = 0;
            }
        }
    }
    pub(super) fn light_column_changed(&mut self, p: [i32; 3]) {
        let pos = ChunkPos::from_block(p[0], p[2]);
        let (x, z) = ChunkPos::local(p[0], p[2]);
        let c = self.chunks.get_mut(&pos).unwrap();
        c.light_publish = true;
        let mut sky = if self.nether { 0u8 } else { 15u8 };
        for y in (0..128u8).rev() {
            let i = index(x, y, z).unwrap();
            sky = sky.saturating_sub(opacity(c.chunk.block(x, y, z).unwrap()));
            set_nibble(&mut *c.direct_sky, 0, i, sky);
        }
        // Chunk::set_block recalculates SKY vertically, so every overwritten cell
        // and its neighbours must participate even if their final level is unchanged.
        for y in 0..128 {
            let at = [p[0], y, p[2]];
            self.queue_light(at);
            for d in SIDES {
                if let Some(q) = crate::agriculture::offset(at, d) {
                    self.queue_light(q);
                }
            }
        }
    }
    /// Current propagated sky/block levels. Missing chunks are never generated.
    pub fn light_at(&self, p: [i32; 3]) -> Option<[u8; 2]> {
        if !(0..128).contains(&p[1]) {
            return None;
        }
        let c = &self.chunks.get(&ChunkPos::from_block(p[0], p[2]))?.chunk;
        let (x, z) = ChunkPos::local(p[0], p[2]);
        let i = index(x, p[1] as u8, z).ok()?;
        Some([nibble(&c.bytes, SKY, i), nibble(&c.bytes, BLOCK_LIGHT, i)])
    }
    /// Whether all resident light work has converged; useful before functional snapshots.
    pub fn lighting_pending(&self) -> bool {
        self.lighting.overflow
            || !self.lighting.cells.is_empty()
            || self.chunks.values().any(|c| c.light_scan < BLOCKS)
    }
    fn scan_light_cell(&mut self) -> Option<[i32; 3]> {
        let next = self
            .chunks
            .iter()
            .find(|(p, c)| self.lighting.cursor.is_none_or(|at| **p > at) && c.light_scan < BLOCKS)
            .or_else(|| self.chunks.iter().find(|(_, c)| c.light_scan < BLOCKS))
            .map(|(p, _)| *p)?;
        self.lighting.cursor = Some(next);
        let c = self.chunks.get_mut(&next).unwrap();
        let i = c.light_scan;
        c.light_scan += 1;
        let x = i64::from(next.x) * 16 + (i >> 11) as i64;
        let z = i64::from(next.z) * 16 + ((i >> 7) & 15) as i64;
        Some([
            i32::try_from(x).ok()?,
            (i & 127) as i32,
            i32::try_from(z).ok()?,
        ])
    }
    /// Process a bounded number of cells; revisions cover light-only changes as well.
    /// Overflow triggers a finite resident rescan, never silent loss or chunk generation.
    pub fn step_lighting(&mut self, budget: usize) -> usize {
        let mut changed = BTreeSet::new();
        let mut done = 0;
        for turn in 0..budget.min(WORK_PER_TICK) {
            if self.lighting.cells.is_empty() && self.lighting.overflow {
                self.lighting.overflow = false;
                for c in self.chunks.values_mut() {
                    c.light_scan = 0;
                }
            }
            // Reserve half the work for scans so continuous changes cannot starve loads.
            let scan = if turn % 2 == 0 {
                self.scan_light_cell()
            } else {
                None
            };
            let p = if let Some(p) = scan {
                Some(p)
            } else if let Some(p) = self.lighting.cells.pop_front() {
                self.lighting.seen.remove(&p);
                Some(p)
            } else {
                self.scan_light_cell()
            };
            let Some(p) = p else {
                break;
            };
            done += 1;
            let Some(b) = self.resident_block(p) else {
                continue;
            };
            let pos = ChunkPos::from_block(p[0], p[2]);
            let (x, z) = ChunkPos::local(p[0], p[2]);
            let i = index(x, p[1] as u8, z).unwrap();
            let mut next = [nibble(&*self.chunks[&pos].direct_sky, 0, i), emission(b)];
            let attenuation = opacity(b).max(1);
            for d in SIDES {
                if let Some(level) = crate::agriculture::offset(p, d).and_then(|q| self.light_at(q))
                {
                    for channel in 0..2 {
                        next[channel] = if channel == 0 && self.nether {
                            0
                        } else {
                            next[channel].max(level[channel].saturating_sub(attenuation))
                        };
                    }
                }
            }
            if self.light_at(p) == Some(next) {
                continue;
            }
            let c = self.chunks.get_mut(&pos).unwrap();
            set_nibble(&mut c.chunk.bytes, SKY, i, next[0]);
            set_nibble(&mut c.chunk.bytes, BLOCK_LIGHT, i, next[1]);
            c.light_publish = true;
            changed.insert(pos);
            for d in SIDES {
                if let Some(q) = crate::agriculture::offset(p, d) {
                    self.queue_light(q);
                }
            }
        }
        for p in changed {
            let c = self.chunks.get_mut(&p).unwrap();
            c.revision = c.revision.saturating_add(1);
        }
        done
    }
    /// Coalesced chunks requiring a refreshed columns packet for connected clients.
    pub fn take_light_updates(&mut self) -> Vec<ChunkPos> {
        self.chunks
            .iter_mut()
            .filter_map(|(p, c)| std::mem::take(&mut c.light_publish).then_some(*p))
            .collect()
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::CACHE_ENTRY_BYTES;
    fn world() -> World {
        let mut w = World::new(CACHE_ENTRY_BYTES * 3).unwrap();
        w.insert(Chunk::flat(ChunkPos { x: 0, z: 0 }), &[]).unwrap();
        w
    }
    fn settle(w: &mut World) {
        for _ in 0..2000 {
            if !w.lighting_pending() {
                return;
            }
            assert!(w.step_lighting(usize::MAX) <= WORK_PER_TICK);
        }
        panic!("lighting did not converge");
    }
    fn put(w: &mut World, p: [i32; 3], id: u8) {
        w.set_block(p[0], p[1] as u8, p[2], Block { id, data: 0 })
            .unwrap();
    }
    #[test]
    fn torch_spreads_into_chunk_bytes_and_removal_clears_cycles() {
        let mut w = world();
        put(&mut w, [8, 5, 8], 50);
        settle(&mut w);
        assert_eq!(w.light_at([8, 5, 8]).unwrap()[1], 15);
        assert_eq!(w.light_at([10, 5, 8]).unwrap()[1], 13);
        let c = &w.chunks[&ChunkPos { x: 0, z: 0 }].chunk;
        assert_eq!(
            nibble(c.columns(), BLOCK_LIGHT, index(10, 5, 8).unwrap()),
            13
        );
        put(&mut w, [8, 5, 8], 0);
        settle(&mut w);
        assert_eq!(w.light_at([10, 5, 8]).unwrap()[1], 0);
        assert!(!w.take_light_updates().is_empty());
        assert!(w.take_light_updates().is_empty());
    }
    #[test]
    fn opaque_enclosure_blocks_emission_and_sky_but_opening_admits_lateral_sky() {
        let mut w = world();
        for x in 3..=9 {
            for z in 3..=9 {
                put(&mut w, [x, 7, z], 1);
            }
        }
        for y in 4..=6 {
            for a in 3..=9 {
                for p in [[3, y, a], [9, y, a], [a, y, 3], [a, y, 9]] {
                    put(&mut w, p, 1);
                }
            }
        }
        settle(&mut w);
        assert_eq!(w.light_at([4, 5, 6]).unwrap(), [0, 0]);
        put(&mut w, [3, 5, 6], 0);
        settle(&mut w);
        assert!(w.light_at([4, 5, 6]).unwrap()[0] >= 12);
        put(&mut w, [3, 5, 6], 1);
        put(&mut w, [4, 5, 6], 50);
        settle(&mut w);
        assert_eq!(w.light_at([2, 5, 6]).unwrap()[1], 0);
        assert_eq!(w.light_at([5, 5, 6]).unwrap()[1], 14);
    }
    #[test]
    fn late_neighbor_load_stitches_negative_seam_and_removal_persists() {
        let mut w = world();
        put(&mut w, [0, 5, 8], 10);
        settle(&mut w);
        assert!(w.light_at([-1, 5, 8]).is_none());
        w.insert(Chunk::flat(ChunkPos { x: -1, z: 0 }), &[])
            .unwrap();
        settle(&mut w);
        assert_eq!(w.light_at([-1, 5, 8]).unwrap()[1], 14);
        put(&mut w, [0, 5, 8], 0);
        settle(&mut w);
        let (revision, c) = w.snapshot(ChunkPos { x: -1, z: 0 }).unwrap();
        assert!(revision > 0);
        let c = Chunk::from_columns(c.position(), c.columns().to_vec()).unwrap();
        let mut restored = World::new(CACHE_ENTRY_BYTES).unwrap();
        restored.insert(c, &[]).unwrap();
        settle(&mut restored);
        assert_eq!(restored.light_at([-1, 5, 8]).unwrap()[1], 0);
    }
    #[test]
    fn alternate_source_survives_removal_and_fluids_attenuate() {
        let mut w = world();
        put(&mut w, [5, 5, 5], 50);
        put(&mut w, [9, 5, 5], 89);
        settle(&mut w);
        put(&mut w, [5, 5, 5], 0);
        put(&mut w, [8, 5, 5], 8);
        settle(&mut w);
        assert_eq!(w.light_at([8, 5, 5]).unwrap()[1], 13);
        assert_eq!(w.light_at([9, 5, 5]).unwrap()[1], 15);
        assert!(w.artificial_light([8, 5, 5], 13));
    }
    #[test]
    fn loaded_phantom_light_is_recomputed_with_bounded_work() {
        let mut c = Chunk::flat(ChunkPos { x: 0, z: 0 });
        set_nibble(&mut c.bytes, BLOCK_LIGHT, index(2, 5, 2).unwrap(), 15);
        let mut w = World::new(CACHE_ENTRY_BYTES).unwrap();
        w.insert(c, &[]).unwrap();
        assert_eq!(w.step_lighting(0), 0);
        assert!(w.lighting_pending());
        settle(&mut w);
        assert_eq!(w.light_at([2, 5, 2]).unwrap()[1], 0);
    }
    #[test]
    fn eviction_rechecks_seam_and_queue_overflow_is_recovered() {
        let mut w = World::new(CACHE_ENTRY_BYTES * 2).unwrap();
        let a = ChunkPos { x: 0, z: 0 };
        let b = ChunkPos { x: 1, z: 0 };
        w.insert(Chunk::flat(a), &[]).unwrap();
        w.insert(Chunk::flat(b), &[]).unwrap();
        put(&mut w, [15, 5, 5], 89);
        settle(&mut w);
        assert_eq!(w.light_at([16, 5, 5]).unwrap()[1], 14);
        for p in [a, b] {
            w.mark_saved(p, w.revision(p).unwrap());
        }
        w.insert(Chunk::flat(ChunkPos { x: 4, z: 0 }), &[b])
            .unwrap();
        settle(&mut w);
        assert_eq!(w.light_at([16, 5, 5]).unwrap()[1], 0);
        // An overflowed queue requests a full finite rescan rather than losing work.
        w.lighting.overflow = true;
        assert!(w.lighting_pending());
        settle(&mut w);
        assert!(!w.lighting_pending());
    }
    #[test]
    fn metadata_only_changes_preserve_lateral_nibbles_without_relighting() {
        let mut w = world();
        put(&mut w, [5, 5, 5], 50);
        settle(&mut w);
        let before = w.light_at([5, 5, 5]).unwrap();
        let revision = w.revision(ChunkPos { x: 0, z: 0 }).unwrap();
        w.set_block(5, 5, 5, Block { id: 50, data: 1 }).unwrap();
        assert_eq!(w.light_at([5, 5, 5]).unwrap(), before);
        assert!(!w.lighting_pending());
        assert!(w.revision(ChunkPos { x: 0, z: 0 }).unwrap() > revision);
    }
}
