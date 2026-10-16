//! Contact with fluid surfaces and fire using entity volume, without chunk generation.
use crate::World;
/// Intersected media; fluid metadata controls the surface height.
#[derive(Clone, Copy, Debug, Default)]
pub struct MediumContact {
    /// Water intersects the body.
    pub water: bool,
    /// Lava intersects the body.
    pub lava: bool,
    /// Fire intersects the body.
    pub fire: bool,
}
impl World {
    /// Finite AABB sample; unloaded terrain contributes no environmental hazard.
    pub fn medium_contact(&self, at: [f32; 3], width: f32, height: f32) -> MediumContact {
        let mut out = MediumContact::default();
        if at.iter().any(|v| !v.is_finite())
            || !width.is_finite()
            || !height.is_finite()
            || !(0.0..=4.0).contains(&width)
            || !(0.0..=4.0).contains(&height)
        {
            return out;
        }
        let min = [
            at[0] - width / 2.0 + 0.001,
            at[1] + 0.001,
            at[2] - width / 2.0 + 0.001,
        ];
        let max = [
            at[0] + width / 2.0 - 0.001,
            at[1] + height - 0.001,
            at[2] + width / 2.0 - 0.001,
        ];
        for x in min[0].floor() as i32..=max[0].floor() as i32 {
            for y in min[1].floor().max(0.0) as i32..=(max[1].floor() as i32).min(127) {
                for z in min[2].floor() as i32..=max[2].floor() as i32 {
                    let Some(b) = self.resident_block([x, y, z]) else {
                        continue;
                    };
                    if b.id == 51 {
                        out.fire = true;
                    }
                    if matches!(b.id, 8..=11) {
                        let level = if b.data >= 8 { 0 } else { b.data };
                        let top = y as f32 + (8.0 - f32::from(level)) / 9.0;
                        if min[1] < top {
                            if b.id <= 9 {
                                out.water = true;
                            } else {
                                out.lava = true;
                            }
                        }
                    }
                }
            }
        }
        out
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Block, CACHE_ENTRY_BYTES, Chunk, ChunkPos};
    #[test]
    fn fluid_surface_and_body_contact_do_not_use_only_the_foot_cell() {
        let mut w = World::new(CACHE_ENTRY_BYTES).unwrap();
        w.insert(Chunk::flat(ChunkPos { x: 0, z: 0 }), &[]).unwrap();
        w.set_block(5, 4, 5, Block { id: 10, data: 7 }).unwrap();
        assert!(!w.medium_contact([5.5, 4.2, 5.5], 0.6, 1.8).lava);
        assert!(w.medium_contact([5.5, 4.05, 5.5], 0.6, 1.8).lava);
        w.set_block(5, 5, 5, Block { id: 10, data: 0 }).unwrap();
        assert!(w.medium_contact([5.5, 4.2, 5.5], 0.6, 1.8).lava);
    }
}
