//! Propriedades físicas históricas; a simulação de circuitos pertence ao proprietário do jogo.
mod stairs;
use crate::Block;

/// Atenuação vertical do céu; folhas deixam passar luz e blocos opacos a encerram.
pub fn sky_opacity(id: u8) -> u8 {
    match id {
        0
        | 6
        | 20
        | 27
        | 28
        | 30..=32
        | 37..=40
        | 50
        | 51
        | 55
        | 59
        | 63
        | 65
        | 66
        | 68
        | 69
        | 70
        | 72
        | 93
        | 94
        | 96
        | 107
        | 126
        | 167
        | 183..=187
        | 193..=197
        | 75..=78
        | 83
        | 90
        | 101
        | 102
        | 104..=106
        | 111
        | 115
        | 127
        | 244
        | 131
        | 132
        | 140..=143
        | 147..=150
        | 171
        | 175
        | 199 => 0,
        18 | 161 => 1,
        8..=11 | 79 => 2,
        _ => 15,
    }
}
/// Ar e plantas simples podem ceder lugar a uma colocação.
pub fn replaceable(id: u8) -> bool {
    matches!(id, 0 | 6 | 31 | 32 | 37..=40 | 78)
}
/// AABB local: árvores sólidas, vegetação atravessável e formas básicas de construção.
pub fn collides(block: Block, min: [f32; 3], max: [f32; 3]) -> bool {
    shape_test(block, |lo, hi| {
        (0..3).all(|i| min[i] < hi[i] && max[i] > lo[i])
    })
}
/// Exact segment intersection with the same collision shapes used by movement.
pub fn ray_collides(block: Block, from: [f32; 3], to: [f32; 3]) -> bool {
    ray_connected(block, [None; 4], from, to)
}
/// Segment intersection against neighbour-aware geometry.
pub fn ray_connected(
    block: Block,
    neighbors: [Option<Block>; 4],
    from: [f32; 3],
    to: [f32; 3],
) -> bool {
    connected_shapes(block, neighbors, |lo, hi| {
        let mut enter = 0.0f32;
        let mut leave = 1.0f32;
        for i in 0..3 {
            let d = to[i] - from[i];
            if d.abs() < 1e-7 {
                if from[i] <= lo[i] || from[i] >= hi[i] {
                    return false;
                }
            } else {
                let a = (lo[i] - from[i]) / d;
                let b = (hi[i] - from[i]) / d;
                enter = enter.max(a.min(b));
                leave = leave.min(a.max(b));
                if enter >= leave {
                    return false;
                }
            }
        }
        leave > 0.0 && enter < 1.0
    })
}
fn shape_test(block: Block, intersects: impl Fn([f32; 3], [f32; 3]) -> bool) -> bool {
    connected_shapes(block, [None; 4], intersects)
}
/// Collision geometry with resident neighbours ordered west, east, north, south.
pub fn connected_shapes(
    block: Block,
    neighbors: [Option<Block>; 4],
    intersects: impl Fn([f32; 3], [f32; 3]) -> bool,
) -> bool {
    if stairs::is_stair(block.id) {
        return stairs::shapes(block, neighbors, intersects);
    }
    if matches!(block.id, 85 | 113 | 139 | 101 | 102) {
        let connects = std::array::from_fn::<_, 4, _>(|index| {
            let b = neighbors[index];
            b.is_some_and(|b| match block.id {
                85 | 113 => {
                    b.id == block.id
                        || (matches!(b.id, 107 | 183..=187) && (index < 2) == (b.data & 1 == 0))
                        || crate::redstone::conductor(b)
                }
                139 => {
                    b.id == 139
                        || (matches!(b.id, 107 | 183..=187) && (index < 2) == (b.data & 1 == 0))
                        || crate::redstone::conductor(b)
                }
                _ => (b.id == block.id || b.id == 20) || crate::redstone::conductor(b),
            })
        });
        let thin = matches!(block.id, 101 | 102);
        let (lo, hi, height) = if thin {
            (0.4375, 0.5625, 1.0)
        } else if block.id == 139 {
            (0.25, 0.75, 1.5)
        } else {
            (0.375, 0.625, 1.5)
        };
        let [west, east, north, south] = connects;
        // A free pane has a cross; arms remain separate to keep diagonal corners free.
        let isolated = thin && !connects.into_iter().any(|v| v);
        return intersects([lo, 0.0, lo], [hi, height, hi])
            || ((west || east || isolated)
                && intersects(
                    [if west || isolated { 0.0 } else { lo }, 0.0, lo],
                    [if east || isolated { 1.0 } else { hi }, height, hi],
                ))
            || ((north || south || isolated)
                && intersects(
                    [lo, 0.0, if north || isolated { 0.0 } else { lo }],
                    [hi, height, if south || isolated { 1.0 } else { hi }],
                ));
    }
    basic_shapes(block, intersects)
}
fn basic_shapes(block: Block, intersects: impl Fn([f32; 3], [f32; 3]) -> bool) -> bool {
    match block.id {
        0
        | 6
        | 8..=11
        | 27
        | 28
        | 31
        | 32
        | 37..=40
        | 50
        | 51
        | 55
        | 59
        | 63
        | 65
        | 66
        | 68
        | 69
        | 70
        | 72
        | 126
        | 75..=77
        | 83
        | 90
        | 104..=106
        | 111
        | 115
        | 244
        | 131
        | 132
        | 140..=143
        | 147
        | 148
        | 175
        | 199 => false,
        29 | 33 if block.data & 8 != 0 => {
            let d = crate::redstone::facing(block.data);
            let axis = if d[0] != 0 {
                0
            } else if d[1] != 0 {
                1
            } else {
                2
            };
            let mut lo = [0.0; 3];
            let mut hi = [1.0; 3];
            if d[axis] > 0 {
                hi[axis] = 0.75;
            } else {
                lo[axis] = 0.25;
            }
            intersects(lo, hi)
        }
        34 => {
            let d = crate::redstone::facing(block.data);
            let axis = if d[0] != 0 {
                0
            } else if d[1] != 0 {
                1
            } else {
                2
            };
            let mut lo = [0.0; 3];
            let mut hi = [1.0; 3];
            if d[axis] > 0 {
                lo[axis] = 0.75;
            } else {
                hi[axis] = 0.25;
            }
            let plate = intersects(lo, hi);
            let mut lo = [0.375; 3];
            let mut hi = [0.625; 3];
            lo[axis] = if d[axis] > 0 { 0.0 } else { 0.25 };
            hi[axis] = if d[axis] > 0 { 0.75 } else { 1.0 };
            plate || intersects(lo, hi)
        }
        93 | 94 | 149 | 150 | 151 | 178 => intersects([0.0; 3], [1.0, 0.125, 1.0]),
        107 | 183..=187 => {
            block.data & 4 == 0
                && if block.data & 1 == 0 {
                    intersects([0.0, 0.0, 0.375], [1.0, 1.5, 0.625])
                } else {
                    intersects([0.375, 0.0, 0.0], [0.625, 1.5, 1.0])
                }
        }
        96 | 167 => {
            if block.data & 4 == 0 {
                let y = if block.data & 8 != 0 { 0.8125 } else { 0.0 };
                intersects([0.0, y, 0.0], [1.0, y + 0.1875, 1.0])
            } else {
                match block.data & 3 {
                    0 => intersects([0.0; 3], [1.0, 1.0, 0.1875]),
                    1 => intersects([0.0, 0.0, 0.8125], [1.0; 3]),
                    2 => intersects([0.0; 3], [0.1875, 1.0, 1.0]),
                    _ => intersects([0.8125, 0.0, 0.0], [1.0; 3]),
                }
            }
        }
        64 | 71 | 193..=197 => {
            let direction = ((block.data & 3) + if block.data & 4 != 0 { 1 } else { 0 }) & 3;
            match direction {
                0 => intersects([0.0; 3], [0.1875, 1.0, 1.0]),
                1 => intersects([0.0; 3], [1.0, 1.0, 0.1875]),
                2 => intersects([0.8125, 0.0, 0.0], [1.0; 3]),
                _ => intersects([0.0, 0.0, 0.8125], [1.0; 3]),
            }
        }
        127 => {
            let size = 0.25 + f32::from((block.data >> 2).min(2)) * 0.125;
            let (lo, hi) = match block.data & 3 {
                0 => (
                    [0.5 - size / 2.0, 0.25, 1.0 - size],
                    [0.5 + size / 2.0, 0.75, 1.0],
                ),
                1 => (
                    [0.0, 0.25, 0.5 - size / 2.0],
                    [size, 0.75, 0.5 + size / 2.0],
                ),
                2 => (
                    [0.5 - size / 2.0, 0.25, 0.0],
                    [0.5 + size / 2.0, 0.75, size],
                ),
                _ => (
                    [1.0 - size, 0.25, 0.5 - size / 2.0],
                    [1.0, 0.75, 0.5 + size / 2.0],
                ),
            };
            intersects(lo, hi)
        }
        44 | 158 | 182 => {
            let y = if block.data & 8 != 0 { 0.5 } else { 0.0 };
            intersects([0.0, y, 0.0], [1.0, y + 0.5, 1.0])
        }
        53 | 67 | 108 | 109 | 114 | 128 | 134..=136 | 156 | 163 | 164 | 180 => {
            let upper = block.data & 4 != 0;
            let base = if upper { 0.5 } else { 0.0 };
            let step = if upper { 0.0 } else { 0.5 };
            let (lo, hi) = match block.data & 3 {
                0 => ([0.5, step, 0.0], [1.0, step + 0.5, 1.0]),
                1 => ([0.0, step, 0.0], [0.5, step + 0.5, 1.0]),
                2 => ([0.0, step, 0.5], [1.0, step + 0.5, 1.0]),
                _ => ([0.0, step, 0.0], [1.0, step + 0.5, 0.5]),
            };
            intersects([0.0, base, 0.0], [1.0, base + 0.5, 1.0]) || intersects(lo, hi)
        }
        78 => intersects([0.0; 3], [1.0, (block.data & 7) as f32 / 8.0, 1.0]),
        171 => intersects([0.0; 3], [1.0, 1.0 / 16.0, 1.0]),
        60 | 198 => intersects([0.0; 3], [1.0, 15.0 / 16.0, 1.0]),
        88 => intersects([0.0; 3], [1.0, 0.875, 1.0]),
        // Contrato histórico consultado: pés no y local 0, tampa em 0.9475.
        // Baús simples e metades de pares compartilham a forma; não são cubos cheios.
        116 => intersects([0.0; 3], [1.0, 0.75, 1.0]),
        54 | 146 => intersects([0.0625, 0.0, 0.0625], [0.9375, 0.9475, 0.9375]),
        26 => intersects([0.0; 3], [1.0, 0.5625, 1.0]),
        92 => intersects(
            [
                (1.0 + 2.0 * f32::from(block.data.min(6))) / 16.0,
                0.0,
                0.0625,
            ],
            [0.9375, 0.5, 0.9375],
        ),
        117 => {
            intersects([0.0; 3], [1.0, 0.125, 1.0])
                || intersects([0.4375, 0.0, 0.4375], [0.5625, 0.875, 0.5625])
        }
        118 => {
            intersects([0.0; 3], [1.0, 0.3125, 1.0])
                || intersects([0.0; 3], [0.125, 1.0, 1.0])
                || intersects([0.875, 0.0, 0.0], [1.0; 3])
                || intersects([0.0; 3], [1.0, 1.0, 0.125])
                || intersects([0.0, 0.0, 0.875], [1.0; 3])
        }
        154 => {
            intersects([0.0, 0.625, 0.0], [1.0, 1.0, 1.0])
                || intersects([0.25, 0.0, 0.25], [0.75, 0.625, 0.75])
        }
        145 => {
            if block.data & 1 == 0 {
                intersects([0.125, 0.0, 0.0], [0.875, 1.0, 1.0])
            } else {
                intersects([0.0, 0.0, 0.125], [1.0, 1.0, 0.875])
            }
        }
        81 => intersects([0.0625, 0.0, 0.0625], [0.9375, 1.0, 0.9375]),
        _ => intersects([0.0; 3], [1.0; 3]),
    }
}
/// Blocos com colocação simples segura nesta etapa; outros exigem mecânica específica.
pub fn simple_placement(id: u8) -> bool {
    matches!(id, 1..=7 | 12..=22 | 24 | 31 | 32 | 35 | 37..=50 | 53 | 56 | 57 | 58 | 67
        | 73 | 78..=82 | 85 | 101 | 102 | 113 | 139 | 87..=89 | 95 | 97..=100 | 103 | 108 | 109 | 112 | 114
        | 121 | 123 | 124 | 128 | 129 | 133..=136 | 152 | 153 | 155..=159
        | 161..=165 | 170..=174 | 179..=182 | 198 | 243)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn plants_slabs_stairs_and_leaves_have_distinct_physics() {
        assert!(!collides(Block { id: 31, data: 1 }, [0.1; 3], [0.9; 3]));
        assert!(!collides(
            Block { id: 44, data: 0 },
            [0.1, 0.5, 0.1],
            [0.9, 0.9, 0.9]
        ));
        assert!(collides(
            Block { id: 44, data: 8 },
            [0.1, 0.5, 0.1],
            [0.9, 0.9, 0.9]
        ));
        assert!(collides(Block { id: 18, data: 0 }, [0.1; 3], [0.9; 3]));
        assert_eq!(sky_opacity(18), 1);
        assert_eq!(sky_opacity(17), 15);
    }
    #[test]
    fn blocks_requiring_connections_do_not_use_a_fake_full_cube_placement() {
        for id in [30, 183] {
            assert!(!simple_placement(id));
        }
        assert!(simple_placement(35));
        assert!(simple_placement(44));
    }
}

#[cfg(test)]
#[path = "blocks/tests_chest.rs"]
mod tests_chest;
#[cfg(test)]
mod piston_shape_tests {
    use super::*;
    #[test]
    fn piston_head_has_plate_and_rod_with_free_corners_in_each_orientation() {
        for direction in 0..6 {
            let d = crate::redstone::facing(direction);
            let axis = if d[0] != 0 {
                0
            } else if d[1] != 0 {
                1
            } else {
                2
            };
            let mut point = [0.1; 3];
            point[axis] = if d[axis] > 0 { 0.1 } else { 0.9 };
            assert!(!collides(
                Block {
                    id: 34,
                    data: direction
                },
                point.map(|v| v - 0.01),
                point.map(|v| v + 0.01)
            ));
            point[axis] = if d[axis] > 0 { 0.9 } else { 0.1 };
            assert!(collides(
                Block {
                    id: 34,
                    data: direction
                },
                point.map(|v| v - 0.01),
                point.map(|v| v + 0.01)
            ));
            assert!(collides(
                Block {
                    id: 34,
                    data: direction
                },
                [0.49; 3],
                [0.51; 3]
            ));
        }
    }
}
