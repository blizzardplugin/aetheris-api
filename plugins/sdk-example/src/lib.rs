//! Plugin Rust completo usando o SDK guest, sem WASI.
#![no_std]
use aetheris_sdk::{
    CommandMap, CommandSender, Entity, Event, EventKind, EventManager, Inventory, InventoryAction,
    InventoryTransaction, Logger, Player, TaskScheduler,
};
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
        || EventManager::subscribe(EventKind::InventoryTransaction, 0).is_err()
        || TaskScheduler::schedule(20, 0).is_err()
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
pub extern "C" fn on_task(_: i32) {
    let _ = Logger::info("Tarefa WASM executada dentro das cotas.");
}
#[unsafe(no_mangle)]
pub extern "C" fn on_command(_: i32) {
    let sender = CommandSender::id();
    if sender != 0 {
        if Inventory(Player(sender)).slot(0, 0).is_err() {
            core::arch::wasm32::unreachable();
        }
        if let Some(entity) = Entity::at(0) {
            let Some(world) = aetheris_sdk::World::current() else {
                core::arch::wasm32::unreachable();
            };
            if entity.read(world).is_err() {
                core::arch::wasm32::unreachable();
            }
        }
    }
    let _ = Logger::info("Engenharia brasileira. Desempenho sem fronteiras.");
}
#[unsafe(no_mangle)]
pub extern "C" fn on_event(kind: i32, handle: i64) -> i32 {
    if kind == EventKind::InventoryTransaction as i32 {
        let mut buffer = [0; 32768];
        let Ok(bytes) = Event::read(&mut buffer) else {
            return 1;
        };
        let Ok(transaction) = InventoryTransaction::parse(bytes) else {
            return 1;
        };
        for change in transaction.changes() {
            for item in [change.before, change.after] {
                if item.properties.external_nbt != [0; 16] {
                    let mut header = [0; 3];
                    if aetheris_sdk::legacy::HistoricalNbt::item(
                        item.properties.external_nbt,
                        0,
                        &mut header,
                    ) != Ok(3)
                        || header != [10, 0, 0]
                    {
                        return 1;
                    }
                    let _ = Logger::info("NBT histórico consultado pela API guest.");
                }
            }
        }
        // Política opcional de exemplo: diamantes/capacete, tábuas por crafting e coleta de água.
        return i32::from(
            transaction.action() == InventoryAction::Bucket
                || transaction
                    .changes()
                    .any(|change| match transaction.action() {
                        InventoryAction::Creative | InventoryAction::Administrative => {
                            matches!(change.after.id, 264 | 310)
                        }
                        InventoryAction::Crafting => {
                            change.after.id == 5
                                && (change.before.id != 5
                                    || change.after.count > change.before.count)
                        }
                        InventoryAction::Bucket => true,
                        InventoryAction::Transfer
                        | InventoryAction::Block
                        | InventoryAction::Consume
                        | InventoryAction::Combat
                        | InventoryAction::Drop
                        | InventoryAction::Pickup
                        | InventoryAction::Projectile
                        | InventoryAction::Animal
                        | InventoryAction::Vehicle => false,
                    }),
        );
    }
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
