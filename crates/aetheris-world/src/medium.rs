//! Contact with fluid surfaces and fire using entity volume, without chunk generation.
use crate::World;
/// Intersected media; fluid metadata controls the surface height.
#[derive(Clone, Copy, Debug, Default)]
pub struct MediumContact {
    /// Escada ou trepadeira intercepta o volume.
    pub climbable: bool,
    /// Teia intercepta o volume.
    pub web: bool,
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
                    out.climbable |= matches!(b.id, 65 | 106);
                    out.web |= b.id == 30;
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
impl World {
    /// Submersion of the eyes, accounting for decay rather than just the voxel ID.
    /// The historical eye threshold is one ninth above the entity-contact surface.
    pub fn eyes_in_water(&self, eye: [f32; 3]) -> bool {
        if eye.iter().any(|v| !v.is_finite()) || !(0.0..128.0).contains(&eye[1]) {
            return false;
        }
        let p = eye.map(|v| v.floor() as i32);
        self.resident_block(p).is_some_and(|b| {
            crate::water::is_water(b)
                && eye[1]
                    < p[1] as f32 + 1.0 - f32::from(if b.data >= 8 { 0 } else { b.data }) / 9.0
        })
    }
    /// Averaged water current over the player's body, normalized before acceleration.
    pub fn body_current(&self, at: [f32; 3]) -> [f32; 3] {
        if at.iter().any(|v| !v.is_finite()) {
            return [0.0; 3];
        }
        let mut flow = [0.0f32; 3];
        for x in (at[0] - 0.299).floor() as i32..=(at[0] + 0.299).floor() as i32 {
            for z in (at[2] - 0.299).floor() as i32..=(at[2] + 0.299).floor() as i32 {
                for y in (at[1] + 0.001).floor() as i32..=(at[1] + 1.799).floor() as i32 {
                    let Some(b) = self
                        .resident_block([x, y, z])
                        .filter(|b| crate::water::is_water(*b))
                    else {
                        continue;
                    };
                    let top =
                        y as f32 + (8.0 - f32::from(if b.data >= 8 { 0 } else { b.data })) / 9.0;
                    if at[1] + 0.001 >= top {
                        continue;
                    }
                    let v = crate::water::flow_vector(self, [x, y, z]);
                    for i in 0..3 {
                        flow[i] += v[i];
                    }
                }
            }
        }
        let length = flow.iter().map(|v| v * v).sum::<f32>().sqrt();
        if length > 0.0 {
            flow.map(|v| v / length)
        } else {
            flow
        }
    }
}
#[cfg(test)]
mod swimming_tests {
    use super::*;
    use crate::{Block, CACHE_ENTRY_BYTES, Chunk, ChunkPos};
    #[test]
    fn eyes_above_shallow_surface_breathe_while_body_still_touches_water() {
        let mut w = World::new(CACHE_ENTRY_BYTES).unwrap();
        w.insert(Chunk::flat(ChunkPos { x: 0, z: 0 }), &[]).unwrap();
        w.set_block(5, 5, 5, Block { id: 8, data: 7 }).unwrap();
        assert!(!w.eyes_in_water([5.5, 5.5, 5.5]));
        assert!(w.eyes_in_water([5.5, 5.2, 5.5]));
        assert!(w.medium_contact([5.5, 5.05, 5.5], 0.6, 1.8).water);
        w.set_block(5, 5, 5, Block { id: 8, data: 8 }).unwrap();
        assert!(w.eyes_in_water([5.5, 5.9, 5.5]));
        assert!(!w.eyes_in_water([f32::NAN, 5.9, 5.5]));
    }
    #[test]
    fn body_current_is_finite_and_uses_body_overlap_beyond_the_foot_cell() {
        let mut w = World::new(CACHE_ENTRY_BYTES).unwrap();
        w.insert(Chunk::flat(ChunkPos { x: 0, z: 0 }), &[]).unwrap();
        w.set_block(5, 4, 5, Block { id: 8, data: 0 }).unwrap();
        w.set_block(6, 4, 5, Block { id: 8, data: 1 }).unwrap();
        let current = w.body_current([4.8, 4.0, 5.5]);
        assert!(current[0] > 0.9);
        assert_eq!(current[1], 0.0);
        assert_eq!(w.body_current([4.5, 5.0, 5.5]), [0.0; 3]);
    }
}
