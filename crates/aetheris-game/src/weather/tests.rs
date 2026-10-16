use super::*;
use crate::tests::{joined, setup};
use aetheris_plugin_api::{PluginId, commands::Invocation};
fn command(g: &mut Game, sender: Option<ConnectionId>, line: &str) -> Result<Vec<String>, String> {
    g.execute_command(sender, Invocation::parse(line).unwrap())
}
#[test]
fn natural_cycle_respects_occupancy_pause_boundaries_and_single_step_per_tick() {
    let (_d, mut g, _s) = setup();
    g.config.gameplay.weather.min_duration_seconds = 1;
    g.config.gameplay.weather.max_duration_seconds = 1;
    g.config.gameplay.weather.storm_chance_percent = 100;
    g.config.gameplay.weather.lightning_interval_seconds = 0;
    g.dynamics.weather.remaining_ticks = 1;
    g.tick = 1;
    g.tick_weather();
    assert_eq!(g.weather_snapshot().remaining_ticks, 1); // vazio congela
    joined(&mut g, ConnectionId(99));
    g.tick = 2;
    g.tick_weather();
    assert_eq!(
        g.weather_snapshot(),
        StoredWeather {
            kind: 2,
            remaining_ticks: 20
        }
    );
    g.tick_weather();
    assert_eq!(g.weather_snapshot().remaining_ticks, 20); // mesmo tick é idempotente
    for tick in 3..=22 {
        g.tick = tick;
        g.tick_weather();
    }
    assert_eq!(
        g.weather_snapshot(),
        StoredWeather {
            kind: 0,
            remaining_ticks: 20
        }
    );
    g.config.gameplay.weather.cycle = false;
    for tick in 23..=90 {
        g.tick = tick;
        g.tick_weather();
    }
    assert_eq!(g.weather_snapshot().remaining_ticks, 20);
    g.set_weather(WeatherKind::Rain, 99).unwrap(); // comandos/API continuam disponíveis
    assert!(g.world.rain_reaches([0, 4, 0]));
    g.shutdown().unwrap();
}
#[test]
fn commands_validate_permission_aliases_duration_and_world_before_mutation() {
    let (_d, mut g, _s) = setup();
    let id = ConnectionId(100);
    joined(&mut g, id);
    assert!(command(&mut g, Some(id), "weather storm 30").is_err());
    assert_eq!(g.weather_snapshot().kind, 0);
    for line in [
        "weather unknown",
        "weather rain 0",
        "weather rain -1",
        "weather rain 86401",
        "weather rain 1 missing",
        "weather query default extra",
    ] {
        assert!(command(&mut g, None, line).is_err(), "{line}");
        assert_eq!(g.weather_snapshot().kind, 0);
        assert_eq!(g.active_realm, "default");
    }
    for (alias, kind) in [
        ("sunny", 0),
        ("rainy", 1),
        ("rain_thunder", 2),
        ("thunder", 3),
    ] {
        command(&mut g, None, &format!("weather {alias} 1")).unwrap();
        assert_eq!(
            g.weather_snapshot(),
            StoredWeather {
                kind,
                remaining_ticks: 20
            }
        );
    }
    assert!(command(&mut g, None, "weather query").unwrap()[0].contains("thunder"));
    assert!(g.set_weather(WeatherKind::Rain, 0).is_err());
    assert!(
        g.set_weather(WeatherKind::Rain, MAX_WEATHER_TICKS + 1)
            .is_err()
    );
    g.shutdown().unwrap();
}
#[test]
fn native_veto_and_failure_preserve_physics_and_rate_limit_expired_retries() {
    use std::sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    };
    let (_d, mut g, _s) = setup();
    joined(&mut g, ConnectionId(101));
    let calls = Arc::new(AtomicUsize::new(0));
    let seen = calls.clone();
    g.events
        .weather
        .register(PluginId(1), 0, false, move |event| {
            assert!(matches!(
                event.proposal(),
                GameplayEvent::WeatherChange {
                    before: WeatherKind::Clear,
                    ..
                }
            ));
            seen.fetch_add(1, Ordering::Relaxed);
            event.cancelled = true;
            Ok(())
        })
        .unwrap();
    assert!(g.set_weather(WeatherKind::Rain, 100).is_err());
    assert!(!g.world.rain_reaches([0, 4, 0]));
    g.dynamics.weather.remaining_ticks = 1;
    for tick in 1..=20 {
        g.tick = tick;
        g.tick_weather();
    }
    assert_eq!(calls.load(Ordering::Relaxed), 2);
    assert_eq!(g.weather_snapshot().kind, 0);
    g.events.weather.remove_owner(PluginId(1));
    g.events
        .weather
        .register(PluginId(2), 0, false, |_| Err("falha contida".into()))
        .unwrap();
    assert!(g.set_weather(WeatherKind::Storm, 100).is_err());
    assert_eq!(g.weather_snapshot().kind, 0);
    g.set_weather(WeatherKind::Storm, 100).unwrap(); // listener falho foi removido
    assert!(g.world.rain_reaches([0, 4, 0]));
    g.shutdown().unwrap();
}
#[test]
fn wasm_weather_veto_reads_real_world_snapshot_without_fabricated_player() {
    let (_d, mut g, _s) = setup();
    let mut plugins = PluginManager::new().unwrap();
    let manifest =
        toml::from_str(include_str!("../../../../plugins/hello-world/plugin.toml")).unwrap();
    let wasm = r#"(module
      (import "aetheris" "subscribe_event" (func $s(param i32 i32)(result i32)))
      (import "aetheris" "event_read" (func $r(param i32 i32)(result i32)))
      (memory(export "memory")1)
      (func(export "on_load")) (func(export "on_enable")i32.const 9 i32.const 0 call $s drop)
      (func(export "on_disable")) (func(export "on_unload")) (func(export "on_error"))
      (func(export "on_event")(param $kind i32)(param $actor i64)(result i32)
       local.get $kind i32.const 9 i32.ne if unreachable end
       local.get $actor i64.eqz i32.eqz if unreachable end
       i32.const 0 i32.const 15 call $r i32.const 15 i32.ne if unreachable end
       i32.const 0 i64.load i64.eqz if unreachable end
       i32.const 9 i32.load8_u i32.const 2 i32.eq))"#;
    plugins.install(manifest, wasm.as_bytes()).unwrap();
    g.install_plugins(plugins).unwrap();
    assert!(g.set_weather(WeatherKind::Storm, 100).is_err());
    assert_eq!(g.weather_snapshot().kind, 0);
    g.set_weather(WeatherKind::Rain, 100).unwrap();
    assert_eq!(g.weather_snapshot().kind, 1);
    g.shutdown().unwrap();
}
#[test]
fn rain_hydrates_exposed_farmland_and_extinguishes_only_without_roof() {
    let (_d, mut g, _s) = setup();
    let id = ConnectionId(102);
    joined(&mut g, id);
    g.config.gameplay.weather.cycle = false;
    g.config.gameplay.agriculture_random_tick_speed = 4096;
    g.players.get_mut(&id).unwrap().position = Position {
        x: 2.5,
        y: 4.0,
        z: 2.5,
    };
    g.players.get_mut(&id).unwrap().fire_ticks = 80;
    g.world
        .set_block(2, 3, 2, Block { id: 60, data: 0 })
        .unwrap();
    g.world
        .set_block(3, 3, 2, Block { id: 60, data: 0 })
        .unwrap();
    g.world
        .set_block(3, 8, 2, Block { id: 20, data: 0 })
        .unwrap();
    g.world
        .set_block(3, 4, 2, Block { id: 59, data: 0 })
        .unwrap();
    g.set_weather(WeatherKind::Storm, 100).unwrap();
    for tick in 1..=20 {
        g.tick = tick;
        g.tick_weather();
        g.tick_agriculture();
    }
    assert_eq!(g.world.block(2, 3, 2).unwrap().data, 7);
    assert_eq!(g.world.block(3, 3, 2).unwrap().data, 0); // teto impede hidratação
    g.tick_effects();
    assert_eq!(g.players[&id].fire_ticks, 0);
    g.world
        .set_block(2, 8, 2, Block { id: 20, data: 0 })
        .unwrap();
    g.players.get_mut(&id).unwrap().fire_ticks = 80;
    g.tick_effects();
    assert_eq!(g.players[&id].fire_ticks, 79);
    g.world.set_block(2, 8, 2, Block::default()).unwrap();
    g.set_weather(WeatherKind::Thunder, 100).unwrap();
    g.tick_effects();
    assert_eq!(g.players[&id].fire_ticks, 78); // trovões secos não apagam fogo
    g.shutdown().unwrap();
}
#[test]
fn weather_restarts_from_joint_journal_with_exact_remaining_time() {
    let (_d, mut g, _s) = setup();
    let config = g.config.clone();
    g.set_weather(WeatherKind::Storm, 12345).unwrap();
    g.shutdown().unwrap();
    drop(g);
    let (network, side) = aetheris_network::bridge::bridge();
    let mut restored = Game::new(config, side, Metrics::new().unwrap()).unwrap();
    assert_eq!(
        restored.weather_snapshot(),
        StoredWeather {
            kind: 2,
            remaining_ticks: 12345
        }
    );
    assert!(
        std::fs::read(restored.config.world.path.join("simulation.aesm"))
            .unwrap()
            .starts_with(b"AESM0003")
    );
    restored.shutdown().unwrap();
    drop(network);
}
#[test]
fn lightning_is_finite_audiovisual_and_never_a_persistent_entity_or_world_mutation() {
    let (_d, mut g, _s) = setup();
    let player = ConnectionId(103);
    joined(&mut g, player);
    g.players.get_mut(&player).unwrap().position = Position {
        x: 8.0,
        y: 4.0,
        z: 8.0,
    };
    let blocks = g.world.snapshot(ChunkPos { x: 0, z: 0 }).unwrap().1;
    g.set_weather(WeatherKind::Storm, 500).unwrap();
    for _ in 0..100 {
        g.weather_lightning();
        if g.dynamics.weather_flash.is_some() {
            break;
        }
    }
    let flash = g
        .dynamics
        .weather_flash
        .as_ref()
        .expect("coluna residente sorteada");
    assert_eq!(flash.recipients, vec![player]);
    let eid = flash.id;
    assert!(!g.dynamics.entities.contains_key(&eid));
    assert_eq!(
        g.world
            .snapshot(ChunkPos { x: 0, z: 0 })
            .unwrap()
            .1
            .columns(),
        blocks.columns()
    );
    g.config.gameplay.weather.lightning_interval_seconds = 0;
    g.tick = 21;
    g.tick_weather();
    assert!(g.dynamics.weather_flash.is_none());
    g.shutdown().unwrap();
}
#[test]
fn worlds_have_independent_weather_and_clear_sync_sends_both_stops() {
    let (dir, mut g, _s) = setup();
    let source = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../config/server.toml"
    ))
    .unwrap();
    let path = dir.path().join("extra.toml");
    std::fs::write(&path, source.replace("../data/world", "extra-world")).unwrap();
    g.config.management.worlds.insert(
        "extra".into(),
        aetheris_core::management::ManagedWorld { config: path },
    );
    g.load_realm("extra").unwrap();
    let deadline = Instant::now() + Duration::from_secs(10);
    while !g.realms.contains_key("extra") {
        assert!(Instant::now() < deadline);
        g.poll_realm_jobs();
        std::thread::sleep(Duration::from_millis(10));
    }
    g.set_weather(WeatherKind::Storm, 400).unwrap();
    let default = g.active_world_handle();
    command(&mut g, None, "weather rain 5 extra").unwrap();
    assert_eq!(g.active_realm, "default");
    assert_eq!(g.weather_snapshot().kind, 2);
    g.activate_realm("extra");
    assert_ne!(g.active_world_handle(), default);
    assert_eq!(
        g.weather_snapshot(),
        StoredWeather {
            kind: 1,
            remaining_ticks: 100
        }
    );
    g.set_weather(WeatherKind::Clear, 100).unwrap();
    assert!(!g.world.rain_reaches([0, 4, 0]));
    let id = ConnectionId(104);
    joined(&mut g, id);
    g.output.clear();
    g.output_bytes = 0;
    g.sync_weather(id);
    let packets: Vec<_> = g
        .output
        .iter()
        .filter_map(|c| match c {
            NetworkCommand::Send { packet, .. } => Some(packet.to_vec()),
            _ => None,
        })
        .collect();
    assert_eq!(packets, game::weather_state(false, false));
    g.shutdown().unwrap();
}
