//! Executado no Windows real pelo job windows da CI, sem emulação de AppContainer.
#![cfg(all(target_os = "windows", target_arch = "x86_64"))]
use std::{
    io::{Read, Write},
    path::Path,
};
#[test]
fn appcontainer_denies_host_files_network_and_child_processes() {
    let directory = tempfile::tempdir().unwrap();
    let canary = directory.path().join("segredo.txt");
    std::fs::write(&canary, b"conteudo privado do host").unwrap();
    let mut worker = aetheris_lua_isolation::spawn_probe(
        Path::new(env!("CARGO_BIN_EXE_aetheris-lua-worker")),
        &canary,
    )
    .unwrap();
    drop(worker.stdin.take());
    let mut line = String::new();
    worker
        .stdout
        .take()
        .unwrap()
        .read_to_string(&mut line)
        .unwrap();
    worker.wait().unwrap();
    let report: serde_json::Value = serde_json::from_str(&line).unwrap();
    for key in ["filesystem_denied", "network_denied", "execution_denied"] {
        assert_eq!(report[key], true, "{key}: {report}");
    }
}
#[test]
fn direct_worker_without_os_sandbox_fails_closed() {
    let mut child = std::process::Command::new(env!("CARGO_BIN_EXE_aetheris-lua-worker"))
        .arg("--sandbox-probe")
        .stdin(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    // A sonda verifica o token e o job antes de aceitar código ou operações de I/O.
    if let Some(mut input) = child.stdin.take() {
        let _ = input.write_all(b"\n");
    }
    assert!(!child.wait().unwrap().success());
}
