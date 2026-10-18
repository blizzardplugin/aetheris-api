//! Lançamento do worker com fronteira de processo nativa por plataforma.
//! FFI fica confinada ao módulo Windows; o engine e o worker mantêm unsafe proibido.
#[cfg(windows)]
#[allow(unsafe_code)]
mod windows;
#[cfg(not(windows))]
pub use std::process::{Child, ChildStdin as Input};
#[cfg(windows)]
pub use windows::{Child, Input, spawn, spawn_probe, verify_worker};
/// Cria os pipes; no Linux o worker instala seccomp antes da fonte Lua.
#[cfg(not(windows))]
pub fn spawn(worker: &std::path::Path) -> std::io::Result<Child> {
    std::process::Command::new(worker)
        .env_clear()
        .current_dir("/")
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .spawn()
}
