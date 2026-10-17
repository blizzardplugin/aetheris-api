//! Planejamento pode atravessar portas elegíveis; movimento espera a mutação real.
use super::*;
use aetheris_plugin_api::block_updates::{BlockChange, BlockUpdateCause as Cause};
use aetheris_storage::{DoorBreakState, MobDoorClose};
pub(super) fn wooden(id: u8) -> bool {
    matches!(id, 64 | 193..=197)
}
impl Game {
    pub(super) fn mob_door_pair(&self, p: [i32; 3]) -> Option<([i32; 3], Block, Block)> {
        let mut p = p;
        let b = self.world.resident_block(p)?;
        if !wooden(b.id) {
            return None;
        }
        if b.data & 8 != 0 {
            p[1] -= 1;
        }
        let lower = self.world.resident_block(p)?;
        let upper = self.world.resident_block([p[0], p[1] + 1, p[2]])?;
        (wooden(lower.id) && lower.data < 8 && upper.id == lower.id && upper.data & 8 != 0)
            .then_some((p, lower, upper))
    }
    pub(super) fn mob_can_use_door(&self, kind: u8) -> bool {
        kind == 15 || (matches!(kind, 32 | 44 | 47) && self.world_difficulty() == 3)
    }
    /// Projeta somente portas; paredes e espaço superior continuam sujeitos à colisão.
    pub(super) fn mob_navigation_space(
        &self,
        e: &StoredEntity,
        at: [f32; 3],
        w: f32,
        h: f32,
    ) -> bool {
        let mut changes = Vec::new();
        for x in (at[0] - w / 2.0).floor() as i32..=(at[0] + w / 2.0).floor() as i32 {
            for z in (at[2] - w / 2.0).floor() as i32..=(at[2] + w / 2.0).floor() as i32 {
                for y in at[1].floor() as i32..=(at[1] + h - 0.001).floor() as i32 {
                    let p = [x, y, z];
                    if let Some(b) = self.world.collision_block(p)
                        && matches!(b.id, 64 | 71 | 193..=197)
                        && b.data & 4 == 0
                        && (b.id == 71 || !self.mob_can_use_door(e.kind))
                    {
                        return false;
                    }
                }
            }
        }
        if self.mob_can_use_door(e.kind) {
            for x in (at[0] - w / 2.0).floor() as i32..=(at[0] + w / 2.0).floor() as i32 {
                for z in (at[2] - w / 2.0).floor() as i32..=(at[2] + w / 2.0).floor() as i32 {
                    for y in at[1].floor() as i32..=(at[1] + h - 0.001).floor() as i32 {
                        if let Some((p, lo, hi)) = self.mob_door_pair([x, y, z]) {
                            for (q, b) in [(p, lo), ([p[0], p[1] + 1, p[2]], hi)] {
                                if !changes.iter().any(|c: &BlockChange| c.position == q) {
                                    changes.push(BlockChange {
                                        position: q,
                                        before: [b.id, b.data],
                                        after: [0, 0],
                                    });
                                }
                            }
                        }
                    }
                }
            }
        }
        self.rs_spawn_space(at, w, h, &changes)
    }
    /// Retorna false enquanto o zumbi trabalha; nenhum passo atravessa porta fechada.
    pub(super) fn navigate_door(&mut self, e: &mut StoredEntity, next: [i32; 3]) -> bool {
        let Some((p, lo, hi)) = self.mob_door_pair(next) else {
            if let Some(m) = &mut e.mob {
                m.door_break = None;
            }
            return true;
        };
        if lo.data & 4 != 0 {
            if let Some(m) = &mut e.mob {
                m.door_break = None;
            }
            return true;
        }
        if !self.mob_can_use_door(e.kind)
            || distance(
                e.position,
                [p[0] as f32 + 0.5, p[1] as f32, p[2] as f32 + 0.5],
            ) > 2.5
        {
            if let Some(m) = &mut e.mob {
                m.door_break = None;
            }
            return false;
        }
        if e.kind == 15 {
            if self.dynamics.mob_doors.len() >= 256
                && !self.dynamics.mob_doors.iter().any(|d| d.position == p)
            {
                return false;
            }
            let open = Block {
                data: lo.data | 4,
                ..lo
            };
            if !self.farm_commit(
                None,
                Cause::MobDoor,
                vec![BlockChange {
                    position: p,
                    before: [lo.id, lo.data],
                    after: [open.id, open.data],
                }],
                None,
                vec![],
            ) {
                return false;
            }
            if let Some(d) = self.dynamics.mob_doors.iter_mut().find(|d| d.position == p) {
                d.ticks = 60;
            } else {
                self.dynamics.mob_doors.push(MobDoorClose {
                    position: p,
                    lower: [open.id, open.data],
                    upper: [hi.id, hi.data],
                    ticks: 60,
                });
            }
            self.dynamics.dirty = true;
            self.broadcast(game::level_event(
                1003,
                position(p.map(|v| v as f32 + 0.5)),
                0,
            ));
            return true;
        }
        let state = e.mob.get_or_insert_default();
        let mut work = state
            .door_break
            .filter(|d| d.position == p && d.block == [lo.id, lo.data])
            .unwrap_or(DoorBreakState {
                position: p,
                block: [lo.id, lo.data],
                ticks: 0,
            });
        work.ticks = work.ticks.saturating_add(1).min(240);
        state.door_break = Some(work);
        if work.ticks.is_multiple_of(20) {
            self.broadcast(game::level_event(
                1010,
                position(p.map(|v| v as f32 + 0.5)),
                0,
            ));
        }
        if work.ticks < 240 {
            return false;
        }
        // Não há drop: quebra destrutiva de zumbi, ambas as metades no mesmo lote.
        let changes = vec![
            BlockChange {
                position: p,
                before: [lo.id, lo.data],
                after: [0, 0],
            },
            BlockChange {
                position: [p[0], p[1] + 1, p[2]],
                before: [hi.id, hi.data],
                after: [0, 0],
            },
        ];
        if !self.farm_commit(None, Cause::MobDoor, changes, None, vec![]) {
            return false;
        }
        e.mob.as_mut().unwrap().door_break = None;
        self.broadcast(game::block_break_effect(
            p[0], p[1] as u8, p[2], lo.id, lo.data,
        ));
        true
    }
    pub(super) fn tick_mob_doors(&mut self) {
        let pending = std::mem::take(&mut self.dynamics.mob_doors);
        for mut d in pending {
            if !self
                .world
                .contains(ChunkPos::from_block(d.position[0], d.position[2]))
            {
                self.dynamics.mob_doors.push(d);
                continue;
            }
            let p = d.position;
            let Some((_, lo, hi)) = self.mob_door_pair(p) else {
                self.dynamics.dirty = true;
                continue;
            };
            if [lo.id, lo.data] != d.lower
                || [hi.id, hi.data] != d.upper
                || self.mob_door_powered(p)
            {
                self.dynamics.dirty = true;
                continue;
            }
            d.ticks = d.ticks.saturating_sub(1);
            self.dynamics.dirty = true;
            if d.ticks > 0 {
                self.dynamics.mob_doors.push(d);
                continue;
            }
            let changes = vec![BlockChange {
                position: p,
                before: [lo.id, lo.data],
                after: [lo.id, lo.data & !4],
            }];
            if self.mob_block_occupied(&changes, None)
                || !self.farm_commit(None, Cause::MobDoor, changes, None, vec![])
            {
                d.ticks = 20;
                self.dynamics.mob_doors.push(d);
            } else {
                self.broadcast(game::level_event(
                    1003,
                    position(p.map(|v| v as f32 + 0.5)),
                    0,
                ));
            }
        }
    }
}
