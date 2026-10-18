//! Regressões de expansão: coordenadas assinadas, envelopes e ordem de exploração.
use super::*;

fn generated(kind: u8, seed: i32, pos: ChunkPos) -> Chunk {
    match kind {
        0 => Chunk::flat(pos),
        1 => terrain::TerrainGenerator::new(seed).generate(pos),
        2 => biomes::BiomeGenerator::new(seed).generate(pos),
        3 => underground::UndergroundGenerator::new(seed).generate(pos),
        4 => nature::NatureGenerator::new(seed).generate(pos),
        5 => landscape::LandscapeGenerator::new(seed).generate(pos),
        6 => climate::ClimateGenerator::new(seed).generate(pos),
        _ => unreachable!(),
    }
}
fn valid_columns(chunk: &Chunk) {
    assert_eq!(chunk.columns().len(), COLUMNS_BYTES);
    let copy = Chunk::from_columns(chunk.position(), chunk.columns().to_vec()).unwrap();
    for x in 0..16 {
        for z in 0..16 {
            assert_eq!(copy.block(x, 0, z).unwrap().id, 7);
            let actual = (0..128)
                .rev()
                .find(|&y| copy.block(x, y, z).unwrap().id != 0)
                .unwrap();
            assert_eq!(copy.highest_block(x, z).unwrap(), actual);
            assert!(matches!(copy.biome_id(x, z).unwrap(), 1..=4 | 12 | 30));
        }
    }
    assert_eq!(&chunk.columns()[COLUMNS_BYTES - 4..], &[0; 4]);
}
#[test]
fn every_generator_preserves_columns_after_expanding_in_reverse_order() {
    let positions = [
        ChunkPos { x: -1, z: -1 },
        ChunkPos { x: 0, z: 0 },
        ChunkPos { x: 1, z: 1 },
        ChunkPos { x: -32, z: 31 },
        ChunkPos { x: 32, z: -33 },
        ChunkPos {
            x: -62500,
            z: 62499,
        },
        ChunkPos {
            x: 62499,
            z: -62500,
        },
    ];
    for seed in [0, i32::MIN, i32::MAX] {
        for kind in 0..7 {
            let first: Vec<_> = positions
                .map(|p| generated(kind, seed, p))
                .into_iter()
                .collect();
            for (pos, old) in positions.into_iter().zip(&first).rev() {
                let expanded = generated(kind, seed, pos);
                assert_eq!(
                    expanded.columns(),
                    old.columns(),
                    "kind={kind}, seed={seed}, pos={pos:?}"
                );
                valid_columns(&expanded);
            }
        }
    }
}
#[test]
fn negative_block_chunk_roundtrips_cover_boundaries_and_integer_limits() {
    for x in [
        i32::MIN,
        -1_000_001,
        -1000000,
        -513,
        -512,
        -511,
        -17,
        -16,
        -15,
        -1,
        0,
        1,
        15,
        16,
        17,
        511,
        512,
        513,
        1_000_000,
        i32::MAX,
    ] {
        for z in [-17, -16, -1, 0, 15, 16, i32::MAX] {
            let p = ChunkPos::from_block(x, z);
            let (lx, lz) = ChunkPos::local(x, z);
            assert_eq!(i64::from(p.x) * 16 + i64::from(lx), i64::from(x));
            assert_eq!(i64::from(p.z) * 16 + i64::from(lz), i64::from(z));
        }
    }
    for pos in [
        ChunkPos { x: i32::MIN, z: 0 },
        ChunkPos { x: 0, z: i32::MAX },
    ] {
        assert_eq!(view_chunks(pos, 4), Err(WorldError::Invalid));
    }
}
#[test]
fn unaddressable_chunk_is_rejected_before_eviction_or_lighting_work() {
    let mut world = World::new(CACHE_ENTRY_BYTES).unwrap();
    let good = ChunkPos { x: -1, z: 0 };
    world.insert(Chunk::flat(good), &[]).unwrap();
    let invalid = ChunkPos {
        x: i32::MAX,
        z: i32::MIN,
    };
    assert_eq!(
        world.insert(Chunk::flat(invalid), &[]),
        Err(WorldError::Invalid)
    );
    assert!(world.contains(good));
    assert!(!world.contains(invalid));
    assert_eq!(world.loaded(), 1);
}
