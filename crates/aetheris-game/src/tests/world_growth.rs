use super::*;
#[test]
fn failed_regions_are_bounded_during_exploration_and_resident_dirty_state_is_preserved() {
    let (_dir, mut g, _side) = setup();
    let home = ChunkPos { x: 0, z: 0 };
    g.world
        .set_block(0, 5, 0, Block { id: 4, data: 0 })
        .unwrap();
    g.record_failed_chunk(home);
    for x in -1024..1024 {
        g.record_failed_chunk(ChunkPos { x, z: 7 });
    }
    assert!(g.blocked.len() <= g.world.capacity() + 256);
    assert!(g.blocked.contains(&home));
    assert!(g.world.dirty().contains(&home));
    assert_eq!(g.world.block(0, 5, 0).unwrap().id, 4);
    g.shutdown().unwrap_err(); // Falha persistente é explícita; não há descarte silencioso.
}
#[test]
fn generation_rejects_unaddressable_positions_before_any_source_is_read() {
    let p = ChunkPos { x: i32::MAX, z: 0 };
    assert!(crate::source::Source::Flat.load(p).is_err());
    let source =
        crate::source::Source::Landscape(aetheris_world::landscape::LandscapeGenerator::new(7));
    assert!(source.load(p).is_err());
}

#[test]
fn undersized_cache_is_rejected_before_creating_the_world() {
    let dir = tempfile::tempdir().unwrap();
    let mut config = Config::load(std::path::Path::new(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../config/server.toml"
    )))
    .unwrap();
    let path = dir.path().join("nao-criar");
    config.world.path = path.clone();
    config.world.cache_mb = 1;
    config.world.view_distance = 2;
    let (_network, side) = aetheris_network::bridge::bridge();
    match Game::new(config, side, Metrics::new().unwrap()) {
        Err(e) => assert!(e.to_string().contains("cache")),
        Ok(mut game) => {
            game.shutdown().unwrap();
            panic!("cache incapaz de conter a visão foi aceito");
        }
    }
    assert!(!path.exists());
}

#[test]
fn cache_budget_covers_each_view_radius_and_a_separate_spawn() {
    for (radius, minimum_mb) in [(1, 2), (2, 6), (3, 10), (4, 16)] {
        let mut config = aetheris_core::config::WorldConfig {
            view_distance: radius,
            cache_mb: minimum_mb,
            ..Default::default()
        };
        let world = configured_world_cache(&config).unwrap();
        assert!(
            world.capacity()
                > view_chunks(ChunkPos { x: -32, z: 31 }, radius)
                    .unwrap()
                    .len()
        );
        config.cache_mb -= 1;
        assert!(configured_world_cache(&config).is_err());
    }
}
