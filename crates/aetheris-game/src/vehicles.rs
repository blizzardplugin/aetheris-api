//! Authoritative legacy vehicles: input, custody, links and rail/water motion.
use super::*;
use aetheris_plugin_api::{InventoryAction, InventoryArea, InventoryChange};
use aetheris_storage::StoredEntity;
use aetheris_world::{rails, water};
fn pos(p: [f32; 3]) -> Position {
    Position {
        x: p[0],
        y: p[1],
        z: p[2],
    }
}
fn cell(p: [f32; 3]) -> [i32; 3] {
    p.map(|v| v.floor() as i32)
}
fn distance(a: [f32; 3], b: [f32; 3]) -> f32 {
    (0..3).map(|i| (a[i] - b[i]).powi(2)).sum::<f32>().sqrt()
}
fn vehicle(kind: u8) -> bool {
    matches!(kind, 84 | 90 | 96..=98)
}
impl Game {
    /// Read-only real inventory; no temporary block tile is manufactured for a cart.
    pub fn vehicle_items(&self, entity: u64) -> Option<Vec<ItemStack>> {
        Some(
            self.dynamics
                .entities
                .get(&entity)?
                .vehicle
                .as_ref()?
                .items
                .iter()
                .copied()
                .map(inventory::item)
                .collect(),
        )
    }
    pub(super) fn authorize_vehicle_inventory(
        &mut self,
        actor: Option<ConnectionId>,
        entity: u64,
        before: &[aetheris_storage::StoredItem],
        after: &[aetheris_storage::StoredItem],
    ) -> bool {
        if before.len() != after.len() {
            return false;
        }
        let changes: Vec<_> = before
            .iter()
            .zip(after)
            .enumerate()
            .filter(|(_, (a, b))| a != b)
            .map(|(slot, (a, b))| InventoryChange {
                area: InventoryArea::Container,
                slot: slot as u8,
                before: transactions::item(inventory::item(*a)),
                after: transactions::item(inventory::item(*b)),
            })
            .collect();
        for batch in changes.chunks(16) {
            let event = GameplayEvent::VehicleInventory {
                world: self.active_world_handle(),
                player: actor.and_then(|id| PlayerHandle::new(id.0)),
                entity,
                changes: batch,
            };
            if event.payload().is_err() {
                return false;
            }
            let mut native = VehicleInventoryEvent {
                world: self.active_world_handle().0.get(),
                player: actor.map(|id| id.0),
                entity,
                changes: batch.to_vec(),
                cancelled: false,
            };
            let report = self.events.vehicle_inventory.dispatch(&mut native);
            native.cancelled |= !report.failures.is_empty();
            self.report(report);
            if self.wasm_cancelled(&event, native.cancelled) {
                return false;
            }
        }
        true
    }
    fn vehicle_interaction(&mut self, id: ConnectionId, target: u64, action: u8) -> bool {
        let mut native = EntityInteractEvent {
            player: id.0,
            entity: target,
            interaction: match action {
                1 => AnimalInteraction::Ride,
                2 => AnimalInteraction::OpenVehicle,
                _ => AnimalInteraction::LeaveVehicle,
            },
            cancelled: false,
        };
        let report = self.events.entity_interact.dispatch(&mut native);
        native.cancelled =
            self.plugin_interact(&native, native.cancelled || !report.failures.is_empty());
        native.cancelled |= !report.failures.is_empty();
        self.report(report);
        !self.wasm_cancelled(
            &GameplayEvent::VehicleInteract {
                world: self.active_world_handle(),
                player: PlayerHandle::new(id.0).unwrap(),
                entity: target,
                action,
            },
            native.cancelled,
        )
    }
    pub(super) fn interact_vehicle(&mut self, id: ConnectionId, target: u64) -> bool {
        let Some(e) = self
            .dynamics
            .entities
            .get(&target)
            .cloned()
            .filter(|e| vehicle(e.kind))
        else {
            return false;
        };
        let p = &self.players[&id];
        if !p.seen_entities.contains(&target)
            || p.vitals.health == 0
            || p.position.distance_squared(pos(e.position)) > 36.0
            || !self.melee_visible(p.position, pos(e.position))
        {
            return true;
        }
        let at = cell(e.position);
        if !self.action_allowed(id, at[0], at[1].clamp(1, 127) as u8, at[2]) {
            return true;
        }
        if matches!(e.kind, 96 | 98) {
            if self.vehicle_interaction(id, target, 2) {
                self.open_vehicle(id, target);
            }
            return true;
        }
        if e.kind == 97 {
            return true;
        }
        if self.ridden_entity(id).is_some() {
            return true;
        }
        let cap = if e.kind == 90 { 2 } else { 1 };
        let occupied: BTreeSet<_> = self
            .players
            .values()
            .filter(|p| p.riding == Some(target))
            .map(|p| p.vehicle_seat)
            .chain(e.vehicle.as_ref().and_then(|v| v.passenger).map(|_| 0))
            .collect();
        let Some(seat) = (0..cap).find(|s| !occupied.contains(s)) else {
            return true;
        };
        if !self.vehicle_interaction(id, target, 1) {
            return true;
        }
        self.leave_vehicle(id, true);
        self.close_container(id, true);
        let p = self.players.get_mut(&id).unwrap();
        p.riding = Some(target);
        p.vehicle_seat = seat;
        p.vehicle_input = [0.0; 2];
        p.impulse = [0.0; 3];
        self.flag(id, 4, true);
        self.publish_vehicle_link(target, id, if seat == 0 { 1 } else { 2 });
        self.sync_vehicle_occupants(&e);
        true
    }
    fn publish_vehicle_link(&mut self, vehicle: u64, rider: ConnectionId, kind: u8) {
        let viewers: Vec<_> = self
            .players
            .iter()
            .filter(|(id, p)| **id == rider || p.seen_entities.contains(&vehicle))
            .map(|(id, _)| *id)
            .collect();
        for id in viewers {
            self.send_checked(
                id,
                game::entity_link(vehicle, if id == rider { 0 } else { rider.0 }, kind),
            );
        }
    }
    pub(super) fn sync_vehicle_links(&mut self, viewer: ConnectionId, target: u64) {
        let links: Vec<_> = self
            .players
            .iter()
            .filter(|(_, p)| p.riding == Some(target))
            .map(|(id, p)| (*id, p.vehicle_seat))
            .collect();
        for (id, seat) in links {
            self.send_checked(
                viewer,
                game::entity_link(
                    target,
                    if viewer == id { 0 } else { id.0 },
                    if seat == 0 { 1 } else { 2 },
                ),
            );
        }
        if let Some(mob) = self
            .dynamics
            .entities
            .get(&target)
            .and_then(|e| e.vehicle.as_ref())
            .and_then(|v| v.passenger)
        {
            self.send_checked(viewer, game::entity_link(target, mob, 1));
        }
    }
    pub(super) fn leave_vehicle(&mut self, id: ConnectionId, force: bool) -> bool {
        let Some(target) = self.players.get(&id).and_then(|p| p.riding) else {
            return true;
        };
        let e = self.dynamics.entities.get(&target).cloned();
        let mut exit = None;
        if !force {
            if !self.vehicle_interaction(id, target, 3) {
                return false;
            }
            let p = e
                .as_ref()
                .map_or(self.players[&id].position, |e| pos(e.position));
            for dy in [0.0, 0.5, 1.0] {
                for (dx, dz) in [(1.3, 0.0), (-1.3, 0.0), (0.0, 1.3), (0.0, -1.3), (0.0, 0.0)] {
                    let q = Position {
                        x: p.x + dx,
                        y: p.y + dy,
                        z: p.z + dz,
                    };
                    if exit.is_none() && self.collision_free(q) {
                        exit = Some(q);
                    }
                }
            }
            if exit.is_none() {
                return false;
            }
        }
        if let Some(p) = self.players.get_mut(&id) {
            p.riding = None;
            p.vehicle_input = [0.0; 2];
            if let Some(q) = exit {
                p.position = q;
                p.fall_peak = q.y;
                p.jump_base = q.y;
            }
        }
        self.flag(id, 4, false);
        self.publish_vehicle_link(target, id, 0);
        // Promote the remaining passenger when the controlling seat becomes free.
        let driver_present = self
            .players
            .values()
            .any(|p| p.riding == Some(target) && p.vehicle_seat == 0)
            || e.as_ref()
                .and_then(|e| e.vehicle.as_ref())
                .is_some_and(|v| v.passenger.is_some());
        if !driver_present {
            let promote = self
                .players
                .iter()
                .find(|(_, p)| p.riding == Some(target))
                .map(|(id, _)| *id);
            if let Some(next) = promote {
                let p = self.players.get_mut(&next).unwrap();
                p.vehicle_seat = 0;
                p.vehicle_input = [0.0; 2];
                self.publish_vehicle_link(target, next, 1);
            }
        }
        if exit.is_some() {
            self.correction(id);
        }
        true
    }
    pub(super) fn detach_vehicle(&mut self, target: u64) {
        let riders: Vec<_> = self
            .players
            .iter()
            .filter(|(_, p)| p.riding == Some(target))
            .map(|(id, _)| *id)
            .collect();
        for id in riders {
            self.leave_vehicle(id, true);
        }
        let viewers: Vec<_> = self
            .players
            .iter()
            .filter(|(_, p)| {
                p.container
                    .as_ref()
                    .is_some_and(|c| c.vehicle == Some(target))
            })
            .map(|(id, _)| *id)
            .collect();
        for id in viewers {
            self.close_container(id, true);
        }
    }
    pub(super) fn vehicle_input(&mut self, id: ConnectionId, input: game::PlayerInput) {
        if self.players[&id].riding.is_none() {
            return;
        }
        if input.sneaking {
            self.leave_vehicle(id, false);
            return;
        }
        let p = self.players.get_mut(&id).unwrap();
        p.vehicle_input = [
            input.motion_x.clamp(-1.0, 1.0),
            input.motion_y.clamp(-1.0, 1.0),
        ];
        p.vehicle_input_tick = self.tick;
    }
    pub(super) fn vehicle_look(&mut self, id: ConnectionId, yaw: f32, pitch: f32) {
        if yaw.is_finite() && pitch.is_finite() {
            let p = self.players.get_mut(&id).unwrap();
            p.rotation[0] = yaw.rem_euclid(360.0);
            p.rotation[2] = pitch.clamp(-90.0, 90.0);
        }
    }
    pub(super) fn sync_vehicle_occupants(&mut self, e: &StoredEntity) {
        let yaw = e.vehicle.as_ref().map_or(0.0, |v| v.yaw).to_radians();
        let ids: Vec<_> = self
            .players
            .iter()
            .filter(|(_, p)| p.riding == Some(e.id))
            .map(|(id, p)| (*id, p.vehicle_seat))
            .collect();
        for (id, seat) in ids {
            let offset = if e.kind == 90 {
                if seat == 0 { 0.2 } else { -0.6 }
            } else {
                0.0
            };
            let p = self.players.get_mut(&id).unwrap();
            let old_center = p.center();
            p.position = Position {
                x: e.position[0] - yaw.sin() * offset,
                y: e.position[1] + 0.35,
                z: e.position[2] + yaw.cos() * offset,
            };
            p.fall_peak = p.position.y;
            p.jump_base = p.position.y;
            p.last_ground = true;
            if p.center() != old_center {
                p.refresh_view();
            }
            self.correction(id);
        }
        if let Some(mob) = e.vehicle.as_ref().and_then(|v| v.passenger)
            && let Some(m) = self.dynamics.entities.get_mut(&mob)
        {
            m.position = [e.position[0], e.position[1] + 0.35, e.position[2]];
            m.motion = [0.0; 3];
            self.dynamics.dirty = true;
        }
    }
    fn driver(&self, e: &StoredEntity) -> Option<(f32, [f32; 2])> {
        self.players
            .values()
            .find(|p| p.riding == Some(e.id) && p.vehicle_seat == 0 && p.vitals.health > 0)
            .map(|p| {
                (
                    p.rotation[0],
                    if self.tick.saturating_sub(p.vehicle_input_tick) <= 20 {
                        p.vehicle_input
                    } else {
                        [0.0; 2]
                    },
                )
            })
    }
    pub(super) fn place_vehicle(
        &mut self,
        id: ConnectionId,
        request: game::BlockUse,
        held: ItemStack,
    ) -> bool {
        let kind = match held.id {
            333 => 90,
            328 => 84,
            342 => 98,
            407 => 97,
            408 => 96,
            _ => return false,
        };
        if request.face > 5 {
            return true;
        }
        let mut p = [request.x, request.y, request.z];
        let Some(clicked) = self.world.resident_block(p) else {
            return true;
        };
        if !(if kind == 90 {
            water::is_water(clicked)
        } else {
            rails::is_rail(clicked)
        }) {
            let d = aetheris_world::redstone::facing(request.face);
            let Some(q) = aetheris_world::agriculture::offset(p, d) else {
                return true;
            };
            p = q;
        }
        if kind != 90
            && !self.world.resident_block(p).is_some_and(rails::is_rail)
            && let Some(q) = aetheris_world::agriculture::offset(p, [0, -1, 0])
            && self.world.resident_block(q).is_some_and(rails::is_rail)
        {
            p = q;
        }
        let Some(surface) = self.world.resident_block(p) else {
            return true;
        };
        if !(if kind == 90 {
            water::is_water(surface)
        } else {
            rails::is_rail(surface)
        }) || !(1..127).contains(&p[1])
            || !self.action_allowed(id, p[0], p[1] as u8, p[2])
        {
            return true;
        }
        let at = [
            p[0] as f32 + 0.5,
            p[1] as f32 + if kind == 90 { 0.55 } else { 0.0625 },
            p[2] as f32 + 0.5,
        ];
        let (width, height) = if kind == 90 { (1.6, 0.7) } else { (0.98, 0.7) };
        if self.dynamics.entities.len() >= aetheris_storage::MAX_ENTITIES
            || !self.entity_free(at, width, height)
        {
            return true;
        }
        let mut next = self.players[&id].inventory;
        if self.players[&id].survival {
            let Some(slot) = self.players[&id].hotbar[self.players[&id].selected] else {
                return true;
            };
            next[slot as usize].count -= 1;
            if next[slot as usize].count == 0 {
                next[slot as usize] = ItemStack::default();
            }
        }
        if !self.authorize_inventory(
            id,
            InventoryAction::Vehicle,
            &transactions::differences(&self.players[&id].inventory, &next),
        ) {
            self.resync_inventory(id);
            return true;
        }
        let Some(eid) = self.new_entity(kind, at, [0.0; 3], ItemStack { count: 1, ..held }, 0)
        else {
            return true;
        };
        self.dynamics
            .entities
            .get_mut(&eid)
            .unwrap()
            .vehicle
            .as_mut()
            .unwrap()
            .yaw = self.players[&id].rotation[0].rem_euclid(360.0);
        self.players.get_mut(&id).unwrap().inventory = next;
        self.checkpoint_inventory(id);
        self.resync_inventory(id);
        true
    }
    fn rail_at(&self, at: [f32; 3]) -> Option<([i32; 3], Block)> {
        let p = cell(at);
        for dy in [0, -1, 1] {
            let q = [p[0], p[1] + dy, p[2]];
            if let Some(b) = self.world.resident_block(q).filter(|b| rails::is_rail(*b)) {
                return Some((q, b));
            }
        }
        None
    }
    fn vehicle_body_free(
        &mut self,
        at: [f32; 3],
        width: f32,
        height: f32,
        rail: Option<([i32; 3], Block)>,
    ) -> bool {
        let Some((p, b)) = rail else {
            return self.entity_free(at, width, height);
        };
        if at.iter().any(|n| !n.is_finite()) || at[1] < 0.0 || at[1] + height > 128.0 {
            return false;
        }
        let ends = rails::endpoints(b).unwrap();
        let high = ends.iter().find(|e| e[1] > 1.0);
        let support = high.map(|e| {
            [
                p[0] + ((e[0] - 0.5) * 2.0) as i32,
                p[1],
                p[2] + ((e[2] - 0.5) * 2.0) as i32,
            ]
        });
        let lo = [
            at[0] - width / 2.0 + 0.001,
            at[1] + 0.001,
            at[2] - width / 2.0 + 0.001,
        ];
        let hi = [
            at[0] + width / 2.0 - 0.001,
            at[1] + height - 0.001,
            at[2] + width / 2.0 - 0.001,
        ];
        for x in lo[0].floor() as i32..=hi[0].floor() as i32 {
            for y in lo[1].floor() as i32..=hi[1].floor() as i32 {
                for z in lo[2].floor() as i32..=hi[2].floor() as i32 {
                    let q = [x, y, z];
                    // Only the raised rail's own bed may intersect the lower nose on ascent.
                    // Ceilings, side walls and unloaded cells retain their full collision.
                    if Some(q) == support
                        && self
                            .world
                            .resident_block([x, y + 1, z])
                            .and_then(rails::endpoints)
                            .is_some_and(|ends| {
                                let point = high.unwrap();
                                ends.iter().any(|end| {
                                    (0..3).all(|i| {
                                        (q[i] as f32 + if i == 1 { 1.0 } else { 0.0 } + end[i]
                                            - (p[i] as f32 + point[i]))
                                            .abs()
                                            < 0.0001
                                    })
                                })
                            })
                    {
                        continue;
                    }
                    if self.world.collides_at(q, lo, hi) != Some(false) {
                        return false;
                    }
                }
            }
        }
        true
    }
    fn move_vehicle_body(
        &mut self,
        e: &mut StoredEntity,
        width: f32,
        height: f32,
        rail: Option<([i32; 3], Block)>,
    ) -> [bool; 3] {
        let mut collided = [false; 3];
        for axis in [1, 0, 2] {
            let steps = (e.motion[axis].abs() / 0.1).ceil().max(1.0) as usize;
            for _ in 0..steps {
                let mut next = e.position;
                next[axis] += e.motion[axis] / steps as f32;
                let free = self.vehicle_body_free(next, width, height, rail);
                if free {
                    e.position = next;
                } else {
                    e.motion[axis] = 0.0;
                    collided[axis] = true;
                    break;
                }
            }
        }
        collided
    }
    pub(super) fn step_vehicle(&mut self, e: &mut StoredEntity) -> bool {
        if e.vehicle.is_none() {
            e.vehicle = aetheris_storage::VehicleState::new(e.kind);
        }
        e.vehicle.as_mut().unwrap().damage = e.vehicle.as_ref().unwrap().damage.saturating_sub(1);
        let medium =
            self.world
                .medium_contact(e.position, if e.kind == 90 { 1.6 } else { 0.98 }, 0.7);
        if (medium.lava || medium.fire)
            && self.tick.is_multiple_of(if medium.lava { 10 } else { 20 })
        {
            let mut event = EntityDamageEvent {
                entity: e.id,
                amount: if medium.lava { 4 } else { 1 },
                cause: DamageCause::Fire,
                cancelled: false,
            };
            let report = self.events.damage.dispatch(&mut event);
            event.cancelled =
                self.plugin_damage(&event, event.cancelled || !report.failures.is_empty());
            event.cancelled |= !report.failures.is_empty();
            self.report(report);
            event.cancelled |= self.legacy_invulnerable(event.entity);
            if !event.cancelled {
                if e.kind == 97 {
                    e.flags |= 1;
                    if e.delay == 0 {
                        e.delay = 80;
                    }
                } else {
                    let v = e.vehicle.as_mut().unwrap();
                    v.damage = v
                        .damage
                        .saturating_add(u16::from(event.amount) * 10)
                        .min(400);
                    if v.damage >= 40 && self.destroy_vehicle(e, None) {
                        return false;
                    }
                }
            }
        }
        let driver = self.driver(e);
        if e.kind == 90 {
            let mut water_surface = None::<f32>;
            let mut currents = BTreeSet::new();
            for dx in [-0.65, 0.0, 0.65] {
                for dz in [-0.65, 0.0, 0.65] {
                    for dy in [-0.2, 0.4] {
                        let p = cell([e.position[0] + dx, e.position[1] + dy, e.position[2] + dz]);
                        if let Some(b) =
                            self.world.resident_block(p).filter(|b| water::is_water(*b))
                        {
                            currents.insert(p);
                            let h = p[1] as f32
                                + if b.data >= 8 {
                                    1.0
                                } else {
                                    (8.0 - f32::from(b.data)) / 9.0
                                };
                            water_surface = Some(water_surface.map_or(h, |v| v.max(h)));
                        }
                    }
                }
            }
            let flow = currents.iter().fold([0.0f32; 3], |mut sum, p| {
                let v = water::flow_vector(&self.world, *p);
                for i in 0..3 {
                    sum[i] += v[i];
                }
                sum
            });
            let len = flow.iter().map(|n| n * n).sum::<f32>().sqrt();
            if len > 0.0 {
                for (motion, current) in e.motion.iter_mut().zip(flow) {
                    *motion += current / len * 0.014;
                }
            }
            let submerged =
                water_surface.map_or(0.0, |h| ((h - e.position[1]) / 0.7).clamp(0.0, 1.0));
            e.motion[1] = (e.motion[1] + 0.04 * (submerged * 2.0 - 1.0)).clamp(-0.3, 0.3) * 0.9;
            if let Some((yaw, input)) = driver {
                let angle = yaw.to_radians();
                let norm = input[0].hypot(input[1]).max(1.0);
                let side = input[0] / norm;
                let forward = input[1] / norm;
                e.motion[0] += (-angle.sin() * forward + angle.cos() * side) * 0.04;
                e.motion[2] += (angle.cos() * forward + angle.sin() * side) * 0.04;
                e.vehicle.as_mut().unwrap().yaw = yaw;
            }
            let speed = e.motion[0].hypot(e.motion[2]);
            if speed > 0.4 {
                e.motion[0] *= 0.4 / speed;
                e.motion[2] *= 0.4 / speed;
            }
            let old_y = e.position[1];
            let falling = e.motion[1] < 0.0;
            self.move_vehicle_body(e, 1.6, 0.7, None);
            let grounded = falling && e.motion[1] == 0.0;
            let v = e.vehicle.as_mut().unwrap();
            if submerged > 0.0 {
                v.fall_distance = 0.0;
            } else {
                v.fall_distance += (old_y - e.position[1]).max(0.0);
            }
            if grounded {
                let fall = v.fall_distance;
                v.fall_distance = 0.0;
                if fall > 3.0 {
                    let mut event = EntityDamageEvent {
                        entity: e.id,
                        amount: (fall - 3.0).ceil().min(255.0) as u8,
                        cause: DamageCause::Fall,
                        cancelled: false,
                    };
                    let report = self.events.damage.dispatch(&mut event);
                    event.cancelled =
                        self.plugin_damage(&event, event.cancelled || !report.failures.is_empty());
                    event.cancelled |= !report.failures.is_empty();
                    self.report(report);
                    event.cancelled |= self.legacy_invulnerable(event.entity);
                    if !event.cancelled && self.destroy_vehicle(e, None) {
                        return false;
                    }
                }
            }
            let drag = if grounded {
                0.5
            } else if submerged > 0.0 {
                0.9
            } else {
                0.98
            };
            e.motion[0] *= drag;
            e.motion[2] *= drag;
        } else if let Some((p, rail)) = self.rail_at(e.position) {
            if rail.id == 126 {
                if e.kind == 97 && rail.data & 8 != 0 && e.flags & 1 == 0 {
                    e.flags |= 1;
                    e.delay = 80;
                }
                if e.kind == 96 {
                    if rail.data & 8 != 0 {
                        e.flags |= 1
                    } else {
                        e.flags &= !1
                    }
                }
                if e.kind == 84 && rail.data & 8 != 0 {
                    self.detach_vehicle(e.id);
                    e.vehicle.as_mut().unwrap().passenger = None;
                }
            }
            let Some(ends) = rails::endpoints(rail) else {
                return true;
            };
            let a = std::array::from_fn::<_, 3, _>(|i| p[i] as f32 + ends[0][i]);
            let b = std::array::from_fn::<_, 3, _>(|i| p[i] as f32 + ends[1][i]);
            let tangent = std::array::from_fn::<_, 3, _>(|i| b[i] - a[i]);
            let length = tangent[0].hypot(tangent[2]);
            let horizontal = [tangent[0] / length, tangent[2] / length];
            let projection = e.motion[0] * horizontal[0] + e.motion[2] * horizontal[1];
            // Turning changes the direction, not the incoming horizontal kinetic speed.
            let mut speed =
                e.motion[0].hypot(e.motion[2]) * if projection < 0.0 { -1.0 } else { 1.0 };
            if let Some((yaw, input)) = driver {
                let angle = yaw.to_radians();
                speed +=
                    (-angle.sin() * horizontal[0] + angle.cos() * horizontal[1]) * input[1] * 0.04;
            }
            speed -= tangent[1] / length * 0.0078125;
            if rail.id == 27 {
                if rail.data & 8 == 0 {
                    speed *= 0.5;
                    if speed.abs() < 0.03 {
                        speed = 0.0;
                    }
                } else if speed.abs() > 0.01 {
                    speed += speed.signum() * 0.06;
                } else {
                    for (i, endpoint) in ends.iter().enumerate() {
                        let q = [
                            p[0] + ((endpoint[0] - 0.5) * 2.0) as i32,
                            p[1],
                            p[2] + ((endpoint[2] - 0.5) * 2.0) as i32,
                        ];
                        if self
                            .world
                            .resident_block(q)
                            .is_some_and(aetheris_world::redstone::conductor)
                        {
                            speed = if i == 0 { 0.02 } else { -0.02 };
                            break;
                        }
                    }
                }
            }
            speed = speed.clamp(-0.4, 0.4);
            let t = ((e.position[0] - a[0]) * horizontal[0]
                + (e.position[2] - a[2]) * horizontal[1])
                / length;
            let desired_t = t + speed / length;
            let next = std::array::from_fn::<_, 3, _>(|i| a[i] + tangent[i] * desired_t);
            e.motion = std::array::from_fn(|i| next[i] - e.position[i]);
            let impact_speed = e.motion[0].hypot(e.motion[2]);
            let collided = self.move_vehicle_body(e, 0.98, 0.7, Some((p, rail)));
            if e.kind == 97
                && (collided[0] || collided[2])
                && impact_speed >= 0.1
                && self.rs_explode(e.position)
            {
                return false;
            }
            e.vehicle.as_mut().unwrap().fall_distance = 0.0;
            // Re-centering on the path is a positional correction, never extra velocity.
            for (axis, j) in [(0, 0), (2, 1)] {
                e.motion[axis] = if collided[axis] {
                    0.0
                } else {
                    speed * horizontal[j]
                };
            }
            e.motion[1] = 0.0;
            let drag = if driver.is_some() || e.vehicle.as_ref().unwrap().passenger.is_some() {
                0.997
            } else {
                0.96
            };
            e.motion[0] *= drag;
            e.motion[2] *= drag;
            if e.motion[0].hypot(e.motion[2]) > 0.001 {
                e.vehicle.as_mut().unwrap().yaw = (-e.motion[0])
                    .atan2(e.motion[2])
                    .to_degrees()
                    .rem_euclid(360.0);
            }
        } else {
            e.motion[0] = e.motion[0].clamp(-0.4, 0.4);
            e.motion[2] = e.motion[2].clamp(-0.4, 0.4);
            e.motion[1] = (e.motion[1] - 0.04).max(-1.5);
            let falling = e.motion[1] < 0.0;
            let old_y = e.position[1];
            let impact_speed = e.motion[0].hypot(e.motion[2]);
            let collided = self.move_vehicle_body(e, 0.98, 0.7, None);
            let grounded = falling && e.motion[1] == 0.0;
            let v = e.vehicle.as_mut().unwrap();
            if medium.water {
                v.fall_distance = 0.0;
            } else {
                v.fall_distance += (old_y - e.position[1]).max(0.0);
            }
            let landed_hard = grounded && v.fall_distance >= 3.0;
            if grounded {
                v.fall_distance = 0.0;
            }
            let horizontal_impact = (collided[0] || collided[2]) && impact_speed >= 0.1;
            if e.kind == 97 && (landed_hard || horizontal_impact) && self.rs_explode(e.position) {
                return false;
            }
            let drag = if falling && e.motion[1] == 0.0 {
                0.5
            } else {
                0.95
            };
            e.motion = e.motion.map(|v| v * drag);
        }
        if e.kind == 97 && e.flags & 1 != 0 && e.delay == 0 {
            return !self.rs_explode(e.position);
        }
        self.vehicle_contacts(e);
        if e.kind == 96 && e.flags & 1 == 0 && e.age.is_multiple_of(4) {
            self.hopper_cart(e);
        }
        if e.position[1] < -8.0 {
            return !self.destroy_vehicle(e, None);
        }
        true
    }
    fn vehicle_contacts(&mut self, e: &mut StoredEntity) {
        let contacts: Vec<_> = self
            .dynamics
            .entities
            .values()
            .filter(|other| other.id != e.id && distance(other.position, e.position) < 1.0)
            .map(|other| (other.id, other.kind, other.position))
            .collect();
        for (id, kind, p) in contacts {
            if vehicle(kind) && e.id < id {
                let dx = e.position[0] - p[0];
                let dz = e.position[2] - p[2];
                let len = dx.hypot(dz).max(0.01);
                let impulse = [dx / len * 0.05, dz / len * 0.05];
                if let Some(other) = self.dynamics.entities.get_mut(&id) {
                    if e.kind != 90 && kind != 90 {
                        for (axis, j) in [(0, 0), (2, 1)] {
                            let average = (e.motion[axis] + other.motion[axis]) * 0.5;
                            e.motion[axis] =
                                (e.motion[axis] - average) * 0.2 + average + impulse[j];
                            other.motion[axis] =
                                (other.motion[axis] - average) * 0.2 + average - impulse[j];
                        }
                    } else {
                        e.motion[0] += impulse[0];
                        e.motion[2] += impulse[1];
                        other.motion[0] -= impulse[0];
                        other.motion[2] -= impulse[1];
                    }
                    self.dynamics.dirty = true;
                }
            } else if matches!(e.kind, 84 | 90)
                && !self.is_entity_ridden(id)
                && self
                    .redstone_mob_dimensions(kind)
                    .is_some_and(|(w, _)| w < 1.0)
                && e.vehicle.as_ref().unwrap().passenger.is_none()
                && !self
                    .players
                    .values()
                    .any(|p| p.riding == Some(e.id) && p.vehicle_seat == 0)
                && !self
                    .dynamics
                    .entities
                    .values()
                    .any(|v| v.vehicle.as_ref().is_some_and(|v| v.passenger == Some(id)))
            {
                e.vehicle.as_mut().unwrap().passenger = Some(id);
                self.entity_packet(e.id, game::entity_link(e.id, id, 1));
            }
        }
    }
    pub(super) fn attack_vehicle(&mut self, id: ConnectionId, target: u64) -> bool {
        let Some(mut e) = self
            .dynamics
            .entities
            .get(&target)
            .cloned()
            .filter(|e| vehicle(e.kind))
        else {
            return false;
        };
        let p = &self.players[&id];
        let damage = survival::combat::weapon(p.held_item().id).0;
        if !p.seen_entities.contains(&target)
            || p.position.distance_squared(pos(e.position)) > 36.0
            || !self.melee_visible(p.position, pos(e.position))
            || e.hurt_ticks > 0
        {
            return true;
        }
        let q = cell(e.position);
        if !self.action_allowed(id, q[0], q[1].clamp(1, 127) as u8, q[2]) {
            return true;
        }
        let mut event = EntityDamageEvent {
            entity: target,
            amount: damage,
            cause: DamageCause::PlayerAttack { attacker: id.0 },
            cancelled: false,
        };
        let report = self.events.damage.dispatch(&mut event);
        event.cancelled =
            self.plugin_damage(&event, event.cancelled || !report.failures.is_empty());
        event.cancelled |= !report.failures.is_empty();
        self.report(report);
        event.cancelled |= self.legacy_invulnerable(event.entity);
        if event.cancelled {
            return true;
        }
        e.hurt_ticks = 5;
        let v = e.vehicle.as_mut().unwrap();
        v.damage = if self.players[&id].survival {
            v.damage
                .saturating_add(u16::from(event.amount) * 10)
                .min(400)
        } else {
            40
        };
        if v.damage >= 40 && self.destroy_vehicle(&e, Some(id)) {
            self.remove_world_entity(target);
        } else {
            self.dynamics.entities.insert(target, e);
            self.dynamics.dirty = true;
        }
        true
    }
    pub(crate) fn blast_vehicle(&mut self, id: u64, damage: u8, motion: [f32; 3]) {
        let Some(mut e) = self.dynamics.entities.get(&id).cloned() else {
            return;
        };
        if e.kind == 97 {
            e.flags |= 1;
            e.delay = e.delay.min(10 + (random::next() % 21) as u16);
        } else {
            let v = e.vehicle.as_mut().unwrap();
            v.damage = v.damage.saturating_add(u16::from(damage) * 10).min(400);
            if v.damage >= 40 && self.destroy_vehicle(&e, None) {
                self.remove_world_entity(id);
                return;
            }
        }
        e.motion = motion;
        self.dynamics.entities.insert(id, e);
        self.dynamics.dirty = true;
    }
    fn destroy_vehicle(&mut self, e: &StoredEntity, actor: Option<ConnectionId>) -> bool {
        let Some(v) = e.vehicle.as_ref() else {
            return false;
        };
        let empty = vec![Default::default(); v.items.len()];
        let mut items: Vec<_> = v
            .items
            .iter()
            .copied()
            .filter(|i| i.id != 0)
            .map(inventory::item)
            .collect();
        let item = match e.kind {
            90 => ItemStack {
                id: 333,
                count: 1,
                data: e.item.data,
                ..Default::default()
            },
            _ => ItemStack {
                id: 328,
                count: 1,
                ..Default::default()
            },
        };
        items.push(item);
        if let Some(id) = match e.kind {
            96 => Some(154),
            97 => Some(46),
            98 => Some(54),
            _ => None,
        } {
            items.push(ItemStack {
                id,
                count: 1,
                ..Default::default()
            });
        }
        if self.dynamics.entities.len() + items.len() > aetheris_storage::MAX_ENTITIES
            || !self.authorize_vehicle_inventory(actor, e.id, &v.items, &empty)
        {
            return false;
        }
        for item in items {
            self.spawn_item(item, pos(e.position))
                .expect("vehicle drops preflighted");
        }
        true
    }
}

impl Game {
    fn open_vehicle(&mut self, id: ConnectionId, entity: u64) {
        self.close_container(id, true);
        if self.players.get(&id).is_none_or(|p| p.station.is_some()) {
            return;
        }
        let Some(e) = self.dynamics.entities.get(&entity) else {
            return;
        };
        let Some(v) = e.vehicle.as_ref() else {
            return;
        };
        let kind = if e.kind == 96 { 8 } else { 0 };
        let slots = v.items.len();
        let position = cell(e.position);
        let p = self.players.get_mut(&id).unwrap();
        let window = p.next_window;
        p.next_window = if window == 99 { 2 } else { window + 1 };
        p.workbench = None;
        p.container = Some(containers::OpenContainer {
            entity: None,
            window,
            positions: vec![],
            offers: None,
            vehicle: Some(entity),
        });
        if let Ok(packet) =
            game::entity_container_open(window, kind, slots as u16, position, entity)
        {
            self.send_checked(id, packet);
            self.sync_container(id);
        }
    }
    pub(super) fn notify_vehicle(&mut self, entity: u64) {
        let ids: Vec<_> = self
            .players
            .iter()
            .filter(|(_, p)| {
                p.container
                    .as_ref()
                    .is_some_and(|o| o.vehicle == Some(entity))
            })
            .map(|(id, _)| *id)
            .collect();
        for id in ids {
            self.sync_container(id);
        }
    }
    fn hopper_cart(&mut self, e: &mut StoredEntity) {
        let Some(v) = e.vehicle.as_ref() else {
            return;
        };
        let before = v.items.clone();
        let mut items: Vec<_> = before.iter().copied().map(inventory::item).collect();
        // First extract one real item from the inventory above the cart.
        let p = cell(e.position);
        let above = [p[0], p[1] + 1, p[2]];
        if self.piston_motion_busy(above) {
            return;
        }
        if let Some(container) = self.container_at(above).cloned()
            && let Some(slot) = container.items.iter().enumerate().position(|(slot, i)| {
                i.id != 0
                    && (container.kind != aetheris_storage::ContainerKind::Furnace
                        || containers::furnace::extractable(slot, *i))
            })
        {
            let mut one = inventory::item(container.items[slot]);
            one.count = 1;
            if containers::insert(&mut items, one) {
                let mut after_source = container.items.clone();
                after_source[slot].count -= 1;
                if after_source[slot].count == 0 {
                    after_source[slot] = Default::default();
                }
                let changes = [aetheris_plugin_api::WorldInventoryChange {
                    position: above,
                    slot: slot as u8,
                    before: transactions::item(inventory::item(container.items[slot])),
                    after: transactions::item(inventory::item(after_source[slot])),
                }];
                let after: Vec<_> = items.iter().copied().map(inventory::stored).collect();
                if self.authorize_vehicle_inventory(None, e.id, &before, &after)
                    && self.world_inventory_allowed(&changes)
                {
                    self.set_machine_items(above, after_source);
                    self.touch_container(above);
                    self.notify_container(above);
                    e.vehicle.as_mut().unwrap().items = after;
                }
                return;
            }
        }
        let found = self
            .dynamics
            .entities
            .values()
            .find(|i| {
                i.kind == 0
                    && distance(
                        i.position,
                        [e.position[0], e.position[1] + 0.5, e.position[2]],
                    ) < 1.4
            })
            .cloned();
        if let Some(item) = found
            && containers::insert(&mut items, inventory::item(item.item))
        {
            let after: Vec<_> = items.into_iter().map(inventory::stored).collect();
            if self.authorize_vehicle_inventory(None, e.id, &before, &after) {
                e.vehicle.as_mut().unwrap().items = after;
                self.remove_world_entity(item.id);
            }
        }
    }
}

#[cfg(test)]
mod tests;
