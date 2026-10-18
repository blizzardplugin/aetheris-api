//! Criação limitada ao mundo residente; inventário, pais e filhotes compartilham journal.
use super::*;
use aetheris_storage::AnimalState;

const LOVE_TICKS: u16 = 600;
const BREED_TICKS: u16 = 6000;
const GROWTH_TICKS: u32 = 24000;
const EGG_MIN_TICKS: u16 = 6000;
const EGG_VARIATION: u64 = 6001;
const INTERACT_RANGE: f32 = 3.5;

pub(super) fn food(kind: u8, item: ItemStack) -> bool {
    match kind {
        14 => matches!(item.id,319|320|363..=366|367|411..=413|423|424) && item.data == 0,
        22 => item.id == 349 && item.data <= 1,
        23 | 24 => (item.id == 322 && item.data <= 1) || (item.id == 396 && item.data == 0),
        _ => {
            item.data == 0
                && match kind {
                    10 => matches!(item.id, 295 | 361 | 362 | 458),
                    11 | 13 | 16 => item.id == 296,
                    12 => matches!(item.id, 391 | 392 | 457),
                    18 => matches!(item.id, 37 | 391 | 396),
                    _ => false,
                }
        }
    }
}
fn egg_interval(e: &StoredEntity) -> u16 {
    EGG_MIN_TICKS + (e.id.wrapping_add(u64::from(e.age)) % EGG_VARIATION) as u16
}
fn state(e: &StoredEntity) -> AnimalState {
    e.animal.unwrap_or_else(|| AnimalState {
        egg_ticks: if e.kind == 10 { egg_interval(e) } else { 0 },
        ..Default::default()
    })
}
pub(super) fn baby(e: &StoredEntity) -> bool {
    e.animal.is_some_and(|a| a.growth_ticks > 0)
        || e.mob
            .as_ref()
            .and_then(|m| m.villager.as_ref())
            .is_some_and(|v| v.growth_ticks > 0)
}
pub(super) fn dimensions(e: &StoredEntity) -> Option<(f32, f32)> {
    let d = mobs::definition(e.kind)?;
    let scale = if baby(e) {
        0.5
    } else if matches!(e.kind, 37 | 42) {
        f32::from(e.mob.as_ref().and_then(|s| s.slime_size).unwrap_or(2)) / 2.0
    } else {
        1.0
    };
    Some((d.width * scale, d.height * scale))
}
pub(super) fn metadata(e: &StoredEntity) -> Option<Vec<u8>> {
    (AnimalState::supports(e.kind) || e.kind == 15).then(|| game::animal_age(e.id, baby(e)))
}
impl Game {
    pub(crate) fn interact_animal(&mut self, id: ConnectionId, target: u64) {
        if self.interact_creature(id, target) {
            return;
        }
        let Some(mut e) = self.dynamics.entities.get(&target).cloned() else {
            return;
        };
        let p = &self.players[&id];
        if !AnimalState::supports(e.kind)
            || e.health == 0
            || p.vitals.health == 0
            || !p.seen_entities.contains(&target)
            || distance(coordinates(p.position), e.position) > INTERACT_RANGE
            || !self.melee_visible(p.position, position(e.position))
        {
            return;
        }
        let p = &self.players[&id];
        let held = p.held_item();
        let Some(slot) = p.hotbar[p.selected] else {
            return;
        };
        let mut state = state(&e);
        let interaction = if food(e.kind, held) {
            if state.growth_ticks > 0 {
                state.growth_ticks -= state.growth_ticks.div_ceil(10);
            } else if state.breed_ticks == 0 && state.love_ticks == 0 {
                state.love_ticks = LOVE_TICKS;
            } else {
                return;
            }
            AnimalInteraction::Feed
        } else if !baby(&e) && matches!(e.kind, 11 | 16) && held.id == 325 && held.data == 0 {
            AnimalInteraction::Milk
        } else if !baby(&e) && e.kind == 16 && held.id == 281 {
            AnimalInteraction::Stew
        } else {
            return;
        };
        let mut next = p.inventory;
        if p.survival || interaction != AnimalInteraction::Feed {
            next[slot as usize].count -= 1;
            if next[slot as usize].count == 0 {
                next[slot as usize] = ItemStack::default();
            }
        }
        let result = match interaction {
            AnimalInteraction::Milk => Some(ItemStack {
                properties: Default::default(),
                repair_cost: 0,
                id: 325,
                count: 1,
                data: 1,
                name: [0; 32],
                enchantments: [0; 25],
            }),
            AnimalInteraction::Stew => Some(ItemStack {
                properties: Default::default(),
                repair_cost: 0,
                id: 282,
                count: 1,
                data: 0,
                name: [0; 32],
                enchantments: [0; 25],
            }),
            _ => None,
        };
        if let Some(item) = result
            && !containers::insert(&mut next, item)
        {
            self.resync_inventory(id);
            return;
        }
        if !self.action_allowed(
            id,
            e.position[0].floor() as i32,
            e.position[1].floor().clamp(1.0, 127.0) as u8,
            e.position[2].floor() as i32,
        ) {
            self.resync_inventory(id);
            return;
        }
        let mut event = EntityInteractEvent {
            player: id.0,
            entity: target,
            interaction,
            cancelled: false,
        };
        let report = self.events.entity_interact.dispatch(&mut event);
        event.cancelled =
            self.plugin_interact(&event, event.cancelled || !report.failures.is_empty());
        event.cancelled |= !report.failures.is_empty();
        self.report(report);
        let changes = transactions::differences(&self.players[&id].inventory, &next);
        if event.cancelled || !self.authorize_inventory(id, InventoryAction::Animal, &changes) {
            self.resync_inventory(id);
            return;
        }
        let was_baby = baby(&e);
        if interaction == AnimalInteraction::Feed {
            e.animal = Some(state);
        }
        self.players
            .get_mut(&id)
            .expect("jogador residente")
            .inventory = next;
        if was_baby != baby(&e) {
            self.entity_packet(target, game::animal_age(target, baby(&e)));
        }
        self.dynamics.entities.insert(target, e);
        self.dynamics.dirty = true;
        self.checkpoint_inventory(id);
        self.resync_inventory(id);
    }
    pub(super) fn animal_direction(&mut self, e: &StoredEntity) -> Option<[f32; 2]> {
        if !AnimalState::supports(e.kind) {
            return None;
        }
        let mate = if e.animal.is_some_and(|a| a.love_ticks > 0) {
            self.dynamics
                .entities
                .values()
                .filter(|other| {
                    other.id != e.id
                        && other.kind == e.kind
                        && other.health > 0
                        && other.animal.is_some_and(|a| a.love_ticks > 0)
                        && distance(e.position, other.position) <= 8.0
                })
                .min_by(|a, b| {
                    distance(e.position, a.position).total_cmp(&distance(e.position, b.position))
                })
                .map(|other| position(other.position))
        } else {
            None
        };
        let at = mate.or_else(|| {
            self.players
                .values()
                .filter(|p| {
                    p.phase == Phase::Spawned
                        && p.vitals.health > 0
                        && food(e.kind, p.held_item())
                        && distance(e.position, coordinates(p.position)) <= 8.0
                })
                .min_by(|a, b| {
                    distance(e.position, coordinates(a.position))
                        .total_cmp(&distance(e.position, coordinates(b.position)))
                })
                .map(|p| p.position)
        })?;
        let delta = [at.x - e.position[0], at.z - e.position[2]];
        Some(if delta[0].hypot(delta[1]) < 1.0 {
            [0.0; 2]
        } else {
            delta
        })
    }
    pub(super) fn tick_animal(&mut self, e: &mut StoredEntity) {
        if !AnimalState::supports(e.kind) {
            return;
        }
        let mut state = state(e);
        let was_baby = baby(e);
        state.growth_ticks = state.growth_ticks.saturating_sub(1);
        state.love_ticks = state.love_ticks.saturating_sub(1);
        state.breed_ticks = state.breed_ticks.saturating_sub(1);
        if state.growth_ticks == 0 && e.kind == 10 {
            state.egg_ticks = state.egg_ticks.saturating_sub(1);
            if state.egg_ticks == 0
                && self
                    .spawn_item(
                        ItemStack {
                            properties: Default::default(),
                            repair_cost: 0,
                            id: 344,
                            count: 1,
                            data: 0,
                            name: [0; 32],
                            enchantments: [0; 25],
                        },
                        position(e.position),
                    )
                    .is_some()
            {
                state.egg_ticks = egg_interval(e);
            }
        }
        e.animal = Some(state);
        if was_baby != baby(e) {
            self.entity_packet(e.id, game::animal_age(e.id, baby(e)));
        }
        if state.love_ticks == 0 || e.delay > 0 || self.dynamics.entities.len() >= MAX_ENTITIES {
            return;
        }
        let mate = self
            .dynamics
            .entities
            .values()
            .find(|other| {
                other.id > e.id
                    && other.kind == e.kind
                    && other.health > 0
                    && other.delay == 0
                    && other.animal.is_some_and(|a| {
                        a.love_ticks > 0 && a.breed_ticks == 0 && a.growth_ticks == 0
                    })
                    && distance(e.position, other.position) <= 3.0
                    && self.world.contains(ChunkPos::from_block(
                        other.position[0].floor() as i32,
                        other.position[2].floor() as i32,
                    ))
            })
            .cloned();
        let Some(mut mate) = mate else {
            return;
        };
        if !self.melee_visible(position(e.position), position(mate.position)) {
            e.delay = 20;
            return;
        }
        let Some((width, height)) = dimensions(e) else {
            return;
        };
        let center: [f32; 3] = std::array::from_fn(|i| (e.position[i] + mate.position[i]) * 0.5);
        let at = [[0.0, 0.0], [0.5, 0.0], [-0.5, 0.0], [0.0, 0.5], [0.0, -0.5]]
            .into_iter()
            .map(|[dx, dz]| [center[0] + dx, center[1], center[2] + dz])
            .find(|at| self.entity_free(*at, width * 0.5, height * 0.5));
        let Some(at) = at else {
            e.delay = 20;
            return;
        };
        let mut event = EntityBreedEvent {
            parents: [e.id, mate.id],
            kind: e.kind,
            cancelled: false,
        };
        let report = self.events.entity_breed.dispatch(&mut event);
        event.cancelled = self.plugin_breed(&event, event.cancelled || !report.failures.is_empty());
        event.cancelled |= !report.failures.is_empty();
        self.report(report);
        if event.cancelled {
            e.delay = 20;
            return;
        }
        let Some(child) = self.new_entity(e.kind, at, [0.0; 3], ItemStack::default(), 0) else {
            return;
        };
        let child = self
            .dynamics
            .entities
            .get_mut(&child)
            .expect("filhote criado");
        if let Some(companion) = e.mob.as_ref().and_then(|s| s.companion) {
            child.mob = Some(aetheris_storage::MobState {
                companion: Some(aetheris_storage::CompanionState {
                    sitting: false,
                    ..companion
                }),
                ..Default::default()
            });
            if child.kind == 14 {
                child.health = 20;
            }
        }
        if e.kind == 13 {
            let parent = if child.id.is_multiple_of(2) {
                &*e
            } else {
                &mate
            };
            if let Some(fleece) = parent.mob.as_ref().and_then(|s| s.fleece) {
                child.mob = Some(aetheris_storage::MobState {
                    fleece: Some(aetheris_storage::FleeceState {
                        sheared: false,
                        ..fleece
                    }),
                    ..Default::default()
                });
            }
        }
        child.animal = Some(AnimalState {
            growth_ticks: GROWTH_TICKS,
            egg_ticks: if e.kind == 10 { egg_interval(e) } else { 0 },
            ..Default::default()
        });
        e.animal = Some(AnimalState {
            love_ticks: 0,
            breed_ticks: BREED_TICKS,
            ..state
        });
        let mate_state = mate.animal.expect("par validado");
        mate.animal = Some(AnimalState {
            love_ticks: 0,
            breed_ticks: BREED_TICKS,
            ..mate_state
        });
        self.dynamics.entities.insert(mate.id, mate);
        self.dynamics.dirty = true;
    }
}

#[cfg(test)]
mod tests;
