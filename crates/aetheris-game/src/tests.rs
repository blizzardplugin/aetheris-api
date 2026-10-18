//! Testes de decisões autoritativas e cancelamento, complementares ao cliente UDP independente.
use super::*;
use aetheris_auth::IdentityAuthority;
use aetheris_plugin_api::PluginId;

fn wait_until(description: &str, mut progress: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        if progress() {
            return;
        }
        assert!(Instant::now() < deadline, "tempo esgotado: {description}");
        // Full-tick callers advance at 20 Hz, leaving time for worker I/O.
        std::thread::sleep(Duration::from_millis(50));
    }
}

fn wait_for_spawn(game: &mut Game, id: ConnectionId) {
    wait_until("spawn após transferência entre mundos", || {
        game.tick(game.tick + 1).unwrap();
        game.activate_player(id);
        let player = game
            .players
            .get(&id)
            .expect("jogador desconectou durante a transferência");
        player.phase == Phase::Spawned
    });
}

pub(super) fn setup() -> (
    tempfile::TempDir,
    Game,
    aetheris_network::bridge::NetworkSide,
) {
    let dir = tempfile::tempdir().unwrap();
    let path = std::path::Path::new(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../config/server.toml"
    ));
    let mut config = Config::load(path).unwrap();
    config.world.path = dir.path().join("world");
    let (side, game_side) = aetheris_network::bridge::bridge();
    let mut game = Game::new(config, game_side, Metrics::new().unwrap()).unwrap();
    wait_until("carregamento do chunk inicial", || {
        // Keep startup simulation time fixed while the asynchronous load completes.
        game.tick(0).unwrap();
        game.world.contains(ChunkPos { x: 0, z: 0 })
    });
    assert!(game.world.contains(ChunkPos { x: 0, z: 0 }));
    (dir, game, side)
}
pub(super) fn joined(game: &mut Game, id: ConnectionId) {
    let mut player = Player::new(game.tick, 1, game.now, &game.config.gameplay);
    player.phase = Phase::Spawned;
    player.sent.insert(ChunkPos { x: 0, z: 0 });
    player.identity = Some(Identity {
        uuid: uuid::Uuid::parse_str("00112233-4455-4677-8899-aabbccddeeff").unwrap(),
        name: "TesteBR".into(),
        authority: IdentityAuthority::SelfSigned,
        client_id: 0,
        skin_id: "Standard_Custom".into(),
        skin: vec![0; 8192],
    });
    game.players.insert(id, player);
}
#[test]
fn captured_empty_slots_held_air_and_armor_do_not_disconnect() {
    let (_dir, mut game, _side) = setup();
    let id = ConnectionId(1);
    joined(&mut game, id);
    let original_mapping = game.players[&id].hotbar;
    for slot in 0..8 {
        game.input(
            id,
            ClientPacket::ContainerSlot(game::ContainerSlot {
                window: 0,
                slot,
                hotbar_hint: 65535,
                item: ItemStack::default(),
            }),
        );
    }
    assert_eq!(game.players[&id].hotbar, original_mapping);
    game.input(
        id,
        ClientPacket::Equipment {
            entity: 0,
            item: ItemStack::default(),
            slot: 255,
            selected: 0,
        },
    );
    game.input(
        id,
        ClientPacket::ArmorEquipment {
            entity: 0,
            slots: [ItemStack::default(); 4],
        },
    );
    assert!(game.players.contains_key(&id));
    assert_eq!(game.players[&id].held_item(), ItemStack::default());
    assert_eq!(game.players[&id].hotbar[0], None);
    assert!(game.world.dirty().is_empty());
    game.shutdown().unwrap();
}
#[test]
fn inventory_proposals_reject_unknown_variants_stacks_and_wrong_armor_slots() {
    let (_dir, mut game, _side) = setup();
    let id = ConnectionId(1);
    joined(&mut game, id);
    let original = game.players[&id].inventory;
    for (window, item) in [
        (
            0,
            ItemStack {
                properties: Default::default(),
                repair_cost: 0,
                name: [0; 32],
                enchantments: [0; 25],
                id: 510,
                count: 64,
                data: 0,
            },
        ),
        (
            0,
            ItemStack {
                properties: Default::default(),
                repair_cost: 0,
                name: [0; 32],
                enchantments: [0; 25],
                id: 1,
                count: 65,
                data: 0,
            },
        ),
        (
            0,
            ItemStack {
                properties: Default::default(),
                repair_cost: 0,
                name: [0; 32],
                enchantments: [0; 25],
                id: 1,
                count: 1,
                data: 15,
            },
        ),
        (
            0x78,
            ItemStack {
                properties: Default::default(),
                repair_cost: 0,
                name: [0; 32],
                enchantments: [0; 25],
                id: 311,
                count: 1,
                data: 0,
            },
        ),
    ] {
        game.input(
            id,
            ClientPacket::ContainerSlot(game::ContainerSlot {
                window,
                slot: 0,
                hotbar_hint: 0,
                item,
            }),
        );
        assert_eq!(game.players[&id].inventory, original);
    }
    assert_eq!(game.metrics.packets_rejected.get(), 4);
    assert_eq!(game.output.len(), 4);
    game.shutdown().unwrap();
}
#[test]
fn catalog_items_variants_and_armor_work_without_truncating_non_block_ids() {
    let (_dir, mut game, _side) = setup();
    let id = ConnectionId(1);
    joined(&mut game, id);
    let diamond = ItemStack {
        properties: Default::default(),
        repair_cost: 0,
        name: [0; 32],
        enchantments: [0; 25],
        id: 264,
        count: 64,
        data: 0,
    };
    game.container_slot(
        id,
        game::ContainerSlot {
            window: 0,
            slot: 0,
            hotbar_hint: 0,
            item: diamond,
        },
        true,
    );
    assert_eq!(game.players[&id].held_item(), diamond);
    game.place_block(
        id,
        game::BlockUse {
            hit: [0.5; 3],
            x: 2,
            y: 3,
            z: 0,
            face: 1,
            item: diamond,
            slot: 0,
        },
    );
    assert_eq!(game.world.block(2, 4, 0).unwrap().id, 0);
    assert!(game.players[&id].phase == Phase::Spawned);
    let variant = ItemStack {
        properties: Default::default(),
        repair_cost: 0,
        name: [0; 32],
        enchantments: [0; 25],
        id: 1,
        count: 64,
        data: 6,
    };
    game.container_slot(
        id,
        game::ContainerSlot {
            window: 0,
            slot: 0,
            hotbar_hint: 0,
            item: variant,
        },
        true,
    );
    game.place_block(
        id,
        game::BlockUse {
            hit: [0.5; 3],
            x: 2,
            y: 3,
            z: 0,
            face: 1,
            item: variant,
            slot: 0,
        },
    );
    assert_eq!(game.world.block(2, 4, 0).unwrap(), Block { id: 1, data: 6 });
    game.world
        .set_block(3, 4, 0, Block { id: 31, data: 1 })
        .unwrap();
    game.place_block(
        id,
        game::BlockUse {
            hit: [0.5; 3],
            x: 3,
            y: 4,
            z: 0,
            face: 1,
            item: variant,
            slot: 0,
        },
    );
    assert_eq!(game.world.block(3, 4, 0).unwrap(), Block { id: 1, data: 6 });
    assert_eq!(game.world.block(3, 5, 0).unwrap().id, 0);
    let helmet = ItemStack {
        properties: Default::default(),
        repair_cost: 0,
        name: [0; 32],
        enchantments: [0; 25],
        id: 310,
        count: 1,
        data: 0,
    };
    game.container_slot(
        id,
        game::ContainerSlot {
            window: 0x78,
            slot: 0,
            hotbar_hint: 0,
            item: helmet,
        },
        true,
    );
    assert_eq!(game.players[&id].armor[0], helmet);
    game.input(
        id,
        ClientPacket::ArmorEquipment {
            entity: 0,
            slots: game.players[&id].armor,
        },
    );
    game.container_slot(
        id,
        game::ContainerSlot {
            window: 0x78,
            slot: 0,
            hotbar_hint: 0,
            item: ItemStack::default(),
        },
        true,
    );
    assert_eq!(game.players[&id].armor, [ItemStack::default(); 4]);
    game.shutdown().unwrap();
}
#[test]
fn equipment_remaps_only_server_owned_slots_and_swaps_duplicate_links() {
    let (_dir, mut game, _side) = setup();
    let id = ConnectionId(1);
    joined(&mut game, id);
    let dirt = game.players[&id].inventory[1];
    game.input(
        id,
        ClientPacket::Equipment {
            entity: 0,
            item: dirt,
            slot: 10,
            selected: 0,
        },
    );
    assert_eq!(game.players[&id].hotbar[..2], [Some(1), Some(0)]);
    assert_eq!(game.players[&id].held_item(), dirt);
    let original = game.players[&id].hotbar;
    game.input(
        id,
        ClientPacket::Equipment {
            entity: 0,
            item: dirt,
            slot: 44,
            selected: 0,
        },
    );
    assert_eq!(game.players[&id].hotbar, original);
    assert_eq!(game.players[&id].inventory[35], ItemStack::default());
    game.shutdown().unwrap();
}
#[test]
fn pre_spawn_slot_proposal_and_foreign_armor_cannot_mutate_state() {
    let (_dir, mut game, _side) = setup();
    let id = ConnectionId(1);
    joined(&mut game, id);
    game.players.get_mut(&id).unwrap().phase = Phase::Streaming;
    let stone = game.players[&id].inventory[0];
    game.input(
        id,
        ClientPacket::ContainerSlot(game::ContainerSlot {
            window: 0,
            slot: 0,
            hotbar_hint: 0,
            item: ItemStack::default(),
        }),
    );
    assert_eq!(game.players[&id].inventory[0], stone);
    game.input(
        id,
        ClientPacket::ArmorEquipment {
            entity: 999,
            slots: [ItemStack::default(); 4],
        },
    );
    assert!(!game.players.contains_key(&id));
    game.shutdown().unwrap();
}
#[test]
fn captured_hotbar_window_mirrors_are_idempotent_and_keep_session_open() {
    let (_dir, mut game, _side) = setup();
    let id = ConnectionId(1);
    joined(&mut game, id);
    let inventory = game.players[&id].inventory;
    let hotbar = game.players[&id].hotbar;
    for _ in 0..2 {
        for hint in 1..=8 {
            game.input(
                id,
                ClientPacket::ContainerSlot(game::ContainerSlot {
                    window: 122,
                    slot: hint + 9,
                    hotbar_hint: hint,
                    item: inventory[hint as usize],
                }),
            );
        }
    }
    assert!(game.players.contains_key(&id));
    assert_eq!(game.players[&id].inventory, inventory);
    assert_eq!(game.players[&id].hotbar, hotbar);
    assert_eq!(game.players[&id].selected, 0);
    assert!(game.output.is_empty());
    assert_eq!(game.metrics.packets_rejected.get(), 0);
    assert!(game.world.dirty().is_empty());
    game.input(
        id,
        ClientPacket::Equipment {
            entity: 0,
            item: ItemStack::default(),
            slot: 255,
            selected: 0,
        },
    );
    game.input(
        id,
        ClientPacket::ContainerSlot(game::ContainerSlot {
            window: 122,
            slot: u16::MAX,
            hotbar_hint: 0,
            item: ItemStack::default(),
        }),
    );
    assert_eq!(game.players[&id].hotbar[0], None);
    assert_eq!(game.metrics.packets_rejected.get(), 0);
    assert!(game.output.is_empty());
    game.shutdown().unwrap();
}
#[test]
fn hotbar_window_cannot_inject_items_change_links_or_index_out_of_bounds() {
    let (_dir, mut game, _side) = setup();
    let id = ConnectionId(1);
    joined(&mut game, id);
    let inventory = game.players[&id].inventory;
    let hotbar = game.players[&id].hotbar;
    let cases = [
        (
            10,
            1,
            ItemStack {
                properties: Default::default(),
                repair_cost: 0,
                name: [0; 32],
                enchantments: [0; 25],
                id: 510,
                count: 64,
                data: 0,
            },
        ),
        (11, 1, inventory[2]),
        (10, u16::MAX, inventory[1]),
        (u16::MAX - 1, 1, ItemStack::default()),
    ];
    for (slot, hotbar_hint, item) in cases {
        game.input(
            id,
            ClientPacket::ContainerSlot(game::ContainerSlot {
                window: 122,
                slot,
                hotbar_hint,
                item,
            }),
        );
        assert!(game.players.contains_key(&id));
        assert_eq!(game.players[&id].inventory, inventory);
        assert_eq!(game.players[&id].hotbar, hotbar);
    }
    assert_eq!(game.metrics.packets_rejected.get(), 4);
    assert_eq!(game.output.len(), 8);
    game.shutdown().unwrap();
}
#[test]
fn invalid_inventory_window_and_slot_are_rejected() {
    let (_dir, mut game, _side) = setup();
    for (window, slot) in [(0, 36), (0x78, 4), (1, 0)] {
        let id = ConnectionId(1);
        joined(&mut game, id);
        game.input(
            id,
            ClientPacket::ContainerSlot(game::ContainerSlot {
                window,
                slot,
                hotbar_hint: 0,
                item: ItemStack::default(),
            }),
        );
        assert!(!game.players.contains_key(&id));
    }
    game.shutdown().unwrap();
}
#[test]
fn cancellable_block_event_prevents_mutation_and_persistence() {
    let (_dir, mut game, _side) = setup();
    let id = ConnectionId(1);
    joined(&mut game, id);
    let listener = game
        .events
        .block_break
        .register(PluginId(1), 0, false, |event| {
            event.cancelled = true;
            Ok(())
        })
        .unwrap();
    game.break_block(id, 0, 3, 0);
    assert_eq!(game.block(0, 3, 0).unwrap().id, 2);
    assert!(game.world.dirty().is_empty());
    assert!(!game.output.iter().any(|command| matches!(command,
        NetworkCommand::Send { packet, .. } if packet[0] == 0x16)));
    game.output.clear();
    game.output_bytes = 0;
    game.events.block_break.remove(listener);
    game.break_block(id, 0, 3, 0);
    assert_eq!(game.block(0, 3, 0).unwrap().id, 0);
    assert_eq!(game.world.dirty(), vec![ChunkPos { x: 0, z: 0 }]);
    let packets: Vec<_> = game
        .output
        .iter()
        .filter_map(|command| match command {
            NetworkCommand::Send { packet, .. } => Some(packet.as_ref()),
            _ => None,
        })
        .collect();
    assert_eq!(packets.len(), 1);
    let packets = decode_batch(packets[0]).unwrap();
    assert_eq!(packets[0][0], 0x13);
    assert_eq!(
        packets[1].as_slice(),
        &[
            0x16, 0x07, 0xd1, 0x3f, 0, 0, 0, 0x40, 0x60, 0, 0, 0x3f, 0, 0, 0, 0, 0, 0, 2,
        ]
    );
    game.break_block(id, 0, 3, 0);
    game.break_block(id, 0, 0, 0);
    assert_eq!(
        game.output
            .iter()
            .filter(|command| matches!(command, NetworkCommand::Send {packet,..} if packet[0]==6))
            .count(),
        1
    );
    game.shutdown().unwrap();
}
#[test]
fn cancellable_chat_and_command_events_do_not_enqueue_effects() {
    let (_dir, mut game, _side) = setup();
    let id = ConnectionId(1);
    joined(&mut game, id);
    game.tick = 50;
    game.events
        .chat
        .register(PluginId(1), 0, false, |event| {
            event.cancelled = true;
            Ok(())
        })
        .unwrap();
    game.chat(id, "cancelado".into());
    assert!(game.output.is_empty());
    game.tick += 20;
    game.events
        .command
        .register(PluginId(1), 0, false, |event| {
            event.cancelled = true;
            Ok(())
        })
        .unwrap();
    game.chat(id, "/ola".into());
    assert!(game.drain_commands().is_empty());
    game.shutdown().unwrap();
}
#[test]
fn movement_budget_and_middle_layer_collision_fail_closed() {
    let (_dir, mut game, _side) = setup();
    let id = ConnectionId(1);
    joined(&mut game, id);
    game.tick = 50;
    let movement = Movement {
        entity: 0,
        position: Position {
            x: 0.9,
            y: 5.62,
            z: 0.5,
        },
        yaw: 0.0,
        body_yaw: 0.0,
        pitch: 0.0,
        mode: 0,
        on_ground: false,
    };
    game.move_player(id, movement);
    assert!((game.player_position(id).unwrap().x - 0.9).abs() < 0.001);
    game.move_player(
        id,
        Movement {
            position: Position {
                x: 500.0,
                y: 5.62,
                z: 500.0,
            },
            ..movement
        },
    );
    assert!((game.player_position(id).unwrap().x - 0.9).abs() < 0.001);
    game.world
        .set_block(2, 5, 0, Block { id: 1, data: 0 })
        .unwrap();
    assert!(!game.collision_free(Position {
        x: 2.5,
        y: 4.6,
        z: 0.5
    }));
    game.shutdown().unwrap();
}
#[test]
fn stale_connection_packets_cannot_resurrect_a_player() {
    let (_dir, mut game, _side) = setup();
    let id = ConnectionId(1);
    joined(&mut game, id);
    game.cleanup(id);
    let before = game.output.len();
    game.packets(id, vec![0xfe, 7]);
    assert!(!game.players.contains_key(&id));
    assert_eq!(game.output.len(), before);
    game.shutdown().unwrap();
}
#[test]
fn invalid_batch_consumes_budget_and_cleans_up_only_its_sender() {
    let (_dir, mut game, _side) = setup();
    let id = ConnectionId(1);
    joined(&mut game, id);
    game.packets(id, vec![0xfe, 6, 0, 0, 0, 1, 0]);
    assert_eq!(game.decoded_bytes, aetheris_protocol::MAX_DECOMPRESSED);
    assert!(!game.players.contains_key(&id));
    game.shutdown().unwrap();
}

#[test]
fn wasm_gameplay_cancellation_preserves_blocks_and_stops_chat() {
    let (_dir, mut game, _side) = setup();
    let mut plugins = PluginManager::new().unwrap();
    let root = std::path::Path::new(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../plugins/example-events"
    ));
    plugins
        .load_files(&root.join("plugin.toml"), &root.join("plugin.wat"))
        .unwrap();
    game.install_plugins(plugins).unwrap();
    let id = ConnectionId(1);
    joined(&mut game, id);
    game.tick = 50;
    game.plugin_manager().unwrap().begin_tick(50);
    game.break_block(id, 0, 3, 0);
    assert_eq!(game.block(0, 3, 0).unwrap().id, 2);
    assert!(game.world.dirty().is_empty());
    let messages = game.output.len();
    game.chat(id, "bloquear: não publicar".into());
    assert_eq!(game.output.len(), messages);
    game.tick += 20;
    game.plugin_manager().unwrap().begin_tick(70);
    game.chat(id, "mensagem permitida".into());
    assert!(game.output.len() > messages);
    game.break_block(id, 3, 3, 0);
    assert_eq!(game.block(3, 3, 0).unwrap().id, 0);
    assert_eq!(game.plugin_manager().unwrap().active_count(), 1);
    game.shutdown().unwrap();
}

#[test]
fn legacy_actions_validate_sender_and_never_grant_position() {
    let (_dir, mut game, _side) = setup();
    let id = ConnectionId(1);
    joined(&mut game, id);
    let action = game::PlayerAction {
        entity: 0,
        action: game::PlayerActionKind::StartSprint,
        x: i32::MAX,
        y: i32::MAX,
        z: i32::MAX,
        face: -1,
    };
    let before = game.player_position(id).unwrap();
    game.input(id, ClientPacket::PlayerAction(action));
    assert_eq!(game.players[&id].flags, game::ENTITY_FLAG_SPRINTING);
    assert_eq!(game.player_position(id).unwrap(), before);
    game.input(
        id,
        ClientPacket::PlayerAction(game::PlayerAction {
            action: game::PlayerActionKind::Jump,
            ..action
        }),
    );
    assert_eq!(game.player_position(id).unwrap(), before);
    game.input(
        id,
        ClientPacket::Animate(game::Animation {
            action: game::Animation::ARM_SWING,
            entity: 999,
        }),
    );
    assert!(!game.players.contains_key(&id));
    game.shutdown().unwrap();
}

#[test]
fn native_move_listener_spends_the_final_authoritative_distance() {
    let (_dir, mut game, _side) = setup();
    let id = ConnectionId(1);
    joined(&mut game, id);
    game.tick = 50;
    game.players.get_mut(&id).unwrap().horizontal = TokenBucket::new(12.0, 0.9, game.now);
    game.events
        .movement
        .register(PluginId(1), 0, false, |event| {
            event.to.x += 0.3;
            Ok(())
        })
        .unwrap();
    let movement = Movement {
        entity: 0,
        position: Position {
            x: 0.9,
            y: 5.62,
            z: 0.5,
        },
        yaw: 0.0,
        body_yaw: 0.0,
        pitch: 0.0,
        mode: 0,
        on_ground: false,
    };
    game.move_player(id, movement);
    assert!((game.player_position(id).unwrap().x - 1.2).abs() < 0.001);
    game.move_player(
        id,
        Movement {
            position: Position {
                x: 1.2,
                ..movement.position
            },
            ..movement
        },
    );
    assert!((game.player_position(id).unwrap().x - 1.2).abs() < 0.001);
    game.shutdown().unwrap();
}
#[test]
fn grouped_walking_and_creative_flight_do_not_trigger_corrections() {
    let (_dir, mut game, _side) = setup();
    let id = ConnectionId(1);
    joined(&mut game, id);
    for (x, y) in [(1.2, 4.0), (1.9, 4.0), (2.6, 4.0), (2.6, 6.0), (2.6, 8.0)] {
        game.move_player(
            id,
            Movement {
                entity: 0,
                position: Position {
                    x,
                    y: y + EYE_HEIGHT,
                    z: 0.5,
                },
                yaw: 0.0,
                body_yaw: 0.0,
                pitch: 0.0,
                mode: 0,
                on_ground: false,
            },
        );
        assert!((game.player_position(id).unwrap().x - x).abs() < 0.001);
        assert!((game.player_position(id).unwrap().y - y).abs() < 0.001);
    }
    assert!(game.output.is_empty());
    assert!(game.collision_free(Position {
        x: 0.5,
        y: 3.9995,
        z: 0.5
    }));
    game.shutdown().unwrap();
}
#[test]
fn correction_ack_does_not_loop_or_grant_client_teleports() {
    let (_dir, mut game, _side) = setup();
    let id = ConnectionId(1);
    joined(&mut game, id);
    let ack = Movement {
        entity: 0,
        position: Position {
            x: 0.5,
            y: 4.0 + EYE_HEIGHT,
            z: 0.5,
        },
        yaw: 0.0,
        body_yaw: 0.0,
        pitch: 0.0,
        mode: 1,
        on_ground: false,
    };
    game.move_player(id, ack);
    assert!(game.output.is_empty());
    let bad = Movement {
        position: Position {
            x: 1000.0,
            ..ack.position
        },
        ..ack
    };
    for _ in 0..10 {
        game.move_player(id, bad);
    }
    assert_eq!(game.metrics.movement_corrections.get(), 1);
    assert_eq!(game.player_position(id).unwrap().x, 0.5);
    game.now += Duration::from_millis(100);
    game.move_player(id, bad);
    assert_eq!(game.metrics.movement_corrections.get(), 2);
    game.shutdown().unwrap();
}
#[test]
fn jumping_onto_a_block_accepts_a_free_axis_resolved_path() {
    let (_dir, mut game, _side) = setup();
    let id = ConnectionId(1);
    joined(&mut game, id);
    game.players.get_mut(&id).unwrap().position.x = 1.5;
    game.world
        .set_block(2, 4, 0, Block { id: 1, data: 0 })
        .unwrap();
    assert!(game.clear_path(
        Position {
            x: 1.5,
            y: 4.0,
            z: 0.5
        },
        Position {
            x: 2.5,
            y: 5.0,
            z: 0.5
        }
    ));
    game.world
        .set_block(1, 6, 0, Block { id: 1, data: 0 })
        .unwrap();
    assert!(!game.clear_path(
        Position {
            x: 1.5,
            y: 4.0,
            z: 0.5
        },
        Position {
            x: 2.5,
            y: 5.0,
            z: 0.5
        }
    ));
    game.shutdown().unwrap();
}
#[test]
fn movement_credit_is_finite_and_collision_is_checked_along_the_path() {
    let (_dir, mut game, _side) = setup();
    let id = ConnectionId(1);
    joined(&mut game, id);
    game.world
        .set_block(2, 4, 0, Block { id: 1, data: 0 })
        .unwrap();
    let request = Movement {
        entity: 0,
        position: Position {
            x: 4.5,
            y: 4.0 + EYE_HEIGHT,
            z: 0.5,
        },
        yaw: 0.0,
        body_yaw: 0.0,
        pitch: 0.0,
        mode: 0,
        on_ground: false,
    };
    game.move_player(id, request);
    assert_eq!(game.player_position(id).unwrap().x, 0.5);
    game.world.set_block(2, 4, 0, Block::default()).unwrap();
    game.move_player(
        id,
        Movement {
            position: Position {
                x: 6.5,
                ..request.position
            },
            ..request
        },
    );
    assert_eq!(game.player_position(id).unwrap().x, 6.5);
    game.move_player(
        id,
        Movement {
            position: Position {
                x: 6.6,
                ..request.position
            },
            ..request
        },
    );
    assert_eq!(game.player_position(id).unwrap().x, 6.5);
    game.now += Duration::from_millis(250);
    game.move_player(
        id,
        Movement {
            position: Position {
                x: 12.5,
                ..request.position
            },
            ..request
        },
    );
    assert_eq!(game.player_position(id).unwrap().x, 12.5);
    game.shutdown().unwrap();
}
#[test]
fn placement_next_to_player_is_accepted_and_overlap_is_restored() {
    let (_dir, mut game, _side) = setup();
    let id = ConnectionId(1);
    joined(&mut game, id);
    game.players.get_mut(&id).unwrap().position.x = 0.2;
    let use_item = game::BlockUse {
        hit: [0.5; 3],
        x: 1,
        y: 3,
        z: 0,
        face: 1,
        item: game.players[&id].held_item(),
        slot: 0,
    };
    game.place_block(id, use_item);
    assert_eq!(game.block(1, 4, 0).unwrap().id, 1);
    game.output.clear();
    game.output_bytes = 0;
    game.place_block(id, game::BlockUse { x: 0, ..use_item });
    assert_eq!(game.block(0, 4, 0).unwrap().id, 0);
    assert!(game.output.iter().any(|command|matches!(command,NetworkCommand::Send{packet,..} if packet.as_ref()==game::update_block(0,4,0,0,0))));
    game.shutdown().unwrap();
}
#[test]
fn start_break_does_not_spend_mutation_quota_and_updates_stay_in_view() {
    let (_dir, mut game, _side) = setup();
    let id = ConnectionId(1);
    joined(&mut game, id);
    let distant = ConnectionId(2);
    joined(&mut game, distant);
    game.players.get_mut(&distant).unwrap().sent.clear();
    for _ in 0..8 {
        game.input(
            id,
            ClientPacket::PlayerAction(game::PlayerAction {
                entity: 0,
                action: game::PlayerActionKind::StartBreak,
                x: 0,
                y: 3,
                z: 0,
                face: 1,
            }),
        );
    }
    for (x, z) in [
        (0, 0),
        (1, 0),
        (2, 0),
        (3, 0),
        (4, 0),
        (0, 1),
        (1, 1),
        (2, 1),
    ] {
        game.break_block(id, x, 3, z);
        assert_eq!(game.block(x, 3, z).unwrap().id, 0);
    }
    assert!(
        !game
            .output
            .iter()
            .any(|command| command_id(command) == distant)
    );
    game.break_block(id, 3, 3, 1);
    assert_eq!(game.block(3, 3, 1).unwrap().id, 2);
    game.shutdown().unwrap();
}

fn invoke(
    game: &mut Game,
    sender: Option<ConnectionId>,
    line: &str,
) -> Result<Vec<String>, String> {
    game.execute_command(
        sender,
        aetheris_plugin_api::commands::Invocation::parse(line).unwrap(),
    )
}
#[test]
fn native_commands_change_authoritative_state_without_granting_selfsigned_privileges() {
    let (_dir, mut game, _side) = setup();
    let id = ConnectionId(71);
    joined(&mut game, id);
    invoke(&mut game, None, "op TesteBR").unwrap();
    assert!(invoke(&mut game, Some(id), "give TesteBR 1 3").is_err());
    game.players
        .get_mut(&id)
        .unwrap()
        .identity
        .as_mut()
        .unwrap()
        .authority = IdentityAuthority::Trusted;
    invoke(&mut game, Some(id), "give TesteBR 1 3").unwrap();
    assert_eq!(game.players[&id].inventory[9].count, 3);
    invoke(&mut game, Some(id), "clear TesteBR 1").unwrap();
    assert_eq!(game.players[&id].inventory[9].id, 0);
    invoke(&mut game, Some(id), "tp ~1 ~ ~1").unwrap();
    assert_eq!(game.players[&id].position.x, 1.5);
    assert!(invoke(&mut game, Some(id), "tp 0 -60 0").is_err());
    invoke(&mut game, Some(id), "gm 0").unwrap();
    assert!(game.players[&id].survival);
    assert!(
        game.output.iter().any(
            |c| matches!(c,NetworkCommand::Send{packet,..} if packet.as_ref()==[0x37,0,0,0,0])
        )
    );
    assert!(invoke(&mut game, Some(id), "op Attacker").is_err());
    invoke(&mut game, Some(id), "kill").unwrap();
    assert_eq!(game.players[&id].vitals.health, 0);
    invoke(&mut game, None, "time set night").unwrap();
    assert_eq!(
        invoke(&mut game, None, "time query").unwrap(),
        vec!["14000"]
    );
    invoke(&mut game, None, "save-off").unwrap();
    assert!(!game.admin.saving_enabled);
    invoke(&mut game, None, "save-on").unwrap();
    assert!(game.admin.saving_enabled);
    game.shutdown().unwrap();
}
#[test]
fn optional_modules_disable_without_removing_core_and_conflicts_are_rejected() {
    let (dir, mut game, _side) = setup();
    let path = game.config.management.server_config.clone().unwrap();
    let mut config = Config::load(&path).unwrap();
    config.world.path = dir.path().join("second");
    let b = &mut config.management.built_in_plugins;
    b.worldtp = false;
    b.world_manager = false;
    b.profiler = false;
    b.doctor = false;
    b.backup = false;
    b.plugin_tools = false;
    b.security_tools = false;
    let (_network, side) = aetheris_network::bridge::bridge();
    let mut disabled = Game::new(config, side, Metrics::new().unwrap()).unwrap();
    for name in [
        "op", "give", "tp", "help", "stop", "reload", "plugins", "status",
    ] {
        assert!(disabled.command_registry().resolve(name).is_some());
    }
    for name in [
        "wtp",
        "worlds",
        "tps",
        "doctor",
        "backup",
        "plugininfo",
        "audit",
    ] {
        assert!(disabled.command_registry().resolve(name).is_none());
    }
    assert_eq!(
        disabled
            .plugins_info()
            .iter()
            .filter(|p| !p.enabled)
            .count(),
        7
    );
    let mut plugins = PluginManager::new().unwrap();
    let manifest =
        toml::from_str(include_str!("../../../plugins/hello-world/plugin.toml")).unwrap();
    let wasm = include_str!("../../../plugins/hello-world/plugin.wat").replace("ola", "say");
    plugins.install(manifest, wasm.as_bytes()).unwrap();
    assert!(game.install_plugins(plugins).is_err());
    assert!(game.command_registry().resolve("say").is_some());
    disabled.shutdown().unwrap();
    game.shutdown().unwrap();
}
#[test]
fn worlds_load_transfer_isolate_mutations_and_refuse_occupied_unload() {
    let (dir, mut game, mut side) = setup();
    let id = ConnectionId(72);
    joined(&mut game, id);
    let source = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../config/server.toml"
    ))
    .unwrap();
    let path = dir.path().join("extra.toml");
    std::fs::write(&path, source.replace("../data/world", "extra-world")).unwrap();
    game.config.management.worlds.insert(
        "extra".into(),
        aetheris_core::management::ManagedWorld { config: path },
    );
    invoke(&mut game, None, "worldload extra").unwrap();
    wait_until("carregamento do mundo extra", || {
        game.tick(game.tick + 1).unwrap();
        game.activate_realm("extra") && game.world.contains(ChunkPos { x: 0, z: 0 })
    });
    game.activate_realm("default");
    assert!(game.realm_names().iter().any(|s| s == "extra"));
    game.world
        .set_block(1, 4, 1, Block { id: 4, data: 0 })
        .unwrap();
    game.set_weather(aetheris_plugin_api::weather::WeatherKind::Storm, 2400)
        .unwrap();
    while side.commands.try_recv().is_ok() {}
    game.transfer(id, "extra").unwrap();
    assert_eq!(game.active_realm, "extra");
    assert_eq!(game.world.block(1, 4, 1).unwrap().id, 0);
    assert!(game.unload_realm("extra").is_err());
    wait_for_spawn(&mut game, id);
    let mut arrival = Vec::new();
    while let Ok(NetworkCommand::Send { packet, .. }) = side.commands.try_recv() {
        arrival.push(packet.to_vec());
    }
    for packet in game::weather_state(false, false) {
        assert!(arrival.contains(&packet));
    }
    assert_eq!(game.weather_snapshot().kind, 0);
    game.transfer(id, "default").unwrap();
    wait_for_spawn(&mut game, id);
    assert_eq!(game.world.block(1, 4, 1).unwrap().id, 4);
    assert_eq!(game.weather_snapshot().kind, 2);
    let mut arrival = Vec::new();
    while let Ok(NetworkCommand::Send { packet, .. }) = side.commands.try_recv() {
        arrival.push(packet.to_vec());
    }
    for packet in game::weather_state(true, true) {
        assert!(arrival.contains(&packet));
    }
    // Manutenção já enfileirada ainda precisa drenar o ACK pelo worker do mundo.
    game.admin.backup_replies.insert(u64::MAX, None);
    assert!(invoke(&mut game, None, "worldunload extra").is_err());
    game.admin.backup_replies.remove(&u64::MAX);
    wait_until("descarregamento do mundo extra após persistência", || {
        game.tick(game.tick + 1).unwrap();
        let _ = invoke(&mut game, None, "worldunload extra");
        !game.realm_names().iter().any(|n| n == "extra")
    });
    assert!(!game.realm_names().iter().any(|n| n == "extra"));
    game.shutdown().unwrap();
}
#[test]
fn access_and_ip_policy_survive_restart_and_backup_reaches_real_worker() {
    let (dir, mut game, _side) = setup();
    invoke(&mut game, None, "ban blocked").unwrap();
    invoke(&mut game, None, "ban-ip 192.0.2.42").unwrap();
    invoke(&mut game, None, "backup create").unwrap();
    wait_until("conclusão do backup pelo worker", || {
        game.tick(game.tick + 1).unwrap();
        game.admin.backup_pending.is_none() && game.admin.backup_replies.is_empty()
    });
    assert!(game.admin.backup_pending.is_none() && game.admin.backup_replies.is_empty());
    let backups = std::fs::read_dir(dir.path().join("world.backups"))
        .unwrap()
        .count();
    assert_eq!(backups, 1);
    game.shutdown().unwrap();
    drop(game);
    let mut config = Config::load(std::path::Path::new(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../config/server.toml"
    )))
    .unwrap();
    config.world.path = dir.path().join("world");
    let (_network, side) = aetheris_network::bridge::bridge();
    let mut game = Game::new(config, side, Metrics::new().unwrap()).unwrap();
    assert!(!game.admin.allowed("blocked", None));
    assert!(
        !game
            .admin
            .allowed("other", Some(&"192.0.2.42".parse().unwrap()))
    );
    game.shutdown().unwrap();
}

#[test]
fn wasm_bridge_reuses_permissions_and_dependency_graph_without_console_escalation() {
    let (_dir, mut game, _side) = setup();
    let id = ConnectionId(73);
    let mut plugins = PluginManager::new().unwrap();
    let manifest =
        toml::from_str(include_str!("../../../plugins/admin-bridge/plugin.toml")).unwrap();
    plugins
        .install(
            manifest,
            include_bytes!("../../../plugins/admin-bridge/plugin.wat"),
        )
        .unwrap();
    game.install_plugins(plugins).unwrap();
    joined(&mut game, id);
    assert_eq!(
        invoke(&mut game, Some(id), "adminhealth").unwrap(),
        vec!["Sem permissão"]
    );
    invoke(&mut game, None, "op TesteBR").unwrap();
    game.players
        .get_mut(&id)
        .unwrap()
        .identity
        .as_mut()
        .unwrap()
        .authority = IdentityAuthority::Trusted;
    let output = invoke(&mut game, Some(id), "adminhealth").unwrap();
    assert!(output.iter().any(|s| s.contains("workers=true")));
    assert!(invoke(&mut game, None, "adminhealth").unwrap().is_empty()); // capability não delega identidade do console
    game.shutdown().unwrap();
}
#[test]
fn inventory_reconnect_waits_for_confirmed_snapshot() {
    let (_dir, mut game, _side) = setup();
    let id = ConnectionId(101);
    joined(&mut game, id);
    game.players.get_mut(&id).unwrap().inventory[0] = ItemStack {
        properties: Default::default(),
        repair_cost: 0,
        name: [0; 32],
        enchantments: [0; 25],
        id: 35,
        count: 12,
        data: 14,
    };
    game.players.get_mut(&id).unwrap().armor[0] = ItemStack {
        properties: Default::default(),
        repair_cost: 0,
        name: [0; 32],
        enchantments: [0; 25],
        id: 310,
        count: 1,
        data: 0,
    };
    let identity = game.players[&id].identity.clone().unwrap();
    game.cleanup(id);
    assert!(game.inventory_pending());
    // Identidade nova da mesma UUID aguarda a gravação anterior, mesmo com fila ocupada.
    let mut reconnect = Player::new(game.tick, 1, game.now, &game.config.gameplay);
    reconnect.identity = Some(identity);
    reconnect.phase = Phase::LoadingInventory;
    game.players.insert(ConnectionId(102), reconnect);
    game.inventory_requests();
    assert!(!game.players[&ConnectionId(102)].inventory_requested);
    wait_until("inventário persistido na reconexão", || {
        game.results().unwrap();
        game.inventory_requests();
        game.players[&ConnectionId(102)].phase == Phase::Streaming
    });
    assert_eq!(
        game.players[&ConnectionId(102)].inventory[0],
        ItemStack {
            properties: Default::default(),
            repair_cost: 0,
            name: [0; 32],
            enchantments: [0; 25],
            id: 35,
            count: 12,
            data: 14
        }
    );
    assert_eq!(game.players[&ConnectionId(102)].armor[0].id, 310);
    game.shutdown().unwrap();
}

#[test]
fn stale_inventory_load_does_not_resurrect_disconnected_session() {
    let (_dir, mut game, _side) = setup();
    game.inventory_loaded(ConnectionId(200), [0; 17], Ok(None));
    assert!(!game.players.contains_key(&ConnectionId(200)));
    assert!(
        game.inventory_saved([0; 17], 1, Err("disco indisponível".into()))
            .is_err()
    );
    game.shutdown().unwrap();
}

#[test]
fn old_inventory_ack_cannot_discard_a_newer_checkpoint() {
    let (_dir, mut game, _side) = setup();
    let id = ConnectionId(301);
    joined(&mut game, id);
    let mut key = [0; 17];
    key[1..].copy_from_slice(game.players[&id].identity.as_ref().unwrap().uuid.as_bytes());
    game.checkpoint_inventory(id);
    game.players.get_mut(&id).unwrap().inventory[0].count = 31;
    game.checkpoint_inventory(id);
    game.inventory_saved(key, 1, Ok(())).unwrap();
    assert!(game.inventory_pending());
    game.inventory_saved(key, 2, Ok(())).unwrap();
    assert!(!game.inventory_pending());
    game.shutdown().unwrap();
}

#[test]
fn water_bucket_respects_cancellable_block_events_and_creative_inventory() {
    let (_dir, mut game, _side) = setup();
    let id = ConnectionId(401);
    joined(&mut game, id);
    let bucket = ItemStack {
        properties: Default::default(),
        repair_cost: 0,
        name: [0; 32],
        enchantments: [0; 25],
        id: 325,
        count: 1,
        data: 8,
    };
    game.players.get_mut(&id).unwrap().inventory[0] = bucket;
    let listener = game
        .events
        .block_place
        .register(PluginId(1), 0, false, |event| {
            event.cancelled = true;
            Ok(())
        })
        .unwrap();
    let request = game::BlockUse {
        hit: [0.5; 3],
        x: 2,
        y: 3,
        z: 0,
        face: 1,
        item: bucket,
        slot: 0,
    };
    game.place_block(id, request);
    assert_eq!(game.world.block(2, 4, 0).unwrap(), Block::default());
    game.events.block_place.remove(listener);
    game.place_block(id, request);
    assert_eq!(game.world.block(2, 4, 0).unwrap(), Block { id: 8, data: 0 });
    assert_eq!(game.players[&id].held_item(), bucket);
    let empty = ItemStack { data: 0, ..bucket };
    game.players.get_mut(&id).unwrap().inventory[0] = empty;
    let listener = game
        .events
        .block_break
        .register(PluginId(1), 0, false, |event| {
            event.cancelled = true;
            Ok(())
        })
        .unwrap();
    game.place_block(
        id,
        game::BlockUse {
            y: 4,
            item: empty,
            ..request
        },
    );
    assert_eq!(game.world.block(2, 4, 0).unwrap().id, 8);
    assert_eq!(game.players[&id].held_item(), empty);
    game.events.block_break.remove(listener);
    game.place_block(
        id,
        game::BlockUse {
            y: 4,
            item: empty,
            ..request
        },
    );
    assert_eq!(game.world.block(2, 4, 0).unwrap(), Block::default());
    assert_eq!(game.players[&id].held_item(), bucket);
    game.shutdown().unwrap();
}

#[test]
fn restart_allows_passable_water_at_spawn_but_rejects_solid_blocks() {
    let (_dir, mut game, _side) = setup();
    let config = game.config.clone();
    game.world
        .set_block(0, 4, 0, Block { id: 8, data: 0 })
        .unwrap();
    game.shutdown().unwrap();
    drop(game);
    let (_network, side) = aetheris_network::bridge::bridge();
    let mut game = Game::new(config.clone(), side, Metrics::new().unwrap())
        .expect("água não é um bloco sólido");
    game.shutdown().unwrap();
    drop(game);
    {
        let store = ChunkStore::open(&config.world.path, config.world.seed).unwrap();
        let mut chunk = store.load(ChunkPos { x: 0, z: 0 }).unwrap().unwrap();
        chunk.set_block(0, 4, 0, Block { id: 1, data: 0 }).unwrap();
        store.save(&chunk).unwrap();
    }
    let (_network, side) = aetheris_network::bridge::bridge();
    assert!(matches!(
        Game::new(config, side, Metrics::new().unwrap()),
        Err(GameError::Service(_))
    ));
}

#[test]
fn inventory_listener_cancels_slots_and_whole_crafting_and_contains_failure() {
    use aetheris_plugin_api::InventoryAction;
    let (_dir, mut game, _side) = setup();
    let id = ConnectionId(501);
    joined(&mut game, id);
    game.events
        .inventory
        .register(PluginId(1), 0, false, |event| {
            assert!(!event.changes().is_empty());
            event.cancelled = true;
            Ok(())
        })
        .unwrap();
    let before = game.players[&id].inventory;
    game.container_slot(
        id,
        game::ContainerSlot {
            window: 0,
            slot: 0,
            hotbar_hint: 65535,
            item: ItemStack {
                properties: Default::default(),
                repair_cost: 0,
                name: [0; 32],
                enchantments: [0; 25],
                id: 264,
                count: 23,
                data: 0,
            },
        },
        true,
    );
    assert_eq!(game.players[&id].inventory, before);
    game.container_slot(
        id,
        game::ContainerSlot {
            window: 0x78,
            slot: 0,
            hotbar_hint: 65535,
            item: ItemStack {
                properties: Default::default(),
                repair_cost: 0,
                name: [0; 32],
                enchantments: [0; 25],
                id: 310,
                count: 1,
                data: 0,
            },
        },
        true,
    );
    assert_eq!(game.players[&id].armor, [ItemStack::default(); 4]);
    game.events.inventory.remove_owner(PluginId(1));
    game.players.get_mut(&id).unwrap().inventory = [ItemStack::default(); 36];
    game.players.get_mut(&id).unwrap().inventory[0] = ItemStack {
        properties: Default::default(),
        repair_cost: 0,
        name: [0; 32],
        enchantments: [0; 25],
        id: 17,
        count: 2,
        data: 0,
    };
    game.events
        .inventory
        .register(PluginId(2), 0, false, |event| {
            assert_eq!(event.action, InventoryAction::Crafting);
            assert_eq!(event.changes().len(), 2);
            Err("falha contida na política de inventário".into())
        })
        .unwrap();
    let before = game.players[&id].inventory;
    let recipe = game.recipes[0].clone();
    let request = game::CraftingEvent {
        window: 0,
        kind: 0,
        uuid: recipe.uuid,
        input: recipe.input,
        output: vec![recipe.output],
    };
    game.craft(id, request.clone());
    assert_eq!(game.players[&id].inventory, before);
    assert_eq!(game.metrics.crafts.get(), 0);
    assert_eq!(game.metrics.crafts_rejected.get(), 1);
    game.craft(id, request);
    assert_eq!(game.players[&id].inventory[0].count, 1);
    assert_eq!(game.players[&id].inventory[1].id, 5);
    game.shutdown().unwrap();
}
#[test]
fn cancelled_bucket_inventory_keeps_both_source_and_empty_bucket() {
    let (_dir, mut game, _side) = setup();
    let id = ConnectionId(502);
    joined(&mut game, id);
    game.world
        .set_block(2, 4, 0, Block { id: 8, data: 0 })
        .unwrap();
    let empty = ItemStack {
        properties: Default::default(),
        repair_cost: 0,
        name: [0; 32],
        enchantments: [0; 25],
        id: 325,
        count: 1,
        data: 0,
    };
    game.players.get_mut(&id).unwrap().inventory[0] = empty;
    game.events
        .inventory
        .register(PluginId(1), 0, false, |event| {
            event.cancelled = true;
            Ok(())
        })
        .unwrap();
    game.place_block(
        id,
        game::BlockUse {
            hit: [0.5; 3],
            x: 2,
            y: 4,
            z: 0,
            face: 1,
            item: empty,
            slot: 0,
        },
    );
    assert_eq!(game.world.block(2, 4, 0).unwrap(), Block { id: 8, data: 0 });
    assert_eq!(game.players[&id].held_item(), empty);
    // Backpressure durante correção remove a sessão sem dereferenciar um jogador já limpo.
    game.output = std::iter::repeat_with(|| NetworkCommand::Send {
        id,
        packet: Arc::from(vec![0]),
    })
    .take(OUTPUT_MESSAGES)
    .collect();
    game.output_bytes = OUTPUT_MESSAGES;
    game.container_slot(
        id,
        game::ContainerSlot {
            window: 0x78,
            slot: 0,
            hotbar_hint: 65535,
            item: ItemStack {
                properties: Default::default(),
                repair_cost: 0,
                name: [0; 32],
                enchantments: [0; 25],
                id: 310,
                count: 1,
                data: 0,
            },
        },
        true,
    );
    assert!(!game.players.contains_key(&id));
    game.shutdown().unwrap();
}

mod containers;

#[path = "tests/chest_physics.rs"]
mod chest_physics;
#[path = "tests/fluid_physics.rs"]
mod fluid_physics;
#[path = "tests/reconciliation.rs"]
mod reconciliation;

#[path = "tests/world_growth.rs"]
mod world_growth;

mod gameplay_completion;
mod plugin_platform;

mod plugin_mutations;
