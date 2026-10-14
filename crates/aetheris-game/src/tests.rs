//! Testes de decisões autoritativas e cancelamento, complementares ao cliente UDP independente.
use super::*;
use aetheris_auth::IdentityAuthority;
use aetheris_plugin_api::PluginId;

fn setup() -> (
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
    for tick in 0..100 {
        game.tick(tick).unwrap();
        if game.world.contains(ChunkPos { x: 0, z: 0 }) {
            break;
        }
        std::thread::sleep(Duration::from_millis(2));
    }
    assert!(game.world.contains(ChunkPos { x: 0, z: 0 }));
    (dir, game, side)
}
fn joined(game: &mut Game, id: ConnectionId) {
    let mut player = Player::new(game.tick, 1);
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
    game.events.block_break.remove(listener);
    game.break_block(id, 0, 3, 0);
    assert_eq!(game.block(0, 3, 0).unwrap().id, 0);
    assert_eq!(game.world.dirty(), vec![ChunkPos { x: 0, z: 0 }]);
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
