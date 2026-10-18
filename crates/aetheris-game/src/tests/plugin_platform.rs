//! Regressões no proprietário real da simulação, antes de saúde/terreno/entidades.
use super::*;
fn veto(game: &mut Game, kind: i32) {
    let mut manifest: aetheris_plugin_api::Manifest =
        toml::from_str(include_str!("../../../../plugins/hello-world/plugin.toml")).unwrap();
    manifest.permissions.events = true;
    manifest.permissions.entities_read = true;
    manifest.permissions.inventory_read = true;
    let wat = format!(
        r#"(module
(import "aetheris" "subscribe_event"(func $sub(param i32 i32)(result i32)))
(memory(export "memory")1)
(func(export "on_load"))(func(export "on_enable")i32.const {kind} i32.const 0 call $sub drop)
(func(export "on_disable"))(func(export "on_unload"))(func(export "on_error"))
(func(export "on_event")(param i32 i64)(result i32)i32.const 1))"#
    );
    if let Some(m) = game.plugins.as_mut() {
        m.install(manifest, wat.as_bytes()).unwrap();
    } else {
        let mut m = PluginManager::new().unwrap();
        m.install(manifest, wat.as_bytes()).unwrap();
        game.install_plugins(m).unwrap();
    }
}
#[test]
fn wasm_damage_veto_precedes_health_armor_and_death() {
    let (_d, mut game, _side) = setup();
    let id = ConnectionId(1);
    veto(&mut game, 15);
    joined(&mut game, id);
    game.players.get_mut(&id).unwrap().survival = true;
    veto(&mut game, 15);
    let before = game.players[&id].vitals.health;
    game.hurt(id, 200, DamageCause::Command);
    assert_eq!(game.players[&id].vitals.health, before);
    assert_eq!(game.plugin_manager().unwrap().active_count(), 1);
}
#[test]
fn all_previously_native_decisions_reach_wasm_and_keep_cancellation() {
    let (_d, mut game, _side) = setup();
    let id = ConnectionId(1);
    veto(&mut game, 17);
    joined(&mut game, id);
    let event = EntityInteractEvent {
        player: id.0,
        entity: (1 << 63) + 1,
        interaction: EntityInteraction::Feed,
        cancelled: false,
    };
    assert!(game.plugin_interact(&event, false));
    veto(&mut game, 18);
    let event = EntityBreedEvent {
        parents: [(1 << 63) + 2, (1 << 63) + 1],
        kind: 10,
        cancelled: false,
    };
    assert!(game.plugin_breed(&event, false));
    veto(&mut game, 19);
    let event = EntityItemPickupEvent {
        collector: (1 << 63) + 1,
        item_entity: (1 << 63) + 2,
        count: 1,
        cancelled: false,
    };
    assert!(game.plugin_pickup(&event, false));
    veto(&mut game, 20);
    let event = SignChangeEvent {
        player: id.0,
        position: [0, 4, 0],
        lines: ["Brasil".into(), String::new(), String::new(), String::new()],
        cancelled: false,
    };
    assert!(game.plugin_sign(&event, false));
    assert_eq!(game.plugin_manager().unwrap().active_count(), 1);
}
#[test]
fn inventory_snapshot_contains_authoritative_slots_and_has_no_foreign_sender() {
    let (_d, mut game, _side) = setup();
    let id = ConnectionId(1);
    veto(&mut game, 15);
    joined(&mut game, id);
    game.players.get_mut(&id).unwrap().inventory[3] = ItemStack {
        id: 1,
        count: 4,
        ..Default::default()
    };
    veto(&mut game, 15);
    let s = game.plugin_snapshot(PlayerHandle::new(1).unwrap()).unwrap();
    assert!(s.valid_for(PlayerHandle::new(1)));
    assert!(!s.valid_for(PlayerHandle::new(2)));
    assert_eq!(s.access.inventory.len(), 40);
    let slot = s
        .access
        .inventory
        .iter()
        .find(|s| s.area == 0 && s.slot == 3)
        .unwrap();
    assert_eq!(&slot.item[..5], &[1, 0, 4, 0, 0]);
    assert_eq!(s.access.sender.unwrap().player, 1);
}
