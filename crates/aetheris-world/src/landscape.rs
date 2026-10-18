//! Paisagem v1: lagos revestidos e ruínas simples, sem alterar nature-v1.
use super::{
    Block, Chunk, ChunkPos, DATA, biomes::Biome, index, nature::NatureGenerator, noise3::hash,
    set_nibble,
};
const CELL: i64 = 128;
const REACH: i64 = 12;
/// Tipos de estrutura natural próprios; não equivalem às estruturas vanilla.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FeatureKind {
    /// Água fonte sobre uma bacia revestida, com margem contínua.
    Lake,
    /// Fundação e paredes de pedra envelhecida, sem loot/block entities.
    Ruin,
}
/// Descritor determinístico consultável para diagnóstico e testes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Feature {
    /// Tipo de população.
    pub kind: FeatureKind,
    /// Centro global x/z.
    pub center: [i64; 2],
    /// Nível de água ou piso da ruína.
    pub level: u8,
    /// Raio do lago ou meia extensão máxima da ruína.
    pub radius: u8,
}
/// Gerador `landscape-v1`, independente da ordem de carregamento dos chunks.
pub struct LandscapeGenerator {
    nature: NatureGenerator,
    seed: u64,
}
impl LandscapeGenerator {
    /// Cria os domínios de população sem RNG global ou geração recursiva de vizinhos.
    pub fn new(seed: i32) -> Self {
        Self {
            nature: NatureGenerator::new(seed),
            seed: seed as u32 as u64,
        }
    }
    fn candidate(&self, cx: i64, cz: i64, kind: FeatureKind) -> Option<Feature> {
        let domain = match kind {
            FeatureKind::Lake => 0x1a4e_7310,
            FeatureKind::Ruin => 0x7a10_2016,
        };
        let h = hash(self.seed ^ domain, cx, 0, cz);
        if !h.is_multiple_of(4) {
            return None;
        }
        let x = cx
            .checked_mul(CELL)?
            .checked_add(16 + ((h >> 8) % 96) as i64)?;
        let z = cz
            .checked_mul(CELL)?
            .checked_add(16 + ((h >> 16) % 96) as i64)?;
        if x.unsigned_abs() > (1u64 << 36) || z.unsigned_abs() > (1u64 << 36) {
            return None;
        }
        let radius = if kind == FeatureKind::Lake {
            6 + ((h >> 24) % 4) as u8
        } else {
            4
        };
        if x.abs() <= 32 + REACH && z.abs() <= 32 + REACH {
            return None;
        }
        let surface = self.nature.ground_surface(x, z);
        if matches!(surface.biome, Biome::Mountains) || surface.height < 12 || surface.height > 112
        {
            return None;
        }
        let extent = if kind == FeatureKind::Lake {
            i64::from(radius) + 2
        } else {
            4
        };
        // Valida toda a base global, inclusive a parte que ficará em chunks vizinhos.
        for dx in -extent..=extent {
            for dz in -extent..=extent {
                if self
                    .nature
                    .ground_surface(x + dx, z + dz)
                    .height
                    .abs_diff(surface.height)
                    > 2
                {
                    return None;
                }
            }
        }
        Some(Feature {
            kind,
            center: [x, z],
            level: surface.height - u8::from(kind == FeatureKind::Lake),
            radius,
        })
    }
    /// Retorna os sítios de uma célula global de 128 blocos, excluindo sobreposição local.
    pub fn features(&self, cx: i64, cz: i64) -> Vec<Feature> {
        let lake = self.candidate(cx, cz, FeatureKind::Lake);
        let ruin = self.candidate(cx, cz, FeatureKind::Ruin).filter(|ruin| {
            lake.is_none_or(|lake| {
                (ruin.center[0] - lake.center[0]).abs() > i64::from(lake.radius) + 7
                    || (ruin.center[1] - lake.center[1]).abs() > i64::from(lake.radius) + 7
            })
        });
        lake.into_iter().chain(ruin).collect()
    }
    fn populate(&self, chunk: &mut Chunk, feature: Feature) {
        let pos = chunk.position();
        for x in 0..16u8 {
            for z in 0..16u8 {
                let gx = i64::from(pos.x) * 16 + i64::from(x);
                let gz = i64::from(pos.z) * 16 + i64::from(z);
                let dx = gx - feature.center[0];
                let dz = gz - feature.center[1];
                let level = feature.level;
                match feature.kind {
                    FeatureKind::Lake => {
                        let d = dx * dx + dz * dz;
                        let r = i64::from(feature.radius);
                        if d > (r + 2) * (r + 2) {
                            continue;
                        }
                        let desert = self.nature.ground_surface(gx, gz).biome == Biome::Desert;
                        let bank = if desert { 12 } else { 2 };
                        // O halo limpa as copas cujos troncos foram removidos pela bacia.
                        for y in level + 2..128 {
                            put(chunk, x, y, z, Block::default());
                        }
                        if d <= r * r {
                            let depth = (1 + (r * r - d) * 3 / (r * r)) as u8;
                            let bottom = level - depth;
                            put(chunk, x, bottom, z, Block { id: 82, data: 0 });
                            for y in bottom + 1..=level {
                                put(chunk, x, y, z, Block { id: 9, data: 0 });
                            }
                            put(chunk, x, level + 1, z, Block::default());
                        } else {
                            for y in level - 4..=level {
                                put(
                                    chunk,
                                    x,
                                    y,
                                    z,
                                    Block {
                                        id: if desert { 12 } else { 3 },
                                        data: 0,
                                    },
                                );
                            }
                            put(chunk, x, level + 1, z, Block { id: bank, data: 0 });
                        }
                    }
                    FeatureKind::Ruin => {
                        if dx.abs() > 3 || dz.abs() > 4 {
                            continue;
                        }
                        for y in level - 3..level {
                            put(chunk, x, y, z, Block { id: 4, data: 0 });
                        }
                        let weather = hash(self.seed ^ 0x7a15, gx, 0, gz);
                        put(
                            chunk,
                            x,
                            level,
                            z,
                            Block {
                                id: 98,
                                data: (weather % 3) as u8,
                            },
                        );
                        let border = dx.abs() == 3 || dz.abs() == 4;
                        let entrance = dz == -4 && dx.abs() <= 1;
                        let height = if border && !entrance {
                            1 + (weather % 3) as u8
                        } else {
                            0
                        };
                        for y in level + 1..128 {
                            let block = if y <= level + height {
                                Block {
                                    id: 98,
                                    data: (weather % 3) as u8,
                                }
                            } else {
                                Block::default()
                            };
                            put(chunk, x, y, z, block);
                        }
                    }
                }
                chunk.recalculate_column(x, z);
            }
        }
    }
    /// Compõe Nature e escreve apenas o chunk solicitado, com halo de sítios globais.
    pub fn generate(&self, pos: ChunkPos) -> Chunk {
        let mut chunk = self.nature.generate(pos);
        let x = i64::from(pos.x) * 16;
        let z = i64::from(pos.z) * 16;
        for cx in (x - REACH).div_euclid(CELL)..=(x + 15 + REACH).div_euclid(CELL) {
            for cz in (z - REACH).div_euclid(CELL)..=(z + 15 + REACH).div_euclid(CELL) {
                for feature in self.features(cx, cz) {
                    self.populate(&mut chunk, feature);
                }
            }
        }
        chunk
    }
}

fn put(chunk: &mut Chunk, x: u8, y: u8, z: u8, block: Block) {
    let at = index(x, y, z).expect("posição gerada válida");
    chunk.bytes[at] = block.id;
    set_nibble(&mut chunk.bytes, DATA, at, block.data);
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn lakes_are_lined_and_ruins_have_floors_entrances_without_changing_origin() {
        let generator = LandscapeGenerator::new(12345);
        assert_eq!(
            generator.generate(ChunkPos { x: 0, z: 0 }).columns(),
            NatureGenerator::new(12345)
                .generate(ChunkPos { x: 0, z: 0 })
                .columns()
        );
        let mut found = [false; 2];
        for cx in -12..12 {
            for cz in -12..12 {
                for feature in generator.features(cx, cz) {
                    let [x, z] = feature.center;
                    let pos = ChunkPos {
                        x: x.div_euclid(16) as i32,
                        z: z.div_euclid(16) as i32,
                    };
                    let chunk = generator.generate(pos);
                    let (lx, lz) = ChunkPos::local(x as i32, z as i32);
                    assert_eq!(chunk.block(lx, 0, lz).unwrap().id, 7);
                    match feature.kind {
                        FeatureKind::Lake => {
                            found[0] = true;
                            assert_eq!(chunk.block(lx, feature.level, lz).unwrap().id, 9);
                            assert_eq!(chunk.block(lx, feature.level - 4, lz).unwrap().id, 82);
                        }
                        FeatureKind::Ruin => {
                            found[1] = true;
                            assert_eq!(chunk.block(lx, feature.level, lz).unwrap().id, 98);
                            assert_eq!(chunk.block(lx, feature.level + 1, lz).unwrap().id, 0);
                        }
                    }
                }
                if found == [true, true] {
                    return;
                }
            }
        }
        assert_eq!(found, [true, true]);
    }
    #[test]
    fn seeds_order_boundaries_and_extremes_are_deterministic() {
        let generator = LandscapeGenerator::new(-72);
        for pos in [
            ChunkPos { x: -1, z: 2 },
            ChunkPos {
                x: i32::MIN,
                z: i32::MAX,
            },
            ChunkPos { x: 45, z: -27 },
        ] {
            let chunk = generator.generate(pos);
            generator.generate(ChunkPos {
                x: pos.x.saturating_add(1),
                z: pos.z,
            });
            assert_eq!(chunk.columns(), generator.generate(pos).columns());
            Chunk::from_columns(pos, chunk.columns().to_vec()).unwrap();
        }
        assert_ne!(
            generator.generate(ChunkPos { x: 0, z: 0 }).columns(),
            LandscapeGenerator::new(0)
                .generate(ChunkPos { x: 0, z: 0 })
                .columns()
        );
    }
}

#[cfg(test)]
#[path = "landscape/borders_tests.rs"]
mod borders_tests;
