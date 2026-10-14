//! Plugin Rust completo usando o SDK guest, sem WASI.
#![no_std]
use aetheris_sdk::{CommandMap, EventKind, EventManager, Logger, Player};
#[panic_handler]
fn panic(_: &core::panic::PanicInfo<'_>) -> ! {
    core::arch::wasm32::unreachable()
}
// Nomes de exports são fixos pelo ABI; não colidem com símbolos do processo host.
#[unsafe(no_mangle)]
pub extern "C" fn on_load() {
    let _ = Logger::info("Plugin brasileiro carregado com SDK Rust.");
}
#[unsafe(no_mangle)]
pub extern "C" fn on_enable() {
    if CommandMap::register("brasil").is_err()
        || EventManager::subscribe(EventKind::Chat, 0).is_err()
    {
        core::arch::wasm32::unreachable();
    }
}
#[unsafe(no_mangle)]
pub extern "C" fn on_disable() {}
#[unsafe(no_mangle)]
pub extern "C" fn on_unload() {}
#[unsafe(no_mangle)]
pub extern "C" fn on_error() {}
#[unsafe(no_mangle)]
pub extern "C" fn on_tick(_: i64) {}
#[unsafe(no_mangle)]
pub extern "C" fn on_command(_: i32) {
    let _ = Logger::info("Engenharia brasileira. Desempenho sem fronteiras.");
}
#[unsafe(no_mangle)]
pub extern "C" fn on_event(_: i32, handle: i64) -> i32 {
    let player = Player(handle as u64);
    let mut name = [0u8; 64];
    if player.name(&mut name).is_err() {
        return 1;
    }
    let Ok(position) = player.position() else {
        return 1;
    };
    let Ok(world) = player.world() else {
        return 1;
    };
    let floor = |v: f32| {
        let i = v as i32;
        if v < i as f32 { i - 1 } else { i }
    };
    let below = [
        floor(position[0]),
        floor(position[1]) - 1,
        floor(position[2]),
    ];
    // A janela de chat contém os pés e o bloco imediatamente abaixo.
    if world.block(below).is_err() {
        return 1;
    }
    let _ = Logger::info("Player/World consultados com handles seguros.");
    0
}
