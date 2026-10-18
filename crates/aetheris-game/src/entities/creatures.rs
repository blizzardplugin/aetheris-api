//! Interações de criaturas em cópias: decisão, vetos e só então commit indivisível.
use super::*;
use aetheris_storage::{CompanionState, MobState};

pub(crate) fn maximum_health(e: &StoredEntity) -> u8 {
    if e.kind == 14 && e.mob.as_ref().is_some_and(|s| s.companion.is_some()) {
        20
    } else if matches!(e.kind, 37 | 42) {
        let size = e.mob.as_ref().and_then(|s| s.slime_size).unwrap_or(2);
        size * size
    } else {
        mobs::definition(e.kind).map_or(0, |d| d.health)
    }
}
fn item(id: u16, count: u8, data: u16) -> ItemStack {
    ItemStack {
        id,
        count,
        data,
        ..Default::default()
    }
}
pub(super) fn roll(e: &StoredEntity, attempts: u16) -> u64 {
    // PRNG de gameplay reprodutível: persistir a tentativa impede reroll por reconexão/restart.
    let mut n = e.id ^ u64::from(attempts).wrapping_mul(0x9e3779b97f4a7c15);
    n = (n ^ (n >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
    n = (n ^ (n >> 27)).wrapping_mul(0x94d049bb133111eb);
    n ^ (n >> 31)
}
fn trial(e: &StoredEntity, attempts: u16, denominator: u64) -> bool {
    roll(e, attempts).is_multiple_of(denominator)
}
impl Game {
    pub(crate) fn creature_access(&self, id: ConnectionId, e: &StoredEntity) -> bool {
        self.players.get(&id).is_some_and(|p| {
            p.phase == Phase::Spawned
                && p.vitals.health > 0
                && e.health > 0
                && p.seen_entities.contains(&e.id)
                && distance(coordinates(p.position), e.position) <= 3.5
                && self.creature_visible(p.position, position(e.position))
                && self.world.contains(ChunkPos::from_block(
                    e.position[0].floor() as i32,
                    e.position[2].floor() as i32,
                ))
        })
    }
    pub(crate) fn creature_authorize(
        &mut self,
        id: ConnectionId,
        e: &StoredEntity,
        operation: AnimalInteraction,
        next: &[ItemStack; 36],
    ) -> bool {
        if !self.action_allowed(
            id,
            e.position[0].floor() as i32,
            e.position[1].floor().clamp(1.0, 127.0) as u8,
            e.position[2].floor() as i32,
        ) {
            return false;
        }
        let mut event = EntityInteractEvent {
            player: id.0,
            entity: e.id,
            interaction: operation,
            cancelled: false,
        };
        let report = self.events.entity_interact.dispatch(&mut event);
        event.cancelled =
            self.plugin_interact(&event, event.cancelled || !report.failures.is_empty());
        event.cancelled |= !report.failures.is_empty();
        self.report(report);
        !event.cancelled
            && self.authorize_inventory(
                id,
                InventoryAction::Animal,
                &transactions::differences(&self.players[&id].inventory, next),
            )
    }
    pub(super) fn interact_creature(&mut self, id: ConnectionId, target: u64) -> bool {
        if self.start_zombie_cure(id, target) {
            return true;
        }
        let Some(mut e) = self.dynamics.entities.get(&target).cloned() else {
            return false;
        };
        if self.equine_interaction(id, target) {
            return true;
        }
        if self.saddle_or_mount(id, target) {
            return true;
        }
        if !matches!(e.kind, 13 | 14 | 16 | 22..=25) {
            return false;
        }
        if !self.creature_access(id, &e) {
            return true;
        }
        let p = &self.players[&id];
        let held = p.held_item();
        let mut next = p.inventory;
        let mut state = e.mob.clone().unwrap_or_default();
        let mut consume = false;
        let mut wear = false;
        let mut drops = Vec::new();
        let mut converted = false;
        let operation;
        if matches!(e.kind, 13 | 16) {
            if held.id == 359 && !animals::baby(&e) {
                if e.kind == 13 {
                    let mut fleece = state.fleece.unwrap_or_default();
                    if fleece.sheared {
                        return true;
                    }
                    drops.push(item(
                        35,
                        1 + ((e.id ^ u64::from(e.age)) % 3) as u8,
                        u16::from(fleece.color),
                    ));
                    fleece.sheared = true;
                    state.fleece = Some(fleece);
                } else {
                    drops.push(item(40, 5, 0));
                    e.kind = 11;
                    converted = true;
                }
                wear = p.survival;
                operation = AnimalInteraction::Shear;
            } else if e.kind == 13 && held.id == 351 && held.data <= 15 {
                let color = 15 - held.data as u8;
                let mut fleece = state.fleece.unwrap_or_default();
                if fleece.color == color {
                    return true;
                }
                fleece.color = color;
                state.fleece = Some(fleece);
                consume = p.survival;
                operation = AnimalInteraction::Dye;
            } else {
                return false;
            }
        } else {
            let Some(identity) = p.identity.as_ref() else {
                return true;
            };
            let key = inventory::key(identity);
            if let Some(mut companion) = state.companion {
                if companion.owner != key {
                    return true;
                }
                let meat = matches!(held.id, 319 | 320 | 363..=366 | 367 | 411..=413 | 423 | 424)
                    && held.data == 0;
                let fish = held.id == 349 && held.data <= 1;
                let horse_food = matches!(held.id, 260 | 296 | 353 | 322 | 396) && held.data <= 1;
                if ((e.kind == 14 && meat)
                    || (e.kind == 22 && fish)
                    || ((23..=25).contains(&e.kind) && horse_food))
                    && e.precise_health() < f32::from(maximum_health(&e))
                {
                    e.set_health((e.precise_health() + 4.0).min(f32::from(maximum_health(&e))));
                    consume = p.survival;
                    operation = AnimalInteraction::Heal;
                } else if e.kind == 14 && held.id == 351 && held.data <= 15 {
                    let color = 15 - held.data as u8;
                    if companion.collar == color {
                        return true;
                    }
                    companion.collar = color;
                    consume = p.survival;
                    operation = AnimalInteraction::Dye;
                } else if held.id == 0 && matches!(e.kind, 14 | 22) {
                    companion.sitting = !companion.sitting;
                    operation = AnimalInteraction::Sit;
                } else if animals::food(e.kind, held) {
                    // Depois de curado, alimento de reprodução segue o pipeline de criação.
                    return false;
                } else {
                    return true;
                }
                state.companion = Some(companion);
            } else {
                let accepted = match e.kind {
                    14 => held.id == 352 && held.data == 0 && state.anger_ticks == 0,
                    22 => held.id == 349 && held.data <= 1,
                    23..=25 => held.id == 0,
                    _ => false,
                };
                if !accepted {
                    return true;
                }
                let Some(attempts) = state.tame_attempts.checked_add(1) else {
                    return true;
                };
                state.tame_attempts = attempts;
                if trial(&e, attempts, if e.kind >= 23 { 5 } else { 3 }) {
                    state.companion = Some(CompanionState {
                        owner: key,
                        sitting: false,
                        collar: 14,
                        cat_type: if e.kind == 22 {
                            1 + (e.id % 3) as u8
                        } else {
                            0
                        },
                    });
                    state.anger = None;
                    state.anger_ticks = 0;
                    if e.kind == 14 {
                        e.set_health(20.0);
                    }
                }
                consume = p.survival && held.id != 0;
                operation = AnimalInteraction::Tame;
            }
        }
        if consume || wear {
            let Some(slot) = p.hotbar[p.selected] else {
                return true;
            };
            let stack = &mut next[slot as usize];
            if wear {
                crate::survival::combat::wear(stack, 1);
            } else {
                stack.count -= 1;
                if stack.count == 0 {
                    *stack = ItemStack::default();
                }
            }
        }
        if self.dynamics.entities.len() + drops.len() > MAX_ENTITIES
            || self
                .dynamics
                .next_id
                .checked_add(drops.len() as u64)
                .is_none()
            || !(0.0..128.0).contains(&e.position[1])
            || !self.creature_authorize(id, &e, operation, &next)
        {
            self.resync_inventory(id);
            return true;
        }
        // Todos os limites e vetos precedem alterações em entidade, ferramenta e drops.
        e.mob = if state == MobState::default() {
            None
        } else {
            Some(state)
        };
        let at = position(e.position);
        self.players
            .get_mut(&id)
            .expect("jogador validado")
            .inventory = next;
        self.dynamics.entities.insert(target, e.clone());
        self.dynamics.dirty = true;
        for drop in drops {
            self.spawn_item(drop, at).expect("cota residente reservada");
        }
        if converted {
            self.entity_packet(target, game::remove_entity(target));
            for p in self.players.values_mut() {
                p.seen_entities.remove(&target);
            }
            self.sync_entities();
        } else {
            self.creature_metadata(&e);
        }
        self.checkpoint_inventory(id);
        self.resync_inventory(id);
        true
    }
    pub(crate) fn creature_metadata(&mut self, e: &StoredEntity) {
        if let Some(packet) = metadata(e) {
            self.entity_packet(e.id, packet);
        }
    }
    pub(super) fn companion_direction(&self, e: &StoredEntity) -> Option<[f32; 2]> {
        let companion = e.mob.as_ref()?.companion?;
        if (23..=25).contains(&e.kind) {
            return None;
        }
        if companion.sitting {
            return Some([0.0; 2]);
        }
        let owner = self.players.values().find(|p| {
            p.phase == Phase::Spawned
                && p.vitals.health > 0
                && p.identity
                    .as_ref()
                    .is_some_and(|i| inventory::key(i) == companion.owner)
        });
        let Some(p) = owner else {
            return Some([0.0; 2]);
        };
        let dist = distance(e.position, coordinates(p.position));
        Some(if !(2.0..=24.0).contains(&dist) {
            [0.0; 2]
        } else {
            [p.position.x - e.position[0], p.position.z - e.position[2]]
        })
    }
}
pub(super) fn metadata(e: &StoredEntity) -> Option<Vec<u8>> {
    let default = MobState::default();
    let state = e.mob.as_ref().unwrap_or(&default);
    match e.kind {
        19 => game::creature_byte(e.id, 16, u8::from(state.resting)).ok(),
        38 => Some(game::enderman_carried(
            e.id,
            state.carried.unwrap_or([0, 0]),
        )),
        12 => game::creature_byte(e.id, 16, u8::from(state.saddled == Some(true))).ok(),
        23..=25 => Some(game::equine_metadata(
            e.id,
            state.companion.is_some(),
            state.saddled == Some(true),
            state.equipment.as_ref().is_some_and(|e| e.chested),
        )),
        13 => {
            let f = state.fleece.unwrap_or_default();
            game::creature_byte(e.id, 16, f.color | if f.sheared { 0x10 } else { 0 }).ok()
        }
        22 => game::creature_byte(e.id, 18, state.companion?.cat_type).ok(),
        37 | 42 => game::creature_byte(e.id, 16, state.slime_size.unwrap_or(2)).ok(),
        _ => None,
    }
}
#[cfg(test)]
mod tests;
