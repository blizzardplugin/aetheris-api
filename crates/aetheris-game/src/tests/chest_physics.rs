use super::*;
#[test]
fn movement_onto_single_and_double_chests_accepts_fractional_feet_but_denies_penetration() {
    let (_dir, mut game, _side) = setup();
    for x in [1, 2] {
        game.world
            .set_block(x, 4, 1, Block { id: 54, data: 2 })
            .unwrap();
    }
    for x in [1.1, 1.5, 1.95, 2.05, 2.5, 2.9] {
        let top = Position {
            x,
            y: 4.9475,
            z: 1.5,
        };
        assert!(game.collision_free(top));
        assert!(!game.collision_free(Position { y: 4.90, ..top }));
    }
    let id = ConnectionId(901);
    joined(&mut game, id);
    let p = game.players.get_mut(&id).unwrap();
    p.survival = true;
    p.position = Position {
        x: 1.5,
        y: 4.9475,
        z: 1.5,
    };
    p.jump_base = p.position.y;
    p.last_ground = true;
    assert!(game.survival_movement_allowed(
        id,
        Position {
            x: 1.5,
            y: 6.25,
            z: 1.5
        }
    ));
    assert!(!game.survival_movement_allowed(
        id,
        Position {
            x: 1.5,
            y: 6.40,
            z: 1.5
        }
    ));
    game.shutdown().unwrap();
}
#[test]
fn placement_uses_chest_shape_and_still_prevents_entombing_another_player() {
    let (_dir, mut game, _side) = setup();
    let id = ConnectionId(902);
    joined(&mut game, id);
    let chest = ItemStack {
        properties: Default::default(),
        repair_cost: 0,
        name: [0; 32],
        enchantments: [0; 25],
        id: 54,
        count: 1,
        data: 0,
    };
    game.players.get_mut(&id).unwrap().inventory[0] = chest;
    // Feet occupy the cube's upper void, but do not intersect the real chest.
    game.players.get_mut(&id).unwrap().position = Position {
        x: 1.5,
        y: 4.9475,
        z: 1.5,
    };
    game.place_block(
        id,
        game::BlockUse {
            hit: [0.5; 3],
            x: 1,
            y: 3,
            z: 1,
            face: 1,
            item: chest,
            slot: 0,
        },
    );
    assert_eq!(game.world.block(1, 4, 1).unwrap().id, 54);
    let other = ConnectionId(903);
    joined(&mut game, other);
    game.players.get_mut(&other).unwrap().position = Position {
        x: 2.5,
        y: 4.4,
        z: 1.5,
    };
    game.place_block(
        id,
        game::BlockUse {
            hit: [0.5; 3],
            x: 2,
            y: 3,
            z: 1,
            face: 1,
            item: chest,
            slot: 0,
        },
    );
    assert_eq!(game.world.block(2, 4, 1).unwrap().id, 0);
    game.shutdown().unwrap();
}
