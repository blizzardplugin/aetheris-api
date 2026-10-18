use super::*;
#[test]
fn generated_fortress_has_active_blazes_and_restart_keeps_its_spawner_clock() {
    let dir = tempfile::tempdir().unwrap();
    let generator = aetheris_world::nether::NetherGenerator::new(12345);
    let spawner = (-2..=2)
        .flat_map(|rx| {
            (-2..=2).filter_map(move |rz| {
                aetheris_world::nether::fortress::Fortress::at_region(12345, rx, rz)
            })
        })
        .flat_map(|f| f.pieces.into_iter().filter_map(|p| p.spawner_position()))
        .next()
        .unwrap()
        .map(|v| v as i32);
    let mut config = Config::load(std::path::Path::new(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../config/nether.toml"
    )))
    .unwrap();
    config.world.path = dir.path().join("world");
    config.world.spawn = [
        spawner[0] as f32 + 1.5,
        spawner[1] as f32,
        spawner[2] as f32 + 0.5,
    ];
    config.world.spawn_on_surface = false;
    config.gameplay.mob_spawning = false;
    let center = ChunkPos::from_block(spawner[0], spawner[2]);
    assert!(generator.features(center).spawners.contains(&spawner));
    let (_side, bridge) = aetheris_network::bridge::bridge();
    let mut g = Game::new(config.clone(), bridge, Metrics::new().unwrap()).unwrap();
    wait_until("Nether fortress spawn chunk", || {
        g.results().unwrap();
        g.world.contains(center)
    });
    for dx in -1..=1 {
        for dz in -1..=1 {
            g.request_load(ChunkPos {
                x: center.x + dx,
                z: center.z + dz,
            });
        }
    }
    wait_until("Nether fortress neighbours", || {
        g.results().unwrap();
        (-1..=1).all(|dx| {
            (-1..=1).all(|dz| {
                g.world.contains(ChunkPos {
                    x: center.x + dx,
                    z: center.z + dz,
                })
            })
        })
    });
    assert_eq!(g.world.resident_block(spawner).unwrap().id, 52);
    assert!(
        g.tile_packet(spawner)
            .unwrap()
            .windows(15)
            .any(|p| p == b"\x03\x08\x00EntityId\x2b\x00\x00\x00")
    );
    let player = ConnectionId(7777);
    joined(&mut g, player);
    let p = g.players.get_mut(&player).unwrap();
    p.position = Position {
        x: config.world.spawn[0],
        y: config.world.spawn[1],
        z: config.world.spawn[2],
    };
    // A valid spawner can roll four obstructed positions. Exercise repeated
    // activations rather than requiring a random first activation to succeed.
    for _ in 0..64 {
        if g.dynamics.entities.values().any(|e| e.kind == 43) {
            break;
        }
        g.dynamics
            .legacy
            .spawners
            .iter_mut()
            .find(|s| s.position == spawner)
            .unwrap()
            .delay = 1;
        g.tick += 1;
        g.tick_legacy();
    }
    assert!(
        g.dynamics.entities.values().any(|e| e.kind == 43),
        "real generated spawner did not create a blaze"
    );
    g.dynamics
        .legacy
        .spawners
        .iter_mut()
        .find(|s| s.position == spawner)
        .unwrap()
        .delay = 317;
    g.shutdown().unwrap();
    drop(g);
    let (_side, bridge) = aetheris_network::bridge::bridge();
    let mut g = Game::new(config, bridge, Metrics::new().unwrap()).unwrap();
    wait_until("Nether fortress restart", || {
        g.results().unwrap();
        g.world.contains(center)
    });
    assert_eq!(
        g.dynamics
            .legacy
            .spawners
            .iter()
            .find(|s| s.position == spawner)
            .unwrap()
            .delay,
        317
    );
    assert!(g.dynamics.entities.values().any(|e| e.kind == 43));
    g.shutdown().unwrap();
}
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
