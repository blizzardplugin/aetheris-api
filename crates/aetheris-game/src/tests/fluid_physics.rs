use super::*;
fn fill(game: &mut Game, p: [i32; 3], id: u8, data: u8) {
    game.world
        .set_block(p[0], p[1] as u8, p[2], Block { id, data })
        .unwrap();
}
#[test]
fn swimming_allows_ascent_only_in_real_fluid_and_resets_fall_distance() {
    let (_dir, mut g, _side) = setup();
    let id = ConnectionId(800);
    joined(&mut g, id);
    let p = g.players.get_mut(&id).unwrap();
    p.survival = true;
    p.position = Position {
        x: 5.8,
        y: 5.0,
        z: 5.5,
    };
    p.jump_base = 4.0;
    p.fall_peak = 30.0;
    fill(&mut g, [6, 5, 5], 8, 0);
    assert!(g.survival_movement_allowed(
        id,
        Position {
            x: 5.8,
            y: 5.5,
            z: 5.5
        }
    ));
    let from = g.players[&id].position;
    g.survival_moved(id, from, from);
    assert_eq!(g.players[&id].fall_peak, 5.0);
    fill(&mut g, [6, 5, 5], 0, 0);
    g.players.get_mut(&id).unwrap().jump_base = 4.0;
    assert!(!g.survival_movement_allowed(
        id,
        Position {
            x: 5.8,
            y: 6.0,
            z: 5.5
        }
    ));
    fill(&mut g, [6, 5, 5], 10, 0);
    assert!(g.survival_movement_allowed(
        id,
        Position {
            x: 5.8,
            y: 5.5,
            z: 5.5
        }
    ));
}
#[test]
fn liquid_travel_costs_drag_and_preserves_creative_budget() {
    let (_dir, mut g, _side) = setup();
    let id = ConnectionId(801);
    joined(&mut g, id);
    let p = g.players.get_mut(&id).unwrap();
    p.survival = true;
    p.position = Position {
        x: 5.5,
        y: 4.0,
        z: 5.5,
    };
    let from = g.players[&id].position;
    let to = Position { x: 6.0, ..from };
    let dry = g.fluid_movement_cost(id, from, to);
    fill(&mut g, [5, 4, 5], 8, 0);
    let wet = g.fluid_movement_cost(id, from, to);
    assert!(wet.0 > dry.0);
    fill(&mut g, [5, 4, 5], 10, 0);
    let lava = g.fluid_movement_cost(id, from, to);
    assert!(lava.0 > wet.0);
    g.players.get_mut(&id).unwrap().survival = false;
    assert_eq!(g.fluid_movement_cost(id, from, to), dry);
}
#[test]
fn tall_fence_support_and_collision_do_not_end_at_the_owning_voxel() {
    let (_dir, mut g, _side) = setup();
    fill(&mut g, [5, 4, 5], 85, 0);
    assert!(!g.collision_free(Position {
        x: 5.5,
        y: 5.1,
        z: 5.5
    }));
    assert!(g.collision_free(Position {
        x: 5.5,
        y: 5.5,
        z: 5.5
    }));
    let id = ConnectionId(803);
    joined(&mut g, id);
    g.players.get_mut(&id).unwrap().survival = true;
    let top = Position {
        x: 5.5,
        y: 5.5,
        z: 5.5,
    };
    g.survival_moved(id, top, top);
    assert!(g.players[&id].last_ground);
    assert!(g.collision_free(Position {
        x: 4.9,
        y: 4.0,
        z: 4.9
    }));
}
#[test]
fn currents_move_authoritatively_and_respect_native_move_veto() {
    let (_dir, mut g, _side) = setup();
    let id = ConnectionId(802);
    joined(&mut g, id);
    let p = g.players.get_mut(&id).unwrap();
    p.survival = true;
    p.position = Position {
        x: 5.5,
        y: 4.0,
        z: 5.5,
    };
    fill(&mut g, [5, 4, 5], 8, 0);
    fill(&mut g, [6, 4, 5], 8, 1);
    g.tick_fluid_currents();
    assert!(g.players[&id].position.x > 5.5);
    let at = g.players[&id].position;
    g.events
        .movement
        .register(PluginId(901), 0, false, |e| {
            e.cancelled = true;
            Ok(())
        })
        .unwrap();
    g.tick_fluid_currents();
    assert_eq!(g.players[&id].position, at);
}
#[test]
fn unsupported_torch_removes_light_source_and_drops_only_once() {
    let (_dir, mut g, _side) = setup();
    fill(&mut g, [5, 4, 5], 1, 0);
    fill(&mut g, [5, 5, 5], 50, 5);
    assert!(g.rs_placement_supported([5, 5, 5], Block { id: 50, data: 5 }));
    fill(&mut g, [5, 4, 5], 0, 0);
    g.tick_neighbor_updates();
    assert_eq!(g.world.resident_block([5, 5, 5]).unwrap().id, 0);
    let count = g
        .dynamics
        .entities
        .values()
        .filter(|e| e.item.id == 50)
        .count();
    assert_eq!(count, 1);
    g.tick_neighbor_updates();
    assert_eq!(
        g.dynamics
            .entities
            .values()
            .filter(|e| e.item.id == 50)
            .count(),
        count
    );
}

#[test]
fn relight_refresh_survives_view_center_changes_without_revoking_sent_chunks() {
    let (_dir, g, _side) = setup();
    let mut p = Player::new(0, 2, std::time::Instant::now(), &g.config.gameplay);
    let a = ChunkPos { x: 0, z: 0 };
    p.sent.insert(a);
    p.pending.push_back(a);
    p.refresh_view();
    assert!(p.sent.contains(&a));
    assert!(p.pending.contains(&a));
}

#[test]
fn unknown_torch_support_defers_without_destroying_imported_block() {
    let (_dir, mut g, _side) = setup();
    fill(&mut g, [15, 5, 5], 50, 2);
    g.tick_neighbor_updates();
    assert_eq!(g.world.resident_block([15, 5, 5]).unwrap().id, 50);
    assert!(g.world.pending_block_updates().contains(&[15, 5, 5]));
    let pos = ChunkPos { x: 1, z: 0 };
    let mut c = aetheris_world::Chunk::flat(pos);
    c.set_block(0, 5, 5, Block { id: 1, data: 0 }).unwrap();
    g.world.insert(c, &[]).unwrap();
    g.tick_neighbor_updates();
    assert_eq!(g.world.resident_block([15, 5, 5]).unwrap().id, 50);
    fill(&mut g, [16, 5, 5], 0, 0);
    g.tick_neighbor_updates();
    assert_eq!(g.world.resident_block([15, 5, 5]).unwrap().id, 0);
}

#[test]
fn light_refresh_never_extends_login_stream_but_is_delivered_after_spawn() {
    let (_dir, mut g, _side) = setup();
    let id = ConnectionId(804);
    joined(&mut g, id);
    let p = g.players.get_mut(&id).unwrap();
    p.phase = Phase::Streaming;
    p.pending.clear();
    fill(&mut g, [5, 4, 5], 50, 5);
    g.tick = 20;
    g.step_lighting();
    let pos = ChunkPos { x: 0, z: 0 };
    assert!(g.players[&id].pending.is_empty());
    assert!(g.players[&id].light_refresh.contains(&pos));
    g.players.get_mut(&id).unwrap().phase = Phase::Spawned;
    g.tick = 21;
    g.step_lighting();
    assert!(g.players[&id].pending.contains(&pos));
    assert!(g.players[&id].light_refresh.is_empty());
}
