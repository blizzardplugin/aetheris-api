//! Two simulation half-steps; the final terrain and custody are committed together.
use super::*;
use aetheris_storage::StoredPistonMotion;
use aetheris_world::moving::MovingShape;
impl Game {
    pub(crate) fn piston_motion_busy(&self, p: [i32; 3]) -> bool {
        self.dynamics
            .pistons
            .iter()
            .any(|m| m.base == p || m.blocks.iter().any(|b| b.from == p || b.to == p))
    }
    pub(super) fn refresh_piston_collisions(&mut self) {
        let shapes: Vec<_> = self
            .dynamics
            .pistons
            .iter()
            .flat_map(|m| {
                m.blocks.iter().map(move |b| MovingShape {
                    origin: std::array::from_fn(|i| {
                        b.from[i] as f32
                            + (b.to[i] - b.from[i]) as f32 * f32::from(m.progress) / 2.0
                    }),
                    destination: b.to,
                    block: Block {
                        id: b.block[0],
                        data: b.block[1],
                    },
                    suppress_destination: !(b.block[0] == 34 && !m.extending),
                })
            })
            .collect();
        self.world
            .set_moving_shapes(&shapes)
            .expect("validated bounded piston courses");
    }
    pub(super) fn piston_arm_packet(&self, p: [i32; 3], b: Block) -> Vec<u8> {
        if let Some(m) = self.dynamics.pistons.iter().find(|m| m.base == p) {
            let progress = if m.extending {
                f32::from(m.progress) / 2.0
            } else {
                1.0 - f32::from(m.progress) / 2.0
            };
            let attached: Vec<_> = m
                .blocks
                .iter()
                .filter(|b| b.block[0] != 34)
                .map(|b| b.from)
                .collect();
            game::piston_arm_motion(p, b.id == 29, m.extending, progress, &attached)
        } else {
            game::piston_arm(p, b.id == 29, b.data & 8 != 0)
        }
    }
    pub(crate) fn piston_visual_block(&self, p: [i32; 3], block: Block) -> Block {
        for m in &self.dynamics.pistons {
            if m.blocks.iter().any(|b| b.to == p && b.block[0] != 34) {
                return Block { id: 250, data: 0 };
            }
            if m.blocks
                .iter()
                .any(|b| b.block[0] == 34 && b.to == p && m.extending)
            {
                return Block::default();
            }
        }
        block
    }
    pub(super) fn stream_piston_motion(&mut self, id: ConnectionId, m: &StoredPistonMotion) {
        let mut packets = Vec::new();
        let mut positions = BTreeSet::from([m.base]);
        for b in &m.blocks {
            positions.insert(b.from);
            positions.insert(b.to);
        }
        for p in positions {
            if !self.players[&id]
                .sent
                .contains(&ChunkPos::from_block(p[0], p[2]))
            {
                continue;
            }
            if let Some(b) = self.world.resident_block(p) {
                let shown = self.piston_visual_block(p, b);
                packets.push(game::update_block(
                    p[0], p[1] as u8, p[2], shown.id, shown.data,
                ));
            }
        }
        for b in &m.blocks {
            if b.block[0] != 34
                && self.players[&id]
                    .sent
                    .contains(&ChunkPos::from_block(b.to[0], b.to[2]))
            {
                packets.push(game::moving_block(b.to, m.base, b.block));
            }
        }
        if self.players[&id]
            .sent
            .contains(&ChunkPos::from_block(m.base[0], m.base[2]))
            && let Some(b) = self.world.resident_block(m.base)
        {
            packets.push(self.piston_arm_packet(m.base, b));
        }
        if !packets.is_empty() {
            let refs: Vec<_> = packets.iter().map(Vec::as_slice).collect();
            self.send_checked(
                id,
                aetheris_protocol::encode_batch(&refs).expect("bounded piston projection"),
            );
        }
    }
    pub(super) fn publish_piston_motion(&mut self, base: [i32; 3]) {
        let Some(m) = self
            .dynamics
            .pistons
            .iter()
            .find(|m| m.base == base)
            .cloned()
        else {
            return;
        };
        let viewers: Vec<_> = self
            .players
            .iter()
            .filter(|(_, p)| {
                p.sent.contains(&ChunkPos::from_block(base[0], base[2]))
                    || m.blocks
                        .iter()
                        .any(|b| p.sent.contains(&ChunkPos::from_block(b.to[0], b.to[2])))
            })
            .map(|(id, _)| *id)
            .collect();
        for id in viewers {
            self.stream_piston_motion(id, &m);
        }
    }
    fn finish_piston_projection(&mut self, m: &StoredPistonMotion) {
        let d = facing(m.facing).map(|v| v * if m.extending { 1 } else { -1 });
        let mut positions = BTreeSet::from([m.base]);
        for b in &m.blocks {
            positions.insert(b.from);
            positions.insert(b.to);
        }
        let mut positions: Vec<_> = positions.into_iter().collect();
        positions.sort_by_key(|p| {
            std::cmp::Reverse(
                (0..3)
                    .map(|i| i64::from(p[i]) * i64::from(d[i]))
                    .sum::<i64>(),
            )
        });
        let viewers: Vec<_> = self.players.keys().copied().collect();
        for id in viewers {
            let mut packets = Vec::new();
            for &p in &positions {
                if self.players[&id]
                    .sent
                    .contains(&ChunkPos::from_block(p[0], p[2]))
                    && let Some(b) = self.world.resident_block(p)
                {
                    packets.push(game::update_block(p[0], p[1] as u8, p[2], b.id, b.data));
                    if let Some(tile) = self.tile_packet(p) {
                        packets.push(tile);
                    }
                    if matches!(b.id, 29 | 33) && p != m.base {
                        packets.push(self.piston_arm_packet(p, b));
                    }
                }
            }
            if self.players[&id]
                .sent
                .contains(&ChunkPos::from_block(m.base[0], m.base[2]))
                && let Some(b) = self.world.resident_block(m.base)
            {
                packets.push(game::piston_arm(m.base, b.id == 29, b.data & 8 != 0));
            }
            if !packets.is_empty() {
                let refs: Vec<_> = packets.iter().map(Vec::as_slice).collect();
                self.send_checked(
                    id,
                    aetheris_protocol::encode_batch(&refs)
                        .expect("bounded final piston projection"),
                );
            }
        }
        for p in positions {
            self.world.notify_block_change(p);
        }
    }
    pub(super) fn tick_piston_motions(&mut self) {
        if self.dynamics.piston_last_tick == Some(self.tick) {
            return;
        }
        self.dynamics.piston_last_tick = Some(self.tick);
        self.refresh_piston_collisions();
        let motions = self.dynamics.pistons.clone();
        for m in motions {
            // A course pauses as a unit if any dependency has left the resident cache.
            if m.blocks
                .iter()
                .any(|b| self.rs_block(b.from).is_none() || self.rs_block(b.to).is_none())
                || self.rs_block(m.base).is_none()
            {
                continue;
            }
            self.push_motion_occupants(&m);
            if let Some(current) = self.dynamics.pistons.iter_mut().find(|v| v.base == m.base) {
                current.progress += 1;
            }
            self.dynamics.dirty = true;
            if m.progress == 1 {
                self.dynamics.pistons.retain(|v| v.base != m.base);
                self.finish_piston_projection(&m);
            } else {
                self.publish_piston_motion(m.base);
            }
        }
        self.refresh_piston_collisions();
    }
    fn push_motion_occupants(&mut self, m: &StoredPistonMotion) {
        let d = facing(m.facing).map(|v| v as f32 * if m.extending { 1.0 } else { -1.0 });
        let start = f32::from(m.progress) / 2.0;
        let push = |at: [f32; 3], width: f32, height: f32| {
            let min = [at[0] - width / 2.0, at[1] + 0.001, at[2] - width / 2.0];
            let max = [
                at[0] + width / 2.0,
                at[1] + height - 0.001,
                at[2] + width / 2.0,
            ];
            let hit = m.blocks.iter().any(|b| {
                let origin =
                    std::array::from_fn::<_, 3, _>(|i| b.from[i] as f32 + d[i] * (start + 0.5));
                let block = Block {
                    id: b.block[0],
                    data: b.block[1],
                };
                aetheris_world::blocks::collides(
                    block,
                    std::array::from_fn(|i| min[i] - origin[i]),
                    std::array::from_fn(|i| max[i] - origin[i]),
                ) || (block.id == 165
                    && (at[1] - (b.from[1] as f32 + d[1] * start + 1.0)).abs() < 0.05
                    && (at[0] - (b.from[0] as f32 + d[0] * start + 0.5)).abs() < 0.5 + width / 2.0
                    && (at[2] - (b.from[2] as f32 + d[2] * start + 0.5)).abs() < 0.5 + width / 2.0)
            });
            hit.then(|| std::array::from_fn(|i| at[i] + d[i] * 0.5))
        };
        let players: Vec<_> = self
            .players
            .iter()
            .filter(|(_, p)| p.phase == Phase::Spawned && p.riding.is_none())
            .filter_map(|(id, p)| {
                push([p.position.x, p.position.y, p.position.z], 0.6, 1.8).map(|q| (*id, q))
            })
            .collect();
        for (id, q) in players {
            let p = self.players.get_mut(&id).unwrap();
            p.position = Position {
                x: q[0],
                y: q[1],
                z: q[2],
            };
            p.fall_peak = q[1];
            self.correction(id);
        }
        let entities: Vec<_> = self
            .dynamics
            .entities
            .iter()
            .filter_map(|(id, e)| {
                let (w, h) = self.redstone_entity_dimensions(e);
                push(e.position, w, h).map(|q| (*id, q))
            })
            .collect();
        for (id, q) in entities {
            self.dynamics.entities.get_mut(&id).unwrap().position = q;
            self.entity_packet(
                id,
                game::move_entity(
                    id,
                    Position {
                        x: q[0],
                        y: q[1],
                        z: q[2],
                    },
                    0.0,
                ),
            );
        }
    }
}
