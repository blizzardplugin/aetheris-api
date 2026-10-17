//! Bounded transient collision shapes. The host journals motion with its terrain transaction.
use crate::{Block, World, WorldError, blocks};
use std::collections::{BTreeMap, BTreeSet};
/// A shape translated between adjacent cells; independent of persistence/protocol crates.
#[derive(Clone, Copy, Debug)]
pub struct MovingShape {
    /// Current lower corner, in world coordinates.
    pub origin: [f32; 3],
    /// Committed destination, suppressed until this moving shape arrives.
    pub destination: [i32; 3],
    /// Authoritative legacy block shape.
    pub block: Block,
    /// A retracting head overlaps the base without replacing its collision.
    pub suppress_destination: bool,
}
#[derive(Default)]
pub(crate) struct MotionCollisions {
    targets: BTreeSet<[i32; 3]>,
    cells: BTreeMap<[i32; 3], Vec<MovingShape>>,
}
impl World {
    fn shape_neighbors(&self, p: [i32; 3]) -> [Option<Block>; 4] {
        [[-1, 0, 0], [1, 0, 0], [0, 0, -1], [0, 0, 1]]
            .map(|d| crate::agriculture::offset(p, d).and_then(|q| self.resident_block(q)))
    }
    /// Replace at most 64 courses of thirteen shapes. Invalid input leaves the old set intact.
    pub fn set_moving_shapes(&mut self, shapes: &[MovingShape]) -> Result<(), WorldError> {
        if shapes.len() > 64 * 13
            || shapes.iter().any(|s| {
                s.block.id == 0
                    || s.block.data > 15
                    || s.origin
                        .iter()
                        .any(|v| !v.is_finite() || v.abs() > 30_000_001.0)
                    || !(0.0..128.0).contains(&s.origin[1])
                    || !(0..128).contains(&s.destination[1])
            })
        {
            return Err(WorldError::Invalid);
        }
        let mut next = MotionCollisions::default();
        for &s in shapes {
            if s.suppress_destination {
                next.targets.insert(s.destination);
            }
            let mut end = s.origin.map(|v| (v + 0.9999).floor() as i32);
            if matches!(s.block.id, 85 | 113 | 139 | 107 | 183..=187) {
                end[1] = (s.origin[1] + 1.4999).floor() as i32;
            }
            let start = s.origin.map(|v| v.floor() as i32);
            for x in start[0]..=end[0] {
                for y in start[1]..=end[1] {
                    for z in start[2]..=end[2] {
                        next.cells.entry([x, y, z]).or_default().push(s);
                    }
                }
            }
        }
        self.moving = next;
        Ok(())
    }
    /// Ray collision against the same translated shapes and terrain as movement.
    pub fn ray_collision_at(&self, cell: [i32; 3], from: [f32; 3], to: [f32; 3]) -> Option<bool> {
        let b = self.collision_block(cell)?;
        if !self.moving.targets.contains(&cell)
            && blocks::ray_connected(
                b,
                self.shape_neighbors(cell),
                std::array::from_fn(|i| from[i] - cell[i] as f32),
                std::array::from_fn(|i| to[i] - cell[i] as f32),
            )
        {
            return Some(true);
        }
        if let Some(below) = crate::agriculture::offset(cell, [0, -1, 0])
            && !self.moving.targets.contains(&below)
            && let Some(b) = self.collision_block(below)
            && matches!(b.id, 85 | 113 | 139 | 107 | 183..=187)
            && blocks::ray_connected(
                b,
                self.shape_neighbors(below),
                std::array::from_fn(|i| from[i] - below[i] as f32),
                std::array::from_fn(|i| to[i] - below[i] as f32),
            )
        {
            return Some(true);
        }
        Some(self.moving.cells.get(&cell).is_some_and(|shapes| {
            shapes.iter().any(|s| {
                blocks::ray_collides(
                    s.block,
                    std::array::from_fn(|i| from[i] - s.origin[i]),
                    std::array::from_fn(|i| to[i] - s.origin[i]),
                )
            })
        }))
    }
    /// Collision for a world-space AABB against terrain and translated piston shapes in this cell.
    pub fn collides_at(&self, cell: [i32; 3], min: [f32; 3], max: [f32; 3]) -> Option<bool> {
        let b = self.collision_block(cell)?;
        if !self.moving.targets.contains(&cell)
            && blocks::connected_shapes(b, self.shape_neighbors(cell), |lo, hi| {
                (0..3)
                    .all(|i| min[i] - (cell[i] as f32) < hi[i] && max[i] - (cell[i] as f32) > lo[i])
            })
        {
            return Some(true);
        }
        if let Some(below) = crate::agriculture::offset(cell, [0, -1, 0])
            && !self.moving.targets.contains(&below)
            && let Some(b) = self.collision_block(below)
            && matches!(b.id, 85 | 113 | 139 | 107 | 183..=187)
            && blocks::connected_shapes(b, self.shape_neighbors(below), |lo, hi| {
                (0..3).all(|i| {
                    min[i] - (below[i] as f32) < hi[i] && max[i] - (below[i] as f32) > lo[i]
                })
            })
        {
            return Some(true);
        }
        Some(self.moving.cells.get(&cell).is_some_and(|shapes| {
            shapes.iter().any(|s| {
                blocks::collides(
                    s.block,
                    std::array::from_fn(|i| min[i] - s.origin[i]),
                    std::array::from_fn(|i| max[i] - s.origin[i]),
                )
            })
        }))
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::{CACHE_ENTRY_BYTES, Chunk, ChunkPos};
    #[test]
    fn half_step_collisions_use_real_shapes_and_do_not_occupy_the_final_cell_early() {
        let mut w = World::new(CACHE_ENTRY_BYTES).unwrap();
        w.insert(Chunk::flat(ChunkPos { x: 0, z: 0 }), &[]).unwrap();
        w.set_block(5, 4, 4, Block { id: 1, data: 0 }).unwrap();
        w.set_moving_shapes(&[MovingShape {
            origin: [4.5, 4.0, 4.0],
            destination: [5, 4, 4],
            block: Block { id: 1, data: 0 },
            suppress_destination: true,
        }])
        .unwrap();
        assert_eq!(
            w.collides_at([4, 4, 4], [4.6, 4.1, 4.1], [4.9, 4.9, 4.9]),
            Some(true)
        );
        assert_eq!(
            w.collides_at([5, 4, 4], [5.6, 4.1, 4.1], [5.9, 4.9, 4.9]),
            Some(false)
        );
        w.set_moving_shapes(&[]).unwrap();
        assert_eq!(
            w.collides_at([5, 4, 4], [5.6, 4.1, 4.1], [5.9, 4.9, 4.9]),
            Some(true)
        );
    }
}
#[cfg(test)]
mod connected_tests {
    use super::*;
    use crate::{CACHE_ENTRY_BYTES, Chunk, ChunkPos};
    #[test]
    fn fence_arms_follow_neighbor_mutations_and_do_not_fill_diagonal_corners() {
        let mut w = World::new(CACHE_ENTRY_BYTES * 2).unwrap();
        w.insert(Chunk::flat(ChunkPos { x: 0, z: 0 }), &[]).unwrap();
        w.insert(Chunk::flat(ChunkPos { x: 1, z: 0 }), &[]).unwrap();
        let p = [15, 4, 5];
        w.set_block(15, 4, 5, Block { id: 85, data: 0 }).unwrap();
        let min = [15.8, 4.2, 5.45];
        let max = [15.9, 4.3, 5.55];
        assert_eq!(w.collides_at(p, min, max), Some(false));
        w.set_block(16, 4, 5, Block { id: 1, data: 0 }).unwrap();
        assert_eq!(w.collides_at(p, min, max), Some(true));
        assert_eq!(
            w.collides_at(p, [15.8, 4.2, 5.8], [15.9, 4.3, 5.9]),
            Some(false)
        );
        assert_eq!(
            w.ray_collision_at(p, [15.8, 4.2, 5.0], [15.8, 4.2, 6.0]),
            Some(true)
        );
        w.set_block(16, 4, 5, Block::default()).unwrap();
        assert_eq!(w.collides_at(p, min, max), Some(false));
    }
    #[test]
    fn hollow_cauldron_bed_cake_and_panes_have_real_free_space() {
        assert!(!blocks::collides(
            Block { id: 118, data: 0 },
            [0.2, 0.4, 0.2],
            [0.8, 0.9, 0.8]
        ));
        assert!(blocks::collides(
            Block { id: 118, data: 0 },
            [0.01, 0.4, 0.2],
            [0.1, 0.9, 0.8]
        ));
        assert!(!blocks::collides(
            Block { id: 26, data: 0 },
            [0.1, 0.6, 0.1],
            [0.9, 0.9, 0.9]
        ));
        assert!(!blocks::collides(
            Block { id: 92, data: 4 },
            [0.1, 0.1, 0.1],
            [0.4, 0.4, 0.9]
        ));
        for id in [101, 102] {
            assert!(!blocks::collides(
                Block { id, data: 0 },
                [0.1, 0.1, 0.1],
                [0.2, 0.9, 0.2]
            ));
            assert!(blocks::collides(
                Block { id, data: 0 },
                [0.1, 0.1, 0.49],
                [0.2, 0.9, 0.51]
            ));
        }
    }
    #[test]
    fn translated_tall_shape_occupies_upper_cell_without_early_destination_collision() {
        let mut w = World::new(CACHE_ENTRY_BYTES).unwrap();
        w.insert(Chunk::flat(ChunkPos { x: 0, z: 0 }), &[]).unwrap();
        let block = Block { id: 85, data: 0 };
        w.set_block(6, 4, 5, block).unwrap();
        w.set_moving_shapes(&[MovingShape {
            origin: [5.5, 4.0, 5.0],
            destination: [6, 4, 5],
            block,
            suppress_destination: true,
        }])
        .unwrap();
        assert_eq!(
            w.collides_at([6, 5, 5], [5.99, 5.1, 5.49], [6.01, 5.2, 5.51]),
            Some(true)
        );
        assert_eq!(
            w.collides_at([6, 5, 5], [6.49, 5.1, 5.49], [6.51, 5.2, 5.51]),
            Some(false)
        );
    }
}
