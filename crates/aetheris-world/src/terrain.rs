//! Relevo próprio por seed, em inteiros; não reproduz o gerador vanilla.
use super::{BIOME, COLUMNS_BYTES, Chunk, ChunkPos, index};
const Q: i64 = 65536;
/// Gerador versionado de colinas com bedrock, stone, dirt e grass.
/// Não gera árvores, água, cavernas, minérios nem estruturas.
pub struct TerrainGenerator {
    seed: i32,
}
impl TerrainGenerator {
    /// Seed faz parte dos metadados persistidos; alterá-la exige outro mundo.
    pub fn new(seed: i32) -> Self {
        Self { seed }
    }
    fn sample(&self, x: i64, z: i64) -> i64 {
        let mut value = (x as u64).wrapping_mul(0x9e3779b97f4a7c15)
            ^ (z as u64).wrapping_mul(0xbf58476d1ce4e5b9)
            ^ (self.seed as u32 as u64);
        value = (value ^ (value >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
        value = (value ^ (value >> 27)).wrapping_mul(0x94d049bb133111eb);
        ((value ^ (value >> 31)) >> 48) as i64 - 32768
    }
    pub(crate) fn noise(&self, x: i64, z: i64, scale: i64) -> i64 {
        fn smooth(t: i64) -> i64 {
            t * t * (3 * Q - 2 * t) / (Q * Q)
        }
        fn lerp(a: i64, b: i64, t: i64) -> i64 {
            a + (b - a) * t / Q
        }
        let gx = x.div_euclid(scale);
        let gz = z.div_euclid(scale);
        let tx = smooth(x.rem_euclid(scale) * Q / scale);
        let tz = smooth(z.rem_euclid(scale) * Q / scale);
        let a = lerp(self.sample(gx, gz), self.sample(gx + 1, gz), tx);
        let b = lerp(self.sample(gx, gz + 1), self.sample(gx + 1, gz + 1), tx);
        lerp(a, b, tz)
    }
    /// Altura global contínua entre chunks, inclusive coordenadas negativas.
    pub fn surface_height(&self, x: i64, z: i64) -> u8 {
        let height = 64
            + [(64, 16), (32, 8), (16, 4), (8, 2)]
                .into_iter()
                .map(|(scale, weight)| self.noise(x, z, scale) * weight / 32768)
                .sum::<i64>();
        height.clamp(32, 96) as u8
    }
    /// Geração limitada a uma coluna histórica 16×16×128, executada no worker.
    pub fn generate(&self, pos: ChunkPos) -> Chunk {
        let mut chunk = Chunk {
            pos,
            bytes: vec![0; COLUMNS_BYTES],
        };
        for x in 0..16u8 {
            for z in 0..16u8 {
                let top = self.surface_height(
                    i64::from(pos.x) * 16 + i64::from(x),
                    i64::from(pos.z) * 16 + i64::from(z),
                );
                for y in 0..=top {
                    chunk.bytes[index(x, y, z).expect("coordenadas geradas")] = if y == 0 {
                        7
                    } else if y == top {
                        2
                    } else if y + 3 >= top {
                        3
                    } else {
                        1
                    };
                }
                chunk.recalculate_column(x, z);
                let column = (z as usize * 16 + x as usize) * 4;
                chunk.bytes[BIOME + column..BIOME + column + 4]
                    .copy_from_slice(&0x0185b24au32.to_be_bytes());
            }
        }
        chunk
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn seed_changes_terrain_and_generation_is_repeatable() {
        let pos = ChunkPos { x: -1, z: 2 };
        let generator = TerrainGenerator::new(12345);
        assert_eq!(
            generator.generate(pos).columns(),
            generator.generate(pos).columns()
        );
        assert_ne!(
            generator.generate(pos).columns(),
            TerrainGenerator::new(-7).generate(pos).columns()
        );
    }
    #[test]
    fn negative_chunks_use_global_heights_and_valid_columns() {
        let generator = TerrainGenerator::new(42);
        for cx in -1..=1 {
            let pos = ChunkPos { x: cx, z: -1 };
            let chunk = generator.generate(pos);
            Chunk::from_columns(pos, chunk.columns().to_vec()).unwrap();
            for x in 0..16u8 {
                for z in 0..16u8 {
                    let top = generator
                        .surface_height(i64::from(cx) * 16 + i64::from(x), -16 + i64::from(z));
                    assert_eq!(chunk.highest_block(x, z).unwrap(), top);
                    assert_eq!(chunk.block(x, 0, z).unwrap().id, 7);
                    assert_eq!(chunk.block(x, top, z).unwrap().id, 2);
                    assert_eq!(chunk.block(x, top - 1, z).unwrap().id, 3);
                    assert_eq!(chunk.block(x, 1, z).unwrap().id, 1);
                    assert_eq!(chunk.block(x, top + 1, z).unwrap().id, 0);
                }
            }
        }
        for x in -65..65 {
            assert!(
                generator
                    .surface_height(x, 15)
                    .abs_diff(generator.surface_height(x, 16))
                    <= 8
            );
        }
        let extreme = generator.generate(ChunkPos {
            x: i32::MAX,
            z: i32::MIN,
        });
        assert_eq!(extreme.columns().len(), COLUMNS_BYTES);
    }
}
