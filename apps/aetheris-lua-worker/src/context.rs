//! API Lua da janela corrente; handles decimais evitam perda de u64 no LuaJIT.
use aetheris_plugin_api::{
    Capabilities, EngineSnapshot, GameplayEventKind, guest_tasks::GuestTasks,
};
use mlua::{Lua, LuaSerdeExt, Table};
use std::{cell::RefCell, collections::BTreeMap, rc::Rc};
#[derive(Default)]
pub(super) struct Context {
    pub mutations: Vec<aetheris_plugin_api::mutations::Mutation>,
    pub world: Option<aetheris_plugin_api::access::WorldSnapshot>,
    pub snapshot: Option<EngineSnapshot>,
    pub sender: Option<u64>,
    pub args: Vec<String>,
    pub payload: Vec<u8>,
    pub cancelled: bool,
    pub server_commands: Vec<String>,
}
fn denied() -> mlua::Error {
    mlua::Error::RuntimeError("capacidade, handle ou contexto indisponível".into())
}
pub(super) fn install(
    lua: &Lua,
    api: &Table,
    caps: &Capabilities,
    context: Rc<RefCell<Context>>,
    subscriptions: Rc<RefCell<BTreeMap<i32, i16>>>,
    registration: Rc<std::cell::Cell<bool>>,
    tasks: Rc<RefCell<GuestTasks>>,
) -> mlua::Result<()> {
    let write_context = context.clone();
    let write_caps = caps.clone();
    api.set(
        "mutation_write",
        lua.create_function(move |_, bytes: mlua::LuaString| {
            use aetheris_plugin_api::mutations::*;
            let m = Mutation::decode(&bytes.as_bytes()).ok_or_else(denied)?;
            let mut c = write_context.borrow_mut();
            if c.mutations.len() >= MAX_MUTATIONS
                || !m.authorized(&write_caps, c.snapshot.as_ref(), c.world.as_ref())
            {
                return Err(denied());
            }
            c.mutations.push(m);
            Ok(())
        })?,
    )?;
    let c = context.clone();
    let allowed = caps.world_read;
    api.set(
        "world_id",
        lua.create_function(move |_, ()| {
            if !allowed {
                return Err(denied());
            }
            let c = c.borrow();
            Ok(c.snapshot
                .as_ref()
                .map(|s| s.player.world.0.get())
                .or_else(|| c.world.as_ref().map(|w| w.world))
                .map(|w| w.to_string()))
        })?,
    )?;
    let c = context.clone();
    let allowed = caps.players_read;
    api.set(
        "player_name",
        lua.create_function(move |_, handle: String| {
            let c = c.borrow();
            let s = c
                .snapshot
                .as_ref()
                .filter(|s| allowed && s.player.handle.get().to_string() == handle)
                .ok_or_else(denied)?;
            Ok(s.player.name.clone())
        })?,
    )?;
    let c = context.clone();
    let allowed = caps.players_read;
    api.set(
        "player_position",
        lua.create_function(move |lua, handle: String| {
            let c = c.borrow();
            let s = c
                .snapshot
                .as_ref()
                .filter(|s| allowed && s.player.handle.get().to_string() == handle)
                .ok_or_else(denied)?;
            lua.to_value(&s.player.position)
        })?,
    )?;
    let c = context.clone();
    let allowed = caps.players_read;
    api.set(
        "player_world",
        lua.create_function(move |_, handle: String| {
            let c = c.borrow();
            let s = c
                .snapshot
                .as_ref()
                .filter(|s| allowed && s.player.handle.get().to_string() == handle)
                .ok_or_else(denied)?;
            Ok(s.player.world.0.get().to_string())
        })?,
    )?;
    let c = context.clone();
    let allowed = caps.world_read;
    api.set(
        "world_block",
        lua.create_function(move |_, (world, x, y, z): (String, i32, i32, i32)| {
            let c = c.borrow();
            if !allowed {
                return Err(denied());
            }
            let blocks = if let Some(s) = c
                .snapshot
                .as_ref()
                .filter(|s| s.player.world.0.get().to_string() == world)
            {
                &s.blocks
            } else if let Some(w) = c.world.as_ref().filter(|w| w.world.to_string() == world) {
                &w.blocks
            } else {
                return Err(denied());
            };
            Ok(blocks
                .iter()
                .find(|b| b.position == [x, y, z])
                .map_or(-1, |b| i32::from(b.id) | (i32::from(b.data) << 8)))
        })?,
    )?;
    let c = context.clone();
    let allowed = caps.entities_read;
    api.set(
        "entity_count",
        lua.create_function(move |_, ()| {
            let c = c.borrow();
            if !allowed {
                return Err(denied());
            }
            let access = c
                .snapshot
                .as_ref()
                .map(|s| &s.access)
                .or_else(|| c.world.as_ref().map(|w| &w.access))
                .ok_or_else(denied)?;
            Ok(access.entities.len())
        })?,
    )?;
    let c = context.clone();
    let allowed = caps.entities_read;
    api.set(
        "entity_at",
        lua.create_function(move |_, index: usize| {
            if !allowed {
                return Err(denied());
            }
            Ok({
                let c = c.borrow();
                c.snapshot
                    .as_ref()
                    .map(|s| &s.access)
                    .or_else(|| c.world.as_ref().map(|w| &w.access))
                    .and_then(|s| s.entities.get(index))
                    .map(|e| e.id.to_string())
            })
        })?,
    )?;
    let c = context.clone();
    let allowed = caps.entities_read;
    api.set(
        "entity_read",
        lua.create_function(move |lua, (world, id): (String, String)| {
            let c = c.borrow();
            let e = c
                .snapshot
                .as_ref()
                .map(|s| &s.access)
                .or_else(|| c.world.as_ref().map(|w| &w.access))
                .and_then(|s| {
                    s.entities
                        .iter()
                        .find(|e| allowed && e.id.to_string() == id && e.world.to_string() == world)
                })
                .ok_or_else(denied)?;
            let t = lua.create_table()?;
            t.set("id", e.id.to_string())?;
            t.set("world", e.world.to_string())?;
            t.set("kind", e.kind)?;
            t.set("position", lua.to_value(&e.position)?)?;
            t.set("velocity", lua.to_value(&e.velocity)?)?;
            t.set("health", e.health)?;
            Ok(t)
        })?,
    )?;
    let c = context.clone();
    let allowed = caps.inventory_read;
    api.set(
        "inventory_read",
        lua.create_function(move |lua, (player, area, slot): (String, u8, u8)| {
            let c = c.borrow();
            let s = c
                .snapshot
                .as_ref()
                .filter(|s| allowed && s.player.handle.get().to_string() == player)
                .ok_or_else(denied)?;
            let item = &s
                .access
                .inventory
                .iter()
                .find(|s| s.area == area && s.slot == slot)
                .ok_or_else(denied)?
                .item;
            if item.len() < 5 {
                return Err(denied());
            }
            let t = lua.create_table()?;
            t.set("id", u16::from_le_bytes([item[0], item[1]]))?;
            t.set("count", item[2])?;
            t.set("data", u16::from_le_bytes([item[3], item[4]]))?;
            t.set("bytes", lua.create_string(item)?)?;
            Ok(t)
        })?,
    )?;
    let c = context.clone();
    let allowed = caps.commands;
    api.set(
        "command_arg_count",
        lua.create_function(move |_, ()| {
            let c = c.borrow();
            if !allowed || c.sender.is_none() {
                return Err(denied());
            }
            Ok(c.args.len())
        })?,
    )?;
    let c = context.clone();
    let allowed = caps.commands;
    api.set(
        "sender_id",
        lua.create_function(move |_, ()| {
            if !allowed {
                return Err(denied());
            }
            Ok(c.borrow().sender.ok_or_else(denied)?.to_string())
        })?,
    )?;
    let c = context.clone();
    let allowed = caps.commands;
    api.set(
        "sender_name",
        lua.create_function(move |_, ()| {
            let c = c.borrow();
            if !allowed || c.sender.is_none() {
                return Err(denied());
            }
            Ok(c.snapshot
                .as_ref()
                .map_or("Console", |s| s.player.name.as_str())
                .to_owned())
        })?,
    )?;
    let c = context.clone();
    let allowed = caps.commands;
    api.set(
        "sender_has_permission",
        lua.create_function(move |_, node: String| {
            if node.is_empty() || node.len() > 128 || node.chars().any(char::is_control) {
                return Err(denied());
            }
            let c = c.borrow();
            if !allowed || c.sender.is_none() {
                return Err(denied());
            }
            Ok(c.sender == Some(0)
                || c.snapshot
                    .as_ref()
                    .and_then(|s| s.access.sender.as_ref())
                    .is_some_and(|s| s.permissions.contains(&node)))
        })?,
    )?;
    let c = context.clone();
    let allowed = caps.commands;
    api.set(
        "command_arg",
        lua.create_function(move |_, index: usize| {
            let c = c.borrow();
            if !allowed || c.sender.is_none() {
                return Err(denied());
            }
            Ok(c.args.get(index).cloned())
        })?,
    )?;
    let c = context.clone();
    let allowed = caps.server_commands;
    api.set(
        "dispatch_command",
        lua.create_function(move |_, line: String| {
            let mut c = c.borrow_mut();
            if !allowed
                || c.sender.is_none_or(|p| p == 0)
                || c.server_commands.len() >= 4
                || aetheris_plugin_api::commands::Invocation::parse(&line).is_err()
            {
                return Err(denied());
            }
            c.server_commands.push(line);
            Ok(())
        })?,
    )?;
    let c = context.clone();
    let allowed = caps.events;
    api.set(
        "event_cancelled",
        lua.create_function(move |_, ()| {
            let c = c.borrow();
            if !allowed || c.payload.is_empty() {
                return Err(denied());
            }
            Ok(c.cancelled)
        })?,
    )?;
    let c = context;
    let allowed = caps.events;
    api.set(
        "event_read",
        lua.create_function(move |lua, ()| {
            let c = c.borrow();
            if !allowed || c.payload.is_empty() {
                return Err(denied());
            }
            lua.create_string(&c.payload)
        })?,
    )?;
    let allowed = caps.events;
    api.set(
        "subscribe_event",
        lua.create_function(move |_, (kind, priority): (i32, i16)| {
            if !allowed
                || !registration.get()
                || GameplayEventKind::from_id(kind).is_none()
                || !(-1000..=1000).contains(&priority)
                || subscriptions.borrow().contains_key(&kind)
            {
                return Err(denied());
            }
            subscriptions.borrow_mut().insert(kind, priority);
            Ok(())
        })?,
    )?;
    let q = tasks.clone();
    let allowed = caps.tasks;
    api.set(
        "task_schedule",
        lua.create_function(move |_, (delay, period): (u64, u64)| {
            if !allowed {
                return Err(denied());
            }
            let id = q.borrow_mut().schedule(delay, period);
            if id == 0 {
                return Err(denied());
            }
            Ok(id)
        })?,
    )?;
    let allowed = caps.tasks;
    api.set(
        "task_cancel",
        lua.create_function(move |_, id: u32| {
            if !allowed {
                return Err(denied());
            }
            Ok(tasks.borrow_mut().cancel(id))
        })?,
    )?;
    Ok(())
}
