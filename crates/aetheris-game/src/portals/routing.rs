//! Asynchronous portal search and player ownership routing.
use super::*;
impl Game {
    pub(super) fn portal_search_capacity(&self) -> bool {
        self.portal_attempts
            .values()
            .chain(self.entity_portal_attempts.values())
            .filter(|a| a.sent && a.landing.is_none() && a.error.is_none())
            .take(2)
            .count()
            < 2
    }
    pub(crate) fn tick_portal_routes(&mut self) {
        if self.portal_job.is_some() {
            return;
        }
        let prior = self.active_realm.clone();
        self.tick_dimensional_respawns();
        if self.portal_job.is_some() {
            self.activate_realm(&prior);
            return;
        }
        for id in self.portal_routes.keys().copied().collect::<Vec<_>>() {
            self.activate_player(id);
            if !self.players.contains_key(&id) {
                self.portal_routes.remove(&id);
                continue;
            }
            let (route, hops) = self.portal_routes[&id].clone();
            if hops > 8 || route.world == self.active_realm {
                self.kick(id, "inventory_load_failed");
                self.portal_routes.remove(&id);
                continue;
            }
            if !self.realm_names().contains(&route.world) {
                if !self.realm_jobs.iter().any(|(n, _)| n == &route.world)
                    && self.load_realm(&route.world).is_err()
                {
                    self.kick(id, "inventory_load_failed");
                    self.portal_routes.remove(&id);
                }
                continue;
            }
            let source = self.active_realm.clone();
            self.activate_realm(&route.world);
            let pos = Position {
                x: route.position[0],
                y: route.position[1],
                z: route.position[2],
            };
            let center = ChunkPos::from_block(pos.x.floor() as i32, pos.z.floor() as i32);
            self.request_load(center);
            // A logout location can be obstructed later; the dimension spawn remains a safe fallback.
            let target = if self.collision_free(pos) {
                pos
            } else {
                let [x, y, z] = self.config.world.spawn;
                Position { x, y, z }
            };
            if !self.collision_free(target) {
                self.activate_realm(&source);
                continue;
            }
            self.activate_realm(&source);
            self.portal_routes.remove(&id);
            self.portal_route_hops.insert(id, hops);
            let _ = self.relocate_player(id, &route.world, target, Some(route.survival));
        }
        for id in self.portal_attempts.keys().copied().collect::<Vec<_>>() {
            let Some(mut a) = self.portal_attempts.remove(&id) else {
                continue;
            };
            self.activate_player(id);
            if self.active_realm != a.source
                || !self.players.get(&id).is_some_and(|p| {
                    self.in_portal(p)
                        && self.portal_contact_live(
                            [p.position.x, p.position.y, p.position.z],
                            0.6,
                            1.8,
                        )
                        && p.phase == Phase::Spawned
                        && p.vitals.health > 0
                        && p.riding.is_none()
                        && p.transfer.is_none()
                })
                || self.tick.saturating_sub(a.since) > 1200
            {
                continue;
            }
            if let Some(e) = a.error {
                if let Some(p) = self.players.get_mut(&id) {
                    p.portal_cooldown = 100;
                }
                self.reply(id, &format!("Portal: {e}"));
                continue;
            }
            if !self.realm_names().contains(&a.target) {
                if !self.realm_jobs.iter().any(|(n, _)| n == &a.target)
                    && let Err(e) = self.load_realm(&a.target)
                {
                    self.reply(id, &e);
                    continue;
                }
                self.portal_attempts.insert(id, a);
                continue;
            }
            self.activate_realm(&a.target);
            if self.realm_errors.contains_key(&a.target)
                || self.admin.unload_pending.contains(&a.target)
                || self.config.world.portal_target.as_deref() != Some(&a.source)
                || self.config.world.dimension == self.realm_dimension(&a.source)
            {
                self.activate_realm(&a.source);
                self.reply(id,"Portal exige dimensões opostas e pareamento recíproco, sem manutenção pendente");
                continue;
            }
            if !a.sent {
                if !self.portal_search_capacity() {
                    self.portal_attempts.insert(id, a);
                    continue;
                }
                if !self.world.dirty().is_empty() {
                    self.save_dirty();
                }
                a.sent = self
                    .workers
                    .world
                    .try_send(WorldRequest::PortalSearch {
                        id,
                        token: a.token,
                        at: a.at,
                    })
                    .is_ok();
            }
            let Some(landing) = a.landing else {
                self.portal_attempts.insert(id, a);
                continue;
            };
            let center = ChunkPos::from_block(landing.frame.base[0], landing.frame.base[2]);
            let mut ready = true;
            for x in center.x - 1..=center.x + 1 {
                for z in center.z - 1..=center.z + 1 {
                    let p = ChunkPos { x, z };
                    if !self.world.contains(p) {
                        self.request_load(p);
                        ready = false;
                    }
                }
            }
            if !ready {
                self.portal_attempts.insert(id, a);
                continue;
            }
            if !landing.create && !self.portal_frame_live(landing.frame) {
                a.sent = false;
                a.landing = None;
                a.token = random::next();
                self.portal_attempts.insert(id, a);
                continue;
            }
            if landing.create && !self.portal_commit(None, landing.blocks(), None) {
                self.activate_realm(&a.source);
                self.reply(id, "Criação de portal recusada; terreno preservado");
                continue;
            }
            if !self.collision_free(landing.position()) {
                continue;
            }
            let target_world = self.active_world_handle();
            let target_dimension = self.config.world.dimension.network_id();
            self.activate_realm(&a.source);
            let (target, rotation, impulse) = self.portal_destination(id, landing);
            let p = &self.players[&id];
            let survival = p.survival;
            let proposal = GameplayEvent::Native {
                world: self.active_world_handle(),
                event: aetheris_plugin_api::native::NativeEvent::DimensionTravel {
                    player: PlayerHandle::new(id.0),
                    entity: 0,
                    target: target_world,
                    dimensions: [self.config.world.dimension.network_id(), target_dimension],
                    positions: [
                        [p.position.x, p.position.y, p.position.z],
                        [target.x, target.y, target.z],
                    ],
                },
            };
            let mut event = DimensionTravelEvent {
                proposal,
                cancelled: false,
            };
            let report = self.events.dimension_travel.dispatch(&mut event);
            event.cancelled |= !report.failures.is_empty();
            self.report(report);
            if self.wasm_cancelled(&proposal, event.cancelled) {
                self.players.get_mut(&id).unwrap().portal_cooldown = 100;
                continue;
            }
            self.leave_vehicle(id, true);
            self.dismount(id);
            self.close_container(id, true);
            self.checkpoint_inventory(id);
            self.checkpoint_extras();
            self.portal_job = Some(TransitJob {
                respawn: false,
                entity: None,
                id,
                source: a.source,
                destination: a.target,
                target,
                survival,
                rotation,
                impulse,
                runner: None,
                source_state: None,
                destination_state: None,
            });
            break;
        }
        if self.portal_job.is_none() {
            self.tick_entity_portal_routes();
        }
        self.activate_realm(&prior);
    }
    pub(super) fn portal_destination(
        &self,
        id: ConnectionId,
        landing: search::Landing,
    ) -> (Position, [f32; 3], [f32; 3]) {
        let p = &self.players[&id];
        let mut target = landing.position();
        let mut rotation = p.rotation;
        let mut impulse = p.impulse;
        if let Some(origin) =
            self.portal_contact_frame([p.position.x, p.position.y, p.position.z], 0.6, 1.8)
        {
            let coordinate = if origin.axis == 0 {
                p.position.x
            } else {
                p.position.z
            };
            let start = origin.base[if origin.axis == 0 { 0 } else { 2 }] as f32;
            let fraction =
                ((coordinate - start - 0.3) / (f32::from(origin.size[0]) - 0.6)).clamp(0.0, 1.0);
            let axis = if landing.frame.axis == 0 { 0 } else { 2 };
            let coordinate = landing.frame.base[axis] as f32
                + 0.3
                + fraction * (f32::from(landing.frame.size[0]) - 0.6);
            if axis == 0 {
                target.x = coordinate;
            } else {
                target.z = coordinate;
            }
            target.y += (p.position.y - origin.base[1] as f32)
                .clamp(0.0, f32::from(landing.frame.size[1]) - 1.8);
            if origin.axis != landing.frame.axis {
                rotation[0] = (rotation[0] + 90.0).rem_euclid(360.0);
                rotation[1] = (rotation[1] + 90.0).rem_euclid(360.0);
                impulse = [-impulse[2], impulse[1], impulse[0]];
            }
        }
        (target, rotation, impulse)
    }
    pub(super) fn realm_dimension(&self, name: &str) -> Dimension {
        if name == self.active_realm {
            self.config.world.dimension
        } else {
            self.realms[name].dimension()
        }
    }
}
