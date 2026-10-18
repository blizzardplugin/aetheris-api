//! Serviço real host/worker, isolamento de namespaces e confirmação transacional.
#![cfg(any(
    all(target_os = "linux", target_arch = "x86_64"),
    all(target_os = "windows", target_arch = "x86_64")
))]
use aetheris_plugin_lua::{LuaManager, data::DataContext};
use std::{collections::BTreeMap, path::Path, sync::Arc};
fn context(world: u64) -> DataContext {
    DataContext {
        world,
        legacy: Arc::new(BTreeMap::from([
            (
                "HistoricoLua/estado.bin".into(),
                Arc::from(&b"a\0b\xff"[..]),
            ),
            ("Outro/secreto".into(), Arc::from(&b"segredo"[..])),
        ])),
        nbt: Arc::new(BTreeMap::from([(
            "entity/1".into(),
            Arc::from(&b"\x0a\0\0\0"[..]),
        )])),
    }
}
fn load(
    source: &str,
    caps: &str,
) -> (
    tempfile::TempDir,
    Result<LuaManager, aetheris_plugin_lua::LuaError>,
) {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(
        dir.path().join("plugin.toml"),
        format!(
            r#"name="HistoricoLua"
version="1"
author="Brasil"
description="Persistência histórica"
api_version=1
runtime="lua"
[permissions]
commands=true
{caps}
[limits]
memory_mb=32
execution_fuel=1000000
"#
        ),
    )
    .unwrap();
    std::fs::write(dir.path().join("plugin.lua"), source).unwrap();
    let manager = LuaManager::load_with_data(
        Path::new(env!("CARGO_BIN_EXE_aetheris-lua-worker")),
        &[(
            dir.path().join("plugin.toml"),
            dir.path().join("plugin.lua"),
        )],
        |_| Ok(()),
        context(7),
    );
    (dir, manager)
}
#[test]
fn binary_reads_nbt_empty_eof_and_successful_transaction() {
    let (_dir, manager) = load(
        r#"
function on_load()
 assert(aetheris.legacy_data_size('estado.bin')==4)
 assert(aetheris.legacy_data_read('estado.bin',0,4)=='a\0b\255')
 assert(aetheris.legacy_data_read('estado.bin',4,1)=='')
 assert(aetheris.historical_nbt_size('entity/1')==4)
 assert(aetheris.historical_nbt_read('entity/1',0,4)=='\10\0\0\0')
 aetheris.legacy_data_write('novo.bin','x\0y\255')
 assert(aetheris.legacy_data_read('novo.bin',0,4)=='x\0y\255')
 aetheris.legacy_data_write('vazio','')
 assert(aetheris.legacy_data_size('vazio')==0)
 assert(not pcall(aetheris.legacy_data_read,'../Outro/secreto',0,1))
 assert(not pcall(aetheris.legacy_data_size,'ausente'))
 assert(not pcall(aetheris.legacy_data_read,'estado.bin',5,1))
end
function on_enable() end
"#,
        "legacy_data=true\nhistorical_nbt=true",
    );
    let manager = manager.unwrap();
    assert!(manager.drain_data(8).is_empty());
    let writes = manager.drain_data(7);
    assert_eq!(writes.len(), 2);
    assert_eq!(writes[0].path, "HistoricoLua/novo.bin");
    assert_eq!(writes[0].bytes, b"x\0y\xff");
    assert_eq!(writes[1].bytes, b"");
    assert!(manager.drain_data(7).is_empty());
}
#[test]
fn initialization_failure_cannot_publish_partial_state() {
    let (_dir, manager) = load(
        "function on_load() aetheris.legacy_data_write('nao-confirmado','x'); error('falha') end",
        "legacy_data=true",
    );
    assert!(manager.is_err());
}
#[test]
fn capabilities_are_required_including_nbt() {
    let (_dir, manager) = load(
        r#"function on_load()
assert(not pcall(aetheris.legacy_data_size,'estado.bin'))
assert(not pcall(aetheris.legacy_data_write,'arquivo','x'))
assert(not pcall(aetheris.historical_nbt_size,'entity/1'))
end
function on_enable() end"#,
        "",
    );
    assert!(manager.unwrap().drain_data(7).is_empty());
}
#[test]
fn maximum_file_is_chunked_without_exceeding_ipc_line() {
    let (_dir, manager) = load(
        r#"function on_load()
local data=string.rep('a',1048576)
aetheris.legacy_data_write('grande',data)
assert(aetheris.legacy_data_size('grande')==1048576)
assert(aetheris.legacy_data_read('grande',1048575,1)=='a')
assert(not pcall(aetheris.legacy_data_write,'excesso',data..'a'))
end
function on_enable() end"#,
        "legacy_data=true",
    );
    let writes = manager.unwrap().drain_data(7);
    assert_eq!(writes.len(), 1);
    assert_eq!(writes[0].bytes.len(), 1048576);
}
#[test]
fn queued_callbacks_retain_world_and_read_their_own_confirmed_writes() {
    let (_dir, manager) = load(
        r#"
function on_load() end
function on_enable() aetheris.register_command('historico') end
function on_command(_)
 local size=aetheris.legacy_data_size('estado.bin')
 local old=aetheris.legacy_data_read('estado.bin',0,size)
 aetheris.legacy_data_write('estado.bin',old..'x')
end
"#,
        "legacy_data=true",
    );
    let manager = manager.unwrap();
    manager.command("historico", 100).unwrap();
    manager.set_data(context(8));
    manager.command("historico", 101).unwrap();
    manager.set_data(context(7));
    manager.command("historico", 102).unwrap();
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(3);
    let mut seen = 0;
    while seen < 3 {
        for output in manager.drain() {
            if output.sender >= 100 {
                assert!(!output.failed);
                seen += 1;
            }
        }
        assert!(std::time::Instant::now() < deadline);
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    let a = manager.drain_data(7);
    let b = manager.drain_data(8);
    assert_eq!(a.len(), 1);
    assert_eq!(b.len(), 1);
    assert_eq!(a[0].bytes, b"a\0b\xffxx");
    assert_eq!(b[0].bytes, b"a\0b\xffx");
}
#[test]
fn callback_error_discards_writes_and_disables_only_the_plugin() {
    let (_dir, manager) = load(
        r#"function on_load() end
function on_enable() aetheris.register_command('historico') end
function on_command(_) aetheris.legacy_data_write('falha','x');error('falhou') end"#,
        "legacy_data=true",
    );
    let manager = manager.unwrap();
    manager.command("historico", 123).unwrap();
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(3);
    loop {
        if let Some(output) = manager.drain().into_iter().find(|o| o.sender == 123) {
            assert!(output.failed);
            break;
        }
        assert!(std::time::Instant::now() < deadline);
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    assert!(manager.drain_data(7).is_empty());
}

#[test]
fn shutdown_uses_selected_world_instead_of_last_command_world() {
    let (_dir, manager) = load(
        r#"function on_load() end
function on_enable() end
function on_disable() aetheris.legacy_data_write('shutdown','final') end
function on_unload() end"#,
        "legacy_data=true",
    );
    let mut manager = manager.unwrap();
    manager.set_data(context(8));
    manager.shutdown();
    assert!(manager.drain_data(7).is_empty());
    let writes = manager.drain_data(8);
    assert_eq!(writes.len(), 1);
    assert_eq!(writes[0].bytes, b"final");
}
