//! Worker LuaJIT sem acesso ao engine/FS/rede, com quota de instruções e syscall allowlist.
use crate::sandbox;
use aetheris_plugin_lua::{MAX_IPC_BYTES, Request, Response};
use mlua::{Function, HookTriggers, Lua, LuaOptions, StdLib, VmState};
use std::{
    cell::{Cell, RefCell},
    io::{BufRead, BufReader, Read, Write},
    rc::Rc,
};
fn read(reader: &mut impl BufRead) -> Result<Request, Box<dyn std::error::Error>> {
    let mut bytes = Vec::new();
    reader
        .take(MAX_IPC_BYTES as u64 + 1)
        .read_until(b'\n', &mut bytes)?;
    if bytes.len() > MAX_IPC_BYTES || bytes.last() != Some(&b'\n') {
        return Err("linha IPC inválida".into());
    }
    Ok(serde_json::from_slice(&bytes)?)
}
fn reply(response: Response) -> Result<(), Box<dyn std::error::Error>> {
    let mut bytes = serde_json::to_vec(&response)?;
    if bytes.len() >= MAX_IPC_BYTES {
        return Err("resposta IPC excedeu cota".into());
    }
    bytes.push(b'\n');
    let mut out = std::io::stdout().lock();
    out.write_all(&bytes)?;
    out.flush()?;
    Ok(())
}
fn run() -> Result<(), Box<dyn std::error::Error>> {
    let mut input = BufReader::new(std::io::stdin());
    let Request::Initialize { manifest, source } = read(&mut input)? else {
        return Err("initialize obrigatório".into());
    };
    manifest.validate_for("lua")?;
    if source.len() > 32768 {
        return Err("fonte Lua excede cota".into());
    }
    sandbox::limits()?;
    let lua = Lua::new_with(
        StdLib::MATH | StdLib::TABLE | StdLib::STRING | StdLib::JIT,
        LuaOptions::default(),
    )?;
    lua.set_memory_limit(manifest.limits.memory_mb as usize * 1024 * 1024)?;
    lua.load("jit.off(); jit=nil; io=nil; os=nil; package=nil; debug=nil; require=nil; dofile=nil; loadfile=nil; load=nil; loadstring=nil; print=nil; collectgarbage=nil; coroutine=nil").exec()?;
    let remaining = Rc::new(Cell::new(manifest.limits.execution_fuel));
    let hook_budget = remaining.clone();
    lua.set_hook(
        HookTriggers::new().every_nth_instruction(1000),
        move |_, _| {
            let budget = hook_budget.get();
            if budget < 1000 {
                return Err(mlua::Error::RuntimeError("cota de instruções".into()));
            }
            hook_budget.set(budget - 1000);
            Ok(VmState::Continue)
        },
    )?;
    let logs = Rc::new(RefCell::new(Vec::<String>::new()));
    let commands = Rc::new(RefCell::new(Vec::<String>::new()));
    let registration = Rc::new(Cell::new(true));
    let api = lua.create_table()?;
    let context = Rc::new(RefCell::new(crate::context::Context::default()));
    let subscriptions = Rc::new(RefCell::new(std::collections::BTreeMap::new()));
    let tasks = Rc::new(RefCell::new(
        aetheris_plugin_api::guest_tasks::GuestTasks::default(),
    ));
    crate::context::install(
        &lua,
        &api,
        &manifest.permissions,
        context.clone(),
        subscriptions.clone(),
        registration.clone(),
        tasks.clone(),
    )?;
    crate::mutations::install(&lua, &api, context.clone(), manifest.permissions.clone())?;
    let messages = logs.clone();
    api.set(
        "log",
        lua.create_function(move |_, text: String| {
            if text.is_empty()
                || text.len() > 1024
                || text.chars().any(char::is_control)
                || messages.borrow().len() >= 32
            {
                return Err(mlua::Error::RuntimeError("cota de log".into()));
            }
            messages.borrow_mut().push(text);
            Ok(())
        })?,
    )?;
    let registered = commands.clone();
    let open = registration.clone();
    let allowed = manifest.permissions.commands;
    api.set(
        "register_command",
        lua.create_function(move |_, name: String| {
            if !allowed
                || !open.get()
                || ["stop", "status"].contains(&name.as_str())
                || name.is_empty()
                || name.len() > 32
                || !name.bytes().all(|b| b.is_ascii_lowercase() || b == b'_')
                || registered.borrow().len() >= 32
                || registered.borrow().contains(&name)
            {
                return Err(mlua::Error::RuntimeError("registro negado".into()));
            }
            registered.borrow_mut().push(name);
            Ok(())
        })?,
    )?;
    crate::historical::install(&lua, &api, &manifest.permissions)?;
    lua.globals().set("aetheris", api)?;
    sandbox::apply()?;
    let initialized = (|| -> mlua::Result<()> {
        lua.load(&source).set_name("plugin").exec()?;
        for hook in ["on_load", "on_enable"] {
            lua.globals().get::<Function>(hook)?.call::<()>(())?;
        }
        if manifest.permissions.tasks {
            lua.globals().get::<Function>("on_task")?;
        }
        if !subscriptions.borrow().is_empty() {
            lua.globals().get::<Function>("on_event")?;
        }
        Ok(())
    })();
    registration.set(false);
    if initialized.is_err() {
        reply(Response::default())?;
        return Ok(());
    }
    reply(Response {
        ok: true,
        commands: commands.borrow().clone(),
        subscriptions: subscriptions.borrow().clone(),
        messages: std::mem::take(&mut *logs.borrow_mut()),
        ..Response::default()
    })?;
    loop {
        remaining.set(manifest.limits.execution_fuel);
        let request = read(&mut input)?;
        let shutdown = matches!(request, Request::Shutdown);
        *context.borrow_mut() = crate::context::Context::default();
        let result: mlua::Result<()> = match request {
            Request::Fence => Ok(()),
            Request::Rebase { tick } => {
                tasks.borrow_mut().rebase(tick);
                Ok(())
            }
            Request::Tick { tick } | Request::ContextTick { tick, .. } => {
                (|| -> mlua::Result<()> {
                    if let Request::ContextTick { world, .. } = request {
                        if !world.valid() {
                            return Err(mlua::Error::RuntimeError("janela inválida".into()));
                        }
                        context.borrow_mut().world = Some(world);
                    }
                    tasks.borrow_mut().advance(tick);
                    while tasks.borrow().has_due() {
                        let id = tasks.borrow_mut().pop_due().expect("tarefa devida");
                        lua.globals().get::<Function>("on_task")?.call::<()>(id)?;
                    }
                    if let Some(f) = lua.globals().get::<Option<Function>>("on_tick")? {
                        f.call::<()>(tick)?;
                    }
                    Ok(())
                })()
            }
            Request::Gameplay {
                kind,
                world,
                player,
                payload,
                snapshot,
                cancelled,
            } => {
                if world.as_ref().is_some_and(|w| !w.valid())
                    || !manifest.permissions.events
                    || !subscriptions.borrow().contains_key(&kind)
                    || payload.len() > 32768
                    || snapshot.as_ref().is_some_and(|s| {
                        !s.valid_for(aetheris_plugin_api::PlayerHandle::new(player))
                    })
                {
                    Err(mlua::Error::RuntimeError("evento inválido".into()))
                } else {
                    *context.borrow_mut() = crate::context::Context {
                        world,
                        snapshot,
                        payload,
                        cancelled,
                        ..Default::default()
                    };
                    lua.globals()
                        .get::<Function>("on_event")
                        .and_then(|f| f.call::<mlua::Value>((kind, player.to_string(), cancelled)))
                        .and_then(|decision| match decision {
                            mlua::Value::Boolean(decision) => {
                                context.borrow_mut().cancelled |= decision;
                                Ok(())
                            }
                            _ => Err(mlua::Error::RuntimeError(
                                "on_event deve retornar booleano".into(),
                            )),
                        })
                }
            }
            Request::ContextCommand {
                name,
                sender,
                args,
                snapshot,
            } => {
                if !commands.borrow().contains(&name)
                    || args.len() > 128
                    || args.iter().map(String::len).sum::<usize>() > 256
                    || snapshot.as_ref().is_some_and(|s| {
                        !s.valid_for(aetheris_plugin_api::PlayerHandle::new(sender))
                    })
                {
                    Err(mlua::Error::RuntimeError("comando inválido".into()))
                } else {
                    *context.borrow_mut() = crate::context::Context {
                        snapshot,
                        sender: Some(sender),
                        args,
                        ..Default::default()
                    };
                    lua.globals()
                        .get::<Function>("on_command")
                        .and_then(|f| f.call::<()>(name))
                }
            }
            Request::Command { name } => {
                if !commands.borrow().contains(&name) {
                    Err(mlua::Error::RuntimeError("comando não registrado".into()))
                } else {
                    lua.globals()
                        .get::<Function>("on_command")
                        .and_then(|f| f.call(name))
                }
            }
            Request::Shutdown => {
                let disable = lua
                    .globals()
                    .get::<Function>("on_disable")
                    .and_then(|f| f.call::<()>(()));
                let unload = lua
                    .globals()
                    .get::<Function>("on_unload")
                    .and_then(|f| f.call::<()>(()));
                disable.and(unload)
            }
            Request::DataReply(_) => Err(mlua::Error::RuntimeError(
                "resposta de dados fora de chamada".into(),
            )),
            Request::Initialize { .. } => {
                Err(mlua::Error::RuntimeError("initialize repetido".into()))
            }
        };
        if result.is_err() {
            let _ = lua
                .globals()
                .get::<Function>("on_error")
                .and_then(|f| f.call::<()>(()));
        }
        let cancelled = context.borrow().cancelled;
        reply(Response {
            mutations: if result.is_ok() {
                std::mem::take(&mut context.borrow_mut().mutations)
            } else {
                Vec::new()
            },
            ok: result.is_ok(),
            commands: Vec::new(),
            messages: std::mem::take(&mut *logs.borrow_mut()),
            cancelled,
            server_commands: if result.is_ok() {
                std::mem::take(&mut context.borrow_mut().server_commands)
            } else {
                Vec::new()
            },
            ..Response::default()
        })?;
        if result.is_err() || shutdown {
            break;
        }
    }
    Ok(())
}
pub fn main() -> std::process::ExitCode {
    if std::env::args().nth(1).as_deref() == Some("--sandbox-probe") {
        if sandbox::limits().and_then(|()| sandbox::apply()).is_err() {
            return std::process::ExitCode::FAILURE;
        }
        #[cfg(target_os = "linux")]
        let protected = std::path::PathBuf::from("/etc/passwd");
        #[cfg(target_os = "windows")]
        let protected = match std::env::args_os().nth(2) {
            Some(path) => std::path::PathBuf::from(path),
            None => return std::process::ExitCode::FAILURE,
        };
        let filesystem = std::fs::File::open(protected)
            .err()
            .is_some_and(|e| e.kind() == std::io::ErrorKind::PermissionDenied);
        let network = std::net::TcpListener::bind("127.0.0.1:0")
            .err()
            .is_some_and(|e| e.kind() == std::io::ErrorKind::PermissionDenied);
        #[cfg(target_os = "linux")]
        let program = std::path::PathBuf::from("/bin/true");
        #[cfg(target_os = "windows")]
        let program = std::env::current_exe().unwrap();
        let execution = std::process::Command::new(program).status().is_err();
        println!(
            "{}",
            serde_json::json!({"filesystem_denied":filesystem,"network_denied":network,"execution_denied":execution})
        );
        return if filesystem && network && execution {
            std::process::ExitCode::SUCCESS
        } else {
            std::process::ExitCode::FAILURE
        };
    }
    match run() {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(_) => std::process::ExitCode::FAILURE,
    }
}
