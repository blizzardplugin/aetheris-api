//! Biomas próprios v1: clima e relevo contínuos em coordenadas globais.
//! Sem população, líquidos, estruturas ou equivalência com seeds vanilla.
use super::{BIOME, COLUMNS_BYTES, Chunk, ChunkPos, index, terrain::TerrainGenerator};

const UNIT: i64 = 32768;
const CLIMATE_SCALE: i64 = 256;
const LAND_SCALE: i64 = 128;
const MOUNTAIN_SCALE: i64 = 192;
const DETAIL_SCALE: i64 = 24;
const BASE_HEIGHT: i64 = 62;
const MIN_HEIGHT: i64 = 40;
const MAX_HEIGHT: i64 = 112;
const ROCK_HEIGHT: u8 = 92;

/// IDs e cores históricos; floresta indica região, ainda sem árvores.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Biome {
    /// Planície de grama.
    Plains,
    /// Região úmida de grama, reservada à futura população de árvores.
    Forest,
    /// Areia sobre arenito; sem simulação de gravidade da areia.
    Desert,
    /// Encostas com pedra exposta em altitudes elevadas.
    Mountains,
}
impl Biome {
    /// Identificador de oito bits do protocolo histórico.
    pub fn id(self) -> u8 {
        match self {
            Self::Plains => 1,
            Self::Forest => 4,
            Self::Desert => 2,
            Self::Mountains => 3,
        }
    }
    fn color(self) -> u32 {
        match self {
            Self::Plains => 0x85b24a,
            Self::Forest => 0x62a044,
            Self::Desert => 0xbfb755,
            Self::Mountains => 0x7caa57,
        }
    }
}

/// Descrição determinística de uma coluna, independente da ordem de geração.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Surface {
    /// Bioma selecionado por clima e influência de montanha.
    pub biome: Biome,
    /// Altura do último bloco sólido (não a posição dos pés do jogador).
    pub height: u8,
}

/// Gerador identificado como `biomes-v1` nos metadados persistidos.
pub struct BiomeGenerator {
    land: TerrainGenerator,
    mountain: TerrainGenerator,
    detail: TerrainGenerator,
    temperature: TerrainGenerator,
    humidity: TerrainGenerator,
}
impl BiomeGenerator {
    /// Deriva campos independentes sem estado aleatório compartilhado entre chunks.
    pub fn new(seed: i32) -> Self {
        Self {
            land: TerrainGenerator::new(seed ^ 0x1357_2468),
            mountain: TerrainGenerator::new(seed ^ 0x2471_5abc),
            detail: TerrainGenerator::new(seed ^ 0x3862_1fed),
            temperature: TerrainGenerator::new(seed ^ 0x4973_20ce),
            humidity: TerrainGenerator::new(seed ^ 0x5a84_31bd),
        }
    }
    /// Superfície global; a altura mistura campos contínuos, sem degrau de bioma.
    pub fn surface(&self, x: i64, z: i64) -> Surface {
        let land = self.land.noise(x, z, LAND_SCALE);
        let mountain = self.mountain.noise(x, z, MOUNTAIN_SCALE);
        let detail = self.detail.noise(x, z, DETAIL_SCALE);
        let temperature = self.temperature.noise(x, z, CLIMATE_SCALE);
        let humidity = self.humidity.noise(x, z, CLIMATE_SCALE);
        let mountain_weight = ((mountain - UNIT / 8) * 2).clamp(0, UNIT);
        let height = BASE_HEIGHT
            + land * 12 / UNIT
            + detail * 3 / UNIT
            + mountain_weight * (26 + detail.abs() * 8 / UNIT) / UNIT;
        let biome = if mountain_weight > UNIT / 2 {
            Biome::Mountains
        } else if temperature > UNIT / 8 && humidity < -UNIT / 8 {
            Biome::Desert
        } else if humidity > 0 {
            Biome::Forest
        } else {
            Biome::Plains
        };
        Surface {
            biome,
            height: height.clamp(MIN_HEIGHT, MAX_HEIGHT) as u8,
        }
    }
    /// Produz um chunk completo com heightmap, skylight vertical e bioma por coluna.
    /// Não aloca chunks vizinhos nem executa tarefas no proprietário da simulação.
    pub fn generate(&self, pos: ChunkPos) -> Chunk {
        let mut chunk = Chunk {
            pos,
            bytes: vec![0; COLUMNS_BYTES],
        };
        for x in 0..16u8 {
            for z in 0..16u8 {
                let surface = self.surface(
                    i64::from(pos.x) * 16 + i64::from(x),
                    i64::from(pos.z) * 16 + i64::from(z),
                );
                for y in 0..=surface.height {
                    let depth = surface.height - y;
                    let id = if y == 0 {
                        7
                    } else if surface.biome == Biome::Desert && depth < 3 {
                        12
                    } else if surface.biome == Biome::Desert && depth < 6 {
                        24
                    } else if surface.biome == Biome::Desert
                        || (surface.biome == Biome::Mountains && surface.height >= ROCK_HEIGHT)
                        || depth > 3
                    {
                        1
                    } else if depth == 0 {
                        2
                    } else {
                        3
                    };
                    chunk.bytes[index(x, y, z).expect("coordenadas geradas")] = id;
                }
                chunk.recalculate_column(x, z);
                let column = (z as usize * 16 + x as usize) * 4;
                let packed = (u32::from(surface.biome.id()) << 24) | surface.biome.color();
                chunk.bytes[BIOME + column..BIOME + column + 4]
                    .copy_from_slice(&packed.to_be_bytes());
            }
        }
        chunk
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn all_biomes_have_correct_layers_and_valid_historical_columns() {
        let generator = BiomeGenerator::new(12345);
        let mut found = [false; 5];
        for x in (-2048..=2048).step_by(128) {
            for z in (-2048..=2048).step_by(128) {
                let surface = generator.surface(x, z);
                if found[surface.biome.id() as usize] {
                    continue;
                }
                found[surface.biome.id() as usize] = true;
                let pos = ChunkPos {
                    x: (x / 16) as i32,
                    z: (z / 16) as i32,
                };
                let chunk = generator.generate(pos);
                Chunk::from_columns(pos, chunk.columns().to_vec()).unwrap();
                assert_eq!(chunk.highest_block(0, 0).unwrap(), surface.height);
                assert_eq!(chunk.block(0, 0, 0).unwrap().id, 7);
                assert_eq!(chunk.block(0, surface.height + 1, 0).unwrap().id, 0);
                assert_eq!(chunk.columns()[BIOME], surface.biome.id());
                if surface.biome == Biome::Desert {
                    assert_eq!(chunk.block(0, surface.height, 0).unwrap().id, 12);
                    assert_eq!(chunk.block(0, surface.height - 3, 0).unwrap().id, 24);
                    assert_eq!(chunk.block(0, surface.height - 6, 0).unwrap().id, 1);
                } else {
                    let rocky = surface.biome == Biome::Mountains && surface.height >= ROCK_HEIGHT;
                    assert_eq!(
                        chunk.block(0, surface.height, 0).unwrap().id,
                        if rocky { 1 } else { 2 }
                    );
                    assert_eq!(
                        chunk.block(0, surface.height - 3, 0).unwrap().id,
                        if rocky { 1 } else { 3 }
                    );
                    assert_eq!(chunk.block(0, surface.height - 4, 0).unwrap().id, 1);
                }
                assert_eq!(
                    crate::nibble(chunk.columns(), crate::SKY, usize::from(surface.height)),
                    0
                );
                assert_eq!(
                    crate::nibble(chunk.columns(), crate::SKY, usize::from(surface.height + 1)),
                    15
                );
            }
        }
        assert!(found[1..].iter().all(|&present| present));
    }
    #[test]
    fn generation_is_order_independent_and_seed_sensitive() {
        let generator = BiomeGenerator::new(-42);
        let pos = ChunkPos { x: -4, z: 7 };
        let before = generator.generate(pos);
        generator.generate(ChunkPos { x: -3, z: 7 });
        assert_eq!(before.columns(), generator.generate(pos).columns());
        assert_ne!(
            before.columns(),
            BiomeGenerator::new(42).generate(pos).columns()
        );
    }
    #[test]
    fn borders_negative_coordinates_and_extremes_use_the_same_global_field() {
        let generator = BiomeGenerator::new(12345);
        for cx in [-2, -1, 0, 1, i32::MIN, i32::MAX] {
            let chunk = generator.generate(ChunkPos { x: cx, z: -1 });
            for x in 0..16u8 {
                for z in 0..16u8 {
                    let global_x = i64::from(cx) * 16 + i64::from(x);
                    let global_z = -16 + i64::from(z);
                    let surface = generator.surface(global_x, global_z);
                    assert_eq!(chunk.highest_block(x, z).unwrap(), surface.height);
                    // Inclui a borda externa do chunk, sem depender do vizinho residente.
                    assert!(
                        surface
                            .height
                            .abs_diff(generator.surface(global_x + 1, global_z).height)
                            <= 4
                    );
                    assert!(
                        surface
                            .height
                            .abs_diff(generator.surface(global_x, global_z + 1).height)
                            <= 4
                    );
                }
            }
        }
    }
}
