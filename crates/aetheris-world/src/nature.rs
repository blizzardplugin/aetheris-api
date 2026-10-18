//! Natureza v1: subsolo, ravinas próprias e população determinística com halos.
use super::{
    Block, Chunk, ChunkPos, DATA,
    biomes::{Biome, Surface},
    index,
    noise3::hash,
    set_nibble,
    terrain::TerrainGenerator,
    underground::UndergroundGenerator,
};

const RAVINE_CELL: i64 = 192;
const RAVINE_REACH: i64 = 96;
const SPAWN_CLEARANCE: i64 = 32;
const TREE_CELL: i64 = 8;
const CROWN_RADIUS: i64 = 2;

#[derive(Clone, Copy)]
struct Ravine {
    x: i64,
    z: i64,
    half: i64,
    width: i64,
    bottom: u8,
    open: bool,
    along_x: bool,
}
/// Gerador `nature-v1`; usa somente IDs e colunas históricos do cliente 0.15.10.
pub struct NatureGenerator {
    underground: UndergroundGenerator,
    curve: TerrainGenerator,
    seed: u64,
}
impl NatureGenerator {
    /// Deriva domínios separados para ravinas, árvores e plantas.
    pub fn new(seed: i32) -> Self {
        Self {
            underground: UndergroundGenerator::new(seed),
            curve: TerrainGenerator::new(seed ^ 0x7013_5abc),
            seed: seed as u32 as u64,
        }
    }
    pub(crate) fn ground_surface(&self, x: i64, z: i64) -> Surface {
        let mut surface = self.underground.surface(x, z);
        let original = surface.height;
        for cx in
            (x - RAVINE_REACH).div_euclid(RAVINE_CELL)..=(x + RAVINE_REACH).div_euclid(RAVINE_CELL)
        {
            for cz in (z - RAVINE_REACH).div_euclid(RAVINE_CELL)
                ..=(z + RAVINE_REACH).div_euclid(RAVINE_CELL)
            {
                if let Some(ravine) = self.ravine(cx, cz).filter(|r| r.open)
                    && let Some((bottom, _)) = self.range(ravine, x, z, original)
                {
                    surface.height = surface.height.min(bottom.saturating_sub(1));
                }
            }
        }
        surface
    }
    fn ravine(&self, cx: i64, cz: i64) -> Option<Ravine> {
        let h = hash(self.seed ^ 0x7a71_9e01, cx, 0, cz);
        if h & 3 != 0 {
            return None;
        }
        let x = cx * RAVINE_CELL + 48 + ((h >> 8) % 96) as i64;
        let z = cz * RAVINE_CELL + 48 + ((h >> 16) % 96) as i64;
        let half = 40 + ((h >> 24) % 24) as i64;
        let width = 4 + ((h >> 32) % 4) as i64;
        let along_x = h & (1 << 40) != 0;
        let (ex, ez) = if along_x {
            (half + 1, width + 10)
        } else {
            (width + 10, half + 1)
        };
        if x.abs() <= SPAWN_CLEARANCE + ex && z.abs() <= SPAWN_CLEARANCE + ez {
            return None;
        }
        let height = self.underground.surface(x, z).height;
        Some(Ravine {
            x,
            z,
            half,
            width,
            bottom: height.saturating_sub(22 + ((h >> 41) % 16) as u8).max(5),
            open: h & (1 << 48) != 0,
            along_x,
        })
    }
    fn nearby(&self, pos: ChunkPos) -> Vec<Ravine> {
        let x = i64::from(pos.x) * 16;
        let z = i64::from(pos.z) * 16;
        let mut values = Vec::with_capacity(9);
        for cx in (x - RAVINE_REACH).div_euclid(RAVINE_CELL)
            ..=(x + 15 + RAVINE_REACH).div_euclid(RAVINE_CELL)
        {
            for cz in (z - RAVINE_REACH).div_euclid(RAVINE_CELL)
                ..=(z + 15 + RAVINE_REACH).div_euclid(RAVINE_CELL)
            {
                if let Some(value) = self.ravine(cx, cz) {
                    values.push(value);
                }
            }
        }
        values
    }
    fn range(&self, r: Ravine, x: i64, z: i64, surface: u8) -> Option<(u8, u8)> {
        let (along, cross) = if r.along_x {
            (x - r.x, z - r.z)
        } else {
            (z - r.z, x - r.x)
        };
        if along.abs() > r.half {
            return None;
        }
        let bend = self.curve.noise(along, r.x ^ r.z, 24) * 8 / 32768;
        let cross = cross - bend;
        let taper = 65536 - along * along * 65536 / (r.half * r.half);
        if cross * cross * 65536 > r.width * r.width * taper {
            return None;
        }
        let bottom = (i64::from(r.bottom)
            + cross * cross * 6 / (r.width * r.width)
            + along * along * 4 / (r.half * r.half))
            .min(120) as u8;
        let top = if r.open {
            surface
        } else {
            surface.saturating_sub(10)
        };
        (bottom + 3 < top).then_some((bottom, top))
    }
    fn tree(&self, cx: i64, cz: i64, ravines: &[Ravine]) -> Option<(i64, i64, Surface, u8, u8)> {
        let h = hash(self.seed ^ 0x7ee5_4012, cx, 0, cz);
        let x = cx * TREE_CELL + ((h >> 8) % 8) as i64;
        let z = cz * TREE_CELL + ((h >> 16) % 8) as i64;
        if x.abs() < 12 && z.abs() < 12 {
            return None;
        }
        let surface = self.underground.surface(x, z);
        let chance = match surface.biome {
            Biome::Forest => 2,
            Biome::Plains => 12,
            _ => return None,
        };
        if !h.is_multiple_of(chance) {
            return None;
        }
        for dx in -2..=2 {
            for dz in -2..=2 {
                let nearby = self.underground.surface(x + dx, z + dz);
                if nearby.height.abs_diff(surface.height) > 2
                    || ravines
                        .iter()
                        .any(|&r| r.open && self.range(r, x + dx, z + dz, nearby.height).is_some())
                {
                    return None;
                }
            }
        }
        let variant = if surface.biome == Biome::Forest && h & (1 << 32) != 0 {
            2
        } else {
            0
        };
        Some((x, z, surface, 5 + ((h >> 33) % 3) as u8, variant))
    }
    fn write(chunk: &mut Chunk, x: i64, y: u8, z: i64, block: Block, leaves: bool) {
        let pos = chunk.position();
        let lx = x - i64::from(pos.x) * 16;
        let lz = z - i64::from(pos.z) * 16;
        if !(0..16).contains(&lx) || !(0..16).contains(&lz) || y >= 128 {
            return;
        }
        let at = index(lx as u8, y, lz as u8).expect("população limitada");
        if leaves && chunk.bytes[at] != 0 {
            return;
        }
        chunk.bytes[at] = block.id;
        set_nibble(&mut chunk.bytes, DATA, at, block.data);
    }
    /// Gera ravinas abertas/subterrâneas, carvalhos/bétulas e vegetação simples.
    /// Cada estágio escreve só no próprio chunk; halo resolve copas nas fronteiras.
    pub fn generate(&self, pos: ChunkPos) -> Chunk {
        let mut chunk = self.underground.generate(pos);
        let ravines = self.nearby(pos);
        let bx = i64::from(pos.x) * 16;
        let bz = i64::from(pos.z) * 16;
        for x in 0..16u8 {
            for z in 0..16u8 {
                let top = chunk.highest_block(x, z).expect("coluna gerada");
                for &r in &ravines {
                    if let Some((bottom, end)) =
                        self.range(r, bx + i64::from(x), bz + i64::from(z), top)
                    {
                        for y in bottom..=end {
                            chunk.bytes[index(x, y, z).expect("ravina limitada")] = 0;
                        }
                    }
                }
            }
        }
        for cx in (bx - CROWN_RADIUS).div_euclid(TREE_CELL)
            ..=(bx + 15 + CROWN_RADIUS).div_euclid(TREE_CELL)
        {
            for cz in (bz - CROWN_RADIUS).div_euclid(TREE_CELL)
                ..=(bz + 15 + CROWN_RADIUS).div_euclid(TREE_CELL)
            {
                if let Some((x, z, surface, height, variant)) = self.tree(cx, cz, &ravines) {
                    let top = surface.height + height;
                    for y in top - 2..=top + 1 {
                        let radius = if y == top + 1 { 1i64 } else { 2 };
                        for dx in -radius..=radius {
                            for dz in -radius..=radius {
                                if dx.abs() == 2 && dz.abs() == 2 {
                                    continue;
                                }
                                Self::write(
                                    &mut chunk,
                                    x + dx,
                                    y,
                                    z + dz,
                                    Block {
                                        id: 18,
                                        data: variant | 4,
                                    },
                                    true,
                                );
                            }
                        }
                    }
                    for y in surface.height + 1..=top {
                        Self::write(
                            &mut chunk,
                            x,
                            y,
                            z,
                            Block {
                                id: 17,
                                data: variant,
                            },
                            false,
                        );
                    }
                }
            }
        }
        for x in 0..16u8 {
            for z in 0..16u8 {
                let wx = bx + i64::from(x);
                let wz = bz + i64::from(z);
                let surface = self.underground.surface(wx, wz);
                let h = hash(self.seed ^ 0x91a0_7e51, wx, 0, wz);
                if !(wx.abs() < 12 && wz.abs() < 12)
                    && h.is_multiple_of(8)
                    && chunk.block(x, surface.height, z).expect("coluna gerada").id == 2
                {
                    let block = match (h >> 8) % 12 {
                        0 => Block { id: 37, data: 0 },
                        1 => Block {
                            id: 38,
                            data: ((h >> 16) % 9) as u8,
                        },
                        _ => Block { id: 31, data: 1 },
                    };
                    Self::write(&mut chunk, wx, surface.height + 1, wz, block, true);
                }
                chunk.recalculate_column(x, z);
            }
        }
        chunk
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ravines_open_the_sky_or_preserve_the_roof_and_never_remove_bedrock() {
        let generator = NatureGenerator::new(12345);
        let mut found = [false; 2];
        for cx in -3..=3 {
            for cz in -3..=3 {
                let Some(r) = generator.ravine(cx, cz) else {
                    continue;
                };
                if found[r.open as usize] {
                    continue;
                }
                for cross in -8..=8 {
                    let (x, z) = if r.along_x {
                        (r.x, r.z + cross)
                    } else {
                        (r.x + cross, r.z)
                    };
                    let surface = generator.underground.surface(x, z);
                    let Some((bottom, top)) = generator.range(r, x, z, surface.height) else {
                        continue;
                    };
                    let pos = ChunkPos {
                        x: x.div_euclid(16) as i32,
                        z: z.div_euclid(16) as i32,
                    };
                    let chunk = generator.generate(pos);
                    let (lx, lz) = (x.rem_euclid(16) as u8, z.rem_euclid(16) as u8);
                    assert_eq!(chunk.block(lx, 0, lz).unwrap().id, 7);
                    assert_eq!(chunk.block(lx, bottom, lz).unwrap().id, 0);
                    assert_eq!(chunk.block(lx, top, lz).unwrap().id, 0);
                    if r.open {
                        assert!(chunk.highest_block(lx, lz).unwrap() < surface.height);
                    } else {
                        assert_eq!(
                            chunk.block(lx, surface.height, lz).unwrap(),
                            generator
                                .underground
                                .generate(pos)
                                .block(lx, surface.height, lz)
                                .unwrap()
                        );
                    }
                    found[r.open as usize] = true;
                    break;
                }
            }
        }
        assert!(found.into_iter().all(|v| v));
    }
    #[test]
    fn trees_cross_chunk_borders_and_generation_does_not_depend_on_order() {
        let generator = NatureGenerator::new(12345);
        let mut found = false;
        'outer: for cx in -20..20 {
            for cz in -20..20 {
                let pos = ChunkPos {
                    x: (cx * 8i64).div_euclid(16) as i32,
                    z: (cz * 8i64).div_euclid(16) as i32,
                };
                let Some((x, z, surface, height, _)) =
                    generator.tree(cx, cz, &generator.nearby(pos))
                else {
                    continue;
                };
                if x.rem_euclid(16) > 1 && x.rem_euclid(16) < 14 {
                    continue;
                }
                let pos = ChunkPos {
                    x: x.div_euclid(16) as i32,
                    z: z.div_euclid(16) as i32,
                };
                let before = generator.generate(pos);
                let direction = if x.rem_euclid(16) <= 1 { -1 } else { 1 };
                let other = generator.generate(ChunkPos {
                    x: pos.x + direction,
                    z: pos.z,
                });
                assert_eq!(before.columns(), generator.generate(pos).columns());
                assert_eq!(
                    before
                        .block(
                            x.rem_euclid(16) as u8,
                            surface.height + 1,
                            z.rem_euclid(16) as u8
                        )
                        .unwrap()
                        .id,
                    17
                );
                let edge = if direction < 0 { 15 } else { 0 };
                assert_eq!(
                    other
                        .block(edge, surface.height + height - 1, z.rem_euclid(16) as u8)
                        .unwrap()
                        .id,
                    18
                );
                found = true;
                break 'outer;
            }
        }
        assert!(found);
    }
    #[test]
    fn origin_is_clear_and_extreme_chunks_are_valid() {
        let generator = NatureGenerator::new(12345);
        let origin = generator.generate(ChunkPos { x: 0, z: 0 });
        let top = generator.underground.surface(0, 0).height;
        assert_eq!(origin.highest_block(0, 0).unwrap(), top);
        assert_eq!(origin.block(0, top + 1, 0).unwrap().id, 0);
        for pos in [
            ChunkPos {
                x: i32::MIN,
                z: i32::MAX,
            },
            ChunkPos { x: -1, z: -1 },
        ] {
            let chunk = generator.generate(pos);
            Chunk::from_columns(pos, chunk.columns().to_vec()).unwrap();
        }
    }
}

#[cfg(test)]
#[path = "nature/borders_tests.rs"]
mod borders_tests;
