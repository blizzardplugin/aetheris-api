//! Versioned Nether generation for 128-high protocol-84 worlds.
//! Classic density formulation, deterministic population and fortress grammar.
//! This identity does NOT promise voxel equality with the proprietary MCPE generator.
pub mod fortress;
mod noise;
#[cfg(test)]
mod tests;
use crate::{
    BIOME, BLOCKS, Block, COLUMNS_BYTES, Chunk, ChunkPos, DATA, SKY, index, lighting, set_nibble,
};
use noise::{Octaves, Random};

/// A generated legacy loot stack, with an explicit chest slot.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Loot {
    /// Index in the 27-slot chest.
    pub slot: u8,
    /// Historical item ID.
    pub id: u16,
    /// Stack size.
    pub count: u8,
}
/// Initial chest contents. Applied only in the transaction creating a new chunk.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Chest {
    /// Global position.
    pub position: [i32; 3],
    /// Nonempty initial slots.
    pub loot: Vec<Loot>,
}
/// Non-terrain population descriptors; the game owns their ordinary persistence.
#[derive(Default, Clone, Debug, PartialEq, Eq)]
pub struct Features {
    /// Fortress loot chests in this chunk.
    pub chests: Vec<Chest>,
    /// Blaze spawner positions in this chunk.
    pub spawners: Vec<[i32; 3]>,
}
/// Generator identity `nether-v1`. Independent of every previously released generator.
pub struct NetherGenerator {
    seed: i32,
    rough: [Octaves; 2],
    detail: Octaves,
    surface: Octaves,
    patches: Octaves,
}
impl NetherGenerator {
    /// Seed initialization follows the Java LCG; this is not the MCPE random engine.
    pub fn new(seed: i32) -> Self {
        let mut random = Random::new(seed as i64 as u64);
        // Reserve the historical height field's random stream even though it does not
        // contribute to this density formula. Ordering is part of nether-v1's identity.
        let _height = Octaves::new(&mut random, 16);
        Self {
            seed,
            rough: [Octaves::new(&mut random, 16), Octaves::new(&mut random, 16)],
            detail: Octaves::new(&mut random, 8),
            surface: Octaves::new(&mut random, 4),
            patches: Octaves::new(&mut random, 4),
        }
    }
    fn random(&self, x: i64, z: i64, domain: u64) -> Random {
        Random::new(
            (self.seed as i64 as u64)
                ^ domain
                ^ (x as u64).wrapping_mul(341873128712)
                ^ (z as u64).wrapping_mul(132897987541),
        )
    }
    fn density(&self, x: i64, y: usize, z: i64) -> f64 {
        let point = [x as f64, y as f64, z as f64];
        let scale = [684.412, 2053.236, 684.412];
        let a = self.rough[0].sample(point, scale) / 512.;
        let b = self.rough[1].sample(point, scale) / 512.;
        let t = ((self
            .detail
            .sample(point, [scale[0] / 80., scale[1] / 60., scale[2] / 80.])
            / 10.
            + 1.)
            / 2.)
            .clamp(0., 1.);
        let edge = y.min(16 - y) as f64;
        let bias = (y as f64 * std::f64::consts::PI * 6. / 17.).cos() * 2.
            - (4. - edge).max(0.).powi(3) * 10.;
        let value = a + (b - a) * t - bias;
        if y > 13 {
            let t = (y - 13) as f64 / 3.;
            value * (1. - t) - 10. * t
        } else {
            value
        }
    }
    /// Continuous, globally sampled terrain before population. Useful for seam tests.
    fn terrain_block(&self, x: i64, y: u8, z: i64) -> Block {
        let gx = x.div_euclid(4);
        let gz = z.div_euclid(4);
        let gy = usize::from(y / 8);
        let tx = x.rem_euclid(4) as f64 / 4.;
        let tz = z.rem_euclid(4) as f64 / 4.;
        let ty = f64::from(y % 8) / 8.;
        let mut value = 0.;
        for dx in 0..=1 {
            for dz in 0..=1 {
                for dy in 0..=1 {
                    value += self.density(gx + dx, gy + dy, gz + dz)
                        * if dx == 0 { 1. - tx } else { tx }
                        * if dz == 0 { 1. - tz } else { tz }
                        * if dy == 0 { 1. - ty } else { ty };
                }
            }
        }
        Block {
            id: if value > 0. {
                87
            } else if y < 32 {
                11
            } else {
                0
            },
            data: 0,
        }
    }
    fn raw_terrain(&self, pos: ChunkPos) -> Chunk {
        let bx = i64::from(pos.x) * 16;
        let bz = i64::from(pos.z) * 16;
        let mut field = [[[0.; 17]; 5]; 5];
        for (x, plane) in field.iter_mut().enumerate() {
            for (z, column) in plane.iter_mut().enumerate() {
                for (y, d) in column.iter_mut().enumerate() {
                    *d = self.density(bx / 4 + x as i64, y, bz / 4 + z as i64);
                }
            }
        }
        let mut chunk = Chunk {
            pos,
            bytes: vec![0; COLUMNS_BYTES],
        };
        for x in 0..16u8 {
            for z in 0..16u8 {
                for y in 0..128u8 {
                    let [ix, iz, iy] = [usize::from(x / 4), usize::from(z / 4), usize::from(y / 8)];
                    let [tx, tz, ty] = [
                        f64::from(x % 4) / 4.,
                        f64::from(z % 4) / 4.,
                        f64::from(y % 8) / 8.,
                    ];
                    let mut density = 0.;
                    for dx in 0..=1 {
                        for dz in 0..=1 {
                            for dy in 0..=1 {
                                density += field[ix + dx][iz + dz][iy + dy]
                                    * if dx == 0 { 1. - tx } else { tx }
                                    * if dz == 0 { 1. - tz } else { tz }
                                    * if dy == 0 { 1. - ty } else { ty };
                            }
                        }
                    }
                    put(
                        &mut chunk,
                        x,
                        y,
                        z,
                        Block {
                            id: if density > 0. {
                                87
                            } else if y < 32 {
                                11
                            } else {
                                0
                            },
                            data: 0,
                        },
                    );
                }
            }
        }
        chunk
    }
    fn terrain(&self, pos: ChunkPos) -> Chunk {
        let mut chunk = self.raw_terrain(pos);
        let bx = i64::from(pos.x) * 16;
        let bz = i64::from(pos.z) * 16;
        let mut r = self.random(i64::from(pos.x), i64::from(pos.z), 0x7465_7272);
        for x in 0..16u8 {
            for z in 0..16u8 {
                let point = [(bx + i64::from(x)) as f64, 0., (bz + i64::from(z)) as f64];
                let soul = self.patches.sample(point, [0.03125; 3]) + r.double() * 0.2 > 0.;
                let gravel = self
                    .patches
                    .sample([point[0], 109., point[2]], [0.03125; 3])
                    + r.double() * 0.2
                    > 0.;
                let thickness =
                    (self.surface.sample(point, [0.0625; 3]) / 3. + 3. + r.double() * 0.25) as i32;
                let mut remaining = -1;
                let mut filler = 87;
                for y in (0..128u8).rev() {
                    if u32::from(y) <= r.int(5) || u32::from(y) >= 127 - r.int(5) {
                        put(&mut chunk, x, y, z, Block { id: 7, data: 0 });
                        continue;
                    }
                    let id = chunk.bytes[index(x, y, z).unwrap()];
                    if id == 0 {
                        remaining = -1;
                    } else if id == 87 {
                        if remaining == -1 {
                            remaining = thickness;
                            filler = if (28..=36).contains(&y) && soul {
                                88
                            } else {
                                87
                            };
                            let top = if thickness <= 0 {
                                if y < 32 { 11 } else { 0 }
                            } else if (28..=36).contains(&y) && soul {
                                88
                            } else if (28..=36).contains(&y) && gravel {
                                13
                            } else {
                                87
                            };
                            put(&mut chunk, x, y, z, Block { id: top, data: 0 });
                        } else if remaining > 0 {
                            remaining -= 1;
                            put(
                                &mut chunk,
                                x,
                                y,
                                z,
                                Block {
                                    id: filler,
                                    data: 0,
                                },
                            );
                        }
                    }
                }
            }
        }
        chunk
    }
    fn populate(&self, chunk: &mut Chunk) {
        let pos = chunk.position();
        let [bx, bz] = [i64::from(pos.x) * 16, i64::from(pos.z) * 16];
        // Population anchors live in 8-block cells. The halo includes each entire
        // feature; clipping never consumes a different random sequence at a seam.
        for cx in (bx - 8).div_euclid(8)..=(bx + 23).div_euclid(8) {
            for cz in (bz - 8).div_euclid(8)..=(bz + 23).div_euclid(8) {
                let mut r = self.random(cx, cz, 0x706f_7075);
                let center = [
                    cx * 8 + i64::from(r.int(8)),
                    10 + i64::from(r.int(108)),
                    cz * 8 + i64::from(r.int(8)),
                ];
                // Quartz vein as a short, reproducible random walk within netherrack.
                let mut p = center;
                for _ in 0..16 {
                    if let Some([x, y, z]) = local(p, pos)
                        && chunk.block(x, y, z).unwrap().id == 87
                    {
                        put(chunk, x, y, z, Block { id: 153, data: 0 });
                    }
                    let axis = r.int(3) as usize;
                    p[axis] = (p[axis] + if r.int(2) == 0 { -1 } else { 1 })
                        .clamp(center[axis] - 4, center[axis] + 4);
                }
                if r.int(3) != 0 {
                    continue;
                }
                // Hanging glowstone: look for a ceiling using the global base field,
                // so loading the neighbouring chunk cannot change the anchor.
                let gy = (40..119u8).rev().find(|&y| {
                    self.terrain_block(center[0], y, center[2]).id == 0
                        && self.terrain_block(center[0], y + 1, center[2]).id == 87
                });
                if let Some(y) = gy {
                    for dy in 0..5i64 {
                        for dx in -2i64..=2 {
                            for dz in -2i64..=2 {
                                if dx * dx + dz * dz > 6 - dy {
                                    continue;
                                }
                                if let Some([x, y, z]) =
                                    local([center[0] + dx, i64::from(y) - dy, center[2] + dz], pos)
                                    && chunk.block(x, y, z).unwrap().id == 0
                                {
                                    put(chunk, x, y, z, Block { id: 89, data: 0 });
                                }
                            }
                        }
                    }
                }
            }
        }
        for x in 0..16u8 {
            for z in 0..16u8 {
                let mut r = self.random(bx + i64::from(x), bz + i64::from(z), 0x6772_6f75);
                if r.int(12) != 0 {
                    continue;
                }
                for y in 33..119u8 {
                    if chunk.block(x, y, z).unwrap().id == 0
                        && chunk.block(x, y - 1, z).unwrap().id == 87
                    {
                        let id = match r.int(10) {
                            0 => 39,
                            1 => 40,
                            _ => 51,
                        };
                        put(chunk, x, y, z, Block { id, data: 0 });
                        break;
                    }
                }
            }
        }
    }
    /// Enumerate all intersecting fortress candidates, including across region edges.
    pub fn fortresses(&self, pos: ChunkPos) -> Vec<fortress::Fortress> {
        let bx = i64::from(pos.x) * 16;
        let bz = i64::from(pos.z) * 16;
        let mut out = Vec::new();
        for rx in
            (bx - fortress::REACH).div_euclid(256)..=(bx + 15 + fortress::REACH).div_euclid(256)
        {
            for rz in
                (bz - fortress::REACH).div_euclid(256)..=(bz + 15 + fortress::REACH).div_euclid(256)
            {
                if let Some(f) = fortress::Fortress::at_region(self.seed, rx, rz) {
                    out.push(f);
                }
            }
        }
        out
    }
    /// Replay only structure descriptors, for existing chunks whose terrain is authoritative.
    pub fn features(&self, pos: ChunkPos) -> Features {
        // Rendering into a scratch chunk uses exactly the same clipping/order as generation.
        let mut chunk = Chunk {
            pos,
            bytes: vec![0; COLUMNS_BYTES],
        };
        let mut features = Features::default();
        for f in self.fortresses(pos) {
            f.render(&mut chunk, &mut features);
        }
        // Overlapping fortresses can overwrite a feature; expose only the final block.
        features.chests.retain(|c| matches!(local(c.position.map(i64::from), pos), Some([x,y,z]) if chunk.block(x,y,z).unwrap().id == 54));
        features.spawners.retain(|p| matches!(local(p.map(i64::from), pos), Some([x,y,z]) if chunk.block(x,y,z).unwrap().id == 52));
        features.chests.sort_by_key(|c| c.position);
        features.chests.dedup_by_key(|c| c.position);
        features.spawners.sort();
        features.spawners.dedup();
        features
    }
    /// Generates only the requested chunk, with no global mutable RNG or neighbour writes.
    pub fn generate(&self, pos: ChunkPos) -> Chunk {
        let mut chunk = self.terrain(pos);
        self.populate(&mut chunk);
        for f in self.fortresses(pos) {
            f.render(&mut chunk, &mut Features::default());
        }
        for x in 0..16 {
            for z in 0..16 {
                chunk.recalculate_column(x, z);
                let column = (usize::from(z) * 16 + usize::from(x)) * 4;
                chunk.bytes[BIOME + column..BIOME + column + 4]
                    .copy_from_slice(&0x08664b3bu32.to_be_bytes());
                for y in 0..128 {
                    let i = index(x, y, z).unwrap();
                    let light = lighting::emission(chunk.block(x, y, z).unwrap());
                    set_nibble(&mut chunk.bytes, SKY + BLOCKS / 2, i, light);
                }
            }
        }
        chunk.clear_sky();
        chunk
    }
}
fn local(p: [i64; 3], pos: ChunkPos) -> Option<[u8; 3]> {
    let [x, y, z] = [
        p[0] - i64::from(pos.x) * 16,
        p[1],
        p[2] - i64::from(pos.z) * 16,
    ];
    ((0..16).contains(&x) && (1..127).contains(&y) && (0..16).contains(&z))
        .then_some([x as u8, y as u8, z as u8])
}
fn put(chunk: &mut Chunk, x: u8, y: u8, z: u8, b: Block) {
    let i = index(x, y, z).unwrap();
    chunk.bytes[i] = b.id;
    set_nibble(&mut chunk.bytes, DATA, i, b.data);
}
