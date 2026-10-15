//! Subsolo próprio v1 sobre biomes-v1; cavernas fechadas e veios por célula global.
use super::{
    Chunk, ChunkPos,
    biomes::{BiomeGenerator, Surface},
    index,
    noise3::{Noise3, hash},
};

const MIN_CAVE_Y: u8 = 5;
const MAX_CAVE_Y: u8 = 96;
const ROOF_DEPTH: u8 = 8;
const CAVE_SCALE: [i64; 3] = [24, 16, 24];
const TUNNEL_WIDTH_A: i64 = 2800;
const TUNNEL_WIDTH_B: i64 = 5800;
const CHAMBER_THRESHOLD_A: i64 = 20000;
const CHAMBER_THRESHOLD_B: i64 = 8000;
const ORE_CELL: i64 = 12;
const MAX_ORE_RADIUS: i64 = 3;

/// Regra própria de minério; não reproduz a distribuição vanilla ou PocketMine.
#[derive(Clone, Copy, Debug)]
pub struct OreRule {
    /// ID histórico do bloco, sempre com metadata zero.
    pub block_id: u8,
    /// Altitude mínima inclusiva, aplicada a cada bloco do veio.
    pub min_y: u8,
    /// Altitude máxima inclusiva, aplicada a cada bloco do veio.
    pub max_y: u8,
    domain: u64,
    chance: u8,
}
/// Prioridade fixa: veios posteriores só substituem pedra, nunca outro minério.
pub const ORE_RULES: [OreRule; 6] = [
    OreRule {
        block_id: 56,
        min_y: 5,
        max_y: 15,
        domain: 0xd1a0,
        chance: 32,
    },
    OreRule {
        block_id: 21,
        min_y: 5,
        max_y: 31,
        domain: 0x1a91,
        chance: 24,
    },
    OreRule {
        block_id: 14,
        min_y: 5,
        max_y: 31,
        domain: 0x901d,
        chance: 48,
    },
    OreRule {
        block_id: 73,
        min_y: 5,
        max_y: 15,
        domain: 0x7ed5,
        chance: 64,
    },
    OreRule {
        block_id: 15,
        min_y: 5,
        max_y: 63,
        domain: 0x17a0,
        chance: 96,
    },
    OreRule {
        block_id: 16,
        min_y: 5,
        max_y: 96,
        domain: 0xc0a1,
        chance: 128,
    },
];

/// Identidade persistida `underground-v1`; não modifica os geradores publicados.
pub struct UndergroundGenerator {
    surface: BiomeGenerator,
    cave_a: Noise3,
    cave_b: Noise3,
    seed: u64,
}
impl UndergroundGenerator {
    /// Campos de caverna e veios têm domínios próprios derivados da seed.
    pub fn new(seed: i32) -> Self {
        Self {
            surface: BiomeGenerator::new(seed),
            cave_a: Noise3::new(seed, 0xca7e_0123),
            cave_b: Noise3::new(seed, 0xca7e_4567),
            seed: seed as u32 as u64,
        }
    }
    /// Superfície idêntica à de biomes-v1, antes e depois da escavação subterrânea.
    pub fn surface(&self, x: i64, z: i64) -> Surface {
        self.surface.surface(x, z)
    }
    fn carves(&self, x: i64, y: u8, z: i64, top: u8) -> bool {
        if !(MIN_CAVE_Y..=MAX_CAVE_Y).contains(&y) || top.saturating_sub(y) < ROOF_DEPTH {
            return false;
        }
        let point = [x, i64::from(y), z];
        let a = self.cave_a.sample(point, CAVE_SCALE);
        let b = self.cave_b.sample(point, CAVE_SCALE);
        (a.abs() < TUNNEL_WIDTH_A && b.abs() < TUNNEL_WIDTH_B)
            || (a > CHAMBER_THRESHOLD_A && b > CHAMBER_THRESHOLD_B)
    }
    /// Gera terreno, escava somente pedra e aplica veios sem escrever nos vizinhos.
    /// Cavernas permanecem sem skylight; não há entradas, lava ou fontes de luz.
    pub fn generate(&self, pos: ChunkPos) -> Chunk {
        let mut chunk = self.surface.generate(pos);
        let base_x = i64::from(pos.x) * 16;
        let base_z = i64::from(pos.z) * 16;
        for x in 0..16u8 {
            for z in 0..16u8 {
                let top = chunk.highest_block(x, z).expect("coluna gerada");
                for y in MIN_CAVE_Y..=MAX_CAVE_Y.min(top.saturating_sub(ROOF_DEPTH)) {
                    let at = index(x, y, z).expect("coordenadas geradas");
                    if chunk.bytes[at] == 1
                        && self.carves(base_x + i64::from(x), y, base_z + i64::from(z), top)
                    {
                        chunk.bytes[at] = 0;
                    }
                }
            }
        }
        self.ores(&mut chunk, base_x, base_z);
        // Nenhum estágio toca o topo; heightmap e luz vertical continuam válidos.
        chunk
    }
    fn ores(&self, chunk: &mut Chunk, base_x: i64, base_z: i64) {
        for rule in ORE_RULES {
            let seed = self.seed ^ rule.domain;
            for cx in (base_x - MAX_ORE_RADIUS).div_euclid(ORE_CELL)
                ..=(base_x + 15 + MAX_ORE_RADIUS).div_euclid(ORE_CELL)
            {
                for cz in (base_z - MAX_ORE_RADIUS).div_euclid(ORE_CELL)
                    ..=(base_z + 15 + MAX_ORE_RADIUS).div_euclid(ORE_CELL)
                {
                    for cy in (i64::from(rule.min_y) - MAX_ORE_RADIUS).div_euclid(ORE_CELL)
                        ..=(i64::from(rule.max_y) + MAX_ORE_RADIUS).div_euclid(ORE_CELL)
                    {
                        if hash(seed, cx, cy, cz) & 255 >= u64::from(rule.chance) {
                            continue;
                        }
                        let value = hash(seed ^ 0x5eed_9e17, cx, cy, cz);
                        let center = [
                            cx * ORE_CELL + (value % ORE_CELL as u64) as i64,
                            cy * ORE_CELL + ((value >> 8) % ORE_CELL as u64) as i64,
                            cz * ORE_CELL + ((value >> 16) % ORE_CELL as u64) as i64,
                        ];
                        let radius = [
                            2 + ((value >> 24) & 1) as i64,
                            1 + ((value >> 32) & 1) as i64,
                            2 + ((value >> 40) & 1) as i64,
                        ];
                        Self::vein(chunk, [base_x, base_z], rule, center, radius);
                    }
                }
            }
        }
    }
    fn vein(chunk: &mut Chunk, base: [i64; 2], rule: OreRule, center: [i64; 3], radius: [i64; 3]) {
        let [base_x, base_z] = base;
        let [cx, cy, cz] = center;
        let [rx, ry, rz] = radius;
        let squared = [rx * rx, ry * ry, rz * rz];
        for x in base_x.max(cx - rx)..=(base_x + 15).min(cx + rx) {
            for z in base_z.max(cz - rz)..=(base_z + 15).min(cz + rz) {
                let lx = (x - base_x) as u8;
                let lz = (z - base_z) as u8;
                let top = chunk.highest_block(lx, lz).expect("coluna gerada");
                for y in i64::from(rule.min_y).max(cy - ry)
                    ..=i64::from(rule.max_y)
                        .min(cy + ry)
                        .min(i64::from(top.saturating_sub(ROOF_DEPTH)))
                {
                    let [dx, dy, dz] = [x - cx, y - cy, z - cz];
                    if dx * dx * squared[1] * squared[2]
                        + dy * dy * squared[0] * squared[2]
                        + dz * dz * squared[0] * squared[1]
                        > squared[0] * squared[1] * squared[2]
                    {
                        continue;
                    }
                    let at = index(lx, y as u8, lz).expect("veio limitado ao chunk");
                    if chunk.bytes[at] == 1 {
                        chunk.bytes[at] = rule.block_id;
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{BLOCKS, Block};
    #[test]
    fn caves_and_all_ores_preserve_surface_bedrock_heightmap_and_darkness() {
        let generator = UndergroundGenerator::new(12345);
        let base = BiomeGenerator::new(12345);
        let mut ore_counts = [0usize; 6];
        let mut carved = 0;
        for x in -2..=2 {
            for z in -2..=2 {
                let pos = ChunkPos { x, z };
                let chunk = generator.generate(pos);
                let original = base.generate(pos);
                Chunk::from_columns(pos, chunk.columns().to_vec()).unwrap();
                assert_eq!(&chunk.columns()[BLOCKS..], &original.columns()[BLOCKS..]);
                for lx in 0..16u8 {
                    for lz in 0..16u8 {
                        let top = original.highest_block(lx, lz).unwrap();
                        for y in 0..=top {
                            let old = original.block(lx, y, lz).unwrap().id;
                            let new = chunk.block(lx, y, lz).unwrap().id;
                            if old != 1 || y < MIN_CAVE_Y || top - y < ROOF_DEPTH {
                                assert_eq!(old, new);
                            } else if new == 0 {
                                carved += 1;
                                assert!(generator.carves(
                                    i64::from(x) * 16 + i64::from(lx),
                                    y,
                                    i64::from(z) * 16 + i64::from(lz),
                                    top
                                ));
                                assert!(y <= MAX_CAVE_Y);
                            } else if new != 1 {
                                let rule = ORE_RULES
                                    .iter()
                                    .position(|r| r.block_id == new)
                                    .expect("minério conhecido");
                                assert!(
                                    (ORE_RULES[rule].min_y..=ORE_RULES[rule].max_y).contains(&y)
                                );
                                ore_counts[rule] += 1;
                            }
                        }
                    }
                }
            }
        }
        assert!(carved > 100, "cavernas precisam existir no conjunto");
        assert!(ore_counts.iter().all(|&count| count > 0), "{ore_counts:?}");
    }
    #[test]
    fn veins_clip_at_chunk_and_altitude_boundaries_and_never_fill_air() {
        let base = BiomeGenerator::new(12345);
        let mut left = base.generate(ChunkPos { x: -1, z: 0 });
        let mut right = base.generate(ChunkPos { x: 0, z: 0 });
        left.set_block(14, 14, 8, Block { id: 0, data: 0 }).unwrap();
        let rule = ORE_RULES[0];
        UndergroundGenerator::vein(&mut left, [-16, 0], rule, [-1, 15, 8], [3, 2, 3]);
        UndergroundGenerator::vein(&mut right, [0, 0], rule, [-1, 15, 8], [3, 2, 3]);
        assert_eq!(left.block(15, 15, 8).unwrap().id, 56);
        assert_eq!(right.block(0, 15, 8).unwrap().id, 56);
        assert_eq!(left.block(14, 14, 8).unwrap().id, 0);
        assert_eq!(left.block(15, 16, 8).unwrap().id, 1);
        assert_eq!(left.block(15, 0, 8).unwrap().id, 7);
    }
    #[test]
    fn order_seed_and_extreme_coordinates_do_not_change_world_identity() {
        let generator = UndergroundGenerator::new(i32::MIN);
        for pos in [
            ChunkPos { x: -1, z: -1 },
            ChunkPos {
                x: i32::MIN,
                z: i32::MAX,
            },
        ] {
            let before = generator.generate(pos);
            generator.generate(ChunkPos { x: 1, z: 0 });
            assert_eq!(before.columns(), generator.generate(pos).columns());
            assert_ne!(
                before.columns(),
                UndergroundGenerator::new(i32::MAX).generate(pos).columns()
            );
        }
    }
    #[test]
    fn cave_field_is_global_at_all_four_chunk_borders() {
        let generator = UndergroundGenerator::new(12345);
        let mut cross_border = 0;
        for x in [-1, 0] {
            for z in [-1, 0] {
                let pos = ChunkPos { x, z };
                let chunk = generator.generate(pos);
                let east = generator.generate(ChunkPos { x: x + 1, z });
                let south = generator.generate(ChunkPos { x, z: z + 1 });
                for local in 0..16u8 {
                    for y in MIN_CAVE_Y..32 {
                        for (a, b, ax, az, bx, bz) in [
                            (&chunk, &east, 15, local, 0, local),
                            (&chunk, &south, local, 15, local, 0),
                        ] {
                            let pa = a.position();
                            let pb = b.position();
                            let cave_a = generator.carves(
                                i64::from(pa.x) * 16 + i64::from(ax),
                                y,
                                i64::from(pa.z) * 16 + i64::from(az),
                                a.highest_block(ax, az).unwrap(),
                            );
                            let cave_b = generator.carves(
                                i64::from(pb.x) * 16 + i64::from(bx),
                                y,
                                i64::from(pb.z) * 16 + i64::from(bz),
                                b.highest_block(bx, bz).unwrap(),
                            );
                            assert_eq!(a.block(ax, y, az).unwrap().id == 0, cave_a);
                            assert_eq!(b.block(bx, y, bz).unwrap().id == 0, cave_b);
                            if cave_a && cave_b {
                                cross_border += 1;
                            }
                        }
                    }
                }
            }
        }
        assert!(cross_border > 0);
    }
}
