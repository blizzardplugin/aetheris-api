//! Geometry shared by cart motion and legacy rail metadata.
use crate::Block;
/// Legacy rail IDs, including detector, power and activator variants.
pub fn is_rail(b: Block) -> bool {
    matches!(b.id, 27 | 28 | 66 | 126)
}
/// Endpoints relative to the rail cell; ascending shapes have one raised endpoint.
pub fn endpoints(b: Block) -> Option<[[f32; 3]; 2]> {
    if !is_rail(b) {
        return None;
    }
    let shape = if b.id == 66 { b.data } else { b.data & 7 };
    Some(match shape {
        0 => [[0.5, 0.0625, 0.0], [0.5, 0.0625, 1.0]],
        1 => [[0.0, 0.0625, 0.5], [1.0, 0.0625, 0.5]],
        2 => [[0.0, 0.0625, 0.5], [1.0, 1.0625, 0.5]],
        3 => [[0.0, 1.0625, 0.5], [1.0, 0.0625, 0.5]],
        4 => [[0.5, 1.0625, 0.0], [0.5, 0.0625, 1.0]],
        5 => [[0.5, 0.0625, 0.0], [0.5, 1.0625, 1.0]],
        6 => [[0.5, 0.0625, 1.0], [1.0, 0.0625, 0.5]],
        7 => [[0.5, 0.0625, 1.0], [0.0, 0.0625, 0.5]],
        8 => [[0.0, 0.0625, 0.5], [0.5, 0.0625, 0.0]],
        9 => [[0.5, 0.0625, 0.0], [1.0, 0.0625, 0.5]],
        _ => return None,
    })
}

impl crate::World {
    /// Neighbor rail geometry, including curves, junction switching and ascending endpoints.
    /// Missing neighborhood dependencies defer the decision without generating terrain.
    pub fn connected_rail_shape(&self, p: [i32; 3], b: Block, powered: bool) -> Option<Block> {
        if !is_rail(b) {
            return None;
        }
        let mut connected = [false; 4];
        let mut raised = [false; 4];
        for (i, [dx, dz]) in [[0, -1], [0, 1], [-1, 0], [1, 0]].into_iter().enumerate() {
            for dy in [0, 1, -1] {
                let q = [p[0] + dx, p[1] + dy, p[2] + dz];
                if !(0..128).contains(&q[1]) {
                    continue;
                }
                let block = self.resident_block(q)?;
                if is_rail(block) {
                    connected[i] = true;
                    raised[i] |= dy == 1;
                }
            }
        }
        let [n, s, w, e] = connected;
        let old = if b.id == 66 { b.data } else { b.data & 7 };
        let mut shape = old;
        if (n || s) && !(w || e) {
            shape = 0;
        }
        if (w || e) && !(n || s) {
            shape = 1;
        }
        if b.id == 66 {
            if s && e && !n && !w {
                shape = 6;
            }
            if s && w && !n && !e {
                shape = 7;
            }
            if n && w && !s && !e {
                shape = 8;
            }
            if n && e && !s && !w {
                shape = 9;
            }
            if connected.into_iter().filter(|v| *v).count() >= 3 {
                let choices = if powered {
                    [(s && e, 6), (s && w, 7), (n && e, 9), (n && w, 8)]
                } else {
                    [(n && w, 8), (n && e, 9), (s && w, 7), (s && e, 6)]
                };
                for (yes, value) in choices {
                    if yes {
                        shape = value;
                    }
                }
            }
        } else if n || s {
            shape = 0;
        } else if w || e {
            shape = 1;
        }
        if shape == 0 {
            if raised[0] {
                shape = 4;
            }
            if raised[1] {
                shape = 5;
            }
        }
        if shape == 1 {
            if raised[3] {
                shape = 2;
            }
            if raised[2] {
                shape = 3;
            }
        }
        Some(Block {
            data: shape | if b.id != 66 { b.data & 8 } else { 0 },
            ..b
        })
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::{CACHE_ENTRY_BYTES, Chunk, ChunkPos, World};
    #[test]
    fn rail_connections_choose_curve_slope_and_preserve_power_bit() {
        let mut w = World::new(CACHE_ENTRY_BYTES).unwrap();
        w.insert(Chunk::flat(ChunkPos { x: 0, z: 0 }), &[]).unwrap();
        let p = [5, 4, 5];
        let b = Block { id: 66, data: 0 };
        w.set_block(5, 4, 6, b).unwrap();
        w.set_block(6, 4, 5, b).unwrap();
        assert_eq!(w.connected_rail_shape(p, b, false).unwrap().data, 6);
        w.set_block(5, 4, 6, Block::default()).unwrap();
        w.set_block(6, 4, 5, Block::default()).unwrap();
        w.set_block(6, 5, 5, b).unwrap();
        assert_eq!(
            w.connected_rail_shape(p, Block { id: 27, data: 8 }, false)
                .unwrap()
                .data,
            10
        );
    }
}
