//! Transferência de custódia: bloco residente ↔ enderman, no mesmo checkpoint.
use super::*;
use aetheris_plugin_api::block_updates::{BlockChange, BlockUpdateCause as Cause};
impl Game {
    pub(super) fn ecology_work(&mut self, entity: u64, units: usize) -> bool {
        if self.dynamics.ecology_tick != Some(self.tick) {
            self.dynamics.ecology_tick = Some(self.tick);
            let exhausted = self.dynamics.ecology_budget == 0;
            self.dynamics.ecology_budget = 128;
            let last = self
                .dynamics
                .entities
                .values()
                .filter(|e| {
                    matches!(e.kind, 15 | 20 | 38)
                        && e.health > 0
                        && self.world.contains(ChunkPos::from_block(
                            e.position[0].floor() as i32,
                            e.position[2].floor() as i32,
                        ))
                })
                .map(|e| e.id)
                .max()
                .unwrap_or(0);
            self.dynamics.ecology_floor = if !exhausted || self.dynamics.ecology_after > last {
                0
            } else {
                self.dynamics.ecology_after
            };
        }
        if entity < self.dynamics.ecology_floor {
            return false;
        }
        if self.dynamics.ecology_budget < units {
            self.dynamics.ecology_budget = 0;
            return false;
        }
        self.dynamics.ecology_budget -= units;
        self.dynamics.ecology_after = entity.saturating_add(1);
        true
    }
    pub(super) fn tick_enderman(&mut self, e: &mut StoredEntity) {
        if e.kind != 38 || e.health == 0 || !e.age.is_multiple_of(20) || !self.ecology_work(e.id, 1)
        {
            return;
        }
        let holding = e.mob.as_ref().is_some_and(|m| m.carried.is_some());
        let draw = random::next();
        if !draw.is_multiple_of(if holding { 100 } else { 10 }) {
            return;
        }
        let base = e.position.map(|v| v.floor() as i32);
        let p = [
            base[0] + ((draw >> 12) % 5) as i32 - 2,
            base[1] + ((draw >> 20) % 3) as i32 - 1,
            base[2] + ((draw >> 28) % 5) as i32 - 2,
        ];
        self.enderman_transfer(e, p);
    }
    /// Mesmo caminho de validação da decisão aleatória; falha preserva custódia/terreno.
    pub(super) fn enderman_transfer(&mut self, e: &mut StoredEntity, p: [i32; 3]) -> bool {
        if e.kind != 38
            || e.health == 0
            || !(1..127).contains(&p[1])
            || distance(e.position, p.map(|v| v as f32 + 0.5)) > 4.0
        {
            return false;
        }
        let Some(before) = self.world.resident_block(p) else {
            return false;
        };
        let carried = e.mob.as_ref().and_then(|m| m.carried);
        let (after, cause) = if let Some([id, data]) = carried {
            if before.id != 0 {
                return false;
            }
            let Some(support) = self.world.resident_block([p[0], p[1] - 1, p[2]]) else {
                return false;
            };
            if !aetheris_world::redstone::conductor(support) || matches!(support.id, 7 | 46) {
                return false;
            }
            let changes = [BlockChange {
                position: p,
                before: [0, 0],
                after: [id, data],
            }];
            if self.mob_block_occupied(&changes, Some(e)) {
                return false;
            }
            (Block { id, data }, Cause::EndermanPlace)
        } else {
            if !aetheris_storage::enderman_block(before.id, before.data) {
                return false;
            }
            (Block::default(), Cause::EndermanPickup)
        };
        // O último bloco sólido é o próprio alvo. O traçado não permite pegar através de paredes.
        let from = [e.position[0], e.position[1] + 2.5, e.position[2]];
        let to = p.map(|v| v as f32 + 0.5);
        let steps = (distance(from, to) / 0.1).ceil().max(1.0) as usize;
        for n in 1..steps {
            let q: [f32; 3] =
                std::array::from_fn(|i| from[i] + (to[i] - from[i]) * n as f32 / steps as f32);
            let cell = q.map(|v| v.floor() as i32);
            if cell == p {
                break;
            }
            if self
                .world
                .collides_at(cell, q.map(|v| v - 0.001), q.map(|v| v + 0.001))
                != Some(false)
            {
                return false;
            }
        }
        if !self.farm_commit(
            None,
            cause,
            vec![BlockChange {
                position: p,
                before: [before.id, before.data],
                after: [after.id, after.data],
            }],
            None,
            vec![],
        ) {
            return false;
        }
        e.mob.get_or_insert_default().carried = if carried.is_some() {
            None
        } else {
            Some([before.id, before.data])
        };
        self.dynamics.dirty = true;
        self.creature_metadata(e);
        true
    }
    /// Só consulta ocupantes que intersectam o lote; chunks distantes não bloqueiam a ação.
    pub(super) fn mob_block_occupied(
        &self,
        changes: &[BlockChange],
        current: Option<&StoredEntity>,
    ) -> bool {
        let touched = |at: [f32; 3], w: f32, h: f32| {
            changes.iter().any(|c| {
                let p = c.position.map(|v| v as f32);
                at[0] + w / 2.0 > p[0]
                    && at[0] - w / 2.0 < p[0] + 1.0
                    && at[1] + h > p[1]
                    && at[1] < p[1] + 1.0
                    && at[2] + w / 2.0 > p[2]
                    && at[2] - w / 2.0 < p[2] + 1.0
            })
        };
        if self
            .players
            .values()
            .filter(|p| matches!(p.phase, Phase::Streaming | Phase::Spawned))
            .any(|p| {
                touched(coordinates(p.position), 0.6, 1.8)
                    && !self.rs_spawn_space(coordinates(p.position), 0.6, 1.8, changes)
            })
        {
            return true;
        }
        self.dynamics
            .entities
            .values()
            .filter(|e| e.health > 0 && current.is_none_or(|c| c.id != e.id))
            .chain(current)
            .any(|e| {
                let (w, h) = self.redstone_entity_dimensions(e);
                touched(e.position, w, h) && !self.rs_spawn_space(e.position, w, h, changes)
            })
    }
}
impl Game {
    pub(super) fn refresh_entity_view(&mut self, id: u64) {
        self.entity_packet(id, game::remove_entity(id));
        for p in self.players.values_mut() {
            p.seen_entities.remove(&id);
        }
    }
    /// Fogo de ghast é uma decisão posterior independente, cancelável e limitada.
    pub(super) fn ghast_ignite(&mut self, at: [f32; 3]) {
        let base = at.map(|v| v.floor() as i32);
        let mut changes = Vec::new();
        for dx in -1..=1 {
            for dz in -1..=1 {
                let p = [base[0] + dx, base[1], base[2] + dz];
                if random::next().is_multiple_of(3)
                    && (1..127).contains(&p[1])
                    && self.world.resident_block(p).is_some_and(|b| b.id == 0)
                    && self
                        .world
                        .resident_block([p[0], p[1] - 1, p[2]])
                        .is_some_and(aetheris_world::redstone::conductor)
                {
                    changes.push(BlockChange {
                        position: p,
                        before: [0, 0],
                        after: [51, 0],
                    });
                }
            }
        }
        if !changes.is_empty() {
            self.farm_commit(None, Cause::Fire, changes, None, vec![]);
        }
    }
}
