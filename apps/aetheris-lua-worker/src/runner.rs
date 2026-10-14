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
    if source.len() > 32768
        || manifest.permissions.events
        || manifest.permissions.players_read
        || manifest.permissions.world_read
    {
        return Err("contrato Lua não suportado".into());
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
    lua.globals().set("aetheris", api)?;
    sandbox::apply()?;
    let initialized = (|| -> mlua::Result<()> {
        lua.load(&source).set_name("plugin").exec()?;
        for hook in ["on_load", "on_enable"] {
            lua.globals().get::<Function>(hook)?.call::<()>(())?;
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
        messages: std::mem::take(&mut *logs.borrow_mut()),
    })?;
    loop {
        remaining.set(manifest.limits.execution_fuel);
        let request = read(&mut input)?;
        let shutdown = matches!(request, Request::Shutdown);
        let result: mlua::Result<()> = match request {
            Request::Tick { tick } => lua
                .globals()
                .get::<Function>("on_tick")
                .and_then(|f| f.call(tick)),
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
        reply(Response {
            ok: result.is_ok(),
            commands: Vec::new(),
            messages: std::mem::take(&mut *logs.borrow_mut()),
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
        let filesystem = std::fs::File::open("/etc/passwd")
            .err()
            .is_some_and(|e| e.kind() == std::io::ErrorKind::PermissionDenied);
        let network = std::net::TcpListener::bind("127.0.0.1:0")
            .err()
            .is_some_and(|e| e.kind() == std::io::ErrorKind::PermissionDenied);
        let execution = std::process::Command::new("/bin/true")
            .status()
            .err()
            .is_some_and(|e| e.kind() == std::io::ErrorKind::PermissionDenied);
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
