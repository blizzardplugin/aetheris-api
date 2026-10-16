//! Normal block updates: FIFO, historical self/down/up/west/east/north/south order.
use crate::{World, WorldError, agriculture::offset};
use std::collections::{BTreeSet, VecDeque};
/// Maximum queued unique normal updates per world; scan recovery remains available on overflow.
pub const MAX_NEIGHBOR_UPDATES: usize = 65536;
#[derive(Default)]
pub(crate) struct NeighborUpdates {
    queue: VecDeque<[i32; 3]>,
    pending: BTreeSet<[i32; 3]>,
    overflow: bool,
}
impl World {
    /// Queue normal callbacks after a committed mutation, preserving source and side order.
    pub fn notify_block_change(&mut self, p: [i32; 3]) {
        for d in [
            [0, 0, 0],
            [0, -1, 0],
            [0, 1, 0],
            [-1, 0, 0],
            [1, 0, 0],
            [0, 0, -1],
            [0, 0, 1],
        ] {
            if let Some(q) = offset(p, d) {
                if q[0].unsigned_abs() > 30_000_000 || q[2].unsigned_abs() > 30_000_000 {
                    continue;
                }
                if self.updates.pending.contains(&q) {
                    continue;
                }
                if self.updates.queue.len() == MAX_NEIGHBOR_UPDATES {
                    self.updates.overflow = true;
                    continue;
                }
                self.updates.pending.insert(q);
                self.updates.queue.push_back(q);
            }
        }
    }
    /// Defer exactly one callback without notifying its neighbors again.
    pub fn defer_block_update(&mut self, p: [i32; 3]) {
        if !(0..128).contains(&p[1])
            || p[0].unsigned_abs() > 30_000_000
            || p[2].unsigned_abs() > 30_000_000
        {
            return;
        }
        if self.updates.pending.contains(&p) {
            return;
        }
        if self.updates.queue.len() >= MAX_NEIGHBOR_UPDATES {
            self.updates.overflow = true;
            return;
        }
        self.updates.pending.insert(p);
        self.updates.queue.push_back(p);
    }
    /// Read the exact remaining order for the joint journal.
    pub fn pending_block_updates(&self) -> Vec<[i32; 3]> {
        self.updates.queue.iter().copied().collect()
    }
    /// Restore before chunk loading; missing dependencies remain queued rather than generated.
    pub fn restore_block_updates(&mut self, positions: &[[i32; 3]]) -> Result<(), WorldError> {
        if positions.len() > MAX_NEIGHBOR_UPDATES
            || positions.iter().any(|p| {
                !(0..128).contains(&p[1])
                    || p[0].unsigned_abs() > 30_000_000
                    || p[2].unsigned_abs() > 30_000_000
            })
        {
            return Err(WorldError::Invalid);
        }
        let set: BTreeSet<_> = positions.iter().copied().collect();
        if set.len() != positions.len() {
            return Err(WorldError::Invalid);
        }
        self.updates = NeighborUpdates {
            queue: positions.iter().copied().collect(),
            pending: set,
            overflow: false,
        };
        Ok(())
    }
    /// Take a bounded resident prefix; unloaded cells pause without blocking other chunks.
    pub fn take_block_updates(&mut self, limit: usize) -> Vec<[i32; 3]> {
        let mut out = Vec::new();
        for _ in 0..limit.min(self.updates.queue.len()) {
            let p = self.updates.queue.pop_front().unwrap();
            if self.resident_block(p).is_some() {
                self.updates.pending.remove(&p);
                out.push(p);
            } else {
                self.updates.queue.push_back(p);
            }
        }
        out
    }
    /// Overflow is visible to the host; indexed component/support scans recover the stable state.
    pub fn take_update_overflow(&mut self) -> bool {
        std::mem::take(&mut self.updates.overflow)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Block, CACHE_ENTRY_BYTES, Chunk, ChunkPos};
    #[test]
    fn order_is_historical_fifo_and_survives_restore_and_unloaded_borders() {
        let mut w = World::new(2 * CACHE_ENTRY_BYTES).unwrap();
        w.insert(Chunk::flat(ChunkPos { x: 0, z: 0 }), &[]).unwrap();
        w.set_block(5, 5, 5, Block { id: 1, data: 0 }).unwrap();
        let expected = vec![
            [5, 5, 5],
            [5, 4, 5],
            [5, 6, 5],
            [4, 5, 5],
            [6, 5, 5],
            [5, 5, 4],
            [5, 5, 6],
        ];
        assert_eq!(w.pending_block_updates(), expected);
        w.restore_block_updates(&expected).unwrap();
        assert_eq!(w.take_block_updates(7), expected);
        w.notify_block_change([15, 5, 5]);
        assert_eq!(w.take_block_updates(7).len(), 6);
        assert_eq!(w.pending_block_updates(), vec![[16, 5, 5]]);
        w.insert(Chunk::flat(ChunkPos { x: 1, z: 0 }), &[]).unwrap();
        assert_eq!(w.take_block_updates(7), vec![[16, 5, 5]]);
    }
}
