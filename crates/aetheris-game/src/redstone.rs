//! Redstone autoritativa e finita, sobre os mesmos chunks, hooks e journal do jogo.
use super::*;
use aetheris_plugin_api::block_updates::{BlockChange, BlockUpdateCause as Cause};
use aetheris_storage::{MAX_CIRCUITS, StoredCircuit};
use aetheris_world::{
    agriculture::offset,
    redstone::{conductor, facing, horizontal},
};
use std::collections::VecDeque;
mod components;
mod dispense;
mod explosions;
mod piston_motion;
mod pistons;
mod signal;
#[cfg(test)]
mod tests;
mod updates;
const SIDES: [[i32; 3]; 6] = [
    [0, -1, 0],
    [0, 1, 0],
    [0, 0, -1],
    [0, 0, 1],
    [-1, 0, 0],
    [1, 0, 0],
];
const HORIZONTAL: [[i32; 3]; 4] = [[0, 0, -1], [0, 0, 1], [-1, 0, 0], [1, 0, 0]];
const COMPONENT_BUDGET: usize = 1024;
// Work quota, never a connected-network size limit. One finite influence query
// may finish past this soft quota; the next wire waits for the following pass.
const WIRE_WORK_BUDGET: usize = 4096;
fn neg(d: [i32; 3]) -> [i32; 3] {
    d.map(|v| -v)
}
fn family(id: u8) -> u8 {
    match id {
        76 => 75,
        94 => 93,
        150 => 149,
        124 => 123,
        _ => id,
    }
}
fn at(p: [f32; 3]) -> Position {
    Position {
        x: p[0],
        y: p[1],
        z: p[2],
    }
}
fn air() -> Block {
    Block::default()
}
fn item(id: u16, count: u8, data: u16) -> ItemStack {
    ItemStack {
        id,
        count,
        data,
        ..Default::default()
    }
}
fn support(b: Block) -> bool {
    conductor(b)
        || matches!(b.id, 20 | 89 | 169)
        || (b.id == 78 && b.data == 7)
        || (matches!(b.id, 44 | 158 | 182) && b.data & 8 != 0)
}
impl Game {
    pub(crate) fn mob_door_powered(&self, p: [i32; 3]) -> bool {
        self.rs_input(p, None, true) > 0 || self.rs_input([p[0], p[1] + 1, p[2]], None, true) > 0
    }

    fn rs_block(&self, p: [i32; 3]) -> Option<Block> {
        self.world.resident_block(p)
    }
    fn rs_signal_block(&self, p: [i32; 3]) -> Option<Block> {
        self.rs_block(p).map(|b| self.piston_visual_block(p, b))
    }
    fn rs_change(&self, p: [i32; 3], after: Block) -> Option<BlockChange> {
        let b = self.rs_block(p)?;
        Some(BlockChange {
            position: p,
            before: [b.id, b.data],
            after: [after.id, after.data],
        })
    }
    fn rs_commit(
        &mut self,
        actor: Option<ConnectionId>,
        cause: Cause,
        changes: Vec<BlockChange>,
    ) -> bool {
        if changes.is_empty() {
            return true;
        }
        self.farm_commit(actor, cause, changes, None, vec![])
    }
    fn rs_set(&mut self, p: [i32; 3], b: Block) -> bool {
        let Some(c) = self.rs_change(p, b) else {
            return false;
        };
        if c.before == c.after {
            return true;
        }
        self.rs_commit(None, Cause::Redstone, vec![c])
    }
    fn rs_state(&self, p: [i32; 3], b: Block) -> Option<StoredCircuit> {
        if let Some(s) = self
            .dynamics
            .circuits
            .get(&p)
            .filter(|s| s.family == family(b.id))
        {
            return Some(s.clone());
        }
        if self.dynamics.circuits.len() >= MAX_CIRCUITS {
            return None;
        }
        Some(StoredCircuit {
            position: p,
            family: family(b.id),
            output: match b.id {
                76 | 94 => 15,
                149 | 150 => 0,
                70 | 72 | 147 | 148 => b.data,
                _ => 0,
            },
            ..Default::default()
        })
    }
    fn rs_store(&mut self, s: StoredCircuit) {
        self.rs_begin_frame();
        if s.ticks > 0
            && self
                .dynamics
                .circuits
                .get(&s.position)
                .is_none_or(|old| old.ticks == 0)
        {
            self.dynamics.circuit_started.insert(s.position);
        }
        if self.dynamics.circuits.get(&s.position) != Some(&s) {
            self.dynamics.circuits.insert(s.position, s);
            self.dynamics.dirty = true;
        }
    }
    /// Sinal realmente entregue ao bloco residente, 0..15; ausência não gera chunks.
    pub fn redstone_power(&self, position: [i32; 3]) -> Option<u8> {
        self.rs_block(position)?;
        self.rs_neighbors_resident(position)
            .then(|| self.rs_input(position, None, true))
    }
    pub(super) fn tick_redstone(&mut self) {
        self.rs_begin_frame();
        self.tick_neighbor_updates();
        self.tick_piston_motions();
        let stale: Vec<_> = self
            .dynamics
            .circuits
            .iter()
            .filter(|(p, s)| self.rs_block(**p).is_some_and(|b| family(b.id) != s.family))
            .map(|(p, _)| *p)
            .take(COMPONENT_BUDGET)
            .collect();
        for p in stale {
            self.dynamics.circuits.remove(&p);
            self.dynamics.dirty = true;
        }
        let cells = self.world.redstone_cells(COMPONENT_BUDGET);
        for &p in &cells {
            if self.rs_block(p).is_some_and(|b| b.id == 55)
                && !self.rs_placement_supported(p, self.rs_block(p).unwrap())
            {
                self.rs_component(p, self.rs_block(p).unwrap());
            }
        }
        self.rs_wires();
        for p in cells {
            if self.piston_motion_busy(p) {
                continue;
            }
            let Some(b) = self.rs_block(p) else {
                continue;
            };
            if b.id != 55 {
                self.rs_component(p, b);
            }
        }
        self.tick_neighbor_updates();
    }
    /// Interações de componentes usam os mesmos controles de alcance e lote cancelável.
    pub(super) fn use_redstone(&mut self, id: ConnectionId, p: [i32; 3]) -> bool {
        let Some(b) = self.rs_block(p) else {
            return false;
        };
        if !matches!(
            b.id,
            69 | 77 | 93 | 94 | 143 | 149 | 150 | 151 | 178 | 25 | 64 | 71 | 96 | 107 | 167 | 183..=187 | 193..=197
        ) {
            return false;
        }
        if !(1..128).contains(&p[1]) || !self.action_allowed(id, p[0], p[1] as u8, p[2]) {
            return true;
        }
        if b.id == 69 {
            let mut legacy = BlockPlaceEvent {
                player: id.0,
                position: p,
                block: 69,
                cancelled: false,
            };
            let report = self.events.block_place.dispatch(&mut legacy);
            legacy.cancelled |= !report.failures.is_empty();
            self.report(report);
            if self.wasm_cancelled(
                &GameplayEvent::BlockPlace {
                    player: PlayerHandle::new(id.0).expect("valid connection"),
                    position: p,
                    block: 69,
                },
                legacy.cancelled,
            ) {
                self.restore_block(id, p[0], p[1] as u8, p[2]);
                return true;
            }
        }
        let mut s = match self.rs_state(p, b) {
            Some(s) => s,
            None => return true,
        };
        let after = match b.id {
            69 => Block {
                data: b.data ^ 8,
                ..b
            },
            77 | 143 => {
                if b.data & 8 != 0 {
                    return true;
                }
                s.ticks = if b.id == 77 { 20 } else { 30 };
                Block {
                    data: b.data | 8,
                    ..b
                }
            }
            93 | 94 => Block {
                data: (b.data & 3) | ((b.data.wrapping_add(4)) & 12),
                ..b
            },
            149 | 150 => Block {
                data: b.data ^ 4,
                ..b
            },
            151 | 178 => Block {
                id: if b.id == 151 { 178 } else { 151 },
                ..b
            },
            25 => {
                let Some(change) = self.rs_change(p, b) else {
                    return true;
                };
                if !self.rs_commit(Some(id), Cause::Redstone, vec![change]) {
                    return true;
                }
                s.input = (s.input + 1) % 25;
                self.rs_note(p, s.input);
                self.rs_store(s);
                return true;
            }
            71 | 167 => return true,
            64 | 193..=197 if b.data & 8 != 0 => {
                let Some(low) = offset(p, [0, -1, 0]) else {
                    return true;
                };
                self.use_redstone(id, low);
                return true;
            }
            _ => Block {
                data: b.data ^ 4,
                ..b
            },
        };
        let Some(c) = self.rs_change(p, after) else {
            return true;
        };
        if self.rs_commit(Some(id), Cause::Redstone, vec![c]) {
            s.family = family(after.id);
            self.rs_store(s);
        }
        true
    }
    /// Orientation/support after item-to-block mapping, before the ordinary placement commit.
    pub(super) fn redstone_placement(
        &self,
        mut b: Block,
        face: u8,
        yaw: f32,
        pitch: f32,
    ) -> Option<Block> {
        if matches!(b.id, 93 | 149) {
            b.data = ((yaw.rem_euclid(360.0) / 90.0).round() as u8 + 2) & 3;
        }
        if matches!(b.id, 107 | 183..=187) {
            b.data = ((yaw.rem_euclid(360.0) / 90.0).round() as u8) & 3;
        }
        if matches!(b.id, 96 | 167) {
            b.data = match face {
                2 => 0,
                3 => 1,
                4 => 2,
                5 => 3,
                _ => [1, 3, 0, 2][((yaw.rem_euclid(360.0) / 90.0).round() as usize) % 4],
            } | if face == 0 { 8 } else { 0 };
        }
        if matches!(b.id, 29 | 33) {
            b.data = if pitch > 60.0 {
                1
            } else if pitch < -60.0 {
                0
            } else {
                [2, 5, 3, 4][((yaw.rem_euclid(360.0) / 90.0).round() as usize) % 4]
            };
        }
        if matches!(b.id, 77 | 143) {
            b.data = face;
        }
        if matches!(b.id, 50 | 75 | 76) {
            b.data = match face {
                1 => 5,
                2 => 4,
                3 => 3,
                4 => 2,
                5 => 1,
                _ => return None,
            };
        }
        if b.id == 131 {
            b.data = match face {
                2 => 2,
                3 => 0,
                4 => 1,
                5 => 3,
                _ => return None,
            };
        }
        Some(b)
    }
}
impl Game {
    pub(super) fn finish_redstone_placement(
        &mut self,
        id: ConnectionId,
        p: [i32; 3],
        b: Block,
        next: [ItemStack; 36],
    ) -> bool {
        if !aetheris_world::redstone::tracked(b.id) {
            return false;
        }
        if !self.rs_placement_supported(p, b) {
            self.restore_block(id, p[0], p[1] as u8, p[2]);
            self.resync_inventory(id);
            return true;
        }
        let mut b = b;
        let mut changes = vec![];
        if matches!(b.id, 64 | 71 | 193..=197) {
            let Some(top) = offset(p, [0, 1, 0]) else {
                return true;
            };
            if top[1] >= 128
                || self.rs_block(top).is_none_or(|b| b.id != 0)
                || offset(p, [0, -1, 0])
                    .and_then(|p| self.rs_block(p))
                    .is_none_or(|b| !support(b))
            {
                return true;
            }
            b.data = ((self.players[&id].rotation[0].rem_euclid(360.0) / 90.0).round() as u8) & 3;
            let direction = horizontal(b.data);
            let other = offset(p, neg(direction)).and_then(|p| self.rs_block(p));
            let next = offset(p, direction).and_then(|p| self.rs_block(p));
            let hinge = other.is_some_and(|other| other.id == b.id)
                || (next.is_some_and(conductor) && other.is_some_and(|b| !conductor(b)));
            changes.push(
                self.rs_change(
                    top,
                    Block {
                        id: b.id,
                        data: 8 | u8::from(hinge),
                    },
                )
                .unwrap(),
            );
        }
        let Some(c) = self.rs_change(p, b) else {
            return true;
        };
        changes.push(c);
        if matches!(b.id, 64 | 71 | 193..=197) {
            let after: BTreeMap<_, _> = changes.iter().map(|c| (c.position, b)).collect();
            if self
                .rs_push_occupants(&after, &BTreeMap::new(), [0; 3])
                .is_none()
            {
                self.resync_inventory(id);
                return true;
            }
        }
        if self.rs_commit(Some(id), Cause::Redstone, changes) {
            self.players.get_mut(&id).unwrap().inventory = next;
            if self.players[&id].survival {
                self.checkpoint_inventory(id);
                self.resync_inventory(id);
            }
            if let Some(kind) = aetheris_storage::ContainerKind::from_block(b.id) {
                self.add_container(p, kind);
            }
        } else {
            self.restore_block(id, p[0], p[1] as u8, p[2]);
            self.resync_inventory(id);
        }
        true
    }
    pub(super) fn finish_redstone_break(
        &mut self,
        id: ConnectionId,
        p: [i32; 3],
        b: Block,
        next: [ItemStack; 36],
    ) -> bool {
        let sheared = b.id == 132 && self.players[&id].held_item().id == 359;
        if !sheared && !matches!(b.id, 29 | 33 | 34 | 64 | 71 | 193..=197) {
            return false;
        }
        let mut positions = vec![p];
        let mut drop_block = b;
        if matches!(b.id, 29 | 33)
            && b.data & 8 != 0
            && let Some(head) = offset(p, facing(b.data))
            && self.rs_block(head).is_some_and(|h| h.id == 34)
        {
            positions.push(head);
        }
        if b.id == 34
            && let Some(base) = offset(p, neg(facing(b.data)))
            && let Some(base_block) = self.rs_block(base)
            && matches!(base_block.id, 29 | 33)
            && base_block.data & 8 != 0
        {
            positions.push(base);
            drop_block = base_block;
        }
        if matches!(b.id, 64 | 71 | 193..=197)
            && let Some(other) = offset(p, [0, if b.data & 8 == 0 { 1 } else { -1 }, 0])
            && self.rs_block(other).is_some_and(|other| other.id == b.id)
        {
            positions.push(other);
        }
        let changes: Vec<_> = positions
            .into_iter()
            .filter_map(|p| self.rs_change(p, air()))
            .collect();
        let drop = match drop_block.id {
            64 => 324,
            71 => 330,
            193..=197 => 427 + u16::from(drop_block.id - 193),
            29 | 33 => u16::from(drop_block.id),
            132 => 287,
            _ => 0,
        };
        let drops = if self.players[&id].survival && drop > 0 {
            vec![(p, item(drop, 1, 0))]
        } else {
            vec![]
        };
        if self.farm_commit(Some(id), Cause::Redstone, changes, None, drops) {
            if sheared {
                for d in HORIZONTAL {
                    for distance in 1..=41 {
                        let Some(q) = offset(p, d.map(|v| v * distance)) else {
                            break;
                        };
                        let Some(block) = self.rs_block(q) else {
                            break;
                        };
                        if block.id == 131 {
                            if let Some(mut state) = self.rs_state(q, block) {
                                state.input = 0;
                                state.ticks = 0;
                                self.rs_store(state);
                            }
                            break;
                        }
                        if block.id != 132 {
                            break;
                        }
                    }
                }
            }
            self.players.get_mut(&id).unwrap().inventory = next;
            self.players.get_mut(&id).unwrap().mining = None;
            self.checkpoint_inventory(id);
            self.resync_inventory(id);
        } else {
            self.restore_block(id, p[0], p[1] as u8, p[2]);
        }
        true
    }
}
impl Game {
    pub(super) fn redstone_washable(&self, id: u8) -> bool {
        matches!(id,50|55|69|70|72|75..=77|93|94|131|132|143|147..=150)
    }
    pub(super) fn wash_redstone(&mut self, p: [i32; 3], b: Block, water: Block) -> bool {
        let id = match b.id {
            55 => 331,
            75 | 76 => 76,
            93 | 94 => 356,
            149 | 150 => 404,
            132 => 287,
            _ => u16::from(b.id),
        };
        let Some(c) = self.rs_change(p, water) else {
            return false;
        };
        self.farm_commit(None, Cause::Wash, vec![c], None, vec![(p, item(id, 1, 0))])
    }
}

impl Game {
    fn rs_reserve_action(&mut self, blast: bool) -> bool {
        if self.dynamics.mechanism_tick != self.tick {
            self.dynamics.mechanism_tick = self.tick;
            self.dynamics.piston_actions = 0;
            self.dynamics.blast_actions = 0;
        }
        let (count, limit) = if blast {
            (&mut self.dynamics.blast_actions, 4)
        } else {
            (&mut self.dynamics.piston_actions, 16)
        };
        if *count >= limit {
            return false;
        }
        *count += 1;
        true
    }
    pub(crate) fn rs_arrow_button(&mut self, point: [f32; 3]) -> bool {
        let p = point.map(|v| v.floor() as i32);
        let Some(b) = self.rs_block(p) else {
            return false;
        };
        if b.id != 143 {
            return false;
        }
        let Some(mut s) = self.rs_state(p, b) else {
            return false;
        };
        if b.data & 8 == 0
            && !self.rs_set(
                p,
                Block {
                    data: b.data | 8,
                    ..b
                },
            )
        {
            return false;
        }
        s.ticks = 30;
        self.rs_store(s);
        true
    }
}
impl Game {
    /// At most 32 piston tiles per streaming call; one cursor per player, no unbounded queue.
    pub(super) fn stream_pistons(&mut self, id: ConnectionId) -> bool {
        let Some((pos, from)) = self.players.get(&id).and_then(|p| p.piston_stream) else {
            return false;
        };
        if !self.players[&id].sent.contains(&pos) {
            self.players.get_mut(&id).unwrap().piston_stream = None;
            return false;
        }
        let motions: Vec<_> = self
            .dynamics
            .pistons
            .iter()
            .filter(|m| {
                ChunkPos::from_block(m.base[0], m.base[2]) == pos
                    || m.blocks
                        .iter()
                        .any(|b| ChunkPos::from_block(b.to[0], b.to[2]) == pos)
            })
            .cloned()
            .collect();
        for m in motions {
            self.stream_piston_motion(id, &m);
        }
        let tiles = self.world.piston_tiles(pos, from, 32);
        let busy = tiles.len() == 32;
        for (index, p, b) in tiles {
            self.players.get_mut(&id).unwrap().piston_stream = Some((pos, index + 1));
            if self
                .dynamics
                .pistons
                .iter()
                .any(|m| m.base != p && m.blocks.iter().any(|b| b.to == p))
            {
                continue;
            }
            if !self.send_checked(id, self.piston_arm_packet(p, b)) {
                self.pending_kicks.insert(id);
                return true;
            }
            self.players.get_mut(&id).unwrap().piston_stream = Some((pos, index + 1));
        }
        if !busy {
            self.players.get_mut(&id).unwrap().piston_stream = None;
        }
        busy
    }
}

impl Game {
    fn rs_neighbors_resident(&self, p: [i32; 3]) -> bool {
        SIDES
            .into_iter()
            .filter_map(|d| offset(p, d))
            .filter(|q| (0..128).contains(&q[1]))
            .all(|q| self.rs_block(q).is_some())
    }
}
