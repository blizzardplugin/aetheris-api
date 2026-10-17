//! Agricultura MCPE 0.15: decisões finitas, lotes canceláveis e journal de mundo/inventário existente.
use super::*;
use aetheris_plugin_api::block_updates::{BlockChange, BlockUpdateCause as Cause};
use aetheris_world::agriculture::offset;
mod fungi;
const SIDES: [[i32; 3]; 4] = [[0, 0, 1], [-1, 0, 0], [0, 0, -1], [1, 0, 0]];
const BUDGET: usize = 128;
fn crop(id: u8) -> bool {
    matches!(id, 59 | 104 | 105 | 141 | 142 | 244)
}
fn plant_item(item: ItemStack) -> Option<u8> {
    Some(match (item.id, item.data) {
        (295, 0) => 59,
        (361, 0) => 104,
        (362, 0) => 105,
        (391, 0) => 141,
        (392, 0) => 142,
        (458, 0) => 244,
        (338, 0) => 83,
        (39, 0) => 39,
        (40, 0) => 40,
        (81, 0) => 81,
        (372, 0) => 115,
        (351, 3) => 127,
        _ => return None,
    })
}
fn item(id: u16, count: u8, data: u16) -> ItemStack {
    ItemStack {
        id,
        count,
        data,
        ..Default::default()
    }
}
struct Roll(u64);
impl Roll {
    fn next(&mut self, n: u64) -> u64 {
        let mut x = self.0.max(1);
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x % n
    }
}
fn solid(b: Block) -> bool {
    aetheris_world::blocks::collides(b, [0.1; 3], [0.9; 3])
}
impl Game {
    /// Override imediato da hidratação; use set_weather para clima persistente/sincronizado.
    /// O ciclo climático reaplica seu estado no próximo tick.
    pub fn set_agriculture_rain(&mut self, raining: bool) {
        self.world.set_raining(raining);
    }
    fn farm_block(&self, p: [i32; 3]) -> Option<Block> {
        self.world.resident_block(p)
    }
    fn farm_change(&self, p: [i32; 3], after: Block) -> Option<BlockChange> {
        let b = self.farm_block(p)?;
        Some(BlockChange {
            position: p,
            before: [b.id, b.data],
            after: [after.id, after.data],
        })
    }
    fn sky_darken(&self) -> u8 {
        let solar = match self.dynamics.time % 24000 {
            0..=12000 => 0,
            12001..=13000 => ((self.dynamics.time - 12000) * 11 / 1000) as u8,
            13001..=23000 => 11,
            _ => ((24000 - self.dynamics.time) * 11 / 1000) as u8,
        };
        solar.max(match self.dynamics.weather.kind {
            1 => 3,
            2 | 3 => 6,
            _ => 0,
        })
    }
    fn crop_light(&self, p: [i32; 3], min: u8) -> bool {
        self.world.agriculture_light(p, min, self.sky_darken())
    }
    fn hydrated(&self, p: [i32; 3]) -> Option<bool> {
        if offset(p, [0, 1, 0]).is_some_and(|at| self.world.rain_reaches(at)) {
            return Some(true);
        }
        let mut complete = true;
        for dx in -4..=4 {
            for dz in -4..=4 {
                for dy in 0..=1 {
                    let Some(at) = offset(p, [dx, dy, dz]) else {
                        complete = false;
                        continue;
                    };
                    match self.farm_block(at) {
                        Some(b) if matches!(b.id, 8 | 9) => return Some(true),
                        None => complete = false,
                        _ => {}
                    }
                }
            }
        }
        complete.then_some(false)
    }
    fn supports_plant(&self, p: [i32; 3], b: Block) -> Option<bool> {
        let below = self.farm_block(offset(p, [0, -1, 0])?)?;
        if crop(b.id) {
            return Some(below.id == 60);
        }
        Some(match b.id {
            31 | 37 | 38 => matches!(below.id, 2 | 3 | 60 | 110 | 243),
            32 => matches!(below.id, 2 | 3 | 12 | 110 | 172 | 179),
            39 | 40 => {
                matches!(below.id, 110 | 243)
                    || (solid(below) && !self.world.agriculture_light(p, 13, self.sky_darken()))
            }
            115 => below.id == 88,
            127 => {
                let support = self.farm_block(offset(p, SIDES[(b.data & 3) as usize])?)?;
                support.id == 17 && support.data & 3 == 3
            }
            83 => {
                let mut base = p;
                // Manual towers can be taller than the natural limit. Follow at most world height.
                while self.farm_block(offset(base, [0, -1, 0])?)?.id == 83 {
                    base[1] -= 1;
                }
                let soil = offset(base, [0, -1, 0])?;
                if !matches!(self.farm_block(soil)?.id, 2 | 3 | 12) {
                    return Some(false);
                }
                let mut complete = true;
                for side in SIDES {
                    match self.farm_block(offset(soil, side)?) {
                        Some(b) if matches!(b.id, 8 | 9) => return Some(true),
                        None => complete = false,
                        _ => {}
                    }
                }
                if !complete {
                    return None;
                }
                false
            }
            81 => {
                if !matches!(below.id, 12 | 81) {
                    return Some(false);
                }
                for side in SIDES {
                    let side = self.farm_block(offset(p, side)?)?;
                    if solid(side) || matches!(side.id, 10 | 11) {
                        return Some(false);
                    }
                }
                true
            }
            _ => true,
        })
    }
    fn growth_bound(&self, p: [i32; 3], id: u8) -> Option<u64> {
        let mut factor = 1.0f32;
        for dx in -1..=1 {
            for dz in -1..=1 {
                let b = self.farm_block(offset(p, [dx, -1, dz])?)?;
                if b.id == 60 {
                    factor += if b.data > 0 { 3.0 } else { 1.0 }
                        / if dx == 0 && dz == 0 { 1.0 } else { 4.0 };
                }
            }
        }
        let same = |d| self.farm_block(offset(p, d)?).map(|b| b.id == id);
        let x = same([1, 0, 0])? | same([-1, 0, 0])?;
        let z = same([0, 0, 1])? | same([0, 0, -1])?;
        let diagonal =
            same([1, 0, 1])? | same([1, 0, -1])? | same([-1, 0, 1])? | same([-1, 0, -1])?;
        if (x && z) || diagonal {
            factor /= 2.0;
        }
        Some((25.0 / factor).floor() as u64 + 1)
    }
    /// Consulta única e determinística por tick/posição: validação e commit veem os mesmos drops.
    pub(super) fn agricultural_drops(
        &self,
        p: [i32; 3],
        b: Block,
        held: ItemStack,
    ) -> Option<Vec<ItemStack>> {
        let mut r = Roll(
            self.config.world.seed as u64
                ^ self.tick.wrapping_mul(0x9e3779b97f4a7c15)
                ^ (p[0] as u64).rotate_left(17)
                ^ (p[1] as u64).rotate_left(31)
                ^ (p[2] as u64).rotate_left(43),
        );
        let fortune = u64::from(crate::enchantments::active(held).enchantments[18].min(3));
        let mature = b.data >= 7;
        let mut drops = match b.id {
            59 => {
                if mature {
                    vec![item(296, 1, 0), item(295, r.next(4 + fortune) as u8, 0)]
                } else {
                    vec![item(295, 1, 0)]
                }
            }
            141 | 142 => {
                let id = if b.id == 141 { 391 } else { 392 };
                let mut v = vec![item(
                    id,
                    if mature {
                        1 + r.next(4 + fortune) as u8
                    } else {
                        1
                    },
                    0,
                )];
                if b.id == 142 && mature && r.next(50) == 0 {
                    v.push(item(394, 1, 0));
                }
                v
            }
            244 => {
                if mature {
                    vec![item(457, 1, 0), item(458, r.next(4) as u8, 0)]
                } else {
                    vec![item(458, 1, 0)]
                }
            }
            104 | 105 => vec![item(
                if b.id == 104 { 361 } else { 362 },
                r.next(3) as u8,
                0,
            )],
            32 => vec![item(280, r.next(3) as u8, 0)],
            37..=40 => vec![item(u16::from(b.id), 1, u16::from(b.data))],
            99 | 100 => vec![if held.enchantments[16] > 0 {
                item(u16::from(b.id), 1, 14)
            } else {
                item(if b.id == 99 { 39 } else { 40 }, r.next(3) as u8, 0)
            }],
            81 => vec![item(81, 1, 0)],
            83 => vec![item(338, 1, 0)],
            115 => vec![item(
                372,
                if b.data >= 3 {
                    2 + r.next(3 + fortune) as u8
                } else {
                    1
                },
                0,
            )],
            127 => vec![item(351, if b.data >= 8 { 3 } else { 1 }, 3)],
            31 => {
                if held.id == 359 {
                    vec![item(31, 1, u16::from(b.data))]
                } else if r.next(16) == 0 {
                    vec![item(295, 1, 0)]
                } else {
                    vec![]
                }
            }
            103 => vec![if held.enchantments[16] > 0 {
                item(103, 1, 0)
            } else {
                item(360, (3 + r.next(5) + r.next(fortune + 1)).min(9) as u8, 0)
            }],
            _ => return None,
        };
        drops.retain(|s| s.count > 0);
        Some(drops)
    }
    pub(super) fn authorize_block_changes(
        &mut self,
        actor: Option<ConnectionId>,
        cause: Cause,
        changes: &[BlockChange],
    ) -> bool {
        if changes.iter().any(|c| {
            self.piston_motion_busy(c.position)
                || self.farm_block(c.position)
                    != Some(Block {
                        id: c.before[0],
                        data: c.before[1],
                    })
        }) {
            return false;
        }
        let event = GameplayEvent::Agriculture {
            player: actor.and_then(|id| PlayerHandle::new(id.0)),
            cause,
            changes,
        };
        if event.payload().is_err() {
            return false;
        }
        let mut native = BlockUpdateEvent::new(actor.map(|id| id.0), cause, changes.to_vec());
        let report = self.events.agriculture.dispatch(&mut native);
        native.cancelled |= !report.failures.is_empty();
        self.report(report);
        if self.wasm_cancelled(&event, native.cancelled) {
            return false;
        }
        true
    }
    pub(super) fn farm_commit(
        &mut self,
        actor: Option<ConnectionId>,
        cause: Cause,
        changes: Vec<BlockChange>,
        next: Option<[ItemStack; 36]>,
        drops: Vec<([i32; 3], ItemStack)>,
    ) -> bool {
        self.farm_commit_mode(actor, cause, changes, next, drops, true)
    }
    pub(crate) fn farm_commit_projected(
        &mut self,
        actor: Option<ConnectionId>,
        cause: Cause,
        changes: Vec<BlockChange>,
        drops: Vec<([i32; 3], ItemStack)>,
    ) -> bool {
        self.farm_commit_mode(actor, cause, changes, None, drops, false)
    }
    fn farm_commit_mode(
        &mut self,
        actor: Option<ConnectionId>,
        cause: Cause,
        changes: Vec<BlockChange>,
        next: Option<[ItemStack; 36]>,
        drops: Vec<([i32; 3], ItemStack)>,
        publish: bool,
    ) -> bool {
        if changes.is_empty()
            || changes.len() > aetheris_plugin_api::block_updates::MAX_BLOCK_CHANGES
            || self.dynamics.entities.len() + drops.len() > aetheris_storage::MAX_ENTITIES
            || self
                .dynamics
                .next_id
                .checked_add(drops.len() as u64)
                .is_none()
            || drops.iter().any(|(p, s)| {
                !catalog::allowed(*s)
                    || !(0..128).contains(&p[1])
                    || p[0].unsigned_abs() > 29_999_999
                    || p[2].unsigned_abs() > 29_999_999
            })
        {
            return false;
        }
        if !self.authorize_block_changes(actor, cause, &changes) {
            return false;
        }
        if let (Some(id), Some(next)) = (actor, next.as_ref()) {
            let differences = transactions::differences(&self.players[&id].inventory, next);
            if !self.authorize_inventory(
                id,
                aetheris_plugin_api::InventoryAction::Block,
                &differences,
            ) {
                return false;
            }
        }
        let batch: Vec<_> = changes
            .iter()
            .map(|c| {
                (
                    c.position,
                    Block {
                        id: c.before[0],
                        data: c.before[1],
                    },
                    Block {
                        id: c.after[0],
                        data: c.after[1],
                    },
                )
            })
            .collect();
        if self.world.apply_blocks(&batch).is_err() {
            return false;
        }
        if let (Some(id), Some(next)) = (actor, next) {
            self.players.get_mut(&id).expect("ator validado").inventory = next;
            self.checkpoint_inventory(id);
            self.resync_inventory(id);
        }
        for c in changes {
            if c.before[0] == 60 && c.after[0] == 3 {
                let raised: Vec<_> = self
                    .players
                    .iter()
                    .filter(|(_, p)| {
                        p.phase == Phase::Spawned
                            && p.position.x + 0.3 > c.position[0] as f32
                            && p.position.x - 0.3 < (c.position[0] + 1) as f32
                            && p.position.z + 0.3 > c.position[2] as f32
                            && p.position.z - 0.3 < (c.position[2] + 1) as f32
                            && p.position.y >= c.position[1] as f32 + 0.93
                            && p.position.y < (c.position[1] + 1) as f32
                    })
                    .map(|(id, _)| *id)
                    .collect();
                for id in raised {
                    let p = self.players.get_mut(&id).unwrap();
                    p.position.y = (c.position[1] + 1) as f32;
                    p.fall_peak = p.position.y;
                    self.correction(id);
                }
            }
            self.wire
                .remove(&ChunkPos::from_block(c.position[0], c.position[2]));
            if !publish {
                self.schedule_fluid_change(
                    c.position[0],
                    c.position[1] as u8,
                    c.position[2],
                    Block {
                        id: c.after[0],
                        data: c.after[1],
                    },
                    None,
                );
                continue;
            }
            self.publish_block(
                c.position[0],
                c.position[1] as u8,
                c.position[2],
                Block {
                    id: c.after[0],
                    data: c.after[1],
                },
                None,
            );
        }
        for (p, s) in drops {
            self.spawn_item(
                s,
                Position {
                    x: p[0] as f32 + 0.5,
                    y: p[1] as f32 + 0.25,
                    z: p[2] as f32 + 0.5,
                },
            )
            .expect("cota e posição previamente validadas");
        }
        true
    }
    fn farm_next_item(&self, id: ConnectionId, hoe: bool) -> Option<[ItemStack; 36]> {
        let p = &self.players[&id];
        let mut next = p.inventory;
        if p.survival {
            let slot = p.hotbar[p.selected]? as usize;
            if hoe {
                survival::combat::wear(&mut next[slot], 1);
            } else {
                next[slot].count = next[slot].count.checked_sub(1)?;
                if next[slot].count == 0 {
                    next[slot] = ItemStack::default();
                }
            }
        }
        Some(next)
    }
    /// Interações agrícolas são reconhecidas antes da colocação genérica de blocos.
    pub(super) fn use_agriculture(&mut self, id: ConnectionId, request: game::BlockUse) -> bool {
        let held = self.players[&id].held_item();
        let hoe = matches!(held.id, 290..=294);
        let meal = held.id == 351 && held.data == 15;
        let Some(plant) = plant_item(held).or_else(|| (hoe || meal).then_some(0)) else {
            return false;
        };
        if request.face > 5 {
            return true;
        }
        let clicked = [request.x, request.y, request.z];
        if !self.action_allowed(id, request.x, request.y as u8, request.z) {
            self.resync_inventory(id);
            return true;
        }
        let Some(old) = self.farm_block(clicked) else {
            return true;
        };
        let mut changes = Vec::new();
        let cause;
        if hoe {
            if request.face != 0
                && matches!(old.id, 2 | 3 | 198)
                && self
                    .farm_block(offset(clicked, [0, 1, 0]).unwrap_or(clicked))
                    .is_some_and(|b| b.id == 0)
            {
                changes.push(
                    self.farm_change(clicked, Block { id: 60, data: 0 })
                        .unwrap(),
                );
            }
            cause = Cause::Till;
        } else if meal {
            changes = self.fertilized(clicked, old, random::next());
            cause = Cause::Fertilize;
        } else {
            let d = match request.face {
                0 => [0, -1, 0],
                1 => [0, 1, 0],
                2 => [0, 0, -1],
                3 => [0, 0, 1],
                4 => [-1, 0, 0],
                _ => [1, 0, 0],
            };
            let p = if aetheris_world::blocks::replaceable(old.id) && old.id != 0 {
                clicked
            } else {
                let Some(p) = offset(clicked, d) else {
                    return true;
                };
                p
            };
            let data = if plant == 127 {
                match request.face {
                    2 => 0,
                    3 => 2,
                    4 => 3,
                    5 => 1,
                    _ => return true,
                }
            } else {
                0
            };
            let block = Block { id: plant, data };
            if p[1] > 0
                && p[1] < 128
                && self
                    .farm_block(p)
                    .is_some_and(|b| aetheris_world::blocks::replaceable(b.id))
                && (!crop(plant) || request.face == 1)
                && self.supports_plant(p, block) == Some(true)
                && (!crop(plant) || self.crop_light(p, 8) || self.world.agriculture_sky(p))
                && !self.players.values().any(|player| {
                    player.phase == Phase::Spawned
                        && aetheris_world::blocks::collides(
                            block,
                            [
                                player.position.x - 0.3 - p[0] as f32,
                                player.position.y - p[1] as f32,
                                player.position.z - 0.3 - p[2] as f32,
                            ],
                            [
                                player.position.x + 0.3 - p[0] as f32,
                                player.position.y + 1.8 - p[1] as f32,
                                player.position.z + 0.3 - p[2] as f32,
                            ],
                        )
                })
            {
                let mut event = BlockPlaceEvent {
                    player: id.0,
                    position: p,
                    block: plant,
                    cancelled: false,
                };
                let report = self.events.block_place.dispatch(&mut event);
                event.cancelled |= !report.failures.is_empty();
                self.report(report);
                if !self.wasm_cancelled(
                    &GameplayEvent::BlockPlace {
                        player: PlayerHandle::new(id.0).unwrap(),
                        position: p,
                        block: plant,
                    },
                    event.cancelled,
                ) {
                    changes.push(self.farm_change(p, block).unwrap());
                }
            }
            cause = Cause::Plant;
        }
        if let Some(next) = self.farm_next_item(id, hoe) {
            self.farm_commit(Some(id), cause, changes, Some(next), vec![]);
        }
        self.restore_block(id, request.x, request.y as u8, request.z);
        if let Some(p) = offset(
            clicked,
            match request.face {
                0 => [0, -1, 0],
                1 => [0, 1, 0],
                2 => [0, 0, -1],
                3 => [0, 0, 1],
                4 => [-1, 0, 0],
                _ => [1, 0, 0],
            },
        ) && (0..128).contains(&p[1])
        {
            self.restore_block(id, p[0], p[1] as u8, p[2]);
        }
        self.resync_inventory(id);
        true
    }
    pub(super) fn fertilized(&self, p: [i32; 3], b: Block, seed: u64) -> Vec<BlockChange> {
        if matches!(b.id, 39 | 40) {
            return self.fertilize_fungus(p, b, seed);
        }
        let mut r = Roll(seed);
        let mut result = Vec::new();
        let next = if crop(b.id) && b.data < 7 {
            Some(Block {
                id: b.id,
                data: (b.data + 2 + r.next(4) as u8).min(7),
            })
        } else if b.id == 127 && b.data < 8 {
            Some(Block {
                id: 127,
                data: b.data + 4,
            })
        } else {
            None
        };
        if let Some(next) = next
            && self.supports_plant(p, b) == Some(true)
        {
            result.push(self.farm_change(p, next).unwrap());
        }
        if b.id == 83 && self.supports_plant(p, b) == Some(true) {
            let mut base = p;
            while base[1] > 0
                && self
                    .farm_block(offset(base, [0, -1, 0]).unwrap())
                    .is_some_and(|b| b.id == 83)
            {
                base[1] -= 1;
            }
            for dy in 1..3 {
                let Some(at) = offset(base, [0, dy, 0]) else {
                    break;
                };
                match self.farm_block(at) {
                    Some(Block { id: 0, .. }) => {
                        result.push(self.farm_change(at, Block { id: 83, data: 0 }).unwrap())
                    }
                    Some(Block { id: 83, .. }) => {}
                    _ => break,
                }
            }
        }
        if b.id == 2 {
            for _ in 0..32 {
                let d = [
                    r.next(7) as i32 - 3,
                    r.next(3) as i32 - 1,
                    r.next(7) as i32 - 3,
                ];
                let Some(at) = offset(p, [d[0], d[1] + 1, d[2]]) else {
                    continue;
                };
                if self.farm_block(at).is_some_and(|b| b.id == 0)
                    && offset(at, [0, -1, 0])
                        .and_then(|p| self.farm_block(p))
                        .is_some_and(|b| b.id == 2)
                    && self.crop_light(at, 8)
                    && !result.iter().any(|c| c.position == at)
                {
                    let id = if r.next(8) == 0 {
                        if r.next(2) == 0 { 37 } else { 38 }
                    } else {
                        31
                    };
                    result.push(
                        self.farm_change(
                            at,
                            Block {
                                id,
                                data: if id == 31 { 1 } else { 0 },
                            },
                        )
                        .unwrap(),
                    );
                }
            }
        }
        result
    }
    fn pop_plant(&mut self, p: [i32; 3], b: Block, cause: Cause) -> bool {
        let drops = self
            .agricultural_drops(p, b, ItemStack::default())
            .unwrap_or_default()
            .into_iter()
            .map(|s| (p, s))
            .collect();
        self.farm_commit(
            None,
            cause,
            vec![self.farm_change(p, Block::default()).unwrap()],
            None,
            drops,
        )
    }
    pub(super) fn agriculture_random(&mut self, p: [i32; 3], seed: u64) {
        let Some(b) = self.farm_block(p) else {
            return;
        };
        let mut r = Roll(seed);
        if b.id == 60 {
            let Some(above) = offset(p, [0, 1, 0]).and_then(|p| self.farm_block(p)) else {
                return;
            };
            let next = if solid(above) {
                Some((Block { id: 3, data: 0 }, Cause::Dry))
            } else {
                match self.hydrated(p) {
                    Some(true) if b.data != 7 => Some((Block { id: 60, data: 7 }, Cause::Hydrate)),
                    Some(false) if b.data > 0 => Some((
                        Block {
                            id: 60,
                            data: b.data - 1,
                        },
                        Cause::Dry,
                    )),
                    Some(false) if !crop(above.id) => Some((Block { id: 3, data: 0 }, Cause::Dry)),
                    _ => None,
                }
            };
            if let Some((next, cause)) = next {
                self.farm_commit(
                    None,
                    cause,
                    vec![self.farm_change(p, next).unwrap()],
                    None,
                    vec![],
                );
            }
            return;
        }
        if self.supports_plant(p, b) == Some(false) {
            self.pop_plant(p, b, Cause::Support);
            return;
        }
        if self.supports_plant(p, b).is_none() {
            return;
        }
        if matches!(b.id, 39 | 40) {
            self.spread_fungus(p, b, seed);
            return;
        }
        if crop(b.id) {
            if !self.crop_light(p, 8) && !self.world.agriculture_sky(p) {
                self.pop_plant(p, b, Cause::Support);
                return;
            }
            if !self.crop_light(p, 9) {
                return;
            }
            let Some(bound) = self.growth_bound(p, b.id) else {
                return;
            };
            if r.next(bound) != 0 {
                return;
            }
            if b.data < 7 {
                self.farm_commit(
                    None,
                    Cause::Grow,
                    vec![
                        self.farm_change(
                            p,
                            Block {
                                id: b.id,
                                data: b.data + 1,
                            },
                        )
                        .unwrap(),
                    ],
                    None,
                    vec![],
                );
            } else if matches!(b.id, 104 | 105) {
                let fruit = if b.id == 104 { 86 } else { 103 };
                if SIDES.iter().any(|d| {
                    offset(p, *d)
                        .and_then(|p| self.farm_block(p))
                        .is_some_and(|b| b.id == fruit)
                }) {
                    return;
                }
                let Some(at) = offset(p, SIDES[r.next(4) as usize]) else {
                    return;
                };
                if self.farm_block(at).is_some_and(|b| b.id == 0)
                    && offset(at, [0, -1, 0])
                        .and_then(|p| self.farm_block(p))
                        .is_some_and(|b| matches!(b.id, 2 | 3 | 60))
                {
                    self.farm_commit(
                        None,
                        Cause::Grow,
                        vec![self.farm_change(at, Block { id: fruit, data: 0 }).unwrap()],
                        None,
                        vec![],
                    );
                }
            }
            return;
        }
        if b.id == 115 && b.data < 3 && r.next(13) == 0 {
            self.farm_commit(
                None,
                Cause::Grow,
                vec![
                    self.farm_change(
                        p,
                        Block {
                            id: 115,
                            data: b.data + 1,
                        },
                    )
                    .unwrap(),
                ],
                None,
                vec![],
            );
        }
        if b.id == 127 && b.data < 8 && r.next(46) == 0 {
            self.farm_commit(
                None,
                Cause::Grow,
                vec![
                    self.farm_change(
                        p,
                        Block {
                            id: 127,
                            data: b.data + 4,
                        },
                    )
                    .unwrap(),
                ],
                None,
                vec![],
            );
        }
        if matches!(b.id, 81 | 83) {
            if offset(p, [0, -1, 0])
                .and_then(|p| self.farm_block(p))
                .is_some_and(|below| below.id == b.id)
            {
                return;
            }
            let mut height = 1;
            while height < 3
                && offset(p, [0, height, 0])
                    .and_then(|p| self.farm_block(p))
                    .is_some_and(|above| above.id == b.id)
            {
                height += 1;
            }
            let Some(top) = offset(p, [0, height, 0]) else {
                return;
            };
            if height >= 3 || !self.farm_block(top).is_some_and(|b| b.id == 0) {
                return;
            }
            let mut changes = vec![
                self.farm_change(
                    p,
                    Block {
                        id: b.id,
                        data: if b.data == 15 { 0 } else { b.data + 1 },
                    },
                )
                .unwrap(),
            ];
            if b.data == 15 {
                changes.push(self.farm_change(top, Block { id: b.id, data: 0 }).unwrap());
            }
            self.farm_commit(None, Cause::Grow, changes, None, vec![]);
        }
    }
    pub(super) fn tick_agriculture(&mut self) {
        for p in self.world.agriculture_cells(BUDGET) {
            let Some(b) = self.farm_block(p) else {
                continue;
            };
            // Suporte/obstrução não aguardam o sorteio de crescimento.
            if b.id != 60 && self.supports_plant(p, b) == Some(false) {
                self.pop_plant(p, b, Cause::Support);
                continue;
            }
            if b.id == 60
                && offset(p, [0, 1, 0])
                    .and_then(|p| self.farm_block(p))
                    .is_some_and(solid)
            {
                self.agriculture_random(p, random::next());
                continue;
            }
            let roll = random::next();
            if roll % 4096 < u64::from(self.config.gameplay.agriculture_random_tick_speed) {
                self.agriculture_random(p, random::next());
            }
        }
    }
    pub(super) fn trample_farmland(&mut self, id: ConnectionId, p: [i32; 3], distance: f32) {
        self.trample(Some(id), p, distance);
    }
    pub(super) fn trample_entity_farmland(&mut self, p: [i32; 3], distance: f32) -> bool {
        self.trample(None, p, distance)
    }
    fn trample(&mut self, actor: Option<ConnectionId>, p: [i32; 3], distance: f32) -> bool {
        if distance <= 0.5 || self.farm_block(p).is_none_or(|b| b.id != 60) {
            return false;
        }
        let chance = ((distance - 0.5) * 1000.0).clamp(0.0, 1000.0) as u64;
        if random::next() % 1000 >= chance {
            return false;
        }
        self.farm_commit(
            actor,
            Cause::Trample,
            vec![self.farm_change(p, Block { id: 3, data: 0 }).unwrap()],
            None,
            vec![],
        )
    }
    pub(super) fn wash_plant(&mut self, p: [i32; 3], old: Block, next: Block) -> bool {
        let drops = self
            .agricultural_drops(p, old, ItemStack::default())
            .unwrap_or_default()
            .into_iter()
            .map(|s| (p, s))
            .collect();
        self.farm_commit(
            None,
            Cause::Wash,
            vec![self.farm_change(p, next).unwrap()],
            None,
            drops,
        )
    }
}
#[cfg(test)]
mod tests;
