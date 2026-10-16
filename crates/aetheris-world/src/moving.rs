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
            let end = s.origin.map(|v| (v + 0.9999).floor() as i32);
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
            && blocks::ray_collides(
                b,
                std::array::from_fn(|i| from[i] - cell[i] as f32),
                std::array::from_fn(|i| to[i] - cell[i] as f32),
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
            && blocks::collides(
                b,
                std::array::from_fn(|i| min[i] - cell[i] as f32),
                std::array::from_fn(|i| max[i] - cell[i] as f32),
            )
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
