//! Exercita o processo real e o supervisor, incluindo falhas de VM e restrição de syscalls.
#![cfg(all(target_os = "linux", target_arch = "x86_64"))]
use aetheris_plugin_lua::{LuaManager, Request, Response};
use std::{
    io::{BufRead, BufReader, Write},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::{Duration, Instant},
};
fn worker() -> &'static Path {
    Path::new(env!("CARGO_BIN_EXE_aetheris-lua-worker"))
}
fn metadata() -> aetheris_plugin_api::Manifest {
    toml_manifest()
}
fn toml_manifest() -> aetheris_plugin_api::Manifest {
    serde_json::from_value(serde_json::json!({"name":"LuaTest","version":"1","author":"Brasil","description":"Teste isolado","api_version":1,"runtime":"lua","permissions":{"commands":true},"limits":{"memory_mb":4,"execution_fuel":10000}})).unwrap()
}
fn source(body: &str) -> String {
    format!(
        "function on_load() end\nfunction on_enable() aetheris.register_command('teste') end\nfunction on_disable() end\nfunction on_unload() end\nfunction on_error() end\nfunction on_tick(_) end\nfunction on_command(_) {body} end"
    )
}
fn exchange(source: String) -> (Response, Response) {
    let mut process = Command::new(worker())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut input = process.stdin.take().unwrap();
    let mut output = BufReader::new(process.stdout.take().unwrap());
    let mut send = |r: Request| {
        writeln!(input, "{}", serde_json::to_string(&r).unwrap()).unwrap();
        input.flush().unwrap();
        let mut line = String::new();
        output.read_line(&mut line).unwrap();
        serde_json::from_str::<Response>(&line).unwrap()
    };
    let initialized = send(Request::Initialize {
        manifest: metadata(),
        source,
    });
    let response = send(Request::Command {
        name: "teste".into(),
    });
    if response.ok {
        let _ = send(Request::Shutdown);
    }
    assert!(process.wait().unwrap().success());
    (initialized, response)
}
#[test]
fn syscall_probe_denies_files_network_and_exec() {
    let output = Command::new(worker())
        .arg("--sandbox-probe")
        .output()
        .unwrap();
    assert!(output.status.success());
    let json: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(json["filesystem_denied"], true);
    assert_eq!(json["network_denied"], true);
    assert_eq!(json["execution_denied"], true);
}
#[test]
fn commands_lifecycle_and_unsafe_libraries_removed() {
    let (init, reply) = exchange(source(
        "assert(io==nil and os==nil and package==nil and require==nil and ffi==nil and jit==nil and debug==nil); aetheris.log('Brasil isolado')",
    ));
    assert!(init.ok && reply.ok);
    assert_eq!(init.commands, vec!["teste"]);
    assert_eq!(reply.messages, vec!["Brasil isolado"]);
}
#[test]
fn infinite_loop_and_memory_exhaustion_contained() {
    for body in [
        "while true do end",
        "local huge=string.rep('x',64*1024*1024)",
    ] {
        let (init, reply) = exchange(source(body));
        assert!(init.ok);
        assert!(!reply.ok);
    }
}
#[test]
fn supervisor_timeout_does_not_block_caller_and_reaps_child() {
    let temp = tempfile::tempdir().unwrap();
    let manifest = PathBuf::from(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../plugins/lua-hello-world/plugin.toml"
    ));
    let module = temp.path().join("attack.lua");
    let text = source("while true do pcall(function() while true do end end) end")
        .replace("'teste'", "'luabrasil'");
    std::fs::write(&module, text).unwrap();
    let mut manager = LuaManager::load(worker(), &[(manifest, module)]).unwrap();
    let start = Instant::now();
    assert!(manager.command("luabrasil", 77).unwrap());
    assert!(start.elapsed() < Duration::from_millis(10));
    let deadline = Instant::now() + Duration::from_secs(3);
    loop {
        let output = manager.drain();
        if output.iter().any(|o| o.sender == 77) {
            let result = output.iter().find(|o| o.sender == 77).unwrap();
            assert!(result.failed);
            break;
        }
        assert!(Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(5));
    }
    manager.shutdown();
}
