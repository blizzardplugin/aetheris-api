//! Chamadas intermediárias ao host; nenhuma operação abre arquivos ou sockets.
use aetheris_plugin_lua::{
    MAX_IPC_BYTES, Request,
    data::{DataCall, DataReply, WorkerMessage},
};
use mlua::{Lua, Table};
use std::io::{BufRead, Read, Write};
fn denied() -> mlua::Error {
    mlua::Error::RuntimeError("dados históricos: capacidade, caminho ou cota inválidos".into())
}
fn call(operation: DataCall) -> mlua::Result<DataReply> {
    let line = serde_json::to_vec(&WorkerMessage::Data {
        host_call: operation,
    })
    .map_err(|_| denied())?;
    let mut output = std::io::stdout().lock();
    output
        .write_all(&line)
        .and_then(|()| output.write_all(b"\n"))
        .and_then(|()| output.flush())
        .map_err(|_| denied())?;
    drop(output);
    let mut line = Vec::new();
    std::io::stdin()
        .lock()
        .take(MAX_IPC_BYTES as u64 + 1)
        .read_until(b'\n', &mut line)
        .map_err(|_| denied())?;
    if line.len() > MAX_IPC_BYTES || line.last() != Some(&b'\n') {
        return Err(denied());
    }
    match serde_json::from_slice::<Request>(&line).map_err(|_| denied())? {
        Request::DataReply(reply) if reply.ok => Ok(reply),
        _ => Err(denied()),
    }
}
pub(super) fn install(
    lua: &Lua,
    api: &Table,
    caps: &aetheris_plugin_api::Capabilities,
) -> mlua::Result<()> {
    for (name, historical) in [("legacy_data", false), ("historical_nbt", true)] {
        let allowed = if historical {
            caps.historical_nbt
        } else {
            caps.legacy_data
        };
        let prefix = name.to_owned();
        api.set(
            format!("{prefix}_size"),
            lua.create_function(move |_, path: String| {
                if !allowed {
                    return Err(denied());
                }
                call(DataCall::Read {
                    path,
                    historical,
                    offset: 0,
                    size: None,
                })
                .map(|r| r.size)
            })?,
        )?;
        api.set(
            format!("{prefix}_read"),
            lua.create_function(move |lua, (path, offset, size): (String, usize, usize)| {
                if !allowed || size > 4096 {
                    return Err(denied());
                }
                let r = call(DataCall::Read {
                    path,
                    historical,
                    offset,
                    size: Some(size),
                })?;
                lua.create_string(r.bytes)
            })?,
        )?;
    }
    let allowed = caps.legacy_data;
    api.set(
        "legacy_data_write",
        lua.create_function(move |_, (path, bytes): (String, mlua::LuaString)| {
            if !allowed {
                return Err(denied());
            }
            let bytes = bytes.as_bytes();
            if bytes.len() > 1048576 {
                return Err(denied());
            }
            if bytes.is_empty() {
                call(DataCall::Write {
                    path,
                    offset: 0,
                    total: 0,
                    bytes: Vec::new(),
                })?;
            } else {
                for (offset, chunk) in bytes.chunks(32768).enumerate() {
                    call(DataCall::Write {
                        path: path.clone(),
                        offset: offset * 32768,
                        total: bytes.len(),
                        bytes: chunk.to_vec(),
                    })?;
                }
            }
            Ok(())
        })?,
    )?;
    Ok(())
}
