use super::*;
use std::collections::BTreeSet;
#[test]
fn signed_seeds_are_repeatable_and_do_not_share_terrain() {
    let pos = ChunkPos { x: -1, z: 0 };
    let mut seen = BTreeSet::new();
    for seed in [0, 1, -1, i32::MIN, i32::MAX] {
        let g = NetherGenerator::new(seed);
        let a = g.generate(pos);
        assert_eq!(a.columns(), g.generate(pos).columns());
        Chunk::from_columns(pos, a.columns().to_vec()).unwrap();
        seen.insert(a.columns()[..BLOCKS].to_vec());
        for x in 0..16 {
            for z in 0..16 {
                assert_eq!(a.block(x, 0, z).unwrap().id, 7);
                assert_eq!(a.block(x, 127, z).unwrap().id, 7);
                assert_eq!(a.highest_block(x, z).unwrap(), 127);
                assert_eq!(a.biome_id(x, z).unwrap(), 8);
            }
        }
        assert!(a.columns()[SKY..SKY + BLOCKS / 2].iter().all(|&b| b == 0));
    }
    assert_eq!(seen.len(), 5);
}
#[test]
fn interpolation_matches_global_samples_on_both_sides_of_negative_seams() {
    let g = NetherGenerator::new(-754);
    for pos in [
        ChunkPos { x: -1, z: -1 },
        ChunkPos { x: 0, z: 0 },
        ChunkPos {
            x: -62500,
            z: 62499,
        },
    ] {
        let raw = g.raw_terrain(pos);
        for x in [0, 1, 14, 15] {
            for z in [0, 15] {
                for y in [8, 24, 40, 63, 64, 80, 112] {
                    let expected = g.terrain_block(
                        i64::from(pos.x) * 16 + i64::from(x),
                        y,
                        i64::from(pos.z) * 16 + i64::from(z),
                    );
                    assert_eq!(
                        raw.block(x, y, z).unwrap(),
                        expected,
                        "global interpolation differs: {pos:?} {x},{y},{z}"
                    );
                }
            }
        }
    }
}
#[test]
fn fortress_pieces_are_nonintersecting_connected_and_bounded_for_signed_regions() {
    let mut kinds = BTreeSet::new();
    let mut fortresses = 0;
    for seed in [0, 12345, -37] {
        for rx in -2..=2 {
            for rz in -2..=2 {
                let Some(f) = fortress::Fortress::at_region(seed, rx, rz) else {
                    continue;
                };
                fortresses += 1;
                assert!(!f.pieces.is_empty() && f.pieces.len() <= 128);
                assert_eq!(f.start.x.div_euclid(16), rx as i32);
                assert_eq!(f.start.z.div_euclid(16), rz as i32);
                for (i, p) in f.pieces.iter().enumerate() {
                    kinds.insert(p.kind as u8);
                    let [a, b] = p.bounds();
                    assert!(a[1] >= 32 && b[1] <= 116);
                    for q in &f.pieces[..i] {
                        let [c, d] = q.bounds();
                        assert!(!(0..3).all(|j| a[j] <= d[j] && c[j] <= b[j]));
                    }
                    if i > 0 {
                        assert!(p.doors[0]);
                        assert!(
                            f.pieces[..i].iter().any(|parent| parent
                                .doors
                                .iter()
                                .enumerate()
                                .any(|(side, &open)| open
                                    && parent.port(side) == (p.origin, p.rotation))),
                            "piece has no actual connected parent"
                        );
                    }
                }
            }
        }
    }
    assert!(fortresses >= 10);
    assert_eq!(
        kinds.len(),
        14,
        "all historical piece families must be reachable: {kinds:?}"
    );
}
#[test]
fn fortress_features_have_real_blocks_and_order_independent_cross_chunk_contents() {
    let g = NetherGenerator::new(12345);
    let f = (-2..=2)
        .flat_map(|x| (-2..=2).filter_map(move |z| fortress::Fortress::at_region(12345, x, z)))
        .find(|f| {
            f.pieces
                .iter()
                .any(|p| p.kind == fortress::PieceKind::Throne)
                && f.pieces.iter().any(|p| {
                    matches!(
                        p.kind,
                        fortress::PieceKind::Left | fortress::PieceKind::Right
                    )
                })
        })
        .unwrap();
    let mut positions = BTreeSet::new();
    // Inspect descriptors directly, then generate only chunks with block entities.
    for p in &f.pieces {
        let [a, b] = p.bounds();
        for x in a[0].div_euclid(16)..=b[0].div_euclid(16) {
            for z in a[2].div_euclid(16)..=b[2].div_euclid(16) {
                positions.insert(ChunkPos {
                    x: x as i32,
                    z: z as i32,
                });
            }
        }
    }
    let mut chest_count = 0;
    let mut spawner_count = 0;
    for pos in positions {
        let features = g.features(pos);
        if features.chests.is_empty() && features.spawners.is_empty() {
            continue;
        }
        let chunk = g.generate(pos);
        for c in &features.chests {
            let [x, y, z] = local(c.position.map(i64::from), pos).unwrap();
            assert_eq!(chunk.block(x, y, z).unwrap().id, 54);
            assert!(!c.loot.is_empty());
            assert!(c.loot.iter().all(|i| i.slot < 27 && i.count > 0));
            assert_eq!(
                chunk.block(x, y + 1, z).unwrap().id,
                0,
                "chest lid is obstructed"
            );
            chest_count += 1;
        }
        for p in &features.spawners {
            let [x, y, z] = local(p.map(i64::from), pos).unwrap();
            assert_eq!(chunk.block(x, y, z).unwrap().id, 52);
            spawner_count += 1;
        }
        assert_eq!(features, g.features(pos));
        assert_eq!(chunk.columns(), g.generate(pos).columns());
    }
    assert!(
        chest_count > 0 && spawner_count > 0,
        "chests={chest_count} spawners={spawner_count}"
    );
}
#[test]
fn terrain_has_cavities_lava_quartz_and_ceiling_and_floor() {
    let g = NetherGenerator::new(12345);
    let mut counts = [0usize; 256];
    for pos in [
        ChunkPos { x: 0, z: 0 },
        ChunkPos { x: -11, z: 7 },
        ChunkPos { x: 23, z: -13 },
    ] {
        let c = g.generate(pos);
        for &id in &c.columns()[..BLOCKS] {
            counts[id as usize] += 1;
        }
    }
    for id in [0, 7, 11, 87, 153] {
        assert!(counts[id] > 0, "missing block {id}");
    }
}
