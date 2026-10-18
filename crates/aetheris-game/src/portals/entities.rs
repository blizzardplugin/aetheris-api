//! Unmounted mobs, items and empty vehicles share the player's two-world custody coordinator.
use super::*;
impl Game {
    fn entity_touches_portal(&self, e: &aetheris_storage::StoredEntity) -> bool {
        let (width, height) = self.redstone_entity_dimensions(e);
        let [x, y, z] = e.position;
        for x in (x - width / 2.0 + 0.001).floor() as i32..=(x + width / 2.0 - 0.001).floor() as i32
        {
            for z in
                (z - width / 2.0 + 0.001).floor() as i32..=(z + width / 2.0 - 0.001).floor() as i32
            {
                for y in (y + 0.001).floor() as i32..=(y + height - 0.001).floor() as i32 {
                    if self
                        .world
                        .resident_block([x, y, z])
                        .is_some_and(|b| b.id == 90)
                    {
                        return true;
                    }
                }
            }
        }
        false
    }
    fn entity_portal_available(&self, id: u64) -> bool {
        !self.is_entity_ridden(id)
            && !self.players.values().any(|p| {
                p.container
                    .as_ref()
                    .is_some_and(|c| c.entity == Some(id) || c.vehicle == Some(id))
            })
    }
    pub(super) fn tick_entity_portals(&mut self) {
        for id in self.dynamics.entities.keys().copied().collect::<Vec<_>>() {
            let e = &self.dynamics.entities[&id];
            let inside = self.entity_touches_portal(e);
            let cooldown = e.portal_cooldown;
            if cooldown > 0 {
                let next = if inside { 300 } else { cooldown - 1 };
                if next != cooldown {
                    self.dynamics.entities.get_mut(&id).unwrap().portal_cooldown = next;
                    self.dynamics.dirty = true;
                }
                continue;
            }
            let key = (self.active_realm.clone(), id);
            if !inside || e.kind == 77 || !self.entity_portal_available(id) {
                self.entity_portal_attempts.remove(&key);
                continue;
            }
            let Some(target) = self.config.world.portal_target.clone() else {
                continue;
            };
            if self.entity_portal_attempts.contains_key(&key) {
                continue;
            }
            let factor = if self.world.is_nether() { 8.0 } else { 0.125 };
            let at = [
                (e.position[0] * factor).clamp(-29_999_800.0, 29_999_800.0),
                e.position[1],
                (e.position[2] * factor).clamp(-29_999_800.0, 29_999_800.0),
            ];
            self.entity_portal_attempts.insert(
                key,
                Attempt {
                    source: self.active_realm.clone(),
                    target,
                    at,
                    token: random::next(),
                    sent: false,
                    landing: None,
                    error: None,
                    since: self.tick,
                },
            );
        }
    }
    pub(crate) fn entity_portal_search_result(
        &mut self,
        id: u64,
        token: u64,
        result: Result<search::Landing, String>,
    ) {
        if let Some((_, a)) = self
            .entity_portal_attempts
            .iter_mut()
            .find(|((_, eid), a)| *eid == id && a.token == token && a.target == self.active_realm)
        {
            match result {
                Ok(v) => a.landing = Some(v),
                Err(e) => a.error = Some(e),
            }
        }
    }
    pub(super) fn tick_entity_portal_routes(&mut self) {
        // One coordinator at a time bounds memory, fsync work and snapshot ownership.
        for key in self
            .entity_portal_attempts
            .keys()
            .cloned()
            .collect::<Vec<_>>()
        {
            let Some(mut a) = self.entity_portal_attempts.remove(&key) else {
                continue;
            };
            if !self.activate_realm(&a.source) {
                continue;
            }
            let Some(e) = self.dynamics.entities.get(&key.1) else {
                continue;
            };
            let (width, height) = self.redstone_entity_dimensions(e);
            if !self.entity_touches_portal(e)
                || !self.portal_contact_live(e.position, width, height)
                || !self.entity_portal_available(key.1)
                || self.tick.saturating_sub(a.since) > 1200
            {
                continue;
            }
            if a.error.is_some() {
                self.dynamics
                    .entities
                    .get_mut(&key.1)
                    .unwrap()
                    .portal_cooldown = 100;
                self.dynamics.dirty = true;
                continue;
            }
            let (width, height) = self.redstone_entity_dimensions(e);
            let size = [(width.ceil() as u8).max(2), (height.ceil() as u8).max(3)];
            let source_position = e.position;
            if !self.realm_names().contains(&a.target) {
                if !self.realm_jobs.iter().any(|(n, _)| n == &a.target)
                    && self.load_realm(&a.target).is_err()
                {
                    continue;
                }
                self.entity_portal_attempts.insert(key, a);
                continue;
            }
            self.activate_realm(&a.target);
            if self.realm_errors.contains_key(&a.target)
                || self.admin.unload_pending.contains(&a.target)
                || self.config.world.portal_target.as_deref() != Some(&a.source)
                || self.config.world.dimension == self.realm_dimension(&a.source)
            {
                continue;
            }
            if !a.sent {
                if !self.portal_search_capacity() {
                    self.entity_portal_attempts.insert(key, a);
                    continue;
                }
                if !self.world.dirty().is_empty() {
                    self.save_dirty();
                }
                a.sent = self
                    .workers
                    .world
                    .try_send(WorldRequest::EntityPortalSearch {
                        id: key.1,
                        token: a.token,
                        at: a.at,
                        size,
                    })
                    .is_ok();
            }
            let Some(landing) = a.landing else {
                self.entity_portal_attempts.insert(key, a);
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
                self.entity_portal_attempts.insert(key, a);
                continue;
            }
            if !landing.create && !self.portal_frame_live(landing.frame) {
                a.sent = false;
                a.landing = None;
                a.token = random::next();
                self.entity_portal_attempts.insert(key, a);
                continue;
            }
            if landing.create && !self.portal_commit(None, landing.blocks(), None) {
                continue;
            }
            let target = landing.position();
            if !self.entity_free([target.x, target.y, target.z], width, height) {
                continue;
            }
            let target_world = self.active_world_handle();
            let target_dimension = self.config.world.dimension.network_id();
            self.activate_realm(&a.source);
            let proposal = GameplayEvent::Native {
                world: self.active_world_handle(),
                event: aetheris_plugin_api::native::NativeEvent::DimensionTravel {
                    player: None,
                    entity: key.1,
                    target: target_world,
                    dimensions: [self.config.world.dimension.network_id(), target_dimension],
                    positions: [source_position, [target.x, target.y, target.z]],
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
                self.dynamics
                    .entities
                    .get_mut(&key.1)
                    .unwrap()
                    .portal_cooldown = 100;
                self.dynamics.dirty = true;
                continue;
            }
            self.portal_job = Some(TransitJob {
                respawn: false,
                entity: Some((key.1, 0)),
                id: ConnectionId(0),
                source: a.source,
                destination: a.target,
                target,
                survival: false,
                rotation: [0.0; 3],
                impulse: [f32::from(landing.frame.axis), 0.0, 0.0],
                runner: None,
                source_state: None,
                destination_state: None,
            });
            break;
        }
    }
    pub(super) fn start_entity_portal_transit(
        &mut self,
        mut job: TransitJob,
    ) -> Result<(), GameError> {
        let (old_id, _) = job.entity.unwrap();
        let Some(mut e) = self.dynamics.entities.get(&old_id).cloned() else {
            return Ok(());
        };
        let source_docs = self.dynamics.documents.clone();
        let source_dimension = self.config.world.dimension.network_id();
        let (width, height) = self.redstone_entity_dimensions(&e);
        if let Some(frame) = self.portal_contact_frame(e.position, width, height)
            && frame.axis != job.impulse[0] as u8
        {
            e.motion = [-e.motion[2], e.motion[1], e.motion[0]];
        }
        let source_tx = self.workers.world.clone();
        let mut source = self.dynamics.snapshot();
        source.entities.retain(|e| e.id != old_id);
        let link = source
            .legacy
            .entities
            .iter()
            .find(|l| l.id == old_id)
            .cloned();
        source.legacy.entities.retain(|l| l.id != old_id);
        let old_key = format!("entity/{old_id}");
        let record = source
            .legacy
            .nbt_records
            .iter()
            .find(|r| r.key == old_key)
            .cloned();
        source.legacy.nbt_records.retain(|r| r.key != old_key);
        self.activate_realm(&job.destination);
        if self.dynamics.entities.len() >= aetheris_storage::MAX_ENTITIES {
            return Ok(());
        }
        let new_id = self.dynamics.next_id;
        self.dynamics.next_id = new_id
            .checked_add(1)
            .ok_or_else(|| GameError::Service("EIDs esgotados".into()))?;
        e.id = new_id;
        e.position = [job.target.x, job.target.y, job.target.z];
        e.portal_cooldown = 300;
        // Session IDs and source-world mob IDs must never name an unrelated target-world entity.
        e.owner = 0;
        let mut destination = self.dynamics.snapshot();
        if remap_entity_items(
            &mut e,
            &source_docs,
            &mut destination.documents,
            source_dimension,
        )
        .is_err()
        {
            return Ok(());
        }
        destination.entities.push(e);
        if let Some(mut link) = link {
            link.id = new_id;
            destination.legacy.entities.push(link);
        }
        if let Some(mut record) = record {
            record.key = format!("entity/{new_id}");
            destination.legacy.nbt_records.push(record);
        }
        if !source.valid() || !destination.valid() {
            return Ok(());
        }
        job.entity = Some((old_id, new_id));
        job.source_state = Some(source.clone());
        job.destination_state = Some(destination.clone());
        job.runner = Some(
            launch_transit(
                &source_tx,
                &self.workers.world,
                None,
                DurableBatch {
                    simulation: Some(source),
                    ..Default::default()
                },
                DurableBatch {
                    simulation: Some(destination),
                    ..Default::default()
                },
            )
            .map_err(GameError::Service)?,
        );
        self.portal_job = Some(job);
        Ok(())
    }
    pub(super) fn install_portal_state(&mut self, state: SimulationSnapshot) {
        self.dynamics.entities = state.entities.into_iter().map(|e| (e.id, e)).collect();
        self.dynamics.players = state.players.into_iter().map(|p| (p.key, p)).collect();
        self.dynamics.documents = state.documents;
        self.dynamics.legacy = state.legacy;
        self.dynamics.historical_nbt = Arc::new(
            self.dynamics
                .legacy
                .nbt_records
                .iter()
                .map(|r| (r.key.clone(), Arc::from(r.bytes.as_slice())))
                .collect(),
        );
        self.prepare_legacy_plugins();
    }
}
fn remap_entity_items(
    e: &mut aetheris_storage::StoredEntity,
    source: &aetheris_storage::Documents,
    destination: &mut aetheris_storage::Documents,
    dimension: u8,
) -> Result<(), String> {
    let mut items = vec![&mut e.item];
    items.extend(e.armor.iter_mut());
    if let Some(v) = &mut e.vehicle {
        items.extend(v.items.iter_mut());
    }
    if let Some(m) = &mut e.mob
        && let Some(eq) = &mut m.equipment
    {
        items.push(&mut eq.saddle);
        items.push(&mut eq.armor);
        items.extend(eq.chest.iter_mut());
        items.extend(eq.cargo.iter_mut());
    }
    for chunk in items.chunks_mut(36) {
        let mut inv = blank_inventory();
        for (to, from) in inv.slots.iter_mut().zip(chunk.iter()) {
            *to = **from;
        }
        let inv = carry_documents(inv, source, destination, dimension)?;
        for (to, from) in chunk.iter_mut().zip(inv.slots) {
            **to = from;
        }
    }
    Ok(())
}
