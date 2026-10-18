use super::*;
use crate::tests::{joined, setup};
fn pair(g: &mut Game, dir: &std::path::Path) {
    let template = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../config/server.toml"
    ))
    .unwrap();
    let child = template.replace("../data/world", "nether-world").replace(
        "[world]",
        "[world]\ndimension = \"nether\"\nportal_target = \"default\"",
    );
    let path = dir.join("nether.toml");
    std::fs::write(&path, child).unwrap();
    g.config.management.worlds.insert(
        "nether".into(),
        aetheris_core::management::ManagedWorld { config: path },
    );
    g.config.world.portal_target = Some("nether".into());
    g.load_realm("nether").unwrap();
    let end = Instant::now() + Duration::from_secs(10);
    while !g.realm_names().iter().any(|n| n == "nether") {
        g.poll_realm_jobs();
        assert!(Instant::now() < end);
        std::thread::sleep(Duration::from_millis(2));
    }
    g.activate_realm("nether");
    while !g.world.contains(ChunkPos { x: 0, z: 0 }) {
        g.results().unwrap();
        assert!(Instant::now() < end);
        std::thread::sleep(Duration::from_millis(2));
    }
    g.activate_realm("default");
}
fn frame(g: &mut Game, f: Frame) {
    for p in f.border() {
        let pos = ChunkPos::from_block(p[0], p[2]);
        if !g.world.contains(pos) {
            g.world
                .insert(aetheris_world::Chunk::flat(pos), &[])
                .unwrap();
        }
        g.world
            .set_block(p[0], p[1] as u8, p[2], Block { id: 49, data: 0 })
            .unwrap();
    }
    assert!(
        g.portal_commit(
            None,
            f.interior()
                .map(|p| (
                    p,
                    Block {
                        id: 90,
                        data: f.axis
                    }
                ))
                .collect(),
            None
        )
    );
}
fn drain(side: &mut aetheris_network::bridge::NetworkSide) {
    while side.commands.try_recv().is_ok() {}
}
fn settle(
    g: &mut Game,
    side: &mut aetheris_network::bridge::NetworkSide,
    id: ConnectionId,
    target: &str,
) {
    let end = Instant::now() + Duration::from_secs(20);
    loop {
        g.tick(g.tick + 1).unwrap();
        drain(side);
        g.activate_player(id);
        if g.active_realm == target && g.players[&id].phase == Phase::Spawned {
            break;
        }
        assert!(
            Instant::now() < end,
            "viagem não completou: realm={}, job={}, attempts={}, phase={}",
            g.active_realm,
            g.portal_job.is_some(),
            g.portal_attempts.len(),
            g.players.get(&id).map_or(99, |p| p.phase as u8)
        );
        std::thread::sleep(Duration::from_millis(2));
    }
}
#[test]
fn native_portal_ignition_veto_extinguishing_and_frame_break_are_atomic() {
    let (_d, mut g, _side) = setup();
    let f = Frame {
        base: [5, 4, 5],
        axis: 0,
        size: [2, 3],
    };
    for p in f.border() {
        g.world
            .set_block(p[0], p[1] as u8, p[2], Block { id: 49, data: 0 })
            .unwrap();
    }
    g.world
        .set_block(5, 4, 5, Block { id: 51, data: 0 })
        .unwrap();
    g.events
        .agriculture
        .register(aetheris_plugin_api::PluginId(900), 0, false, |e| {
            if e.cause == BlockUpdateCause::Portal {
                e.cancelled = true;
            }
            Ok(())
        })
        .unwrap();
    g.tick_portals();
    assert_eq!(g.world.resident_block(f.base).unwrap().id, 51);
    g.events
        .agriculture
        .remove_owner(aetheris_plugin_api::PluginId(900));
    for _ in 0..3 {
        g.tick_portals();
    }
    assert!(
        f.interior()
            .all(|p| g.world.resident_block(p).unwrap().id == 90)
    );
    let p = f.cell(-1, 1);
    g.world
        .set_block(p[0], p[1] as u8, p[2], Block::default())
        .unwrap();
    for _ in 0..4 {
        g.tick_portals();
    }
    assert!(
        f.interior()
            .all(|p| g.world.resident_block(p).unwrap().id == 0)
    );
    g.shutdown().unwrap();
}
#[test]
fn warmup_coordinates_cooldown_and_cancelled_travel_do_not_move_inventory() {
    let (d, mut g, mut side) = setup();
    pair(&mut g, d.path());
    let id = ConnectionId(301);
    joined(&mut g, id);
    let f = Frame {
        base: [5, 4, 5],
        axis: 0,
        size: [2, 3],
    };
    frame(&mut g, f);
    let p = g.players.get_mut(&id).unwrap();
    p.position = Position {
        x: 5.5,
        y: 4.0,
        z: 5.5,
    };
    p.survival = true;
    p.inventory = [ItemStack::default(); 36];
    p.inventory[0] = ItemStack {
        id: 264,
        count: 7,
        ..Default::default()
    };
    for _ in 0..79 {
        g.tick_portals();
    }
    assert!(!g.portal_attempts.contains_key(&id));
    g.tick_portals();
    assert_eq!(g.portal_attempts[&id].at, [5.5 / 8.0, 4.0, 5.5 / 8.0]);
    g.events
        .dimension_travel
        .register(aetheris_plugin_api::PluginId(901), 0, false, |e| {
            e.cancelled = true;
            Ok(())
        })
        .unwrap();
    let end = Instant::now() + Duration::from_secs(10);
    loop {
        g.tick(g.tick + 1).unwrap();
        drain(&mut side);
        g.activate_player(id);
        if g.players[&id].portal_cooldown > 0 {
            break;
        }
        assert!(Instant::now() < end);
        std::thread::sleep(Duration::from_millis(2));
    }
    assert_eq!(g.active_realm, "default");
    assert_eq!(g.players[&id].inventory[0].count, 7);
    assert!(g.portal_job.is_none());
    let p = g.players.get_mut(&id).unwrap();
    p.portal_cooldown = 1;
    p.portal_ticks = 80;
    g.tick_portals();
    assert_eq!(g.players[&id].portal_cooldown, 300);
    g.shutdown().unwrap();
}
#[test]
fn roundtrip_carries_inventory_experience_effects_and_relogin_routes_to_custody() {
    let (d, mut g, mut side) = setup();
    pair(&mut g, d.path());
    let id = ConnectionId(302);
    joined(&mut g, id);
    let f = Frame {
        base: [5, 4, 5],
        axis: 0,
        size: [2, 3],
    };
    frame(&mut g, f);
    let p = g.players.get_mut(&id).unwrap();
    p.position = Position {
        x: 5.5,
        y: 4.0,
        z: 5.5,
    };
    p.inventory = [ItemStack::default(); 36];
    p.inventory[0] = ItemStack {
        id: 264,
        count: 7,
        ..Default::default()
    };
    p.experience = 123;
    p.effects = vec![aetheris_storage::StoredEffect {
        id: 1,
        amplifier: 1,
        ticks: 6000,
    }];
    let key = inventory::key(p.identity.as_ref().unwrap());
    settle(&mut g, &mut side, id, "nether");
    assert_eq!(g.players[&id].inventory[0].count, 7);
    assert_eq!(g.players[&id].experience, 123);
    assert!(!g.players[&id].effects.is_empty());
    // Disconnect and reconnect at default using the real asynchronous inventory loader.
    g.cleanup(id);
    g.activate_realm("default");
    joined(&mut g, id);
    let p = g.players.get_mut(&id).unwrap();
    p.phase = Phase::LoadingInventory;
    p.inventory_requested = false;
    g.inventory_requests();
    settle(&mut g, &mut side, id, "nether");
    assert_eq!(g.players[&id].inventory[0].count, 7);
    let p = g.players.get_mut(&id).unwrap();
    p.portal_cooldown = 0;
    p.portal_ticks = 0;
    settle(&mut g, &mut side, id, "default");
    assert_eq!(g.players[&id].inventory[0].count, 7);
    assert_eq!(g.players[&id].experience, 123);
    g.shutdown().unwrap();
    drop(g);
    let source = ChunkStore::open_existing(&d.path().join("world")).unwrap();
    let target = ChunkStore::open_existing(&d.path().join("nether-world")).unwrap();
    assert_eq!(
        source.load_inventory(key).unwrap().unwrap().slots[0].count,
        7
    );
    assert!(
        target
            .load_inventory(key)
            .unwrap()
            .unwrap()
            .slots
            .iter()
            .all(|i| i.id == 0)
    );
    assert!(source.traveler(key).unwrap().is_none());
    assert_eq!(target.traveler(key).unwrap().unwrap().world, "default");
}
#[test]
fn nether_weather_and_water_bucket_do_not_create_rain_or_delete_replaceable_blocks() {
    let (d, mut g, _side) = setup();
    pair(&mut g, d.path());
    g.activate_realm("nether");
    let id = ConnectionId(303);
    joined(&mut g, id);
    assert!(
        g.set_weather(aetheris_plugin_api::weather::WeatherKind::Rain, 100)
            .is_err()
    );
    g.tick_weather();
    assert_eq!(g.weather_snapshot().kind, 0);
    g.world
        .set_block(2, 4, 0, Block { id: 31, data: 1 })
        .unwrap();
    let p = g.players.get_mut(&id).unwrap();
    p.survival = true;
    p.inventory = [ItemStack::default(); 36];
    p.inventory[0] = ItemStack {
        id: 325,
        count: 1,
        data: 8,
        ..Default::default()
    };
    let held = g.players[&id].held_item();
    g.water_bucket(
        id,
        game::BlockUse {
            hit: [0.5; 3],
            x: 2,
            y: 4,
            z: 0,
            face: 1,
            item: held,
            slot: 0,
        },
        held,
    );
    assert_eq!(
        g.world.resident_block([2, 4, 0]),
        Some(Block { id: 31, data: 1 })
    );
    assert_eq!(g.players[&id].inventory[0].data, 0);
    g.shutdown().unwrap();
}
#[test]
fn items_and_empty_vehicle_cargo_move_once_and_keep_cooldown_after_restart() {
    let (d, mut g, mut side) = setup();
    pair(&mut g, d.path());
    let f = Frame {
        base: [5, 4, 5],
        axis: 0,
        size: [2, 3],
    };
    frame(&mut g, f);
    let eid = g
        .spawn_item(
            ItemStack {
                id: 264,
                count: 9,
                ..Default::default()
            },
            Position {
                x: 5.5,
                y: 4.0,
                z: 5.5,
            },
        )
        .unwrap();
    let end = Instant::now() + Duration::from_secs(20);
    loop {
        g.tick(g.tick + 1).unwrap();
        drain(&mut side);
        g.activate_realm("nether");
        if g.dynamics.entities.values().any(|e| e.item.id == 264) {
            break;
        }
        assert!(Instant::now() < end, "item não atravessou portal");
        std::thread::sleep(Duration::from_millis(2));
    }
    assert_eq!(
        g.dynamics
            .entities
            .values()
            .filter(|e| e.item.id == 264)
            .count(),
        1
    );
    assert_eq!(
        g.dynamics
            .entities
            .values()
            .find(|e| e.item.id == 264)
            .unwrap()
            .item
            .count,
        9
    );
    g.activate_realm("default");
    assert!(!g.dynamics.entities.contains_key(&eid));
    let cart = g
        .new_entity(98, [6.0, 4.0, 5.5], [0.0; 3], ItemStack::default(), 0)
        .unwrap();
    g.dynamics
        .entities
        .get_mut(&cart)
        .unwrap()
        .vehicle
        .as_mut()
        .unwrap()
        .items[0] = aetheris_storage::StoredItem {
        id: 266,
        count: 12,
        ..Default::default()
    };
    g.dynamics.dirty = true;
    let end = Instant::now() + Duration::from_secs(20);
    loop {
        g.tick(g.tick + 1).unwrap();
        drain(&mut side);
        g.activate_realm("nether");
        if g.dynamics.entities.values().any(|e| e.kind == 98) {
            break;
        }
        assert!(Instant::now() < end, "carrinho não atravessou portal");
        std::thread::sleep(Duration::from_millis(2));
    }
    let e = g.dynamics.entities.values().find(|e| e.kind == 98).unwrap();
    assert_eq!(e.vehicle.as_ref().unwrap().items[0].count, 12);
    assert!(e.portal_cooldown > 0);
    g.shutdown().unwrap();
    drop(g);
    let root = ChunkStore::open_existing(&d.path().join("world")).unwrap();
    let target = ChunkStore::open_existing(&d.path().join("nether-world")).unwrap();
    assert!(
        !root
            .load_simulation()
            .unwrap()
            .entities
            .iter()
            .any(|e| e.kind == 98 || e.item.id == 264)
    );
    let state = target.load_simulation().unwrap();
    assert_eq!(
        state
            .entities
            .iter()
            .filter(|e| e.kind == 98 || e.item.id == 264)
            .count(),
        2,
        "{:?}",
        state
            .entities
            .iter()
            .map(|e| (e.id, e.kind, e.item.id, e.age, e.portal_cooldown))
            .collect::<Vec<_>>()
    );
    assert!(state.entities.iter().all(|e| e.portal_cooldown > 0));
}
#[test]
fn death_in_linked_nether_respawns_in_overworld_without_reviving_source_custody() {
    let (d, mut g, mut side) = setup();
    pair(&mut g, d.path());
    let id = ConnectionId(304);
    joined(&mut g, id);
    let f = Frame {
        base: [5, 4, 5],
        axis: 0,
        size: [2, 3],
    };
    frame(&mut g, f);
    g.players.get_mut(&id).unwrap().position = Position {
        x: 5.5,
        y: 4.0,
        z: 5.5,
    };
    settle(&mut g, &mut side, id, "nether");
    let p = g.players.get_mut(&id).unwrap();
    p.survival = true;
    p.vitals.health = 0;
    g.respawn_player(id);
    settle(&mut g, &mut side, id, "default");
    assert_eq!(g.players[&id].vitals.health, 20);
    assert_eq!(g.players[&id].position.y, 4.0);
    g.shutdown().unwrap();
}
#[test]
fn largest_portal_veto_in_last_batch_never_commits_an_earlier_batch() {
    let (_d, mut g, _side) = setup();
    let f = Frame {
        base: [5, 4, 5],
        axis: 0,
        size: [21, 21],
    };
    for p in f.border() {
        let pos = ChunkPos::from_block(p[0], p[2]);
        if !g.world.contains(pos) {
            g.world
                .insert(aetheris_world::Chunk::flat(pos), &[])
                .unwrap();
        }
        g.world
            .set_block(p[0], p[1] as u8, p[2], Block { id: 49, data: 0 })
            .unwrap();
    }
    let count = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let c = count.clone();
    g.events
        .agriculture
        .register(aetheris_plugin_api::PluginId(902), 0, false, move |e| {
            if c.fetch_add(1, std::sync::atomic::Ordering::SeqCst) == 3 {
                e.cancelled = true;
            }
            Ok(())
        })
        .unwrap();
    assert!(
        !g.portal_commit(
            None,
            f.interior()
                .map(|p| (p, Block { id: 90, data: 0 }))
                .collect(),
            None
        )
    );
    assert_eq!(count.load(std::sync::atomic::Ordering::SeqCst), 4);
    assert!(
        f.interior()
            .all(|p| g.world.resident_block(p).unwrap().id == 0)
    );
    g.shutdown().unwrap();
}
#[test]
fn nether_bed_blast_has_strength_five_veto_and_no_bed_drop() {
    let (d, mut g, _side) = setup();
    pair(&mut g, d.path());
    g.activate_realm("nether");
    for x in -1..=1 {
        for z in -1..=1 {
            let p = ChunkPos { x, z };
            if !g.world.contains(p) {
                g.world.insert(aetheris_world::Chunk::flat(p), &[]).unwrap();
            }
        }
    }
    g.world
        .set_block(8, 4, 8, Block { id: 26, data: 0 })
        .unwrap();
    g.world
        .set_block(8, 4, 9, Block { id: 26, data: 8 })
        .unwrap();
    g.events
        .explosion
        .register(aetheris_plugin_api::PluginId(903), 0, false, |e| {
            assert_eq!(e.strength, 5.0);
            e.cancelled = true;
            Ok(())
        })
        .unwrap();
    assert!(!g.rs_bed_explode([8, 4, 8]));
    assert_eq!(g.world.resident_block([8, 4, 8]).unwrap().id, 26);
    g.events
        .explosion
        .remove_owner(aetheris_plugin_api::PluginId(903));
    assert!(g.rs_bed_explode([8, 4, 8]));
    assert_ne!(g.world.resident_block([8, 4, 8]).unwrap().id, 26);
    assert_ne!(g.world.resident_block([8, 4, 9]).unwrap().id, 26);
    assert!(
        !g.dynamics
            .entities
            .values()
            .any(|e| e.kind == 0 && e.item.id == 355)
    );
    g.shutdown().unwrap();
}
#[test]
fn failed_transit_never_checkpoints_stale_memory_over_its_recovery_intent() {
    let (d, mut g, _side) = setup();
    let root = d.path().join("world");
    g.world
        .set_block(2, 4, 2, Block { id: 4, data: 0 })
        .unwrap();
    let bytes = b"failed transfer intent preserved";
    std::fs::write(root.join("pending.aetr"), bytes).unwrap();
    let job = TransitJob {
        respawn: false,
        entity: None,
        id: ConnectionId(1),
        source: "default".into(),
        destination: "nether".into(),
        target: Position {
            x: 0.5,
            y: 4.0,
            z: 0.5,
        },
        survival: false,
        rotation: [0.0; 3],
        impulse: [0.0; 3],
        runner: Some(std::thread::spawn(|| Err("fault after prepare".into()))),
        source_state: None,
        destination_state: None,
    };
    assert!(g.finish_portal_transit(job).is_err());
    assert!(g.portal_failed);
    assert!(g.shutdown().is_err());
    drop(g);
    let store = ChunkStore::open_existing(&root).unwrap();
    assert_eq!(
        store
            .load(ChunkPos { x: 0, z: 0 })
            .unwrap()
            .unwrap()
            .block(2, 4, 2)
            .unwrap()
            .id,
        0
    );
    assert_eq!(std::fs::read(root.join("pending.aetr")).unwrap(), bytes);
    assert!(store.check_integrity().is_err());
}

#[test]
fn edge_contact_rotates_between_axes_before_the_player_center_enters_the_plane() {
    let (_d, mut g, _side) = setup();
    let id = ConnectionId(310);
    joined(&mut g, id);
    let origin = Frame {
        base: [5, 4, 5],
        axis: 1,
        size: [2, 3],
    };
    frame(&mut g, origin);
    let p = g.players.get_mut(&id).unwrap();
    p.position = Position {
        x: 4.8,
        y: 4.0,
        z: 5.5,
    };
    p.rotation = [0.0; 3];
    p.impulse = [1.0, 2.0, 3.0];
    assert!(g.in_portal(&g.players[&id]));
    assert_eq!(
        g.portal_contact_frame([4.8, 4.0, 5.5], 0.6, 1.8),
        Some(origin)
    );
    let destination = search::Landing {
        frame: Frame {
            base: [8, 4, 8],
            axis: 0,
            size: [2, 3],
        },
        create: false,
        platform: false,
    };
    let (position, rotation, impulse) = g.portal_destination(id, destination);
    assert!((position.x - 8.5).abs() < 0.001);
    assert_eq!(rotation, [90.0, 90.0, 0.0]);
    assert_eq!(impulse, [-3.0, 2.0, 1.0]);
    g.shutdown().unwrap();
}
