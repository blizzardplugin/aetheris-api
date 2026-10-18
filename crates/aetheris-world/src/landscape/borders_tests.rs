use super::*;
use std::collections::BTreeMap;
#[test]
fn complete_lake_and_ruin_footprints_survive_negative_chunk_and_corner_boundaries() {
    let generator = LandscapeGenerator::new(12345);
    for (cell, kind, expected) in [
        ([-12, -7], FeatureKind::Lake, [-1429, -809]),
        ([-12, -8], FeatureKind::Ruin, [-1499, -964]),
    ] {
        let feature = generator
            .features(cell[0], cell[1])
            .into_iter()
            .find(|f| f.kind == kind)
            .unwrap();
        assert_eq!(feature.center, expected);
        let mut chunks = BTreeMap::new();
        let extent = i64::from(feature.radius) + 2;
        for dx in -extent..=extent {
            for dz in -extent..=extent {
                let gx = (feature.center[0] + dx) as i32;
                let gz = (feature.center[1] + dz) as i32;
                let pos = ChunkPos::from_block(gx, gz);
                let chunk = chunks.entry(pos).or_insert_with(|| generator.generate(pos));
                let (x, z) = ChunkPos::local(gx, gz);
                let read = |y| chunk.block(x, y, z).unwrap().id;
                assert_eq!(read(0), 7);
                match feature.kind {
                    FeatureKind::Lake => {
                        let d = dx * dx + dz * dz;
                        let r = i64::from(feature.radius);
                        if d <= r * r {
                            assert_eq!(read(feature.level), 9);
                            assert_eq!(read(feature.level + 1), 0);
                            assert!((1..=4).any(|depth| read(feature.level - depth) == 82));
                        } else if d <= (r + 2) * (r + 2) {
                            assert!(
                                !matches!(read(feature.level), 0 | 8 | 9),
                                "bacia aberta em {gx}/{gz}"
                            );
                        }
                    }
                    FeatureKind::Ruin if dx.abs() <= 3 && dz.abs() <= 4 => {
                        assert_eq!(read(feature.level), 98);
                        if dz == -4 && dx.abs() <= 1 {
                            assert_eq!(read(feature.level + 1), 0);
                        }
                    }
                    _ => (),
                }
            }
        }
        assert!(chunks.len() >= 2);
        if kind == FeatureKind::Lake {
            assert!(chunks.len() >= 4);
        }
    }
}
