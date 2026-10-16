use super::*;
fn chunk(id: u8) -> Chunk {
    let mut c = Chunk::flat(ChunkPos { x: -1, z: -1 });
    for x in 0..16 {
        for z in 0..16 {
            c.set_biome(x, z, id, 0x123456).unwrap();
        }
    }
    c
}
#[test]
fn historical_climates_distinguish_dry_cold_wet_mutations_and_altitude() {
    for id in 0..=39 {
        assert!(Climate::for_biome(id).is_some(), "{id}");
    }
    for id in [2, 8, 9, 17, 35, 36, 37, 38, 39, 130, 163, 165] {
        assert_eq!(
            Climate::for_biome(id).unwrap().precipitation(100),
            Precipitation::None
        );
    }
    for id in [5, 10, 11, 12, 13, 19, 26, 30, 31, 140, 158] {
        assert_eq!(
            Climate::for_biome(id).unwrap().precipitation(64),
            Precipitation::Snow
        );
    }
    assert_eq!(
        Climate::for_biome(3).unwrap().precipitation(94),
        Precipitation::Rain
    );
    assert_eq!(
        Climate::for_biome(3).unwrap().precipitation(95),
        Precipitation::Snow
    );
    for id in [1, 4, 6, 7, 27, 32] {
        assert_eq!(
            Climate::for_biome(id).unwrap().precipitation(100),
            Precipitation::Rain
        );
    }
    assert!(Climate::for_biome(255).is_none());
    assert!(Climate::for_biome(40).is_none());
}
#[test]
fn biome_color_high_byte_roundtrips_and_rain_respects_cover_and_missing_data() {
    let mut w = World::new(CACHE_ENTRY_BYTES * 2).unwrap();
    let c = chunk(12);
    let bytes = c.columns().to_vec();
    assert_eq!(&bytes[BIOME..BIOME + 4], &[12, 0x12, 0x34, 0x56]);
    let c = Chunk::from_columns(c.position(), bytes).unwrap();
    assert_eq!(c.biome_id(15, 15).unwrap(), 12);
    w.insert(c, &[]).unwrap();
    w.set_raining(true);
    assert_eq!(w.precipitation_at([-1, 4, -1]), Some(Precipitation::Snow));
    assert!(!w.rain_reaches([-1, 4, -1]));
    w.set_block(-1, 8, -1, Block { id: 20, data: 0 }).unwrap();
    assert_eq!(w.precipitation_at([-1, 4, -1]), Some(Precipitation::None));
    assert_eq!(w.precipitation_at([0, 4, 0]), None);
    assert_eq!(w.precipitation_at([-1, 128, -1]), None);
    w.set_raining(false);
    assert_eq!(w.precipitation_at([-2, 4, -2]), Some(Precipitation::None));
    let mut c = chunk(2);
    c.set_biome(0, 0, 255, 0).unwrap();
    assert!(c.set_biome(16, 0, 1, 0).is_err());
    assert!(c.set_biome(0, 0, 1, 0x1000000).is_err());
}
#[test]
fn snow_has_safe_support_and_layer_collision_never_becomes_a_fake_full_cube() {
    for id in [1, 2, 3, 18, 80, 161, 174] {
        assert!(supports_snow(Block { id, data: 0 }), "{id}");
    }
    for id in [
        0, 8, 9, 20, 44, 50, 60, 65, 78, 79, 81, 85, 101, 116, 154, 171,
    ] {
        assert!(!supports_snow(Block { id, data: 0 }), "{id}");
    }
    assert!(supports_snow(Block { id: 44, data: 8 }));
    assert!(!blocks::collides(
        Block { id: 78, data: 0 },
        [0.1, 0.0, 0.1],
        [0.9, 0.1, 0.9]
    ));
    assert!(blocks::collides(
        Block { id: 78, data: 1 },
        [0.1, 0.0, 0.1],
        [0.9, 0.1, 0.9]
    ));
    assert!(!blocks::collides(
        Block { id: 78, data: 7 },
        [0.1, 0.875, 0.1],
        [0.9, 1.0, 0.9]
    ));
    assert_eq!(blocks::sky_opacity(78), 0);
    assert_eq!(blocks::sky_opacity(79), 2);
}
#[test]
fn winter_index_surface_cursor_and_lru_are_bounded_and_independent_of_farmland() {
    let mut w = World::new(CACHE_ENTRY_BYTES).unwrap();
    let mut c = chunk(12);
    c.set_block(2, 4, 2, Block { id: 78, data: 0 }).unwrap();
    w.insert(c, &[]).unwrap();
    assert!(w.agriculture_cells(100).is_empty());
    assert_eq!(w.winter_cells(1), vec![[-14, 4, -14]]);
    let first = w.surface_columns(16);
    let second = w.surface_columns(16);
    assert_eq!(first.len(), 16);
    assert!(!first.iter().any(|p| second.contains(p)));
    w.set_block(-14, 4, -14, Block::default()).unwrap();
    assert!(w.winter_cells(100).is_empty());
    w.mark_saved(
        ChunkPos { x: -1, z: -1 },
        w.revision(ChunkPos { x: -1, z: -1 }).unwrap(),
    );
    w.insert(Chunk::flat(ChunkPos { x: 0, z: 0 }), &[]).unwrap();
    assert!(w.surface_columns(16).iter().all(|p| p[0] >= 0 && p[2] >= 0));
    assert_eq!(w.surface_columns(0).len(), 0);
}
#[test]
fn solar_light_never_melts_cold_snow_but_live_emitters_do() {
    let mut w = World::new(CACHE_ENTRY_BYTES).unwrap();
    w.insert(chunk(12), &[]).unwrap();
    assert!(w.agriculture_light([-8, 4, -8], 12, 0));
    assert!(!w.artificial_light([-8, 4, -8], 12));
    w.set_block(-7, 4, -8, Block { id: 50, data: 0 }).unwrap();
    assert!(w.artificial_light([-8, 4, -8], 12));
    w.set_block(-7, 4, -8, Block::default()).unwrap();
    assert!(!w.artificial_light([-8, 4, -8], 12)); // sem calor fantasma de luz importada
}
#[test]
fn climate_generator_adds_cold_columns_deterministically_without_altering_landscape_geometry() {
    let generator = ClimateGenerator::new(12345);
    let base = landscape::LandscapeGenerator::new(12345);
    let mut found = false;
    for x in -8..=8 {
        let pos = ChunkPos { x: x * 8, z: 0 };
        let c = generator.generate(pos);
        let original = base.generate(pos);
        assert_eq!(&c.columns()[..BIOME], &original.columns()[..BIOME]);
        assert_eq!(c.columns(), generator.generate(pos).columns());
        found |= (0..16).any(|lx| (0..16).any(|lz| matches!(c.biome_id(lx, lz), Ok(12 | 30))));
        if found {
            break;
        }
    }
    assert!(
        found,
        "seed deve disponibilizar regiões frias em climate-v1"
    );
}
