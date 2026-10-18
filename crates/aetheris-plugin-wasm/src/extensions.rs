//! Imports com capacidade e janela explícitas; falha retorna -1/zero, nunca dados parciais.
use super::*;
pub(super) fn snapshot(s: &HostState) -> Option<&EngineSnapshot> {
    s.event
        .as_ref()
        .and_then(|e| e.snapshot.as_ref())
        .or(s.command_snapshot.as_ref())
}
fn access(s: &HostState) -> Option<&aetheris_plugin_api::access::AccessSnapshot> {
    snapshot(s).map(|s| &s.access).or_else(|| {
        s.event
            .as_ref()
            .and_then(|e| e.world.as_ref())
            .map(|w| &w.access)
            .or_else(|| s.world_context.as_ref().map(|w| &w.access))
    })
}
pub(super) fn link(linker: &mut Linker<HostState>, caps: &Capabilities) -> Result<(), PluginError> {
    if caps.players_write || caps.entities_write || caps.inventory_write || caps.world_write {
        linker
            .func_wrap(
                "aetheris",
                "mutation_write",
                |mut c: Caller<'_, HostState>, ptr: i32, len: i32| -> i32 {
                    use aetheris_plugin_api::mutations::*;
                    if ptr < 0 || !(17..=MAX_MUTATION_BYTES as i32).contains(&len) {
                        return -1;
                    }
                    let Some(memory) = c.get_export("memory").and_then(|e| e.into_memory()) else {
                        return -1;
                    };
                    let Some(end) = (ptr as usize).checked_add(len as usize) else {
                        return -1;
                    };
                    let Some(bytes) = memory.data(&c).get(ptr as usize..end) else {
                        return -1;
                    };
                    let Some(m) = Mutation::decode(bytes) else {
                        return -1;
                    };
                    let s = c.data();
                    if s.staged_mutations.len() >= MAX_MUTATIONS
                        || s.mutations.len() + s.staged_mutations.len() >= 64
                        || !m.authorized(
                            &s.permissions,
                            snapshot(s),
                            s.event
                                .as_ref()
                                .and_then(|e| e.world.as_ref())
                                .or(s.world_context.as_ref()),
                        )
                    {
                        return -1;
                    }
                    c.data_mut().staged_mutations.push(m);
                    0
                },
            )
            .map_err(runtime)?;
    }
    if caps.world_read {
        linker
            .func_wrap("aetheris", "world_id", |c: Caller<'_, HostState>| -> i64 {
                snapshot(c.data())
                    .map(|s| s.player.world.0.get())
                    .or_else(|| {
                        c.data()
                            .event
                            .as_ref()
                            .and_then(|e| e.world.as_ref())
                            .map(|w| w.world)
                            .or_else(|| c.data().world_context.as_ref().map(|w| w.world))
                    })
                    .unwrap_or(0) as i64
            })
            .map_err(runtime)?;
    }
    if caps.entities_read {
        linker
            .func_wrap(
                "aetheris",
                "entity_count",
                |c: Caller<'_, HostState>| -> i32 {
                    access(c.data()).map_or(-1, |s| s.entities.len() as i32)
                },
            )
            .map_err(runtime)?;
        linker
            .func_wrap(
                "aetheris",
                "entity_at",
                |c: Caller<'_, HostState>, index: i32| -> i64 {
                    access(c.data())
                        .and_then(|s| s.entities.get(index as usize))
                        .map_or(0, |e| e.id as i64)
                },
            )
            .map_err(runtime)?;
        linker
            .func_wrap(
                "aetheris",
                "entity_read",
                |mut c: Caller<'_, HostState>, world: i64, id: i64, ptr: i32, len: i32| -> i32 {
                    let bytes = access(c.data())
                        .and_then(|s| {
                            s.entities
                                .iter()
                                .find(|e| e.world == world as u64 && e.id == id as u64)
                        })
                        .map(|e| e.bytes());
                    bytes.map_or(-1, |b| write_snapshot(&mut c, ptr, len, &b))
                },
            )
            .map_err(runtime)?;
    }
    if caps.inventory_read {
        linker
            .func_wrap(
                "aetheris",
                "inventory_read",
                |mut c: Caller<'_, HostState>,
                 player: i64,
                 area: i32,
                 slot: i32,
                 ptr: i32,
                 len: i32|
                 -> i32 {
                    let bytes = snapshot(c.data())
                        .filter(|s| s.player.handle.get() == player as u64)
                        .and_then(|s| {
                            s.access
                                .inventory
                                .iter()
                                .find(|v| i32::from(v.area) == area && i32::from(v.slot) == slot)
                        })
                        .map(|v| v.item.clone());
                    bytes.map_or(-1, |b| write_snapshot(&mut c, ptr, len, &b))
                },
            )
            .map_err(runtime)?;
    }
    if caps.commands {
        linker
            .func_wrap("aetheris", "sender_id", |c: Caller<'_, HostState>| -> i64 {
                c.data()
                    .command_context
                    .as_ref()
                    .and_then(|(s, _)| *s)
                    .map_or(0, |p| p.get() as i64)
            })
            .map_err(runtime)?;
        linker
            .func_wrap(
                "aetheris",
                "sender_name",
                |mut c: Caller<'_, HostState>, ptr: i32, len: i32| -> i32 {
                    if c.data().command_context.is_none() {
                        return -1;
                    }
                    let name = snapshot(c.data())
                        .and_then(|s| s.access.sender.as_ref())
                        .map_or("Console", |s| s.name.as_str())
                        .as_bytes()
                        .to_vec();
                    write_snapshot(&mut c, ptr, len, &name)
                },
            )
            .map_err(runtime)?;
        linker
            .func_wrap(
                "aetheris",
                "sender_has_permission",
                |mut c: Caller<'_, HostState>, ptr: i32, len: i32| -> i32 {
                    let Some((sender, _)) = &c.data().command_context else {
                        return -1;
                    };
                    let console = sender.is_none();
                    let Some(node) = text(&mut c, ptr, len) else {
                        return -1;
                    };
                    if node.len() > 128 || node.chars().any(char::is_control) {
                        return -1;
                    }
                    if console {
                        return 1;
                    }
                    snapshot(c.data())
                        .and_then(|s| s.access.sender.as_ref())
                        .map_or(-1, |s| i32::from(s.permissions.contains(&node)))
                },
            )
            .map_err(runtime)?;
    }
    if caps.tasks {
        linker
            .func_wrap(
                "aetheris",
                "task_schedule",
                |mut c: Caller<'_, HostState>, delay: i64, period: i64| -> i32 {
                    if delay < 0 || period < 0 {
                        return 0;
                    }
                    c.data_mut().tasks.schedule(delay as u64, period as u64) as i32
                },
            )
            .map_err(runtime)?;
        linker
            .func_wrap(
                "aetheris",
                "task_cancel",
                |mut c: Caller<'_, HostState>, id: i32| -> i32 {
                    i32::from(c.data_mut().tasks.cancel(id as u32))
                },
            )
            .map_err(runtime)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    fn manifest() -> Manifest {
        toml::from_str(
            r#"name="Extensoes"
version="1"
author="Brasil"
description="Contrato"
api_version=1
runtime="wasm"
[permissions]
events=true
commands=true
entities_read=true
inventory_read=true
players_read=true
world_read=true
tasks=true
[limits]
memory_mb=4
execution_fuel=100000
"#,
        )
        .unwrap()
    }
    fn wat(imports: &str, enable: &str, callbacks: &str) -> String {
        let default_task = if callbacks.contains("on_task") {
            ""
        } else {
            r#"(func(export "on_task")(param i32))"#
        };
        format!(
            r#"(module {imports}
(memory (export "memory") 1)
(data (i32.const 0) "ok")
(func (export "on_load")) (func (export "on_enable") {enable})
(func (export "on_disable")) (func (export "on_unload")) (func (export "on_error"))
{callbacks}{default_task})"#
        )
    }
    #[test]
    fn scheduled_callbacks_work_without_tick_subscription_and_cancel_on_failure_or_reload() {
        let imports = r#"(import "aetheris" "task_schedule" (func $schedule (param i64 i64)(result i32)))
(import "aetheris" "task_cancel" (func $cancel (param i32)(result i32)))
(import "aetheris" "log" (func $log(param i32 i32)(result i32)))"#;
        let module = wat(
            imports,
            "i64.const 0 i64.const 2 call $schedule drop i64.const 0 i64.const 0 call $schedule call $cancel drop",
            r#"(func(export "on_task")(param i32) i32.const 0 i32.const 2 call $log drop)"#,
        );
        let mut m = PluginManager::new().unwrap();
        m.install(manifest(), module.as_bytes()).unwrap();
        assert!(m.tick(0).is_empty());
        assert!(m.drain_output().is_empty());
        assert!(m.tick(1).is_empty());
        assert_eq!(m.drain_output().len(), 1);
        m.tick(1);
        assert!(m.drain_output().is_empty());
        m.tick(100);
        assert_eq!(m.drain_output().len(), 1);
        let replacement = wat("", "", "");
        m.install(manifest(), replacement.as_bytes()).unwrap();
        m.tick(102);
        assert!(m.drain_output().is_empty());
        let trap = wat(
            imports,
            "i64.const 0 i64.const 1 call $schedule drop",
            r#"(func(export "on_task")(param i32) unreachable)"#,
        );
        m.install(manifest(), trap.as_bytes()).unwrap();
        assert_eq!(m.tick(103).len(), 1);
        assert_eq!(m.active_count(), 0);
        assert!(m.tick(104).is_empty());
        let mut denied = manifest();
        denied.permissions.tasks = false;
        assert!(m.install(denied, module.as_bytes()).is_err());
    }
    #[test]
    fn native_event_kind_and_world_are_preserved_and_invalid_payload_fails_closed() {
        let module = wat(
            r#"(import "aetheris" "subscribe_event"(func $sub(param i32 i32)(result i32)))
(import "aetheris" "event_read"(func $read(param i32 i32)(result i32)))"#,
            "i32.const 15 i32.const 0 call $sub drop",
            r#"(func(export "on_event")(param i32 i64)(result i32)
i32.const 0 i32.const 64 call $read i32.const 29 i32.ne if unreachable end
i32.const 0 i64.load i64.const 2 i64.ne if unreachable end i32.const 1)"#,
        );
        let mut m = PluginManager::new().unwrap();
        m.install(manifest(), module.as_bytes()).unwrap();
        let event = GameplayEvent::Native {
            world: aetheris_plugin_api::WorldHandle(std::num::NonZeroU64::new(2).unwrap()),
            event: aetheris_plugin_api::native::NativeEvent::Damage {
                entity: 1,
                amount: 3.0,
                cause: 1,
                source: 0,
            },
        };
        let r = m.dispatch_gameplay(&event, false);
        assert!(r.cancelled);
        assert_eq!(r.executed, 1);
        assert!(r.errors.is_empty());
        let bad = GameplayEvent::Native {
            world: aetheris_plugin_api::WorldHandle(std::num::NonZeroU64::new(2).unwrap()),
            event: aetheris_plugin_api::native::NativeEvent::Damage {
                entity: 0,
                amount: f32::NAN,
                cause: 0,
                source: 0,
            },
        };
        assert!(!m.dispatch_gameplay(&bad, false).errors.is_empty());
    }
}

#[cfg(test)]
mod read_tests {
    use super::*;
    #[test]
    fn getters_require_capabilities_and_expire_after_command() {
        let mut manifest: Manifest =
            toml::from_str(include_str!("../../../plugins/hello-world/plugin.toml")).unwrap();
        manifest.permissions.commands = true;
        manifest.permissions.entities_read = true;
        manifest.permissions.inventory_read = true;
        let wat = r#"(module
(import "aetheris" "register_command"(func $register(param i32 i32)(result i32)))
(import "aetheris" "sender_id"(func $sender(result i64)))
(import "aetheris" "entity_read"(func $entity(param i64 i64 i32 i32)(result i32)))
(import "aetheris" "inventory_read"(func $item(param i64 i32 i32 i32 i32)(result i32)))
(memory(export "memory") 1)(data(i32.const 0) "ler")
(func(export "on_load"))(func(export "on_enable")i32.const 0 i32.const 3 call $register drop)
(func(export "on_disable"))(func(export "on_unload"))(func(export "on_error"))
(func(export "on_command")(param i32)
 call $sender i64.const 7 i64.ne if unreachable end
 i64.const 2 i64.const -9223372036854775807 i32.const 128 i32.const 45 call $entity i32.const 45 i32.ne if unreachable end
 i64.const 3 i64.const -9223372036854775807 i32.const 128 i32.const 45 call $entity i32.const -1 i32.ne if unreachable end
 i64.const 7 i32.const 0 i32.const 0 i32.const 128 i32.const 4096 call $item i32.const 0 i32.lt_s if unreachable end
 i64.const 8 i32.const 0 i32.const 0 i32.const 128 i32.const 4096 call $item i32.const -1 i32.ne if unreachable end))"#;
        let mut m = PluginManager::new().unwrap();
        m.install(manifest.clone(), wat.as_bytes()).unwrap();
        let h = PlayerHandle::new(7).unwrap();
        let snapshot = EngineSnapshot {
            player: aetheris_plugin_api::PlayerSnapshot {
                handle: h,
                name: "Brasil".into(),
                position: [0.; 3],
                world: aetheris_plugin_api::WorldHandle(std::num::NonZeroU64::new(2).unwrap()),
            },
            blocks: vec![],
            access: aetheris_plugin_api::access::AccessSnapshot {
                entities: vec![aetheris_plugin_api::access::EntitySnapshot {
                    id: (1 << 63) + 1,
                    world: 2,
                    kind: 10,
                    position: [0.; 3],
                    velocity: [0.; 3],
                    health: 10.,
                }],
                inventory: vec![aetheris_plugin_api::access::SlotSnapshot {
                    area: 0,
                    slot: 0,
                    item: aetheris_plugin_api::ItemSnapshot::default().snapshot_bytes(),
                }],
                sender: None,
            },
        };
        assert!(
            m.command_with_snapshot("ler", Some(h), &[], Some(&snapshot))
                .unwrap()
        );
        let p = m.plugins.values_mut().next().unwrap();
        assert!(super::snapshot(p.store.data()).is_none());
        assert!(p.store.data().command_context.is_none());
        let mut denied = manifest;
        denied.permissions.entities_read = false;
        assert!(m.install(denied, wat.as_bytes()).is_err());
        assert_eq!(m.active_count(), 1);
    }
}
