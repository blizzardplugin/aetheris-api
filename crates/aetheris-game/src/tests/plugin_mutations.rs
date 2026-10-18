//! Escritas passam pela VM real e depois pelo proprietário autoritativo.
use super::*;
use aetheris_plugin_api::mutations::Mutation;
fn manager(game: &Game, ops: &[Mutation], trap: bool) -> PluginManager {
    let mut manifest: aetheris_plugin_api::Manifest =
        toml::from_str(include_str!("../../../../plugins/hello-world/plugin.toml")).unwrap();
    manifest.permissions.commands = true;
    manifest.permissions.players_write = true;
    manifest.permissions.world_write = true;
    manifest.permissions.inventory_write = true;
    manifest.permissions.entities_write = true;
    let mut data = String::new();
    let mut calls = String::new();
    let mut offset = 64;
    for m in ops {
        let mut b = vec![m.code];
        b.extend(m.world.to_le_bytes());
        b.extend(m.target.to_le_bytes());
        b.extend(&m.data);
        let hex = b.iter().map(|b| format!("\\{b:02x}")).collect::<String>();
        data.push_str(&format!("(data(i32.const {offset})\"{hex}\")"));
        calls.push_str(&format!(
            "i32.const {offset} i32.const {} call $write i32.const 0 i32.ne if unreachable end ",
            b.len()
        ));
        offset += b.len();
    }
    let source = format!(
        r#"(module(import "aetheris" "register_command"(func $reg(param i32 i32)(result i32)))(import "aetheris" "mutation_write"(func $write(param i32 i32)(result i32)))(memory(export "memory")1)(data(i32.const 0)"escrever"){data}(func(export "on_load"))(func(export "on_enable")i32.const 0 i32.const 8 call $reg drop)(func(export "on_disable"))(func(export "on_unload"))(func(export "on_error"){calls})(func(export "on_command")(param i32){calls}{}))"#,
        if trap { "unreachable" } else { "" }
    );
    let mut manager = PluginManager::new().unwrap();
    manager.install(manifest, source.as_bytes()).unwrap();
    let _ = game;
    manager
}
fn call(game: &mut Game) -> Result<bool, aetheris_plugin_wasm::PluginError> {
    let s = game.plugin_snapshot(PlayerHandle::new(1).unwrap()).unwrap();
    game.plugins.as_mut().unwrap().command_with_snapshot(
        "escrever",
        PlayerHandle::new(1),
        &[],
        Some(&s),
    )
}
fn operation(game: &Game, code: u8, data: Vec<u8>) -> Mutation {
    Mutation {
        code,
        world: game.active_world_handle().0.get(),
        target: 1,
        data,
    }
}
#[test]
fn confirmed_wasm_writes_apply_only_after_return_and_traps_discard_them() {
    let (_d, mut g, _side) = setup();
    let op = operation(&g, 2, vec![7]);
    let manager = manager(&g, std::slice::from_ref(&op), false);
    g.install_plugins(manager).unwrap();
    joined(&mut g, ConnectionId(1));
    assert!(call(&mut g).unwrap());
    assert_eq!(g.players[&ConnectionId(1)].vitals.food, 20);
    assert!(g.flush_plugin_mutations().is_empty());
    assert_eq!(g.players[&ConnectionId(1)].vitals.food, 7);
    g.plugins = Some(manager_for(&g, &[operation(&g, 2, vec![3])], true));
    assert!(call(&mut g).is_err());
    assert!(g.flush_plugin_mutations().is_empty());
    assert_eq!(g.players[&ConnectionId(1)].vitals.food, 7);
}
fn manager_for(game: &Game, ops: &[Mutation], trap: bool) -> PluginManager {
    manager(game, ops, trap)
}
fn slots(game: &Game) -> Mutation {
    let empty = aetheris_plugin_api::ItemSnapshot::default().snapshot_bytes();
    let diamond = aetheris_plugin_api::ItemSnapshot {
        id: 264,
        count: 2,
        ..Default::default()
    }
    .snapshot_bytes();
    let mut data = vec![2];
    for slot in 0..2 {
        data.extend([0, slot]);
        data.extend(&empty);
        data.extend(&diamond);
    }
    operation(game, 12, data)
}
#[test]
fn inventory_compare_and_set_is_indivisible_and_veto_precedes_all_slots() {
    let (_d, mut g, _side) = setup();
    g.install_plugins(manager(&g, &[slots(&g)], false)).unwrap();
    joined(&mut g, ConnectionId(1));
    g.players.get_mut(&ConnectionId(1)).unwrap().inventory = [Default::default(); 36];
    let snapshot = g.plugin_snapshot(PlayerHandle::new(1).unwrap()).unwrap();
    assert!(
        slots(&g).authorized(
            &aetheris_plugin_api::Capabilities {
                inventory_write: true,
                ..Default::default()
            },
            Some(&snapshot),
            None
        ),
        "slots={:?}",
        snapshot
            .access
            .inventory
            .iter()
            .take(2)
            .map(|s| &s.item[..5])
            .collect::<Vec<_>>()
    );
    assert!(call(&mut g).unwrap());
    g.players.get_mut(&ConnectionId(1)).unwrap().inventory[1] = ItemStack {
        id: 1,
        count: 1,
        ..Default::default()
    };
    assert_eq!(g.flush_plugin_mutations().len(), 1);
    assert_eq!(
        g.players[&ConnectionId(1)].inventory[0],
        ItemStack::default()
    );
    g.players.get_mut(&ConnectionId(1)).unwrap().inventory[1] = ItemStack::default();
    g.events
        .inventory
        .register(aetheris_plugin_api::PluginId(99), 0, false, |e| {
            e.cancelled = true;
            Ok(())
        })
        .unwrap();
    assert!(call(&mut g).unwrap());
    assert_eq!(g.flush_plugin_mutations().len(), 1);
    assert_eq!(
        g.players[&ConnectionId(1)].inventory[0],
        ItemStack::default()
    );
    g.events
        .inventory
        .remove_owner(aetheris_plugin_api::PluginId(99));
    assert!(call(&mut g).unwrap());
    assert!(g.flush_plugin_mutations().is_empty());
    assert_eq!(g.players[&ConnectionId(1)].inventory[0].id, 264);
    assert_eq!(g.players[&ConnectionId(1)].inventory[1].count, 2);
}
#[test]
fn removed_player_does_not_receive_pending_writes() {
    let (_d, mut g, _side) = setup();
    g.install_plugins(manager(&g, &[operation(&g, 2, vec![1])], false))
        .unwrap();
    joined(&mut g, ConnectionId(1));
    call(&mut g).unwrap();
    g.players.remove(&ConnectionId(1));
    assert_eq!(g.flush_plugin_mutations().len(), 1);
}
#[test]
fn reload_failure_keeps_previous_commands_instance_and_configuration() {
    let (d, mut g, _side) = setup();
    g.install_plugins(manager(&g, &[], false)).unwrap();
    joined(&mut g, ConnectionId(1));
    let mut config = g.config.clone();
    let manifest = d.path().join("bad.toml");
    let module = d.path().join("bad.wasm");
    std::fs::write(
        &manifest,
        include_str!("../../../../plugins/hello-world/plugin.toml"),
    )
    .unwrap();
    std::fs::write(&module, b"not wasm").unwrap();
    config.plugins = vec![aetheris_core::config::PluginConfig { manifest, module }];
    config.lua_plugins.clear();
    assert!(g.reload_plugins(&config).is_err());
    assert_eq!(g.plugins.as_ref().unwrap().active_count(), 1);
    assert!(g.admin.registry.resolve("escrever").is_some());
    assert!(call(&mut g).unwrap());
    config.plugins.clear();
    g.reload_plugins(&config).unwrap();
    assert_eq!(g.plugins.as_ref().unwrap().active_count(), 0);
    assert!(g.admin.registry.resolve("escrever").is_none());
    assert!(g.admin.registry.resolve("help").is_some());
    assert!(g.players.contains_key(&ConnectionId(1)));
}

#[test]
fn player_entity_and_world_writes_use_existing_simulation_paths() {
    let (_d, mut g, _side) = setup();
    joined(&mut g, ConnectionId(1));
    let entity = g
        .spawn_mob(
            10,
            Position {
                x: 4.,
                y: 4.,
                z: 4.,
            },
        )
        .unwrap();
    let world = g.active_world_handle().0.get();
    let mut ops = vec![
        operation(&g, 1, vec![15]),
        operation(&g, 2, vec![12]),
        operation(&g, 3, vec![0]),
        operation(&g, 6, vec![1, 0, 200, 0, 0, 0]),
        operation(&g, 16, b"mensagem SDK".to_vec()),
    ];
    ops.extend([
        Mutation {
            code: 8,
            world,
            target: entity,
            data: vec![3],
        },
        Mutation {
            code: 9,
            world,
            target: entity,
            data: [0.1f32, 0., 0.]
                .into_iter()
                .flat_map(f32::to_le_bytes)
                .collect(),
        },
        Mutation {
            code: 10,
            world,
            target: entity,
            data: [6f32, 4., 6.]
                .into_iter()
                .flat_map(f32::to_le_bytes)
                .collect(),
        },
        Mutation {
            code: 19,
            world,
            target: entity,
            data: vec![1, 0, 200, 0, 0, 0],
        },
        Mutation {
            code: 14,
            world,
            target: 0,
            data: 12000u32.to_le_bytes().to_vec(),
        },
        Mutation {
            code: 15,
            world,
            target: 0,
            data: vec![0, 100, 0, 0, 0],
        },
    ]);
    g.plugins = Some(manager(&g, &ops, false));
    assert!(call(&mut g).unwrap());
    assert!(g.flush_plugin_mutations().is_empty());
    assert_eq!(g.players[&ConnectionId(1)].vitals.health, 15);
    assert_eq!(g.players[&ConnectionId(1)].vitals.food, 12);
    assert!(g.players[&ConnectionId(1)].survival);
    assert!(
        g.players[&ConnectionId(1)]
            .effects
            .iter()
            .any(|e| e.id == 1)
    );
    assert_eq!(g.dynamics.entities[&entity].position, [6., 4., 6.]);
    assert_eq!(g.dynamics.entities[&entity].health, 3);
    assert_eq!(g.dynamics.time, 12000);
    assert_eq!(g.weather_snapshot().remaining_ticks, 100);
    g.events
        .damage
        .register(aetheris_plugin_api::PluginId(90), 0, false, |e| {
            e.cancelled = true;
            Ok(())
        })
        .unwrap();
    g.plugins = Some(manager(&g, &[operation(&g, 1, vec![1])], false));
    call(&mut g).unwrap();
    assert_eq!(g.flush_plugin_mutations().len(), 1);
    assert_eq!(g.players[&ConnectionId(1)].vitals.health, 15);
    g.events
        .damage
        .remove_owner(aetheris_plugin_api::PluginId(90));
    g.plugins = Some(manager(
        &g,
        &[
            operation(&g, 1, 14.25f32.to_le_bytes().to_vec()),
            Mutation {
                code: 8,
                world,
                target: entity,
                data: 2.125f32.to_le_bytes().to_vec(),
            },
        ],
        false,
    ));
    call(&mut g).unwrap();
    assert!(g.flush_plugin_mutations().is_empty());
    assert_eq!(g.players[&ConnectionId(1)].vitals.precise_health(), 14.25);
    assert_eq!(g.dynamics.entities[&entity].precise_health(), 2.125);
    // Bloco CAS na janela: recusa de estado antigo e depois alteração real com luz/física.
    let pos = [1, 3, 1];
    let old = g.world.resident_block(pos).unwrap();
    let mut data: Vec<_> = pos.into_iter().flat_map(i32::to_le_bytes).collect();
    data.extend([old.id, old.data, 5, 0]);
    let m = Mutation {
        code: 13,
        world,
        target: 0,
        data,
    };
    g.plugins = Some(manager(&g, std::slice::from_ref(&m), false));
    call(&mut g).unwrap();
    assert!(g.flush_plugin_mutations().is_empty());
    assert_eq!(g.world.resident_block(pos).unwrap().id, 5);
    // Limpa efeitos e entidade pela mesma fila, sem fabricar drops.
    g.plugins = Some(manager(
        &g,
        &[
            operation(&g, 7, vec![]),
            Mutation {
                code: 20,
                world,
                target: entity,
                data: vec![],
            },
            Mutation {
                code: 11,
                world,
                target: entity,
                data: vec![],
            },
        ],
        false,
    ));
    call(&mut g).unwrap();
    assert!(g.flush_plugin_mutations().is_empty());
    assert!(g.players[&ConnectionId(1)].effects.is_empty());
    assert!(!g.dynamics.entities.contains_key(&entity));
}
