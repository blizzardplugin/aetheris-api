//! Precipitação por coluna, biomas históricos e índice superficial finito.
use super::*;
/// Tipo potencial/local de precipitação. Não são estados globais de WeatherKind.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Precipitation {
    /// Região seca, cobertura ou tempo sem precipitação.
    None,
    /// Precipitação líquida que pode hidratar solo/apagar fogo.
    Rain,
    /// Neve; não é convertida em chuva para hidratar ou apagar fogo.
    Snow,
}
/// Clima de um ID histórico, separado do estado global de chuva/trovões.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Climate {
    /// Temperatura em milésimos; evita dependência de ponto flutuante na regra.
    pub temperature_milli: i16,
    /// Permite precipitação; desertos/Nether/End/savanas/mesas permanecem secos.
    pub precipitation_enabled: bool,
}
impl Climate {
    /// Tabela explícita dos IDs históricos 0..39 e variantes mutadas registradas.
    /// IDs desconhecidos são ausentes, nunca inferidos da cor ou do terreno.
    pub fn for_biome(id: u8) -> Option<Self> {
        let id = match id {
            129..=134
            | 140
            | 149
            | 151
            | 155
            | 156
            | 157
            | 158
            | 160
            | 161
            | 162
            | 163
            | 164
            | 165
            | 166
            | 167 => id - 128,
            id => id,
        };
        let (temperature_milli, precipitation_enabled) = match id {
            0 | 7 | 9 | 24 => (500, id != 9),
            1 | 6 | 16 => (800, true),
            2 | 8 | 17 | 37..=39 => (2000, false),
            3 | 20 | 25 | 34 => (200, true),
            4 | 18 | 29 => (700, true),
            // A referência fornecida usa Taiga como SnowyBiome com temperatura 0.05.
            5 | 19 | 26 => (50, true),
            10..=13 => (0, true),
            14 | 15 => (900, true),
            21..=23 => (950, true),
            27 | 28 => (600, true),
            30 | 31 => (-500, true),
            32 | 33 => (300, true),
            35 => (1200, false),
            36 => (1000, false),
            _ => return None,
        };
        Some(Self {
            temperature_milli,
            precipitation_enabled,
        })
    }
    /// Acima de y=64, reduz 1/600 por bloco. Neve abaixo de 0.15.
    pub fn temperature_at(self, y: i32) -> i32 {
        i32::from(self.temperature_milli) - (y.saturating_sub(64).clamp(0, 64) * 1000 / 600)
    }
    /// Potencial da coluna/altitude, independente de teto e da chuva global.
    pub fn precipitation(self, y: i32) -> Precipitation {
        if !self.precipitation_enabled {
            Precipitation::None
        } else if self.temperature_at(y) < 150 {
            Precipitation::Snow
        } else {
            Precipitation::Rain
        }
    }
}
impl Chunk {
    /// ID real no byte alto de BiomeColors; valida coordenadas locais.
    pub fn biome_id(&self, x: u8, z: u8) -> Result<u8, WorldError> {
        index(x, 0, z)?;
        Ok(self.bytes[BIOME + (z as usize * 16 + x as usize) * 4])
    }
    /// Define ID e RGB em chunk de geração/importação, antes de inseri-lo no cache.
    pub fn set_biome(&mut self, x: u8, z: u8, id: u8, color: u32) -> Result<(), WorldError> {
        index(x, 0, z)?;
        if color > 0x00ff_ffff {
            return Err(WorldError::Invalid);
        }
        let at = BIOME + (z as usize * 16 + x as usize) * 4;
        self.bytes[at..at + 4].copy_from_slice(&((u32::from(id) << 24) | color).to_be_bytes());
        Ok(())
    }
}
pub(super) fn mark(bits: &mut [u64; 512], i: usize, id: u8) {
    let bit = 1u64 << (i % 64);
    if matches!(id, 78 | 79) {
        bits[i / 64] |= bit;
    } else {
        bits[i / 64] &= !bit;
    }
}
pub(super) fn index_chunk(chunk: &Chunk) -> Box<[u64; 512]> {
    let mut bits = Box::new([0; 512]);
    for (i, &id) in chunk.bytes[..BLOCKS].iter().enumerate() {
        mark(&mut bits, i, id);
    }
    bits
}
impl World {
    /// Consulta residente sem alocar, gerar chunks ou tocar LRU.
    pub fn biome_id(&self, x: i32, z: i32) -> Option<u8> {
        let (lx, lz) = ChunkPos::local(x, z);
        self.chunks
            .get(&ChunkPos::from_block(x, z))?
            .chunk
            .biome_id(lx, lz)
            .ok()
    }
    /// Clima conhecido da posição; ausência indica chunk/ID não suportado.
    pub fn climate_at(&self, p: [i32; 3]) -> Option<Climate> {
        if !(0..128).contains(&p[1]) {
            return None;
        }
        let id = self.biome_id(p[0], p[2])?;
        if self.nether {
            Some(Climate {
                temperature_milli: 2000,
                precipitation_enabled: false,
            })
        } else {
            Climate::for_biome(id)
        }
    }
    /// Precipitação efetiva: clima local + chuva global + coluna sem cobertura.
    pub fn precipitation_at(&self, p: [i32; 3]) -> Option<Precipitation> {
        let climate = self.climate_at(p)?;
        if !self.raining || self.nether {
            return Some(Precipitation::None);
        }
        let c = &self.chunks.get(&ChunkPos::from_block(p[0], p[2]))?.chunk;
        let (x, z) = ChunkPos::local(p[0], p[2]);
        if i32::from(c.highest_block(x, z).ok()?) > p[1] {
            return Some(Precipitation::None);
        }
        Some(climate.precipitation(p[1]))
    }
    /// Neve/gelo residentes, inclusive sob telhados; índice separado não atrasa cultivos.
    pub fn winter_cells(&mut self, limit: usize) -> Vec<[i32; 3]> {
        self.indexed_cells(limit, 1)
    }
    /// Visita circular de colunas de superfície, no máximo limit, sem chunks de vizinhos.
    pub fn surface_columns(&mut self, limit: usize) -> Vec<[i32; 3]> {
        let mut result = Vec::new();
        let cursor = self.surface_cursor;
        for pass in 0..2 {
            use std::ops::Bound::{Included, Unbounded};
            if pass == 1 && cursor.is_none() {
                break;
            }
            let bounds = match cursor {
                Some((pos, _)) if pass == 0 => (Included(pos), Unbounded),
                Some((pos, _)) => (Unbounded, Included(pos)),
                None => (Unbounded, Unbounded),
            };
            for (&pos, cached) in self.chunks.range(bounds) {
                let (start, end) = match cursor {
                    Some((old, local)) if old == pos && pass == 0 => (local + 1, 256),
                    Some((old, local)) if old == pos => (0, local + 1),
                    _ => (0, 256),
                };
                for local in start..end {
                    let key = (pos, local);
                    let after = cursor.is_none_or(|c| key > c);
                    if after != (pass == 0) || (cursor.is_none() && pass == 1) {
                        continue;
                    }
                    if result.len() >= limit {
                        return result;
                    }
                    let x = i64::from(pos.x) * 16 + i64::from(local % 16);
                    let z = i64::from(pos.z) * 16 + i64::from(local / 16);
                    if let (Ok(x), Ok(z)) = (i32::try_from(x), i32::try_from(z)) {
                        result.push([
                            x,
                            i32::from(
                                cached
                                    .chunk
                                    .highest_block((local % 16) as u8, (local / 16) as u8)
                                    .expect("coluna interna"),
                            ),
                            z,
                        ]);
                        self.surface_cursor = Some(key);
                    }
                }
            }
        }
        result
    }
}
/// Superfície que suporta neve: cubo/face superior completa ou folhas; não água/gelo fino/vidro.
pub fn supports_snow(block: Block) -> bool {
    if block.id == 78 {
        return block.data == 7;
    }
    if matches!(block.id, 18 | 161) {
        return true;
    }
    if matches!(block.id, 0 | 8..=11 | 20 | 78 | 79 | 81 | 85 | 90 | 101 | 102 | 107 | 113 | 116 | 117 | 120 | 127 | 139 | 140 | 145 | 151 | 154 | 160 | 171 | 175..=178 | 183..=197)
        || blocks::sky_opacity(block.id) < 15
    {
        return false;
    }
    [
        (0.001, 0.001),
        (0.989, 0.001),
        (0.001, 0.989),
        (0.989, 0.989),
        (0.495, 0.495),
    ]
    .iter()
    .all(|&(x, z)| blocks::collides(block, [x, 0.999, z], [x + 0.01, 1.0, z + 0.01]))
}
/// Gerador opt-in climate-v1: terreno/vegetação Landscape com regiões frias por seed.
/// Não modifica qualquer resultado dos geradores v1 anteriores.
pub struct ClimateGenerator {
    landscape: landscape::LandscapeGenerator,
    temperature: terrain::TerrainGenerator,
}
impl ClimateGenerator {
    /// Deriva um campo climático independente, sem estado compartilhado de PRNG.
    pub fn new(seed: i32) -> Self {
        Self {
            landscape: landscape::LandscapeGenerator::new(seed),
            temperature: terrain::TerrainGenerator::new(seed ^ 0x61b2_3d47),
        }
    }
    /// Mantém relevo/estruturas da base; planícies/florestas frias recebem IDs 12/30.
    pub fn generate(&self, pos: ChunkPos) -> Chunk {
        let mut chunk = self.landscape.generate(pos);
        for x in 0..16u8 {
            for z in 0..16u8 {
                let temperature = self.temperature.noise(
                    i64::from(pos.x) * 16 + i64::from(x),
                    i64::from(pos.z) * 16 + i64::from(z),
                    256,
                );
                if temperature < -4096 {
                    let (id, color) = match chunk.biome_id(x, z).expect("local") {
                        1 => (12, 0x83b593),
                        4 => (30, 0x80b497),
                        _ => continue,
                    };
                    chunk.set_biome(x, z, id, color).expect("local");
                }
            }
        }
        chunk
    }
}
#[cfg(test)]
mod tests;
