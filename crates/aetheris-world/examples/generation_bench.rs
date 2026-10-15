//! Medição reproduzível de geração; não inclui rede, compressão ou persistência.
use aetheris_world::{
    Chunk, ChunkPos, biomes::BiomeGenerator, nature::NatureGenerator, terrain::TerrainGenerator,
    underground::UndergroundGenerator,
};
use std::{hint::black_box, time::Instant};

fn measure(name: &str, generate: impl Fn(ChunkPos) -> Chunk) {
    const COUNT: usize = 256;
    for x in 0..8 {
        black_box(generate(ChunkPos { x, z: 0 }));
    }
    let mut samples = Vec::with_capacity(COUNT);
    let mut checksum = 0u64;
    let mut biome_columns = [0usize; 5];
    for i in 0..COUNT {
        let pos = ChunkPos {
            x: ((i % 16) as i32 - 8) * 16,
            z: ((i / 16) as i32 - 8) * 16,
        };
        let start = Instant::now();
        let chunk = black_box(generate(black_box(pos)));
        samples.push(start.elapsed().as_secs_f64());
        // Consumir fora da região medida evita medir um hash como geração.
        for &byte in chunk.columns() {
            checksum = checksum.wrapping_mul(31).wrapping_add(u64::from(byte));
        }
        for column in chunk.columns()[82176..83200].as_chunks::<4>().0 {
            if let Some(count) = biome_columns.get_mut(column[0] as usize) {
                *count += 1;
            }
        }
    }
    let total: f64 = samples.iter().sum();
    samples.sort_by(f64::total_cmp);
    let percentile = |p: usize| samples[(COUNT * p).div_ceil(100) - 1] * 1000.0;
    println!(
        "{{\"generator\":\"{name}\",\"samples\":{COUNT},\"warmup\":8,\"p50_ms\":{},\"p95_ms\":{},\"p99_ms\":{},\"chunks_per_second\":{},\"biome_columns\":{biome_columns:?},\"checksum\":{checksum}}}",
        percentile(50),
        percentile(95),
        percentile(99),
        COUNT as f64 / total
    );
}
fn main() {
    let terrain = TerrainGenerator::new(12345);
    let biomes = BiomeGenerator::new(12345);
    let underground = UndergroundGenerator::new(12345);
    let nature = NatureGenerator::new(12345);
    let landscape = aetheris_world::landscape::LandscapeGenerator::new(12345);
    measure("flat-v1", Chunk::flat);
    measure("terrain-v1", |pos| terrain.generate(pos));
    measure("biomes-v1", |pos| biomes.generate(pos));
    measure("underground-v1", |pos| underground.generate(pos));
    measure("nature-v1", |pos| nature.generate(pos));
    measure("landscape-v1", |pos| landscape.generate(pos));
}
