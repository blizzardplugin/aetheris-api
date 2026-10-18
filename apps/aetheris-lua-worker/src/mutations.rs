//! Adaptadores Lua tipados; IDs permanecem strings decimais até a validação no host.
use crate::context::Context;
use aetheris_plugin_api::{Capabilities, mutations::Mutation};
use mlua::{Lua, Table};
use std::{cell::RefCell, rc::Rc};
fn denied() -> mlua::Error {
    mlua::Error::RuntimeError("escrita fora de capacidade/contexto/cota".into())
}
fn id(text: &str) -> mlua::Result<u64> {
    let n = text.parse::<u64>().map_err(|_| denied())?;
    if n.to_string() != text {
        return Err(denied());
    }
    Ok(n)
}
fn admit(context: &RefCell<Context>, caps: &Capabilities, m: Mutation) -> mlua::Result<()> {
    let mut c = context.borrow_mut();
    if c.mutations.len() >= 16 || !m.authorized(caps, c.snapshot.as_ref(), c.world.as_ref()) {
        return Err(denied());
    }
    c.mutations.push(m);
    Ok(())
}
pub(super) fn install(
    lua: &Lua,
    api: &Table,
    context: Rc<RefCell<Context>>,
    caps: Capabilities,
) -> mlua::Result<()> {
    for (name, code) in [("player_set_health", 1), ("entity_set_health", 8)] {
        let c = context.clone();
        let cp = caps.clone();
        api.set(
            name,
            lua.create_function(move |_, (world, target, health): (String, String, f32)| {
                admit(
                    &c,
                    &cp,
                    Mutation {
                        code,
                        world: id(&world)?,
                        target: id(&target)?,
                        data: health.to_le_bytes().to_vec(),
                    },
                )
            })?,
        )?;
    }
    for (name, code) in [("player_set_food", 2), ("player_set_gamemode", 3)] {
        let c = context.clone();
        let caps = caps.clone();
        api.set(
            name,
            lua.create_function(move |_, (world, target, value): (String, String, u8)| {
                admit(
                    &c,
                    &caps,
                    Mutation {
                        code,
                        world: id(&world)?,
                        target: id(&target)?,
                        data: vec![value],
                    },
                )
            })?,
        )?;
    }
    for (name, code) in [
        ("player_teleport", 4),
        ("player_set_motion", 5),
        ("entity_set_motion", 9),
        ("entity_teleport", 10),
    ] {
        let c = context.clone();
        let caps = caps.clone();
        api.set(
            name,
            lua.create_function(
                move |_, (world, target, x, y, z): (String, String, f32, f32, f32)| {
                    admit(
                        &c,
                        &caps,
                        Mutation {
                            code,
                            world: id(&world)?,
                            target: id(&target)?,
                            data: [x, y, z].into_iter().flat_map(f32::to_le_bytes).collect(),
                        },
                    )
                },
            )?,
        )?;
    }
    for (name, code) in [("player_clear_effects", 7), ("entity_close", 11)] {
        let c = context.clone();
        let caps = caps.clone();
        api.set(
            name,
            lua.create_function(move |_, (world, target): (String, String)| {
                admit(
                    &c,
                    &caps,
                    Mutation {
                        code,
                        world: id(&world)?,
                        target: id(&target)?,
                        data: vec![],
                    },
                )
            })?,
        )?;
    }
    let c = context.clone();
    let cp = caps.clone();
    api.set(
        "player_add_effect",
        lua.create_function(
            move |_, (world, target, effect, ticks, amplifier): (String, String, u8, u32, u8)| {
                let mut data = vec![effect, amplifier];
                data.extend(ticks.to_le_bytes());
                admit(
                    &c,
                    &cp,
                    Mutation {
                        code: 6,
                        world: id(&world)?,
                        target: id(&target)?,
                        data,
                    },
                )
            },
        )?,
    )?;
    let c = context.clone();
    let cp = caps.clone();
    api.set(
        "player_send_message",
        lua.create_function(move |_, (world, target, text): (String, String, String)| {
            admit(
                &c,
                &cp,
                Mutation {
                    code: 16,
                    world: id(&world)?,
                    target: id(&target)?,
                    data: text.into_bytes(),
                },
            )
        })?,
    )?;
    let c = context.clone();
    let cp = caps.clone();
    api.set(
        "world_set_time",
        lua.create_function(move |_, (world, time): (String, u32)| {
            admit(
                &c,
                &cp,
                Mutation {
                    code: 14,
                    world: id(&world)?,
                    target: 0,
                    data: time.to_le_bytes().to_vec(),
                },
            )
        })?,
    )?;
    let c = context.clone();
    let cp = caps.clone();
    api.set(
        "world_set_weather",
        lua.create_function(move |_, (world, kind, ticks): (String, u8, u32)| {
            let mut data = vec![kind];
            data.extend(ticks.to_le_bytes());
            admit(
                &c,
                &cp,
                Mutation {
                    code: 15,
                    world: id(&world)?,
                    target: 0,
                    data,
                },
            )
        })?,
    )?;
    let c = context.clone();
    let cp = caps.clone();
    api.set(
        "world_compare_set_block",
        lua.create_function(
            move |_,
                  (world, x, y, z, before_id, before_data, after_id, after_data): (
                String,
                i32,
                i32,
                i32,
                u8,
                u8,
                u8,
                u8,
            )| {
                let mut data: Vec<_> = [x, y, z].into_iter().flat_map(i32::to_le_bytes).collect();
                data.extend([before_id, before_data, after_id, after_data]);
                admit(
                    &c,
                    &cp,
                    Mutation {
                        code: 13,
                        world: id(&world)?,
                        target: 0,
                        data,
                    },
                )
            },
        )?,
    )?;
    let c = context.clone();
    let cp = caps.clone();
    api.set(
        "world_spawn_mob",
        lua.create_function(
            move |_, (world, kind, x, y, z): (String, u8, f32, f32, f32)| {
                let mut data = vec![kind];
                data.extend([x, y, z].into_iter().flat_map(f32::to_le_bytes));
                admit(
                    &c,
                    &cp,
                    Mutation {
                        code: 17,
                        world: id(&world)?,
                        target: 0,
                        data,
                    },
                )
            },
        )?,
    )?;
    let c = context.clone();
    let cp = caps.clone();
    api.set("player_set_sign",lua.create_function(move|_,(world,target,x,y,z,lines):(String,String,i32,i32,i32,[String;4])|{let mut data:Vec<_>=[x,y,z].into_iter().flat_map(i32::to_le_bytes).collect();for line in lines{if line.len()>96{return Err(denied());}data.extend((line.len()as u16).to_le_bytes());data.extend(line.as_bytes());}admit(&c,&cp,Mutation{code:18,world:id(&world)?,target:id(&target)?,data})})?)?;
    let c = context.clone();
    let cp = caps.clone();
    api.set(
        "entity_add_effect",
        lua.create_function(
            move |_, (world, target, effect, ticks, amplifier): (String, String, u8, u32, u8)| {
                let mut data = vec![effect, amplifier];
                data.extend(ticks.to_le_bytes());
                admit(
                    &c,
                    &cp,
                    Mutation {
                        code: 19,
                        world: id(&world)?,
                        target: id(&target)?,
                        data,
                    },
                )
            },
        )?,
    )?;
    let c = context.clone();
    let cp = caps.clone();
    api.set(
        "entity_clear_effects",
        lua.create_function(move |_, (world, target): (String, String)| {
            admit(
                &c,
                &cp,
                Mutation {
                    code: 20,
                    world: id(&world)?,
                    target: id(&target)?,
                    data: vec![],
                },
            )
        })?,
    )?;
    let c = context;
    let cp = caps;
    api.set(
        "inventory_set_slots",
        lua.create_function(
            move |_, (world, target, changes): (String, String, Table)| {
                if changes.raw_len() == 0 || changes.raw_len() > 16 {
                    return Err(denied());
                }
                let mut data = vec![changes.raw_len() as u8];
                for value in changes.sequence_values::<Table>() {
                    let t = value?;
                    let area: u8 = t.get("area")?;
                    let slot: u8 = t.get("slot")?;
                    let before: mlua::LuaString = t.get("before")?;
                    let after: mlua::LuaString = t.get("after")?;
                    let size = aetheris_plugin_api::mutations::ITEM_BYTES;
                    if before.as_bytes().len() != size || after.as_bytes().len() != size {
                        return Err(denied());
                    }
                    data.extend([area, slot]);
                    data.extend_from_slice(&before.as_bytes());
                    data.extend_from_slice(&after.as_bytes());
                }
                admit(
                    &c,
                    &cp,
                    Mutation {
                        code: 12,
                        world: id(&world)?,
                        target: id(&target)?,
                        data,
                    },
                )
            },
        )?,
    )?;
    Ok(())
}
