//! Death in a linked Nether returns to the paired Overworld without reviving a source-world profile.
use super::*;
impl Game {
    pub(super) fn tick_dimensional_respawns(&mut self) {
        for id in self.portal_respawns.iter().copied().collect::<Vec<_>>() {
            self.activate_player(id);
            let Some(p) = self.players.get(&id) else {
                self.portal_respawns.remove(&id);
                continue;
            };
            if p.vitals.health != 0 || !self.world.is_nether() {
                self.portal_respawns.remove(&id);
                continue;
            }
            let Some(destination) = self.config.world.portal_target.clone() else {
                self.portal_respawns.remove(&id);
                continue;
            };
            let source = self.active_realm.clone();
            let position = p.position;
            let survival = p.survival;
            let name = p
                .identity
                .as_ref()
                .map_or(String::new(), |i| i.name.to_ascii_lowercase());
            if !self.realm_names().contains(&destination) {
                if !self.realm_jobs.iter().any(|(n, _)| n == &destination)
                    && self.load_realm(&destination).is_err()
                {
                    self.portal_respawns.remove(&id);
                }
                continue;
            }
            self.activate_realm(&destination);
            if self.world.is_nether()
                || self.realm_errors.contains_key(&destination)
                || self.admin.unload_pending.contains(&destination)
            {
                self.portal_respawns.remove(&id);
                continue;
            }
            let [x, y, z] = self.config.world.spawn;
            let target = self
                .admin
                .spawnpoint_for(&format!("{destination}:{name}"))
                .unwrap_or(Position { x, y, z });
            self.request_load(ChunkPos::from_block(
                target.x.floor() as i32,
                target.z.floor() as i32,
            ));
            if !self.collision_free(target) {
                continue;
            }
            let target_world = self.active_world_handle();
            self.activate_realm(&source);
            let proposal = GameplayEvent::Native {
                world: self.active_world_handle(),
                event: aetheris_plugin_api::native::NativeEvent::DimensionTravel {
                    player: PlayerHandle::new(id.0),
                    entity: 0,
                    target: target_world,
                    dimensions: [1, 0],
                    positions: [
                        [position.x, position.y, position.z],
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
            self.portal_respawns.remove(&id);
            if self.wasm_cancelled(&proposal, event.cancelled) {
                continue;
            }
            self.portal_job = Some(TransitJob {
                respawn: true,
                entity: None,
                id,
                source,
                destination,
                target,
                survival,
                rotation: [0.0; 3],
                impulse: [0.0; 3],
                runner: None,
                source_state: None,
                destination_state: None,
            });
            break;
        }
    }
}
