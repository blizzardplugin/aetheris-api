use super::*;
use aetheris_plugin_api::InventoryAction;
use aetheris_world::Chunk;

fn load_extra(game: &mut Game, dir: &std::path::Path) {
    let path = dir.join("extra.toml");
    let template = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../config/server.toml"
    ))
    .unwrap();
    std::fs::write(
        &path,
        template.replace(
            "\"../data/world\"",
            &toml::Value::String(dir.join("extra-world").to_str().unwrap().into()).to_string(),
        ),
    )
    .unwrap();
    game.config.management.worlds.insert(
        "extra".into(),
        aetheris_core::management::ManagedWorld { config: path },
    );
    game.load_realm("extra").unwrap();
    wait_until("carregamento do mundo extra", || {
        game.tick(game.tick + 1).unwrap();
        game.activate_realm("extra") && game.world.contains(ChunkPos { x: 0, z: 0 })
    });
    game.activate_realm("default");
}

#[test]
fn secondary_world_output_overload_disconnects_its_player_and_preserves_primary_context() {
    let (dir, mut game, _side) = setup();
    load_extra(&mut game, dir.path());
    let primary = ConnectionId(701);
    let secondary = ConnectionId(702);
    joined(&mut game, primary);
    game.activate_realm("extra");
    joined(&mut game, secondary);

    // Hold the transport queue full so the tick cannot drain the saturated output.
    let packet: Arc<[u8]> = Arc::from([0u8]);
    while game
        .side
        .commands
        .try_send(NetworkCommand::Send {
            id: secondary,
            packet: packet.clone(),
        })
        .is_ok()
    {}
    for _ in 0..OUTPUT_MESSAGES {
        assert!(game.queue(secondary, packet.clone()));
    }
    assert!(!game.send_checked(secondary, vec![0]));
    assert!(game.pending_kicks.contains(&secondary));
    // A stale request must not disconnect an unrelated player.
    game.pending_kicks.insert(ConnectionId(u64::MAX));
    game.activate_realm("default");
    // Avoid periodic broadcasts so only the secondary player exhausts its output.
    game.tick(501).unwrap();

    assert_eq!(game.active_realm, "default");
    assert!(game.players.contains_key(&primary));
    assert!(game.pending_kicks.is_empty());
    assert!(game.output.iter().any(|command| {
        matches!(command, NetworkCommand::Disconnect { id, .. } if *id == secondary)
    }));
    game.activate_realm("extra");
    assert!(!game.players.contains_key(&secondary));
    game.shutdown().unwrap();
}

#[test]
fn loading_timeout_applies_to_both_worlds_and_preserves_boundary_and_spawned_players() {
    let (dir, mut game, mut side) = setup();
    load_extra(&mut game, dir.path());
    for (realm, base) in [("default", 710), ("extra", 720)] {
        game.activate_realm(realm);
        for (offset, phase, since) in [
            (0, Phase::LoadingInventory, 299),
            (1, Phase::Streaming, 299),
            (2, Phase::LoadingInventory, 300),
            (3, Phase::Spawned, 0),
        ] {
            let id = ConnectionId(base + offset);
            joined(&mut game, id);
            let player = game.players.get_mut(&id).unwrap();
            player.phase = phase;
            player.since = since;
            player.inventory_requested = true;
        }
    }
    game.tick(700).unwrap();
    assert_eq!(game.active_realm, "default");
    for (realm, base) in [("default", 710), ("extra", 720)] {
        game.activate_realm(realm);
        assert!(!game.players.contains_key(&ConnectionId(base)));
        assert!(!game.players.contains_key(&ConnectionId(base + 1)));
        assert!(game.players[&ConnectionId(base + 2)].phase == Phase::LoadingInventory);
        assert!(game.players[&ConnectionId(base + 3)].phase == Phase::Spawned);
    }
    let expected = game::disconnect(game.locale.get("login_timeout")).unwrap();
    let mut disconnected = BTreeSet::new();
    while let Ok(command) = side.commands.try_recv() {
        if let NetworkCommand::Disconnect { id, packet } = command {
            assert_eq!(&*packet, expected.as_slice());
            disconnected.insert(id);
        }
    }
    assert_eq!(
        disconnected,
        BTreeSet::from([
            ConnectionId(710),
            ConnectionId(711),
            ConnectionId(720),
            ConnectionId(721)
        ])
    );
    game.shutdown().unwrap();
}

#[test]
fn world_metrics_include_secondary_state_and_remove_it_after_unload() {
    let (dir, mut game, _side) = setup();
    load_extra(&mut game, dir.path());
    let primary_chunks = game.world.loaded();
    joined(&mut game, ConnectionId(731));
    game.checkpoint_inventory(ConnectionId(731));
    game.world
        .set_block(2, 4, 2, Block { id: 10, data: 0 })
        .unwrap();
    game.water.changed((2, 4, 2), game.tick);
    let primary_water = game.water.pending();
    game.activate_realm("extra");
    for pos in [ChunkPos { x: 1, z: 0 }, ChunkPos { x: 2, z: 0 }] {
        game.world.insert(Chunk::flat(pos), &[pos]).unwrap();
    }
    let secondary_chunks = game.world.loaded();
    joined(&mut game, ConnectionId(732));
    game.checkpoint_inventory(ConnectionId(732));
    game.world
        .set_block(2, 4, 2, Block { id: 10, data: 0 })
        .unwrap();
    game.water.changed((2, 4, 2), game.tick);
    game.water.changed((8, 4, 8), game.tick);
    let secondary_water = game.water.pending();
    game.tick(game.tick + 1).unwrap();

    for realm in ["default", "extra"] {
        game.activate_realm(realm);
        game.update_world_metrics();
        assert_eq!(game.active_realm, realm);
        assert_eq!(
            game.metrics.loaded_chunks.get(),
            (primary_chunks + secondary_chunks) as i64
        );
        assert_eq!(game.metrics.inventory_pending.get(), 2);
        assert_eq!(
            game.metrics.water_pending.get(),
            (primary_water + secondary_water) as i64
        );
        assert_eq!(game.metrics.players_online.get(), 2);
    }

    game.cleanup(ConnectionId(732));
    game.activate_realm("default");
    wait_until("descarregamento do mundo extra após persistência", || {
        game.tick(game.tick + 1).unwrap();
        let _ = game.unload_realm("extra");
        !game.realm_names().iter().any(|n| n == "extra")
    });
    wait_until("persistência do inventário no mundo principal", || {
        game.tick(game.tick + 1).unwrap();
        game.metrics.inventory_pending.get() == 0
    });
    assert_eq!(game.metrics.loaded_chunks.get(), primary_chunks as i64);
    assert!(game.water.pending() > 0); // the primary lava source remains scheduled
    assert_eq!(
        game.metrics.water_pending.get(),
        game.water.pending() as i64
    );
    assert_eq!(game.metrics.inventory_pending.get(), 0);
    assert_eq!(game.metrics.players_online.get(), 1);
    game.shutdown().unwrap();
}

#[test]
fn clear_cancelled_in_second_batch_never_partially_commits() {
    let (_dir, mut game, _side) = setup();
    let id = ConnectionId(601);
    joined(&mut game, id);
    game.players.get_mut(&id).unwrap().inventory = [ItemStack {
        properties: Default::default(),
        repair_cost: 0,
        name: [0; 32],
        enchantments: [0; 25],
        id: 1,
        count: 64,
        data: 0,
    }; 36];
    let before = game.players[&id].inventory;
    let calls = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let observed = calls.clone();
    game.events
        .inventory
        .register(PluginId(1), 0, false, move |event| {
            assert_eq!(event.action, InventoryAction::Administrative);
            if observed.fetch_add(1, std::sync::atomic::Ordering::SeqCst) == 1 {
                event.cancelled = true;
            }
            Ok(())
        })
        .unwrap();
    assert!(invoke(&mut game, None, "clear TesteBR").is_err());
    assert_eq!(calls.load(std::sync::atomic::Ordering::SeqCst), 2);
    assert_eq!(game.players[&id].inventory, before);
    assert!(!game.inventory_pending());
    game.events.inventory.remove_owner(PluginId(1));
    invoke(&mut game, None, "clear TesteBR").unwrap();
    assert_eq!(game.players[&id].inventory, [ItemStack::default(); 36]);
    assert!(game.inventory_pending());
    game.shutdown().unwrap();
}

#[test]
fn commands_cannot_modify_inventory_before_loading() {
    let (_dir, mut game, _side) = setup();
    let id = ConnectionId(602);
    joined(&mut game, id);
    game.players.get_mut(&id).unwrap().phase = Phase::LoadingInventory;
    let before = game.players[&id].inventory;
    assert!(invoke(&mut game, None, "give TesteBR 1 3").is_err());
    assert!(invoke(&mut game, None, "clear TesteBR").is_err());
    assert!(game.transfer(id, "default").is_err());
    assert_eq!(game.players[&id].inventory, before);
    game.shutdown().unwrap();
}

#[test]
fn cross_world_profiles_are_journaled_in_their_own_world_without_state_leak() {
    let (dir, mut game, _side) = setup();
    let id = ConnectionId(603);
    joined(&mut game, id);
    load_extra(&mut game, dir.path());
    let original = game.players[&id].inventory;
    game.spawn_item(
        ItemStack {
            properties: Default::default(),
            repair_cost: 0,
            id: 264,
            count: 2,
            data: 0,
            name: [0; 32],
            enchantments: [0; 25],
        },
        Position {
            x: 5.5,
            y: 4.0,
            z: 5.5,
        },
    )
    .unwrap();
    game.transfer(id, "extra").unwrap();
    wait_for_spawn(&mut game, id);
    assert_eq!(game.active_realm, "extra");
    assert!(game.players[&id].phase == Phase::Spawned);
    assert!(game.dynamics.entities.is_empty());
    assert!(game.containers.values().all(Vec::is_empty));
    invoke(&mut game, None, "give TesteBR 264 7").unwrap();
    let extra = game.players[&id].inventory;
    game.transfer(id, "default").unwrap();
    wait_for_spawn(&mut game, id);
    assert_eq!(game.active_realm, "default");
    assert_eq!(game.players[&id].inventory, original);
    game.shutdown().unwrap();
    drop(game);
    let mut key = [0; 17];
    key[1..].copy_from_slice(
        uuid::Uuid::parse_str("00112233-4455-4677-8899-aabbccddeeff")
            .unwrap()
            .as_bytes(),
    );
    let store = aetheris_storage::ChunkStore::open(&dir.path().join("extra-world"), 0).unwrap();
    assert_eq!(
        store
            .load_inventory(key)
            .unwrap()
            .unwrap()
            .slots
            .map(inventory::item),
        extra
    );
}

#[test]
fn water_steps_in_extra_world_without_leaking_into_primary() {
    let (dir, mut game, _side) = setup();
    load_extra(&mut game, dir.path());
    game.activate_realm("extra");
    game.world
        .set_block(2, 4, 2, Block { id: 8, data: 0 })
        .unwrap();
    game.water.changed((2, 4, 2), 500);
    for tick in 500..530 {
        game.tick(tick).unwrap();
    }
    assert_eq!(game.world.block(3, 4, 2).unwrap().id, 0); // tick restores primary context
    game.activate_realm("extra");
    assert_eq!(game.world.block(3, 4, 2).unwrap().id, 8);
    game.shutdown().unwrap();
}

#[test]
fn difficulty_and_time_commands_control_the_survival_simulator() {
    let (_dir, mut game, _side) = setup();
    let id = ConnectionId(604);
    joined(&mut game, id);
    game.players.get_mut(&id).unwrap().survival = true;
    game.tick = 100;
    invoke(&mut game, None, "difficulty peaceful").unwrap();
    game.hurt(id, 6, DamageCause::MobAttack { attacker: 1 << 63 });
    assert_eq!(game.players[&id].vitals.health, 20);
    invoke(&mut game, None, "difficulty hard").unwrap();
    game.hurt(id, 6, DamageCause::MobAttack { attacker: 1 << 63 });
    assert_eq!(game.players[&id].vitals.health, 11);
    invoke(&mut game, None, "time stop").unwrap();
    invoke(&mut game, None, "time set night").unwrap();
    game.tick_entities();
    assert_eq!(game.dynamics.time, 14000);
    invoke(&mut game, None, "time start").unwrap();
    game.tick_entities();
    assert_eq!(game.dynamics.time, 14001);
    game.shutdown().unwrap();
}

#[test]
fn save_off_pauses_standalone_autosave_but_save_all_forces_the_complete_batch() {
    let (_dir, mut game, _side) = setup();
    invoke(&mut game, None, "save-off").unwrap();
    // save-off não cancela um journal que o boot já enviou ao worker.
    wait_until(
        "confirmação do salvamento inicial antes de testar save-off",
        || {
            game.results().unwrap();
            !game.persisting
        },
    );
    game.world
        .set_block(2, 4, 2, Block { id: 1, data: 0 })
        .unwrap();
    game.save_dirty();
    assert!(!game.persisting);
    assert!(!game.world.dirty().is_empty());
    invoke(&mut game, None, "save-all").unwrap();
    game.administration_tick();
    assert!(game.persisting);
    wait_until("save-all após save-off", || {
        game.tick(game.tick + 1).unwrap();
        game.world.dirty().is_empty() && !game.persisting
    });
    assert!(game.world.dirty().is_empty());
    game.shutdown().unwrap();
}

#[test]
fn save_all_simulation_only_waits_for_its_commit_ack_and_captures_current_time() {
    let (dir, mut game, _side) = setup();
    let id = ConnectionId(605);
    joined(&mut game, id);
    // Isolate the requested save from an already in-flight startup journal.
    wait_until("confirmação do journal inicial antes de save-all", || {
        game.results().unwrap();
        !game.persisting
    });
    game.tick = 101;
    game.dynamics.time = 12345;
    game.dynamics.dirty = true;
    invoke(&mut game, None, "save-all").unwrap();
    game.administration_tick();
    assert!(game.admin.save_all_pending.contains("default"));
    assert!(game.persisting);
    wait_until("confirmação do journal de simulação", || {
        game.results().unwrap();
        // Startup may still have a commit in flight. Progress the queued save-all
        // as the real tick does, and wait for its own acknowledgement.
        game.administration_tick();
        !game.persisting && !game.admin.save_all_pending.contains("default")
    });
    assert!(!game.persisting);
    assert!(!game.admin.save_all_pending.contains("default"));
    game.shutdown().unwrap();
    drop(game);
    let store = aetheris_storage::ChunkStore::open(&dir.path().join("world"), 0).unwrap();
    assert_eq!(store.load_simulation().unwrap().time, 12345);
}

#[test]
fn secondary_realms_process_map_requests_in_their_own_tick_context() {
    let (dir, mut game, _side) = setup();
    load_extra(&mut game, dir.path());
    game.activate_realm("extra");
    let id = ConnectionId(1912);
    joined(&mut game, id);
    let player = game.players.get_mut(&id).unwrap();
    player.inventory = [Default::default(); 36];
    player.inventory[0] = ItemStack {
        id: 395,
        count: 1,
        ..Default::default()
    };
    player.hotbar[0] = Some(0);
    player.selected = 0;
    let map = game.create_map(id).unwrap();
    game.output.clear();
    assert_eq!(game.dynamics.map_requests[&id].front(), Some(&(map, 0)));
    game.activate_realm("default");
    game.tick = 101;
    game.finish_other_realms().unwrap();
    assert_eq!(game.active_realm, "default");
    assert!(game.output.iter().any(
        |c| matches!(c,NetworkCommand::Send{id:target,packet}if *target==id && packet[0]==0x3b)
    ));
    game.activate_realm("extra");
    assert!(
        game.dynamics.map_requests[&id]
            .front()
            .is_some_and(|(m, row)| *m == map && *row > 0)
    );
    game.activate_realm("default");
    game.shutdown().unwrap();
}
