//! Exercita a extensão pelo worker real sob seccomp, sem simular IPC/VM.
#![cfg(all(
    any(target_os = "linux", target_os = "windows"),
    target_arch = "x86_64"
))]
use aetheris_plugin_api::{access::*, *};
use aetheris_plugin_lua::LuaManager;
use std::path::Path;
fn plugin(body: &str, enable: &str, permissions: &str) -> (tempfile::TempDir, LuaManager) {
    let d = tempfile::tempdir().unwrap();
    let manifest = format!(
        r#"name="PlataformaLua"
version="1"
author="Brasil"
description="Contrato"
api_version=1
runtime="lua"
[permissions]
commands=true
{permissions}
[limits]
memory_mb=8
execution_fuel=100000
"#
    );
    let source = format!(
        "function on_load() end\nfunction on_enable() aetheris.register_command('plataforma'); {enable} end\nfunction on_disable() end\nfunction on_unload() end\nfunction on_error() end\n{body}"
    );
    std::fs::write(d.path().join("plugin.toml"), manifest).unwrap();
    std::fs::write(d.path().join("plugin.lua"), source).unwrap();
    let m = LuaManager::load(
        Path::new(env!("CARGO_BIN_EXE_aetheris-lua-worker")),
        &[(d.path().join("plugin.toml"), d.path().join("plugin.lua"))],
    )
    .unwrap();
    (d, m)
}
fn snapshot() -> EngineSnapshot {
    EngineSnapshot {
        player: PlayerSnapshot {
            handle: PlayerHandle::new(7).unwrap(),
            name: "Brasil".into(),
            position: [1., 4., 2.],
            world: WorldHandle(std::num::NonZeroU64::new(2).unwrap()),
        },
        blocks: vec![BlockSnapshot {
            position: [1, 3, 2],
            id: 2,
            data: 0,
        }],
        access: AccessSnapshot {
            entities: vec![EntitySnapshot {
                id: (1 << 63) + 9,
                world: 2,
                kind: 10,
                position: [1., 4., 2.],
                velocity: [0.; 3],
                health: 10.,
            }],
            inventory: vec![SlotSnapshot {
                area: 0,
                slot: 0,
                item: ItemSnapshot {
                    id: 1,
                    count: 2,
                    ..Default::default()
                }
                .snapshot_bytes(),
            }],
            sender: Some(SenderSnapshot {
                player: 7,
                name: "Brasil".into(),
                permissions: vec!["aetheris.command.status".into()],
            }),
        },
    }
}
#[test]
fn player_world_entity_inventory_sender_and_native_delegation_are_bounded() {
    let (_d, m) = plugin(
        r#"function on_command(name)
 assert(name=='plataforma'); assert(aetheris.sender_id()=='7');assert(aetheris.sender_name()=='Brasil');assert(aetheris.command_arg(0)=='arg');assert(aetheris.command_arg(1)==nil)
 assert(aetheris.sender_has_permission('aetheris.command.status'));assert(not aetheris.sender_has_permission('aetheris.command.stop'))
 assert(aetheris.player_name('7')=='Brasil');assert(aetheris.player_world('7')=='2');assert(aetheris.player_position('7')[2]==4)
 assert(aetheris.world_block('2',1,3,2)==2);assert(aetheris.world_block('2',9,3,2)==-1)
 local id=aetheris.entity_at(0);assert(id=='9223372036854775817');assert(aetheris.entity_read('2',id).kind==10)
 assert(aetheris.inventory_read('7',0,0).count==2)
 assert(not pcall(function() aetheris.inventory_read('8',0,0) end));assert(not pcall(function()aetheris.entity_read('3',id)end))
 aetheris.dispatch_command('status');aetheris.log('contrato aprovado')
 end"#,
        "",
        "players_read=true\nworld_read=true\nentities_read=true\ninventory_read=true\nserver_commands=true",
    );
    let s = snapshot();
    let r = m
        .command_with_snapshot("plataforma", 7, &["arg".into()], Some(&s))
        .unwrap()
        .unwrap();
    assert!(r.ok);
    assert_eq!(r.messages, vec!["contrato aprovado"]);
    assert_eq!(r.server_commands, vec!["status"]);
}
#[test]
fn cancellation_is_synchronous_monotonic_and_includes_world_only_entities() {
    let (_d, m) = plugin(
        r#"function on_event(kind,player,cancelled)
 assert(kind==18);assert(player=='0');assert(cancelled);assert(#aetheris.event_read()==25)
 local id=aetheris.entity_at(0);assert(aetheris.entity_read('2',id).health==10)
 return false end"#,
        "aetheris.subscribe_event(18,-1000)",
        "events=true\nentities_read=true",
    );
    let s = snapshot();
    let w = WorldSnapshot {
        world: 2,
        blocks: vec![],
        access: s.access,
    };
    let e = GameplayEvent::Native {
        world: WorldHandle(std::num::NonZeroU64::new(2).unwrap()),
        event: native::NativeEvent::Breed {
            parents: [(1 << 63) + 1, (1 << 63) + 2],
            kind: 10,
        },
    };
    assert!(m.dispatch_with_world(&e, None, Some(&w), true).unwrap());
    assert_eq!(m.active_count(), 1);
}
#[test]
fn infinite_event_cancels_and_disables_child_without_killing_host() {
    let (_d, m) = plugin(
        "function on_event() while true do end end",
        "aetheris.subscribe_event(1,0)",
        "events=true",
    );
    let e = GameplayEvent::Chat {
        player: PlayerHandle::new(7).unwrap(),
        message: "oi",
    };
    assert!(m.dispatch(&e, None, false).is_err());
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(1);
    while m.active_count() != 0 && std::time::Instant::now() < deadline {
        std::thread::yield_now();
    }
    assert_eq!(m.active_count(), 0);
}
#[test]
fn tasks_execute_once_cancel_and_cannot_read_expired_command_context() {
    let (_d, m) = plugin(
        r#"function on_command() aetheris.log('comando') end
 function on_task(id) assert(id==1);assert(not pcall(function()aetheris.player_name('7')end));aetheris.log('tarefa');aetheris.task_cancel(id) end"#,
        "aetheris.task_schedule(0,1);local cancelled=aetheris.task_schedule(0,0);assert(aetheris.task_cancel(cancelled))",
        "tasks=true\nplayers_read=true",
    );
    m.drain();
    m.tick(1).unwrap();
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(1);
    let mut messages = Vec::new();
    while messages.is_empty() && std::time::Instant::now() < deadline {
        messages.extend(m.drain().into_iter().flat_map(|o| o.messages));
        std::thread::yield_now();
    }
    assert_eq!(messages, vec!["tarefa"]);
}
#[test]
fn missing_capability_denies_read_even_when_snapshot_contains_data() {
    let (_d, m) = plugin(
        "function on_command() assert(not pcall(function()aetheris.player_name('7')end));assert(not pcall(function()aetheris.task_schedule(0,0)end));aetheris.log('negado') end",
        "",
        "",
    );
    let r = m
        .command_with_snapshot("plataforma", 7, &[], Some(&snapshot()))
        .unwrap()
        .unwrap();
    assert_eq!(r.messages, vec!["negado"]);
}

#[test]
fn invalid_decision_is_contained_instead_of_lua_truthiness() {
    let (_d, m) = plugin(
        "function on_event() return 1 end",
        "aetheris.subscribe_event(1,0)",
        "events=true",
    );
    let e = GameplayEvent::Chat {
        player: PlayerHandle::new(7).unwrap(),
        message: "oi",
    };
    assert!(m.dispatch(&e, None, false).is_err());
}

#[test]
fn maximum_documented_payload_and_full_container_snapshot_fit_the_ipc_contract() {
    let (_d, m) = plugin(
        r#"function on_event(kind,player,cancelled) assert(kind==7);assert(#aetheris.event_read()>16384);return false end
function on_command() assert(aetheris.inventory_read('7',2,53).id==0);aetheris.log('janela completa') end"#,
        "aetheris.subscribe_event(7,0)",
        "events=true\ninventory_read=true",
    );
    let mut item = ItemSnapshot {
        id: 1,
        count: 1,
        ..Default::default()
    };
    item.properties.external_nbt = [1; 16];
    let changes: Vec<_> = (0..16)
        .map(|slot| WorldInventoryChange {
            position: [0, 4, 0],
            slot,
            before: ItemSnapshot::default(),
            after: item,
        })
        .collect();
    let event = GameplayEvent::WorldTransaction { changes: &changes };
    assert!(event.payload().unwrap().len() > 16384);
    assert!(!m.dispatch(&event, None, false).unwrap());
    m.begin_tick(1);
    let mut s = snapshot();
    s.access.inventory.clear();
    for (area, count) in [(0, 36), (1, 4), (2, 54)] {
        for slot in 0..count {
            s.access.inventory.push(SlotSnapshot {
                area,
                slot,
                item: ItemSnapshot::default().snapshot_bytes(),
            });
        }
    }
    let world = WorldSnapshot {
        world: 2,
        blocks: s.blocks.clone(),
        access: s.access.clone(),
    };
    let wire = aetheris_plugin_lua::Request::Gameplay {
        kind: 7,
        world: Some(world),
        player: 7,
        payload: event.payload().unwrap(),
        snapshot: Some(s.clone()),
        cancelled: false,
    };
    let bytes = serde_json::to_vec(&wire).unwrap();
    assert!(bytes.len() > 262144);
    assert!(bytes.len() < aetheris_plugin_lua::MAX_IPC_BYTES);
    let r = m
        .command_with_snapshot("plataforma", 7, &[], Some(&s))
        .unwrap()
        .unwrap();
    assert_eq!(r.messages, vec!["janela completa"]);
}

#[test]
fn ipc_byte_codec_is_canonical_bounded_and_roundtrips() {
    use aetheris_plugin_lua::Request;
    let request = Request::Gameplay {
        kind: 1,
        world: None,
        player: 7,
        payload: vec![255; 32768],
        snapshot: None,
        cancelled: false,
    };
    let wire = serde_json::to_vec(&request).unwrap();
    assert!(
        matches!(serde_json::from_slice::<Request>(&wire).unwrap(),Request::Gameplay{payload,..} if payload==vec![255;32768])
    );
    for hex in ["f", "FF", "zz"] {
        let wire = format!(
            r#"{{"operation":"gameplay","kind":1,"player":7,"payload":"{hex}","snapshot":null,"cancelled":false}}"#
        );
        assert!(serde_json::from_str::<Request>(&wire).is_err());
    }
    let oversized = Request::Gameplay {
        kind: 1,
        world: None,
        player: 7,
        payload: vec![0; 32769],
        snapshot: None,
        cancelled: false,
    };
    assert!(serde_json::to_vec(&oversized).is_err());
}

#[test]
fn controlled_writes_are_scoped_queued_and_discarded_on_callback_failure() {
    let (_d, m) = plugin(
        r#"function on_command(name)
      aetheris.player_set_food('2','7',8)
      aetheris.entity_set_motion('2','9223372036854775817',0.2,0,0)
      aetheris.world_set_time('2',6000)
      aetheris.player_set_health('2','7',14.25)
      aetheris.entity_set_health('2','9223372036854775817',2.125)
      assert(not pcall(function()aetheris.player_set_food('2','8',8)end))
      assert(not pcall(function()aetheris.world_set_time('3',6000)end))
      assert(not pcall(function()aetheris.entity_set_motion('2','9223372036854775817',0/0,0,0)end))
      assert(not pcall(function()aetheris.world_set_time('02',6000)end))
    end"#,
        "",
        "players_write=true\nentities_write=true\nworld_write=true",
    );
    let s = snapshot();
    let response = m
        .command_with_snapshot("plataforma", 7, &[], Some(&s))
        .unwrap()
        .unwrap();
    assert!(response.ok);
    let writes = m.drain_mutations();
    assert_eq!(writes.len(), 5);
    assert_eq!(writes[1].target, (1 << 63) + 9);
    assert!(m.drain_mutations().is_empty());
    let (_d, m) = plugin(
        "function on_command() aetheris.player_set_food('2','7',8); error('falha') end",
        "",
        "players_write=true",
    );
    assert!(
        m.command_with_snapshot("plataforma", 7, &[], Some(&s))
            .is_err()
    );
    assert!(m.drain_mutations().is_empty());
    let (_d, m) = plugin(
        "function on_command() assert(not pcall(function()aetheris.player_set_food('2','7',8)end)) end",
        "",
        "",
    );
    assert!(
        m.command_with_snapshot("plataforma", 7, &[], Some(&s))
            .unwrap()
            .is_some()
    );
    assert!(m.drain_mutations().is_empty());
}
#[test]
fn background_writes_have_world_but_never_inherit_command_player_and_rebase_tasks() {
    let (_d, m) = plugin(
        r#"function on_command()end
      function on_task(id)
        assert(aetheris.world_id()=='2');aetheris.world_set_time('2',12000)
        assert(not pcall(function()aetheris.player_set_food('2','7',8)end))
      end"#,
        "aetheris.task_schedule(5,0)",
        "tasks=true\nworld_read=true\nworld_write=true\nplayers_write=true",
    );
    m.rebase(100).unwrap();
    let world = WorldSnapshot {
        world: 2,
        blocks: vec![],
        access: AccessSnapshot::default(),
    };
    m.tick_with_world(104, world.clone()).unwrap();
    m.fence().unwrap();
    assert!(m.drain_mutations().is_empty());
    m.tick_with_world(105, world).unwrap();
    m.fence().unwrap();
    let writes = m.drain_mutations();
    assert_eq!(writes.len(), 1);
    assert_eq!(writes[0].code, 14);
}
