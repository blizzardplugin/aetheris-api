use super::*;
use aetheris_plugin_api::InventoryAction;

fn wait_for_spawn(game: &mut Game, id: ConnectionId) {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        game.tick(game.tick + 1).unwrap();
        game.activate_player(id);
        let player = game
            .players
            .get(&id)
            .expect("jogador desconectou durante a transferência");
        if player.phase == Phase::Spawned {
            return;
        }
        assert!(
            Instant::now() < deadline,
            "transferência não concluiu no mundo {}: inventário pendente={}, chunks pendentes={}",
            game.active_realm,
            player.phase == Phase::LoadingInventory,
            player.pending.len()
        );
        // Pace simulated ticks at 20 Hz so worker I/O gets time without exhausting login ticks.
        std::thread::sleep(Duration::from_millis(50));
    }
}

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
    for tick in 100..500 {
        game.tick(tick).unwrap();
        if game.activate_realm("extra") && game.world.contains(ChunkPos { x: 0, z: 0 }) {
            game.activate_realm("default");
            return;
        }
        std::thread::sleep(Duration::from_millis(2));
    }
    panic!("mundo extra não carregou");
}

#[test]
fn clear_cancelled_in_second_batch_never_partially_commits() {
    let (_dir, mut game, _side) = setup();
    let id = ConnectionId(601);
    joined(&mut game, id);
    game.players.get_mut(&id).unwrap().inventory = [ItemStack {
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
            id: 264,
            count: 2,
            data: 0,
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
    game.world
        .set_block(2, 4, 2, Block { id: 1, data: 0 })
        .unwrap();
    game.save_dirty();
    assert!(!game.persisting);
    assert!(!game.world.dirty().is_empty());
    invoke(&mut game, None, "save-all").unwrap();
    game.administration_tick();
    assert!(game.persisting);
    for tick in 500..600 {
        game.tick(tick).unwrap();
        if game.world.dirty().is_empty() && !game.persisting {
            break;
        }
        std::thread::sleep(Duration::from_millis(2));
    }
    assert!(game.world.dirty().is_empty());
    game.shutdown().unwrap();
}

#[test]
fn save_all_simulation_only_waits_for_its_commit_ack_and_captures_current_time() {
    let (dir, mut game, _side) = setup();
    let id = ConnectionId(605);
    joined(&mut game, id);
    game.tick = 101;
    game.dynamics.time = 12345;
    game.dynamics.dirty = true;
    invoke(&mut game, None, "save-all").unwrap();
    game.administration_tick();
    assert!(game.admin.save_all_pending.contains("default"));
    assert!(game.persisting);
    for _ in 0..100 {
        game.results().unwrap();
        if !game.persisting {
            break;
        }
        std::thread::sleep(Duration::from_millis(2));
    }
    assert!(!game.persisting);
    assert!(!game.admin.save_all_pending.contains("default"));
    game.shutdown().unwrap();
    drop(game);
    let store = aetheris_storage::ChunkStore::open(&dir.path().join("world"), 0).unwrap();
    assert_eq!(store.load_simulation().unwrap().time, 12345);
}
