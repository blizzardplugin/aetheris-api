use super::*;
use crate::tests::{joined, setup};
use aetheris_plugin_api::PluginId;
fn actor(g: &mut Game, n: u64) -> ConnectionId {
    let id = ConnectionId(n);
    joined(g, id);
    let p = g.players.get_mut(&id).unwrap();
    p.position = pos([4.5, 4.0, 4.5]);
    p.survival = true;
    p.inventory = [ItemStack::default(); 36];
    g.config.gameplay.mob_spawning = false;
    id
}
fn item(id: u16, count: u8) -> ItemStack {
    ItemStack {
        id,
        count,
        ..Default::default()
    }
}
fn spawn(g: &mut Game, kind: u8) -> u64 {
    let id = g
        .new_entity(kind, [5.5, 4.0, 4.5], [0.0; 3], ItemStack::default(), 0)
        .unwrap();
    for p in g.players.values_mut() {
        p.seen_entities.insert(id);
    }
    id
}
fn step(g: &mut Game, ticks: usize) {
    for _ in 0..ticks {
        g.tick += 1;
        g.now += Duration::from_millis(50);
        g.tick_entities();
    }
}

#[test]
fn ridden_pig_cannot_be_captured_as_a_boat_passenger() {
    let (_d, mut g, _s) = setup();
    let id = actor(&mut g, 9001);
    let pig = spawn(&mut g, 12);
    g.dynamics.entities.get_mut(&pig).unwrap().mob = Some(aetheris_storage::MobState {
        saddled: Some(true),
        ..Default::default()
    });
    g.input(
        id,
        ClientPacket::Interact {
            action: 1,
            target: pig,
        },
    );
    assert_eq!(g.ridden_entity(id), Some(pig));
    let boat = spawn(&mut g, 90);
    let mut state = g.dynamics.entities[&boat].clone();
    g.vehicle_contacts(&mut state);
    assert_eq!(state.vehicle.as_ref().unwrap().passenger, None);
    assert_eq!(g.ridden_entity(id), Some(pig));
    g.shutdown().unwrap();
}

#[test]
fn cart_window_refuses_unreturnable_private_station_custody() {
    let (_d, mut g, _s) = setup();
    let id = actor(&mut g, 9001);
    let cart = spawn(&mut g, 98);
    let p = g.players.get_mut(&id).unwrap();
    p.inventory.fill(item(1, 64));
    p.station = Some(aetheris_storage::StationInventory {
        kind: 6,
        items: vec![
            inventory::stored(item(264, 1)),
            Default::default(),
            Default::default(),
        ],
    });
    g.interact_vehicle(id, cart);
    assert!(g.players[&id].container.is_none());
    assert_eq!(g.players[&id].station.as_ref().unwrap().items[0].id, 264);
    assert!(g.vehicle_items(cart).unwrap().iter().all(|i| i.id == 0));
    g.shutdown().unwrap();
}
#[test]
fn boat_two_seats_promotion_links_and_removal_release_all_riders() {
    let (_d, mut g, _s) = setup();
    let a = actor(&mut g, 9001);
    let b = actor(&mut g, 9002);
    let c = actor(&mut g, 9003);
    let boat = spawn(&mut g, 90);
    assert!(g.interact_vehicle(a, boat));
    assert!(g.interact_vehicle(b, boat));
    assert!(g.interact_vehicle(c, boat));
    assert_eq!(g.players[&a].vehicle_seat, 0);
    assert_eq!(g.players[&b].vehicle_seat, 1);
    assert_eq!(g.players[&c].riding, None);
    assert_ne!(g.players[&a].flags & 4, 0);
    assert!(g.leave_vehicle(a, false));
    assert_eq!(g.players[&b].vehicle_seat, 0);
    assert_eq!(g.players[&a].flags & 4, 0);
    g.remove_world_entity(boat);
    assert_eq!(g.players[&b].riding, None);
    assert_eq!(g.players[&b].flags & 4, 0);
    g.shutdown().unwrap();
}
#[test]
fn vehicle_visibility_range_and_native_interaction_veto_are_enforced() {
    let (_d, mut g, _s) = setup();
    let a = actor(&mut g, 9001);
    let boat = spawn(&mut g, 90);
    g.players.get_mut(&a).unwrap().seen_entities.clear();
    g.interact_vehicle(a, boat);
    assert_eq!(g.players[&a].riding, None);
    g.players.get_mut(&a).unwrap().seen_entities.insert(boat);
    g.events
        .entity_interact
        .register(PluginId(901), 0, false, |e| {
            e.cancelled = true;
            Ok(())
        })
        .unwrap();
    g.interact_vehicle(a, boat);
    assert_eq!(g.players[&a].riding, None);
    g.events.entity_interact.remove_owner(PluginId(901));
    g.players.get_mut(&a).unwrap().position.x = 100.0;
    g.interact_vehicle(a, boat);
    assert_eq!(g.players[&a].riding, None);
    g.shutdown().unwrap();
}
#[test]
fn boat_joystick_is_authoritative_bounded_and_stale_input_expires() {
    let (_d, mut g, _s) = setup();
    let a = actor(&mut g, 9001);
    for x in 1..15 {
        for z in 1..15 {
            g.world
                .set_block(x, 4, z, Block { id: 9, data: 0 })
                .unwrap();
        }
    }
    let boat = spawn(&mut g, 90);
    g.interact_vehicle(a, boat);
    g.vehicle_look(a, 0.0, 0.0);
    g.vehicle_input(
        a,
        game::PlayerInput {
            motion_x: 0.0,
            motion_y: 1000.0,
            jumping: false,
            sneaking: false,
            reserved_flags: 0,
        },
    );
    assert_eq!(g.players[&a].vehicle_input, [0.0, 1.0]);
    step(&mut g, 12);
    let e = &g.dynamics.entities[&boat];
    assert!(e.position[2] > 5.0, "{e:?}");
    assert!(e.motion[0].hypot(e.motion[2]) <= 0.4);
    assert!(e.position[1] > 4.0 && e.position[1] < 5.0);
    assert!((g.players[&a].position.z - e.position[2] - 0.2).abs() < 0.001);
    step(&mut g, 25);
    let e = &g.dynamics.entities[&boat];
    assert_eq!(g.driver(e).unwrap().1, [0.0; 2]);
    g.shutdown().unwrap();
}
#[test]
fn chest_cart_transfer_veto_and_destroy_preserve_real_items_and_tags() {
    let (_d, mut g, _s) = setup();
    let a = actor(&mut g, 9001);
    let cart = spawn(&mut g, 98);
    let mut diamond = item(264, 3);
    diamond.name[..3].copy_from_slice(b"BR!");
    g.dynamics
        .entities
        .get_mut(&cart)
        .unwrap()
        .vehicle
        .as_mut()
        .unwrap()
        .items[0] = inventory::stored(diamond);
    g.interact_vehicle(a, cart);
    let window = g.players[&a].container.as_ref().unwrap().window;
    assert_eq!(
        g.players[&a].container.as_ref().unwrap().vehicle,
        Some(cart)
    );
    g.events
        .vehicle_inventory
        .register(PluginId(902), 0, false, |e| {
            e.cancelled = true;
            Ok(())
        })
        .unwrap();
    g.conservative_slot(
        a,
        game::ContainerSlot {
            window,
            slot: 0,
            hotbar_hint: 65535,
            item: ItemStack::default(),
        },
    );
    g.conservative_slot(
        a,
        game::ContainerSlot {
            window: 0,
            slot: 0,
            hotbar_hint: 65535,
            item: diamond,
        },
    );
    assert_eq!(g.vehicle_items(cart).unwrap()[0], diamond);
    assert_eq!(g.players[&a].inventory[0].id, 0);
    let e = g.dynamics.entities[&cart].clone();
    assert!(!g.destroy_vehicle(&e, Some(a)));
    assert_eq!(g.dynamics.entities.len(), 1);
    g.events.vehicle_inventory.remove_owner(PluginId(902));
    g.conservative_slot(
        a,
        game::ContainerSlot {
            window,
            slot: 0,
            hotbar_hint: 65535,
            item: ItemStack::default(),
        },
    );
    g.conservative_slot(
        a,
        game::ContainerSlot {
            window: 0,
            slot: 0,
            hotbar_hint: 65535,
            item: diamond,
        },
    );
    assert_eq!(g.vehicle_items(cart).unwrap()[0].id, 0);
    assert_eq!(g.players[&a].inventory[0], diamond);
    assert!(g.destroy_vehicle(&g.dynamics.entities[&cart].clone(), Some(a)));
    g.remove_world_entity(cart);
    assert!(g.players[&a].container.is_none());
    let drops: Vec<_> = g.dynamics.entities.values().map(|e| e.item.id).collect();
    assert!(drops.contains(&328) && drops.contains(&54));
    assert!(!drops.contains(&264));
    g.shutdown().unwrap();
}
#[test]
fn hopper_cart_pickup_veto_and_persistence_keep_item_custody() {
    let (_d, mut g, _s) = setup();
    let cart = spawn(&mut g, 96);
    let dropped = g.spawn_item(item(264, 4), pos([5.5, 4.5, 4.5])).unwrap();
    g.events
        .vehicle_inventory
        .register(PluginId(903), 0, false, |e| {
            e.cancelled = true;
            Ok(())
        })
        .unwrap();
    step(&mut g, 4);
    assert!(g.dynamics.entities.contains_key(&dropped));
    assert_eq!(g.vehicle_items(cart).unwrap()[0].id, 0);
    g.events.vehicle_inventory.remove_owner(PluginId(903));
    step(&mut g, 4);
    assert!(!g.dynamics.entities.contains_key(&dropped));
    assert_eq!(g.vehicle_items(cart).unwrap()[0], item(264, 4));
    let snapshot = g.dynamics.snapshot();
    let restored = entities::Dynamics::load(snapshot.clone()).unwrap();
    assert_eq!(restored.snapshot(), snapshot);
    g.shutdown().unwrap();
}
#[test]
fn destroying_a_vehicle_in_survival_is_possible_and_passenger_removal_clears_links() {
    let (_d, mut g, _s) = setup();
    let a = actor(&mut g, 9001);
    let boat = spawn(&mut g, 90);
    for _ in 0..12 {
        g.attack_vehicle(a, boat);
        if !g.dynamics.entities.contains_key(&boat) {
            break;
        }
        step(&mut g, 5);
    }
    assert!(!g.dynamics.entities.contains_key(&boat));
    let cart = spawn(&mut g, 84);
    let mob = g.spawn_mob(10, pos([5.5, 4.0, 4.5])).unwrap();
    g.dynamics
        .entities
        .get_mut(&cart)
        .unwrap()
        .vehicle
        .as_mut()
        .unwrap()
        .passenger = Some(mob);
    g.remove_world_entity(mob);
    assert_eq!(
        g.dynamics.entities[&cart]
            .vehicle
            .as_ref()
            .unwrap()
            .passenger,
        None
    );
    g.shutdown().unwrap();
}

#[test]
fn dropper_and_block_hopper_transfer_with_cart_and_world_veto_before_either_side_changes() {
    let (_d, mut g, _s) = setup();
    let p = [4, 4, 4];
    g.world
        .set_block(4, 4, 4, Block { id: 125, data: 5 })
        .unwrap();
    g.add_container(p, aetheris_storage::ContainerKind::Dropper);
    g.container_at_mut(p).unwrap().items[0] = inventory::stored(item(264, 3));
    let cart = spawn(&mut g, 98);
    g.events
        .vehicle_inventory
        .register(PluginId(904), 0, false, |e| {
            e.cancelled = true;
            Ok(())
        })
        .unwrap();
    assert!(!g.activate_dispenser(p));
    assert_eq!(g.container_at(p).unwrap().items[0].count, 3);
    g.events.vehicle_inventory.remove_owner(PluginId(904));
    g.events
        .world_inventory
        .register(PluginId(905), 0, false, |e| {
            e.cancelled = true;
            Ok(())
        })
        .unwrap();
    assert!(!g.activate_dispenser(p));
    assert_eq!(g.vehicle_items(cart).unwrap()[0].id, 0);
    g.events.world_inventory.remove_owner(PluginId(905));
    assert!(g.activate_dispenser(p));
    assert_eq!(g.vehicle_items(cart).unwrap()[0], item(264, 1));
    assert_eq!(g.container_at(p).unwrap().items[0].count, 2);
    g.shutdown().unwrap();
}
#[test]
fn wasm_vehicle_inventory_and_boarding_veto_use_public_additive_events() {
    for event in [10, 11] {
        let (_d, mut g, _s) = setup();
        let mut manager = PluginManager::new().unwrap();
        let manifest: aetheris_plugin_api::Manifest =
            toml::from_str(include_str!("../../../../plugins/hello-world/plugin.toml")).unwrap();
        let wat = format!(
            r#"(module(import "aetheris" "subscribe_event"(func $s(param i32 i32)(result i32)))(memory(export "memory")1)(func(export "on_load"))(func(export "on_enable")i32.const {event} i32.const 0 call $s drop)(func(export "on_disable"))(func(export "on_unload"))(func(export "on_error"))(func(export "on_event")(param i32 i64)(result i32)i32.const 1))"#
        );
        manager.install(manifest, wat.as_bytes()).unwrap();
        g.install_plugins(manager).unwrap();
        let a = actor(&mut g, 9001);
        if event == 11 {
            let boat = spawn(&mut g, 90);
            g.interact_vehicle(a, boat);
            assert_eq!(g.players[&a].riding, None);
        } else {
            let cart = spawn(&mut g, 98);
            g.dynamics
                .entities
                .get_mut(&cart)
                .unwrap()
                .vehicle
                .as_mut()
                .unwrap()
                .items[0] = inventory::stored(item(264, 1));
            assert!(!g.destroy_vehicle(&g.dynamics.entities[&cart].clone(), None));
            assert_eq!(g.dynamics.entities.len(), 1);
        }
        g.shutdown().unwrap();
    }
}

#[test]
fn cart_rail_speed_braking_slope_activator_and_mob_passenger_are_real() {
    let (_d, mut g, _s) = setup();
    let cart = spawn(&mut g, 84);
    for x in 1..15 {
        g.world
            .set_block(x, 4, 4, Block { id: 27, data: 9 })
            .unwrap();
    }
    let mut e = g.dynamics.entities[&cart].clone();
    e.position = [5.5, 4.0625, 4.5];
    e.motion = [0.1, 0.0, 0.0];
    for _ in 0..10 {
        g.step_vehicle(&mut e);
    }
    assert!(e.motion[0] > 0.3 && e.motion[0] <= 0.4);
    for x in 1..15 {
        g.world
            .set_block(x, 4, 4, Block { id: 27, data: 1 })
            .unwrap();
    }
    for _ in 0..10 {
        g.step_vehicle(&mut e);
    }
    assert!(e.motion[0].abs() < 0.01);
    g.world
        .set_block(5, 4, 4, Block { id: 27, data: 10 })
        .unwrap();
    e.position = [5.5, 4.5625, 4.5];
    e.motion = [0.1, 0.0, 0.0];
    g.step_vehicle(&mut e);
    assert!(e.position[1] > 4.5625);
    let tnt = spawn(&mut g, 97);
    let mut e = g.dynamics.entities[&tnt].clone();
    e.position = [5.5, 4.0625, 4.5];
    g.world
        .set_block(5, 4, 4, Block { id: 126, data: 9 })
        .unwrap();
    g.step_vehicle(&mut e);
    assert_ne!(e.flags & 1, 0);
    assert_eq!(e.delay, 80);
    let mob = g.spawn_mob(10, pos([5.5, 4.0625, 4.5])).unwrap();
    g.dynamics
        .entities
        .get_mut(&cart)
        .unwrap()
        .vehicle
        .as_mut()
        .unwrap()
        .passenger = Some(mob);
    step(&mut g, 1);
    let c = &g.dynamics.entities[&cart];
    let m = &g.dynamics.entities[&mob];
    assert!((m.position[0] - c.position[0]).abs() < 0.001);
    assert!(g.dynamics.snapshot().valid());
    g.shutdown().unwrap();
}

#[test]
fn rail_curves_preserve_incoming_speed_and_ramps_do_not_ignore_ceiling_or_side_obstacles() {
    let (_d, mut g, _s) = setup();
    let id = spawn(&mut g, 84);
    let mut e = g.dynamics.entities[&id].clone();
    for shape in 6..=9 {
        g.world
            .set_block(
                5,
                4,
                4,
                Block {
                    id: 66,
                    data: shape,
                },
            )
            .unwrap();
        e.position = [5.5, 4.0625, 4.5];
        e.motion = [0.2, 0.0, 0.0];
        assert!(g.step_vehicle(&mut e));
        assert!(
            (e.motion[0].hypot(e.motion[2]) - 0.192).abs() < 0.0001,
            "shape {shape}: {:?}",
            e.motion
        );
    }
    g.world
        .set_block(5, 4, 4, Block { id: 66, data: 2 })
        .unwrap();
    g.world
        .set_block(6, 4, 4, Block { id: 1, data: 0 })
        .unwrap();
    g.world
        .set_block(6, 5, 4, Block { id: 66, data: 1 })
        .unwrap();
    assert!(g.vehicle_body_free(
        [5.8, 4.8625, 4.5],
        0.98,
        0.7,
        Some(([5, 4, 4], Block { id: 66, data: 2 }))
    ));
    // A perpendicular upper rail does not make its bed part of this ramp.
    g.world
        .set_block(6, 5, 4, Block { id: 66, data: 0 })
        .unwrap();
    assert!(!g.vehicle_body_free(
        [5.8, 4.8625, 4.5],
        0.98,
        0.7,
        Some(([5, 4, 4], Block { id: 66, data: 2 }))
    ));
    g.world
        .set_block(6, 5, 4, Block { id: 66, data: 1 })
        .unwrap();
    g.world
        .set_block(5, 5, 4, Block { id: 1, data: 0 })
        .unwrap();
    assert!(!g.vehicle_body_free(
        [5.8, 4.8625, 4.5],
        0.98,
        0.7,
        Some(([5, 4, 4], Block { id: 66, data: 2 }))
    ));
    g.world.set_block(5, 5, 4, Block::default()).unwrap();
    g.world
        .set_block(5, 4, 5, Block { id: 1, data: 0 })
        .unwrap();
    assert!(!g.vehicle_body_free(
        [5.5, 4.5, 4.9],
        0.98,
        0.7,
        Some(([5, 4, 4], Block { id: 66, data: 2 }))
    ));
    g.shutdown().unwrap();
}
#[test]
fn boat_currents_move_unridden_boat_and_landing_damage_is_cancellable_and_persistent() {
    let (_d, mut g, _s) = setup();
    let id = spawn(&mut g, 90);
    let mut e = g.dynamics.entities[&id].clone();
    for x in 3..=7 {
        for z in 3..=6 {
            g.world
                .set_block(
                    x,
                    4,
                    z,
                    Block {
                        id: 8,
                        data: (x - 3) as u8,
                    },
                )
                .unwrap();
        }
    }
    e.position = [5.5, 4.0, 4.5];
    e.motion = [0.0; 3];
    assert!(g.step_vehicle(&mut e));
    assert!(e.motion[0] > 0.0);
    assert!(e.position[0] > 5.5);
    for x in 3..=7 {
        for z in 3..=6 {
            g.world.set_block(x, 4, z, Block::default()).unwrap();
        }
    }
    e.position = [5.5, 10.0, 4.5];
    e.motion = [0.0; 3];
    for _ in 0..6 {
        assert!(g.step_vehicle(&mut e));
    }
    assert!(e.vehicle.as_ref().unwrap().fall_distance > 0.0);
    g.dynamics.entities.insert(id, e.clone());
    let restored = entities::Dynamics::load(g.dynamics.snapshot()).unwrap();
    assert_eq!(restored.entities[&id].vehicle, e.vehicle);
    g.events
        .damage
        .register(PluginId(990), 0, false, |e| {
            if e.cause == DamageCause::Fall {
                e.cancelled = true;
            }
            Ok(())
        })
        .unwrap();
    for _ in 0..50 {
        assert!(g.step_vehicle(&mut e));
    }
    assert!(e.position[1] >= 4.0);
    assert_eq!(e.vehicle.as_ref().unwrap().fall_distance, 0.0);
    g.events.damage.remove_owner(PluginId(990));
    e.position = [5.5, 10.0, 4.5];
    e.motion = [0.0; 3];
    let mut destroyed = false;
    for _ in 0..60 {
        if !g.step_vehicle(&mut e) {
            destroyed = true;
            break;
        }
    }
    assert!(destroyed);
    g.shutdown().unwrap();
}
#[test]
fn head_on_carts_exchange_momentum_instead_of_only_adding_repulsion() {
    let (_d, mut g, _s) = setup();
    let a = spawn(&mut g, 84);
    let b = spawn(&mut g, 98);
    let mut e = g.dynamics.entities.remove(&a).unwrap();
    e.position = [5.1, 4.0, 4.5];
    e.motion = [0.3, 0.0, 0.0];
    let other = g.dynamics.entities.get_mut(&b).unwrap();
    other.position = [5.8, 4.0, 4.5];
    other.motion = [-0.3, 0.0, 0.0];
    g.vehicle_contacts(&mut e);
    let other = &g.dynamics.entities[&b];
    assert!(e.motion[0].abs() < 0.3 && other.motion[0].abs() < 0.3);
    assert!((e.motion[0] + other.motion[0]).abs() < 0.0001);
    g.shutdown().unwrap();
}

#[test]
fn tnt_cart_horizontal_impact_uses_the_same_cancellable_explosion_as_primed_tnt() {
    let (_d, mut g, _s) = setup();
    for x in -1..=1 {
        for z in -1..=1 {
            let p = ChunkPos { x, z };
            if !g.world.contains(p) {
                g.world.insert(aetheris_world::Chunk::flat(p), &[]).unwrap();
            }
        }
    }
    let id = spawn(&mut g, 97);
    let mut e = g.dynamics.entities.remove(&id).unwrap();
    g.world
        .set_block(5, 4, 4, Block { id: 66, data: 1 })
        .unwrap();
    g.world
        .set_block(6, 4, 4, Block { id: 1, data: 0 })
        .unwrap();
    e.position = [5.5, 4.0625, 4.5];
    e.motion = [0.3, 0.0, 0.0];
    g.events
        .explosion
        .register(PluginId(991), 0, false, |e| {
            e.cancelled = true;
            Ok(())
        })
        .unwrap();
    assert!(g.step_vehicle(&mut e));
    assert_eq!(g.world.resident_block([6, 4, 4]).unwrap().id, 1);
    g.events.explosion.remove_owner(PluginId(991));
    g.tick += 1;
    e.motion = [0.3, 0.0, 0.0];
    assert!(!g.step_vehicle(&mut e));
    assert!(g.world.resident_block([6, 4, 4]).unwrap().id != 1);
    g.shutdown().unwrap();
}
