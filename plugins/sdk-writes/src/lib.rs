//! Exemplo compilável de escrita com capacidade, sender e comparação do estado anterior.
#![no_std]
use aetheris_sdk::{
    CommandMap, CommandSender, Inventory, InventoryArea, InventoryChange, InventoryItem, Logger,
    Player, World,
};
#[panic_handler]
fn panic(_: &core::panic::PanicInfo<'_>) -> ! {
    core::arch::wasm32::unreachable()
}
#[unsafe(no_mangle)]
pub extern "C" fn on_load() {}
#[unsafe(no_mangle)]
pub extern "C" fn on_enable() {
    if CommandMap::register("sdkescrever").is_err() {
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
pub extern "C" fn on_command(_: i32) {
    let player = Player(CommandSender::id());
    let Some(world) = World::current() else {
        return;
    };
    let inventory = Inventory(player);
    let Ok(before) = inventory.slot(0, 0) else {
        core::arch::wasm32::unreachable();
    };
    if inventory
        .set_slots(
            world,
            &[InventoryChange {
                area: InventoryArea::Backpack,
                slot: 0,
                before,
                after: InventoryItem {
                    id: 265,
                    count: 3,
                    ..Default::default()
                },
            }],
        )
        .is_err()
        || player.set_gamemode(world, 0).is_err()
        || player.set_health(world, 19.9375).is_err()
        || player.set_food(world, 8).is_err()
        || player.add_effect(world, 1, 200, 0).is_err()
        || world.set_time(6000).is_err()
        || player
            .send_message(world, "Escritas SDK admitidas")
            .is_err()
    {
        core::arch::wasm32::unreachable();
    }
    let _ = Logger::info("Escritas SDK enfileiradas com contexto validado");
}
