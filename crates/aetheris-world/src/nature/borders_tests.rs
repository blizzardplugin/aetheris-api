use super::*;
use std::collections::BTreeMap;
#[test]
fn crowns_cross_four_chunks_without_truncating_the_global_tree() {
    let generator = NatureGenerator::new(12345);
    let mut found = None;
    'search: for cx in -64..0 {
        for cz in -64..0 {
            let nearby = generator.nearby(ChunkPos::from_block((cx * 8) as i32, (cz * 8) as i32));
            if let Some(t) = generator.tree(cx, cz, &nearby)
                && matches!(t.0.rem_euclid(16), 0 | 15)
                && matches!(t.1.rem_euclid(16), 0 | 15)
            {
                found = Some(t);
                break 'search;
            }
        }
    }
    let (gx, gz, surface, height, _) = found.expect("fixture de copa na esquina");
    let mut chunks = BTreeMap::new();
    for dx in -1..=1 {
        for dz in -1..=1 {
            let x = (gx + dx) as i32;
            let z = (gz + dz) as i32;
            let p = ChunkPos::from_block(x, z);
            let chunk = chunks.entry(p).or_insert_with(|| generator.generate(p));
            let (lx, lz) = ChunkPos::local(x, z);
            assert!(matches!(
                chunk.block(lx, surface.height + height + 1, lz).unwrap().id,
                17 | 18
            ));
        }
    }
    assert_eq!(chunks.len(), 4);
}
#[test]
fn open_ravine_uses_the_same_global_carving_range_on_both_sides_of_seams() {
    let generator = NatureGenerator::new(-72);
    let ravine = (-8..0)
        .flat_map(|x| (-8..0).map(move |z| (x, z)))
        .find_map(|(x, z)| generator.ravine(x, z).filter(|r| r.open))
        .unwrap();
    let mut chunks = BTreeMap::new();
    let mut checked = 0;
    for along in -ravine.half..=ravine.half {
        let (x, z) = if ravine.along_x {
            (ravine.x + along, ravine.z)
        } else {
            (ravine.x, ravine.z + along)
        };
        let surface = generator.underground.surface(x, z).height;
        if let Some((bottom, top)) = generator.range(ravine, x, z, surface) {
            let p = ChunkPos::from_block(x as i32, z as i32);
            let chunk = chunks.entry(p).or_insert_with(|| generator.generate(p));
            let (lx, lz) = ChunkPos::local(x as i32, z as i32);
            for y in bottom..=top {
                assert_eq!(chunk.block(lx, y, lz).unwrap().id, 0);
            }
            checked += 1;
        }
    }
    assert!(checked >= 8 && chunks.len() >= 2);
}
