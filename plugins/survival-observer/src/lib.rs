use aetheris_sdk::{
    Event, EventKind, EventManager, InventoryTransaction, Logger, WorldTransaction,
};
#[unsafe(no_mangle)]
pub extern "C" fn on_load() {}
#[unsafe(no_mangle)]
pub extern "C" fn on_enable() {
    EventManager::subscribe(EventKind::InventoryTransaction, 0).expect("inventory hook");
    EventManager::subscribe(EventKind::WorldTransaction, 0).expect("world hook");
}
#[unsafe(no_mangle)]
pub extern "C" fn on_event(kind: i32, actor: i64) -> i32 {
    let mut bytes = [0u8; 32768];
    let Ok(data) = Event::read(&mut bytes) else {
        return 1;
    };
    match kind {
        6 => {
            let Ok(event) = InventoryTransaction::parse(data) else {
                return 1;
            };
            if event.changes().any(|c| {
                c.before.properties != Default::default()
                    || c.after.properties != Default::default()
            }) {
                Logger::info("SDK item properties parsed").expect("log");
            }
            let tagged = event
                .changes()
                .any(|c| c.before.enchantments != [0; 25] || c.after.enchantments != [0; 25]);
            if tagged {
                Logger::info("SDK inventory enchantments parsed").expect("log");
            }
            i32::from(actor == 0)
        }
        7 => {
            let Ok(event) = WorldTransaction::parse(data) else {
                return 1;
            };
            if event.changes().any(|c| {
                c.before.properties != Default::default()
                    || c.after.properties != Default::default()
            }) {
                Logger::info("SDK world properties parsed").expect("log");
            }
            if event.changes().next().is_none() {
                return 1;
            }
            Logger::info("SDK world transaction parsed, actor zero").expect("log");
            i32::from(actor != 0)
        }
        _ => 0,
    }
}
#[unsafe(no_mangle)]
pub extern "C" fn on_disable() {}
#[unsafe(no_mangle)]
pub extern "C" fn on_unload() {}
#[unsafe(no_mangle)]
pub extern "C" fn on_error() {}
