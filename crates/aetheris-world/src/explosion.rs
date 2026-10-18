//! Historical strength-four explosions, ray resistance and collision-shape exposure.
use crate::{Block, World, WorldError};
use std::collections::BTreeMap;
/// Blast resistance in the units consumed by the ray attenuation formula.
/// Fluids absorb terrain blasts; unbreakable blocks never acquire a negative resistance.
pub fn resistance(b: Block) -> f32 {
    match b.id {
        7 | 90 | 119 | 120 | 137 | 166 | 209..=211 | 217 | 255 => 3_600_000.0,
        49 => 1200.0,
        116 | 130 => 600.0,
        8..=11 => 100.0,
        0
        | 6
        | 27
        | 28
        | 31
        | 32
        | 37..=40
        | 46
        | 50
        | 51
        | 55
        | 59
        | 63
        | 65
        | 66
        | 68..=70
        | 72
        | 75..=77
        | 83
        | 93
        | 94
        | 104..=106
        | 111
        | 115
        | 126
        | 131
        | 132
        | 140..=143
        | 147..=150
        | 165
        | 175
        | 244 => 0.0,
        18 | 161 | 78 | 80 | 26 => 0.2,
        20 | 89 | 95 | 102 | 160 | 169 => 0.3,
        87 | 81 => 0.4,
        3 | 12 | 13 | 29 | 33 | 34 | 79 | 88 | 92 | 117 | 174 => 0.5,
        2 | 60 | 82 | 110 | 198 | 243 => 0.6,
        24 | 25 | 35 | 43 | 44 | 128 | 155 | 156 | 171 | 179..=182 => 0.8,
        86 | 91 | 103 => 1.0,
        17 | 47 | 162 => 2.0,
        54 | 58 | 146 => 2.5,
        5
        | 14..=16
        | 21
        | 56
        | 53
        | 64
        | 73
        | 74
        | 85
        | 96
        | 107
        | 129
        | 134..=136
        | 158
        | 163
        | 164
        | 183..=187
        | 193..=197 => 3.0,
        23 | 61 | 62 | 125 => 3.5,
        154 => 4.8,
        52 | 71 | 101 | 167 => 5.0,
        1
        | 4
        | 22
        | 41
        | 42
        | 45
        | 48
        | 57
        | 67
        | 84
        | 97..=100
        | 108
        | 109
        | 112..=114
        | 118
        | 123
        | 124
        | 133
        | 139
        | 145
        | 152
        | 153
        | 173 => 6.0,
        121 => 9.0,
        138 => 3.0,
        _ => 2.0,
    }
}
impl World {
    /// 1352 surface rays, step .3, force .7..1.3 times strength. Never loads chunks.
    /// Strength is bounded to five (Nether beds); no truncation to the public event batch size.
    pub fn explosion_blocks(
        &self,
        center: [f32; 3],
        strength: f32,
        seed: u64,
    ) -> Result<Vec<([i32; 3], Block)>, WorldError> {
        self.explosion_reachable(center, strength, seed, false)
    }
    /// Same rays including air cells, used only for the post-blast fire decision.
    pub fn explosion_fire_cells(
        &self,
        center: [f32; 3],
        strength: f32,
        seed: u64,
    ) -> Result<Vec<([i32; 3], Block)>, WorldError> {
        self.explosion_reachable(center, strength, seed, true)
    }
    fn explosion_reachable(
        &self,
        center: [f32; 3],
        strength: f32,
        mut seed: u64,
        include_air: bool,
    ) -> Result<Vec<([i32; 3], Block)>, WorldError> {
        if center.iter().any(|v| !v.is_finite()) || !(0.1..=5.0).contains(&strength) {
            return Err(WorldError::Invalid);
        }
        let mut affected = BTreeMap::new();
        for x in 0..16 {
            for y in 0..16 {
                for z in 0..16 {
                    if ![x, y, z].iter().any(|v| *v == 0 || *v == 15) {
                        continue;
                    }
                    let direction = [x, y, z].map(|v| v as f32 / 15.0 * 2.0 - 1.0);
                    let length = direction.iter().map(|v| v * v).sum::<f32>().sqrt();
                    let step = direction.map(|v| v / length * 0.3);
                    seed = seed.max(1);
                    seed ^= seed << 13;
                    seed ^= seed >> 7;
                    seed ^= seed << 17;
                    let mut force = strength * (0.7 + (seed % 601) as f32 / 1000.0);
                    let mut at = center;
                    while force > 0.0 {
                        let p = at.map(|v| v.floor() as i32);
                        if !(0..128).contains(&p[1]) {
                            break;
                        }
                        let b = self.resident_block(p).ok_or(WorldError::Missing)?;
                        if b.id != 0 {
                            force -= (resistance(b) + 0.3) * 0.3;
                        }
                        if force > 0.0 && (include_air || b.id != 0) {
                            affected.insert(p, b);
                        }
                        at = std::array::from_fn(|i| at[i] + step[i]);
                        force -= 0.225;
                    }
                }
            }
        }
        Ok(affected.into_iter().collect())
    }
    /// DDA through resident collision shapes; partial blocks do not become full cubes.
    pub fn segment_clear(&self, from: [f32; 3], to: [f32; 3]) -> bool {
        if from.iter().chain(to.iter()).any(|v| !v.is_finite())
            || (0..3).any(|i| (to[i] - from[i]).abs() > 32.0)
        {
            return false;
        }
        let mut p = from.map(|v| v.floor() as i32);
        let end = to.map(|v| v.floor() as i32);
        let delta = std::array::from_fn::<_, 3, _>(|i| to[i] - from[i]);
        let step = delta.map(|v| {
            if v > 0.0 {
                1
            } else if v < 0.0 {
                -1
            } else {
                0
            }
        });
        let stride = delta.map(|v| {
            if v == 0.0 {
                f32::INFINITY
            } else {
                v.abs().recip()
            }
        });
        let mut next = std::array::from_fn::<_, 3, _>(|i| {
            if step[i] > 0 {
                (p[i] as f32 + 1.0 - from[i]) * stride[i]
            } else if step[i] < 0 {
                (from[i] - p[i] as f32) * stride[i]
            } else {
                f32::INFINITY
            }
        });
        for _ in 0..100 {
            if self.ray_collision_at(p, from, to) != Some(false) {
                return false;
            }
            if p == end {
                return true;
            }
            let t = next.into_iter().fold(f32::INFINITY, f32::min);
            if t > 1.0 {
                return true;
            }
            for i in 0..3 {
                if next[i] <= t + 1e-6 {
                    p[i] += step[i];
                    next[i] += stride[i];
                }
            }
        }
        false
    }
    /// Fraction of the entity volume visible to the blast, using the historical sample grid.
    pub fn explosion_exposure(&self, center: [f32; 3], min: [f32; 3], max: [f32; 3]) -> f32 {
        if (0..3).any(|i| {
            !min[i].is_finite() || !max[i].is_finite() || max[i] < min[i] || max[i] - min[i] > 4.0
        }) {
            return 0.0;
        }
        let steps = std::array::from_fn::<_, 3, _>(|i| {
            ((max[i] - min[i]) * 2.0 + 1.0).floor().max(1.0) as usize
        });
        let mut visible = 0;
        let mut total = 0;
        for x in 0..=steps[0] {
            for y in 0..=steps[1] {
                for z in 0..=steps[2] {
                    let sample = [x, y, z];
                    let at = std::array::from_fn(|i| {
                        // Amostras no interior evitam vazamento por planos inteiros entre cubos.
                        let inset = ((max[i] - min[i]) * 0.001).min(0.001);
                        min[i]
                            + inset
                            + (max[i] - min[i] - 2.0 * inset) * sample[i] as f32 / steps[i] as f32
                    });
                    total += 1;
                    visible += usize::from(self.segment_clear(at, center));
                }
            }
        }
        visible as f32 / total as f32
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{CACHE_ENTRY_BYTES, Chunk, ChunkPos};
    fn world() -> World {
        let mut w = World::new(CACHE_ENTRY_BYTES * 9).unwrap();
        for x in -1..=1 {
            for z in -1..=1 {
                w.insert(Chunk::flat(ChunkPos { x, z }), &[]).unwrap();
            }
        }
        w
    }
    #[test]
    fn ray_blast_has_no_128_cell_truncation_and_resistance_stops_it() {
        let mut w = world();
        for x in 1..=13 {
            for y in 14..=26 {
                for z in 1..=13 {
                    w.set_block(x, y, z, Block { id: 20, data: 0 }).unwrap();
                }
            }
        }
        w.set_block(7, 20, 7, Block::default()).unwrap();
        let cells = w.explosion_blocks([7.5, 20.5, 7.5], 4.0, 12345).unwrap();
        assert!(cells.len() > 128, "{}", cells.len());
        w.set_block(7, 20, 7, Block { id: 8, data: 0 }).unwrap();
        assert!(
            w.explosion_blocks([7.5, 20.5, 7.5], 4.0, 12345)
                .unwrap()
                .is_empty()
        );
        assert!(resistance(Block { id: 49, data: 0 }) > resistance(Block { id: 1, data: 0 }));
    }
    #[test]
    fn exposure_uses_intact_wall_and_partial_collision_shapes() {
        let mut w = world();
        let center = [3.5, 5.0, 5.5];
        let min = [7.2, 4.0, 5.2];
        let max = [7.8, 5.8, 5.8];
        assert_eq!(w.explosion_exposure(center, min, max), 1.0);
        for y in 3..=8 {
            for z in 2..=9 {
                w.set_block(5, y, z, Block { id: 49, data: 0 }).unwrap();
            }
        }
        assert_eq!(w.explosion_exposure(center, min, max), 0.0);
        w.set_block(5, 5, 5, Block { id: 44, data: 0 }).unwrap();
        assert!(w.segment_clear([3.5, 5.75, 5.5], [7.5, 5.75, 5.5]));
        assert!(!w.segment_clear([3.5, 5.25, 5.5], [7.5, 5.25, 5.5]));
    }
    #[test]
    fn bulk_plan_validates_every_late_record_before_any_mutation() {
        let mut w = world();
        let mut changes = Vec::new();
        for x in 0..16 {
            for z in 0..16 {
                let p = [x, 3, z];
                changes.push((p, w.resident_block(p).unwrap(), Block::default()));
            }
        }
        assert!(w.apply_blocks(&changes).is_err());
        let mut bad = changes.clone();
        bad[255].1 = Block::default();
        assert!(w.apply_bulk_blocks(&bad).is_err());
        assert_eq!(w.resident_block([0, 3, 0]).unwrap().id, 2);
        w.apply_bulk_blocks(&changes).unwrap();
        assert!(
            changes
                .iter()
                .all(|(p, _, _)| w.resident_block(*p) == Some(Block::default()))
        );
    }
}
#[cfg(test)]
mod boundary_tests {
    use super::*;
    use crate::{CACHE_ENTRY_BYTES, Chunk, ChunkPos};
    #[test]
    fn full_wall_does_not_leak_exposure_through_coplanar_bottom_samples() {
        let mut w = World::new(CACHE_ENTRY_BYTES).unwrap();
        w.insert(Chunk::flat(ChunkPos { x: 0, z: 0 }), &[]).unwrap();
        for z in 5..12 {
            for y in 3..9 {
                w.set_block(9, y, z, Block { id: 1, data: 0 }).unwrap();
            }
        }
        assert_eq!(
            w.explosion_exposure([8.5, 4.0, 8.5], [10.2, 4.0, 8.2], [10.8, 5.8, 8.8]),
            0.0
        );
        assert!(w.explosion_exposure([8.5, 4.0, 8.5], [8.2, 4.0, 10.2], [8.8, 5.8, 10.8]) > 0.9);
    }
}
