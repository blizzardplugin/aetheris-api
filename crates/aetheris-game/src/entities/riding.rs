//! Ocupação transitória e controles limitados; nenhum deslocamento é concedido pelo cliente.
use super::*;

const INPUT_TTL: u64 = 10;
const HORSE_SPEED: f32 = 0.22;
const PIG_SPEED: f32 = 0.12;
const JUMP_SPEED: f32 = 0.48;

pub(super) struct Ride {
    pub entity: u64,
    owner: aetheris_storage::InventoryKey,
    pub input: [f32; 2],
    pub jump: bool,
    pub jumping: bool,
    pub updated: u64,
    wild_ticks: u8,
}
impl Game {
    pub(crate) fn ridden_entity(&self, id: ConnectionId) -> Option<u64> {
        self.dynamics.rides.get(&id).map(|r| r.entity)
    }
    pub(crate) fn is_entity_ridden(&self, entity: u64) -> bool {
        self.dynamics.rides.values().any(|r| r.entity == entity)
            || self
                .dynamics
                .legacy
                .entities
                .iter()
                .any(|s| s.riding == Some(entity) || (s.id == entity && s.riding.is_some()))
    }
    pub(crate) fn riding_jump(&mut self, id: ConnectionId) {
        if let Some(ride) = self.dynamics.rides.get_mut(&id) {
            ride.jump = true;
        }
    }
    pub(crate) fn riding_vehicle_input(
        &mut self,
        id: ConnectionId,
        entity: u64,
        to: Position,
        yaw: f32,
    ) {
        if !to.valid() || !yaw.is_finite() {
            return;
        }
        let Some(ride) = self.dynamics.rides.get(&id) else {
            return;
        };
        if ride.entity != entity {
            return;
        }
        let Some(e) = self.dynamics.entities.get(&entity) else {
            return;
        };
        let delta = [to.x - e.position[0], to.z - e.position[2]];
        if delta[0].hypot(delta[1]) > 1.0 || (to.y - e.position[1]).abs() > 1.0 {
            self.entity_packet(entity, game::move_entity(entity, position(e.position), 0.0));
            return;
        }
        let angle = yaw.to_radians();
        self.players
            .get_mut(&id)
            .expect("montador conectado")
            .rotation[0] = yaw;
        self.riding_input(
            id,
            game::PlayerInput {
                motion_x: (delta[0] * angle.cos() + delta[1] * angle.sin()) / HORSE_SPEED,
                motion_y: (-delta[0] * angle.sin() + delta[1] * angle.cos()) / HORSE_SPEED,
                jumping: to.y - e.position[1] > 0.1,
                sneaking: false,
                reserved_flags: 0,
            },
        );
    }
    pub(super) fn saddle_or_mount(&mut self, id: ConnectionId, target: u64) -> bool {
        let Some(e) = self.dynamics.entities.get(&target).cloned() else {
            return false;
        };
        if !matches!(e.kind, 12 | 23..=25) {
            return false;
        }
        if !self.creature_access(id, &e) || animals::baby(&e) {
            return true;
        }
        let p = &self.players[&id];
        let held = p.held_item();
        let Some(key) = p.identity.as_ref().map(inventory::key) else {
            return true;
        };
        let companion = e.mob.as_ref().and_then(|m| m.companion);
        if companion.is_some_and(|c| c.owner != key) {
            return true;
        }
        let saddled = e.mob.as_ref().and_then(|m| m.saddled) == Some(true);
        if held.id == 329 && e.kind != 12 {
            self.equip_equine_item(id, target);
            return true;
        }
        if held.id == 329 && held.data == 0 {
            if saddled || (e.kind != 12 && companion.is_none()) {
                return true;
            }
            let mut next = p.inventory;
            if p.survival {
                let Some(slot) = p.hotbar[p.selected] else {
                    return true;
                };
                next[slot as usize].count -= 1;
                if next[slot as usize].count == 0 {
                    next[slot as usize] = ItemStack::default();
                }
            }
            if !self.creature_authorize(id, &e, AnimalInteraction::Saddle, &next) {
                self.resync_inventory(id);
                return true;
            }
            self.players
                .get_mut(&id)
                .expect("jogador validado")
                .inventory = next;
            self.dynamics
                .entities
                .get_mut(&target)
                .expect("animal residente")
                .mob
                .get_or_insert_default()
                .saddled = Some(true);
            self.dynamics.dirty = true;
            let e = self.dynamics.entities[&target].clone();
            self.creature_metadata(&e);
            self.checkpoint_inventory(id);
            self.resync_inventory(id);
            return true;
        }
        if held.id != 0 && !(e.kind == 12 && held.id == 398) {
            return false;
        }
        if e.kind == 12 && !saddled {
            return true;
        }
        if self.players[&id].riding.is_some()
            || self.dynamics.entities.values().any(|carrier| {
                carrier
                    .vehicle
                    .as_ref()
                    .is_some_and(|v| v.passenger == Some(target))
            })
            || self.dynamics.rides.contains_key(&id)
            || self.is_entity_ridden(target)
        {
            return true;
        }
        let inventory = p.inventory;
        let seat = seat(&e);
        if !self.collision_free(seat)
            || !self.creature_authorize(id, &e, AnimalInteraction::Mount, &inventory)
        {
            return true;
        }
        self.close_container(id, true);
        self.dynamics.rides.insert(
            id,
            Ride {
                entity: target,
                owner: key,
                input: [0.0; 2],
                jump: false,
                jumping: false,
                updated: self.tick,
                wild_ticks: 0,
            },
        );
        let p = self.players.get_mut(&id).expect("jogador validado");
        p.position = seat;
        p.fall_peak = seat.y;
        p.jump_base = seat.y;
        p.impulse = [0.0; 3];
        p.mining = None;
        p.eating = None;
        p.using_item = None;
        p.refresh_view();
        self.flag(id, game::ENTITY_FLAG_RIDING, true);
        self.broadcast_ride(target, id, 1);
        self.correction(id);
        true
    }
    fn broadcast_ride(&mut self, entity: u64, rider: ConnectionId, kind: u8) {
        let ids: Vec<_> = self
            .players
            .iter()
            .filter(|(_, p)| p.phase == Phase::Spawned && p.seen_entities.contains(&entity))
            .map(|(id, _)| *id)
            .collect();
        for id in ids {
            self.send_checked(
                id,
                game::try_entity_link(entity, if id == rider { 0 } else { rider.0 }, kind)
                    .expect("ligação validada"),
            );
        }
    }
    /// Uma saída explícita nunca pode deixar jogador preso por veto de plugin.
    pub(crate) fn dismount(&mut self, id: ConnectionId) {
        let Some(ride) = self.dynamics.rides.remove(&id) else {
            return;
        };
        if self
            .players
            .get(&id)
            .and_then(|p| p.container.as_ref())
            .is_some_and(|o| o.entity == Some(ride.entity))
        {
            self.close_container(id, true);
        }
        self.flag(id, game::ENTITY_FLAG_RIDING, false);
        self.broadcast_ride(ride.entity, id, 0);
        let Some(e) = self.dynamics.entities.get(&ride.entity).cloned() else {
            return;
        };
        let mut destination = None;
        for [dx, dz] in [[1.5, 0.0], [-1.5, 0.0], [0.0, 1.5], [0.0, -1.5]] {
            for dy in [0.0, 1.0, -1.0] {
                let at = Position {
                    x: e.position[0] + dx,
                    y: e.position[1] + dy,
                    z: e.position[2] + dz,
                };
                if self.collision_free(at) && !self.entity_free([at.x, at.y - 0.1, at.z], 0.6, 0.1)
                {
                    destination = Some(at);
                    break;
                }
            }
            if destination.is_some() {
                break;
            }
        }
        if let Some(p) = self.players.get_mut(&id) {
            if let Some(at) = destination {
                p.position = at;
                p.refresh_view();
            }
            p.fall_peak = p.position.y;
            p.jump_base = p.position.y;
            p.impulse = [0.0; 3];
        }
        if self.players.contains_key(&id) {
            self.correction(id);
        }
    }
    pub(super) fn unseat_entity(&mut self, entity: u64) {
        let riders: Vec<_> = self
            .dynamics
            .rides
            .iter()
            .filter(|(_, r)| r.entity == entity)
            .map(|(id, _)| *id)
            .collect();
        for id in riders {
            self.dismount(id);
        }
    }
    pub(super) fn cleanup_rides(&mut self) {
        let ids: Vec<_> = self
            .dynamics
            .rides
            .iter()
            .filter(|(id, r)| {
                !self.players.get(id).is_some_and(|p| {
                    p.phase == Phase::Spawned
                        && p.vitals.health > 0
                        && p.seen_entities.contains(&r.entity)
                        && p.identity
                            .as_ref()
                            .is_some_and(|i| inventory::key(i) == r.owner)
                }) || !self
                    .dynamics
                    .entities
                    .get(&r.entity)
                    .is_some_and(|e| e.health > 0)
            })
            .map(|(id, _)| *id)
            .collect();
        for id in ids {
            self.dismount(id);
        }
    }
    pub(crate) fn riding_input(&mut self, id: ConnectionId, input: game::PlayerInput) {
        if !input.valid() || input.reserved_flags != 0 {
            return;
        }
        if input.sneaking {
            self.dismount(id);
            return;
        }
        if let Some(r) = self.dynamics.rides.get_mut(&id) {
            let mut v = [
                input.motion_x.clamp(-1.0, 1.0),
                input.motion_y.clamp(-1.0, 1.0),
            ];
            let len = v[0].hypot(v[1]).max(1.0);
            for n in &mut v {
                *n /= len;
            }
            r.input = v;
            r.jump |= input.jumping && !r.jumping;
            r.jumping = input.jumping;
            r.updated = self.tick;
        }
    }
    pub(crate) fn riding_movement(&mut self, id: ConnectionId, m: Movement) -> bool {
        if !self.dynamics.rides.contains_key(&id) {
            return false;
        }
        if m.entity != 0
            || !m.position.valid()
            || !m.yaw.is_finite()
            || !m.pitch.is_finite()
            || !m.body_yaw.is_finite()
        {
            self.correction(id);
            return true;
        }
        let p = self.players.get_mut(&id).expect("montador conectado");
        p.rotation = [m.yaw, m.body_yaw, m.pitch];
        let mut feet = m.position;
        feet.y -= EYE_HEIGHT;
        if p.position.distance_squared(feet) > 1.0 {
            self.correction(id);
        }
        true
    }
    /// Retorna true somente quando a simulação de montaria substitui a IA do animal.
    pub(super) fn step_ridden(&mut self, e: &mut StoredEntity) -> bool {
        let Some(id) = self
            .dynamics
            .rides
            .iter()
            .find(|(_, r)| r.entity == e.id)
            .map(|(id, _)| *id)
        else {
            return false;
        };
        if !self
            .players
            .get(&id)
            .is_some_and(|p| p.phase == Phase::Spawned && p.vitals.health > 0)
        {
            self.dismount(id);
            return false;
        }
        let r = self
            .dynamics
            .rides
            .get_mut(&id)
            .expect("montaria existente");
        if e.kind != 12 && e.mob.as_ref().is_none_or(|m| m.companion.is_none()) {
            r.wild_ticks = r.wild_ticks.saturating_add(1);
            if r.wild_ticks >= 40 {
                r.wild_ticks = 0;
                let inventory = self.players[&id].inventory;
                if !self.creature_authorize(id, e, AnimalInteraction::Tame, &inventory) {
                    return true;
                }
                let key = self.players[&id].identity.as_ref().map(inventory::key);
                let state = e.mob.get_or_insert_default();
                if let Some(attempts) = state.tame_attempts.checked_add(1) {
                    state.tame_attempts = attempts;
                    if creatures::roll(e, attempts) % 100
                        < u64::from(e.mob.as_ref().expect("estado presente").temper)
                        && let Some(key) = key
                    {
                        e.mob.as_mut().expect("estado presente").companion =
                            Some(aetheris_storage::CompanionState {
                                owner: key,
                                sitting: false,
                                collar: 14,
                                cat_type: 0,
                            });
                        self.creature_metadata(e);
                    } else {
                        let state = e.mob.as_mut().expect("estado presente");
                        state.temper = state.temper.saturating_add(5).min(100);
                        self.dismount(id);
                        return true;
                    }
                } else {
                    self.dismount(id);
                    return true;
                }
            }
        }
        let r = self
            .dynamics
            .rides
            .get_mut(&id)
            .expect("montaria existente");
        let input = if self.tick.saturating_sub(r.updated) <= INPUT_TTL {
            r.input
        } else {
            [0.0; 2]
        };
        let jump = std::mem::take(&mut r.jump);
        let p = &self.players[&id];
        let yaw = p.rotation[0].to_radians();
        let enabled = if e.kind == 12 {
            p.held_item().id == 398
        } else {
            e.mob
                .as_ref()
                .is_some_and(|m| m.companion.is_some() && m.saddled == Some(true))
        };
        let speed = if e.kind == 12 { PIG_SPEED } else { HORSE_SPEED };
        let old = e.clone();
        let from = p.position;
        e.motion[0] = if enabled {
            (input[0] * yaw.cos() - input[1] * yaw.sin()) * speed
        } else {
            0.0
        };
        e.motion[2] = if enabled {
            (input[0] * yaw.sin() + input[1] * yaw.cos()) * speed
        } else {
            0.0
        };
        let (width, height) = animals::dimensions(e).expect("espécie montável");
        if enabled
            && jump
            && e.kind != 12
            && !self.entity_free(
                [e.position[0], e.position[1] - 0.05, e.position[2]],
                width,
                height,
            )
        {
            e.motion[1] = JUMP_SPEED;
        }
        self.integrate_entity(e, width, height);
        let to = seat(e);
        if !self.players[&id].sent.contains(&ChunkPos::from_block(
            to.x.floor() as i32,
            to.z.floor() as i32,
        )) || !self.collision_free(to)
        {
            *e = old;
            e.motion = [0.0; 3];
            return true;
        }
        let mut event = PlayerMoveEvent {
            player: id.0,
            from,
            to,
            cancelled: false,
        };
        let report = self.events.movement.dispatch(&mut event);
        event.cancelled |= !report.failures.is_empty();
        self.report(report);
        event.cancelled = self.wasm_cancelled(
            &GameplayEvent::Move {
                player: PlayerHandle::new(id.0).expect("conexão válida"),
                position: [to.x, to.y, to.z],
            },
            event.cancelled,
        );
        // Alterar o destino de um passageiro não pode mover a montaria sem colisão validada.
        if event.cancelled || event.to != to {
            *e = old;
            e.motion = [0.0; 3];
            return true;
        }
        let p = self.players.get_mut(&id).expect("montador validado");
        let center = p.center();
        p.position = to;
        p.fall_peak = to.y;
        p.jump_base = to.y;
        if center != p.center() {
            p.refresh_view();
        }
        if to != from {
            let m = Movement {
                entity: 0,
                position: Position {
                    y: to.y + EYE_HEIGHT,
                    ..to
                },
                yaw: p.rotation[0],
                body_yaw: p.rotation[1],
                pitch: p.rotation[2],
                mode: 0,
                on_ground: false,
            };
            self.send_checked(id, game::movement(m));
            self.broadcast_others(id, game::movement(Movement { entity: id.0, ..m }));
        }
        true
    }
    pub(super) fn sync_ride_for(&mut self, viewer: ConnectionId, entity: u64) {
        if let Some(rider) = self
            .dynamics
            .rides
            .iter()
            .find(|(_, r)| r.entity == entity)
            .map(|(id, _)| *id)
        {
            self.send_checked(
                viewer,
                game::try_entity_link(entity, if viewer == rider { 0 } else { rider.0 }, 1)
                    .expect("ligação validada"),
            );
        }
    }
}
fn seat(e: &StoredEntity) -> Position {
    Position {
        x: e.position[0],
        y: e.position[1] + if e.kind == 12 { 0.9 } else { 1.4 },
        z: e.position[2],
    }
}
