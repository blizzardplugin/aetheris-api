//! Entidades autoritativas finitas; snapshots de mundo e jogadores compartilham journal.
use super::*;
use aetheris_plugin_api::InventoryAction;
use aetheris_storage::{MAX_ENTITIES, PlayerExtras, SimulationSnapshot, StoredEntity};
mod animals;
mod mob_effects;
mod mobs;
mod projectiles;
#[cfg(test)]
mod tests;
pub(super) struct Dynamics {
    pub entities: BTreeMap<u64, StoredEntity>,
    pub players: BTreeMap<aetheris_storage::InventoryKey, PlayerExtras>,
    pub dirty: bool,
    pub(super) next_id: u64,
    fall_peaks: BTreeMap<u64, f32>,
    pub(super) time: u32,
    pub(super) weather: aetheris_storage::StoredWeather,
    pub(super) weather_last_tick: Option<u64>,
    pub(super) weather_flash: Option<crate::weather::Flash>,
}
impl Dynamics {
    pub fn load(state: SimulationSnapshot) -> Result<Self, String> {
        if !state.valid()
            || state.players.iter().any(|p| {
                p.station.as_ref().is_some_and(|s| {
                    s.items
                        .iter()
                        .any(|i| !catalog::allowed(inventory::item(*i)))
                })
            })
            || state.entities.iter().any(|e| {
                (e.item.id != 0 && !catalog::allowed(inventory::item(e.item))) || !supported(e.kind)
            })
        {
            return Err("entidades persistentes fora do catálogo/simulador".into());
        }
        let next_id = state
            .entities
            .iter()
            .map(|e| e.id)
            .max()
            .unwrap_or(1 << 63)
            .checked_add(1)
            .ok_or("EIDs esgotados")?;
        Ok(Self {
            entities: state.entities.into_iter().map(|e| (e.id, e)).collect(),
            players: state.players.into_iter().map(|p| (p.key, p)).collect(),
            dirty: false,
            next_id,
            fall_peaks: BTreeMap::new(),
            time: state.time,
            weather: state.weather.unwrap_or(aetheris_storage::StoredWeather {
                kind: 0,
                remaining_ticks: 6000,
            }),
            weather_last_tick: None,
            weather_flash: None,
        })
    }
    pub fn snapshot(&self) -> SimulationSnapshot {
        SimulationSnapshot {
            weather: Some(self.weather),
            time: self.time,
            entities: self.entities.values().cloned().collect(),
            players: self.players.values().cloned().collect(),
        }
    }
}
fn supported(kind: u8) -> bool {
    kind == 0 || mobs::definition(kind).is_some() || matches!(kind, 69 | 80..=82 | 86)
}
fn position(p: [f32; 3]) -> Position {
    Position {
        x: p[0],
        y: p[1],
        z: p[2],
    }
}
fn coordinates(p: Position) -> [f32; 3] {
    [p.x, p.y, p.z]
}
fn distance(a: [f32; 3], b: [f32; 3]) -> f32 {
    a.into_iter()
        .zip(b)
        .map(|(a, b)| (a - b).powi(2))
        .sum::<f32>()
        .sqrt()
}
impl Game {
    pub(crate) fn new_entity(
        &mut self,
        kind: u8,
        at: [f32; 3],
        motion: [f32; 3],
        item: ItemStack,
        owner: u64,
    ) -> Option<u64> {
        if self.dynamics.entities.len() >= MAX_ENTITIES
            || !supported(kind)
            || !catalog::allowed(item)
        {
            return None;
        }
        let id = self.dynamics.next_id;
        let next = id.checked_add(1)?;
        let entity = StoredEntity {
            id,
            kind,
            position: at,
            motion,
            health: mobs::definition(kind).map_or(0, |d| d.health),
            age: 0,
            item: inventory::stored(item),
            owner,
            owner_key: self
                .players
                .get(&ConnectionId(owner))
                .and_then(|p| p.identity.as_ref())
                .map(inventory::key),
            delay: if kind == 0 { 10 } else { 0 },
            hurt_ticks: 0,
            effects: Vec::new(),
            fire_ticks: 0,
            flags: 0,
            animal: None,
        };
        if !entity.valid()
            || !self.world.contains(ChunkPos::from_block(
                at[0].floor() as i32,
                at[2].floor() as i32,
            ))
        {
            return None;
        }
        self.dynamics.next_id = next;
        self.dynamics.entities.insert(id, entity);
        self.dynamics.dirty = true;
        Some(id)
    }
    /// Cria pilha física no mundo carregado; falha deixa o chamador responsável pela pilha.
    pub fn spawn_item(&mut self, item: ItemStack, at: Position) -> Option<u64> {
        self.new_entity(0, coordinates(at), [0.0, 0.1, 0.0], item, 0)
    }
    /// Cria mob suportado em área residente e livre; nenhum download/plugin é necessário.
    pub fn spawn_mob(&mut self, kind: u8, at: Position) -> Option<u64> {
        let def = mobs::definition(kind)?;
        if !self.entity_free(coordinates(at), def.width, def.height) {
            return None;
        }
        self.new_entity(kind, coordinates(at), [0.0; 3], ItemStack::default(), 0)
    }
    /// Lista snapshots imutáveis das entidades para hosts/plugins nativos.
    pub fn entity_snapshots(&self) -> Vec<StoredEntity> {
        self.dynamics.entities.values().cloned().collect()
    }
    pub(super) fn checkpoint_extras(&mut self) {
        for p in self.players.values() {
            let Some(identity) = &p.identity else {
                continue;
            };
            if !matches!(p.phase, Phase::Streaming | Phase::Spawned) {
                continue;
            }
            let key = inventory::key(identity);
            if !self.dynamics.players.contains_key(&key) && self.dynamics.players.len() >= 8192 {
                continue;
            }
            let state = PlayerExtras {
                key,
                effects: p.effects.clone(),
                experience: p.experience,
                absorption: p.absorption,
                fire_ticks: p.fire_ticks,
                station: p.station.clone(),
            };
            if self.dynamics.players.get(&key) != Some(&state) {
                self.dynamics.players.insert(key, state);
                self.dynamics.dirty = true;
            }
        }
    }
    fn entity_free(&mut self, at: [f32; 3], width: f32, height: f32) -> bool {
        if at.iter().any(|v| !v.is_finite()) || at[1] < 0.0 || at[1] + height > 128.0 {
            return false;
        }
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
            for z in lo[2].floor() as i32..=hi[2].floor() as i32 {
                for y in lo[1].floor() as i32..=hi[1].floor() as i32 {
                    let Ok(block) = self.world.block(x, y as u8, z) else {
                        return false;
                    };
                    if aetheris_world::blocks::collides(
                        block,
                        [lo[0] - x as f32, lo[1] - y as f32, lo[2] - z as f32],
                        [hi[0] - x as f32, hi[1] - y as f32, hi[2] - z as f32],
                    ) {
                        return false;
                    }
                }
            }
        }
        true
    }
    fn integrate_entity(&mut self, e: &mut StoredEntity, width: f32, height: f32) -> bool {
        e.motion[1] = (e.motion[1] - 0.04).max(-1.5);
        let mut grounded = false;
        for axis in [1, 0, 2] {
            let steps = (e.motion[axis].abs() / 0.1).ceil().max(1.0) as usize;
            for _ in 0..steps {
                let mut next = e.position;
                next[axis] += e.motion[axis] / steps as f32;
                if self.entity_free(next, width, height) {
                    e.position = next;
                } else {
                    if axis == 1 && e.motion[1] < 0.0 {
                        grounded = true;
                    }
                    e.motion[axis] = 0.0;
                    break;
                }
            }
        }
        e.motion[0] *= if grounded { 0.6 } else { 0.98 };
        e.motion[1] *= 0.98;
        e.motion[2] *= if grounded { 0.6 } else { 0.98 };
        grounded
    }
    fn sync_entities(&mut self) {
        let clients: Vec<_> = self
            .players
            .iter()
            .filter(|(_, p)| p.phase == Phase::Spawned)
            .map(|(id, _)| *id)
            .collect();
        for id in clients {
            let wanted: BTreeSet<_> = self
                .dynamics
                .entities
                .iter()
                .filter(|(_, e)| {
                    self.players[&id].sent.contains(&ChunkPos::from_block(
                        e.position[0].floor() as i32,
                        e.position[2].floor() as i32,
                    ))
                })
                .map(|(id, _)| *id)
                .collect();
            let old = self.players[&id].seen_entities.clone();
            for entity in old.difference(&wanted) {
                if !self.send_checked(id, game::remove_entity(*entity)) {
                    self.pending_kicks.insert(id);
                }
            }
            for entity in wanted.difference(&old) {
                let e = &self.dynamics.entities[entity];
                let packet = if e.kind == 0 {
                    game::add_item_entity(
                        e.id,
                        inventory::item(e.item),
                        position(e.position),
                        e.motion,
                    )
                } else {
                    game::add_entity(e.id, e.kind, position(e.position), e.motion)
                };
                if !self.send_checked(id, packet) {
                    self.pending_kicks.insert(id);
                }
                if let Some(packet) = animals::metadata(&self.dynamics.entities[entity])
                    && !self.send_checked(id, packet)
                {
                    self.pending_kicks.insert(id);
                }
            }
            self.players
                .get_mut(&id)
                .expect("jogador residente")
                .seen_entities = wanted;
        }
    }
    fn entity_packet(&mut self, entity: u64, packet: Vec<u8>) {
        let clients: Vec<_> = self
            .players
            .iter()
            .filter(|(_, p)| p.seen_entities.contains(&entity))
            .map(|(id, _)| *id)
            .collect();
        for id in clients {
            if !self.send_checked(id, packet.clone()) {
                self.pending_kicks.insert(id);
            }
        }
    }
    pub(crate) fn remove_world_entity(&mut self, id: u64) {
        self.dynamics.entities.remove(&id);
        self.dynamics.dirty = true;
        self.entity_packet(id, game::remove_entity(id));
        for p in self.players.values_mut() {
            p.seen_entities.remove(&id);
        }
    }
    fn pickup_entity(&mut self, id: u64) {
        let Some(e) = self.dynamics.entities.get(&id).cloned() else {
            return;
        };
        if !matches!(e.kind, 0 | 69) || e.delay > 0 {
            return;
        }
        let players: Vec<_> = self
            .players
            .iter()
            .filter(|(_, p)| {
                p.phase == Phase::Spawned
                    && p.vitals.health > 0
                    && distance(coordinates(p.position), e.position) <= 1.5
            })
            .map(|(id, _)| *id)
            .collect();
        for player in players {
            if e.kind == 69 {
                let p = self.players.get_mut(&player).expect("jogador existe");
                p.experience = (p.experience + u32::from(e.health.max(1))).min(1_000_000);
                self.entity_packet(id, game::take_item(id, player.0));
                self.remove_world_entity(id);
                self.checkpoint_extras();
                self.sync_experience(player);
                return;
            }
            let mut next = self.players[&player].inventory;
            if !containers::insert(&mut next, inventory::item(e.item)) {
                continue;
            }
            if !self.authorize_inventory(
                player,
                InventoryAction::Pickup,
                &transactions::differences(&self.players[&player].inventory, &next),
            ) {
                continue;
            }
            self.players
                .get_mut(&player)
                .expect("jogador existe")
                .inventory = next;
            self.checkpoint_inventory(player);
            self.entity_packet(id, game::take_item(id, player.0));
            self.remove_world_entity(id);
            self.resync_inventory(player);
            return;
        }
    }
    pub(super) fn drop_held_item(&mut self, id: ConnectionId, requested: ItemStack) {
        let p = &self.players[&id];
        let held = p.held_item();
        if requested.identity() != held.identity()
            || requested.count == 0
            || requested.count > held.count
            || self.dynamics.entities.len() >= MAX_ENTITIES
        {
            self.resync_inventory(id);
            return;
        }
        let Some(slot) = p.hotbar[p.selected] else {
            return;
        };
        let mut next = p.inventory;
        next[slot as usize].count -= requested.count;
        if next[slot as usize].count == 0 {
            next[slot as usize] = ItemStack::default();
        }
        let at = [p.position.x, p.position.y + 0.8, p.position.z];
        let yaw = p.rotation[0].to_radians();
        let motion = [-yaw.sin() * 0.2, 0.2, yaw.cos() * 0.2];
        if !self.authorize_inventory(
            id,
            InventoryAction::Drop,
            &transactions::differences(&self.players[&id].inventory, &next),
        ) {
            self.resync_inventory(id);
            return;
        }
        if let Some(entity) = self.new_entity(0, at, motion, requested, id.0) {
            self.dynamics
                .entities
                .get_mut(&entity)
                .expect("novo item")
                .delay = 40;
            self.players.get_mut(&id).expect("jogador existe").inventory = next;
            self.checkpoint_inventory(id);
        }
        self.resync_inventory(id);
    }
    pub(crate) fn drop_death_inventory(&mut self, id: ConnectionId) {
        if self.config.gameplay.keep_inventory {
            return;
        }
        let p = &self.players[&id];
        let drops: Vec<_> = p
            .inventory
            .iter()
            .chain(&p.armor)
            .copied()
            .filter(|i| i.id != 0)
            .collect();
        if self.dynamics.entities.len() + drops.len() + 1 > MAX_ENTITIES {
            return;
        }
        let empty = [ItemStack::default(); 36];
        let changes = transactions::differences(&p.inventory, &empty);
        if changes
            .chunks(16)
            .any(|batch| !self.authorize_inventory(id, InventoryAction::Drop, batch))
        {
            return;
        }
        let mut remaining: Vec<_> = self.players[&id]
            .armor
            .iter()
            .enumerate()
            .filter(|(_, i)| i.id != 0)
            .map(|(slot, i)| aetheris_plugin_api::InventoryChange {
                area: aetheris_plugin_api::InventoryArea::Armor,
                slot: slot as u8,
                before: transactions::item(*i),
                after: Default::default(),
            })
            .collect();
        if !self.authorize_inventory(id, InventoryAction::Drop, &remaining) {
            return;
        }
        remaining.clear();
        let p = self.players.get_mut(&id).expect("jogador existe");
        let at = p.position;
        let xp = p.experience.min(100);
        p.inventory = empty;
        p.armor = [ItemStack::default(); 4];
        p.experience = 0;
        for item in drops {
            let _ = self.spawn_item(item, at);
        }
        if xp > 0
            && let Some(orb) = self.new_entity(
                69,
                coordinates(at),
                [0.0, 0.1, 0.0],
                ItemStack::default(),
                0,
            )
        {
            self.dynamics
                .entities
                .get_mut(&orb)
                .expect("orb criado")
                .health = xp as u8;
        }
        self.checkpoint_inventory(id);
        self.checkpoint_extras();
        self.resync_inventory(id);
    }
    pub(super) fn tick_entities(&mut self) {
        if self.config.gameplay.daylight_cycle
            && self.players.values().any(|p| p.phase == Phase::Spawned)
        {
            self.dynamics.time = (self.dynamics.time + 1) % 24000;
            self.dynamics.dirty = true;
            if self.tick.is_multiple_of(200) {
                self.broadcast(game::world_time(
                    self.dynamics.time,
                    self.config.gameplay.daylight_cycle,
                ));
            }
        }
        self.sync_entities();
        self.dynamics
            .fall_peaks
            .retain(|id, _| self.dynamics.entities.contains_key(id));
        let ids: Vec<_> = self.dynamics.entities.keys().copied().collect();
        for id in ids {
            let Some(mut e) = self.dynamics.entities.get(&id).cloned() else {
                continue;
            };
            if !self.world.contains(ChunkPos::from_block(
                e.position[0].floor() as i32,
                e.position[2].floor() as i32,
            )) {
                continue;
            }
            let before = e.clone();
            e.age = e.age.saturating_add(1).min(100_000_000);
            e.delay = e.delay.saturating_sub(1);
            e.hurt_ticks = e.hurt_ticks.saturating_sub(1);
            if matches!(e.kind, 0 | 69) {
                self.integrate_entity(&mut e, 0.25, 0.25);
                if e.age >= 6000 || e.position[1] < 0.0 {
                    self.remove_world_entity(id);
                    continue;
                }
            } else if mobs::definition(e.kind).is_some() {
                if self.world_difficulty() == 0
                    && mobs::definition(e.kind).is_some_and(|d| d.hostile)
                {
                    self.remove_world_entity(id);
                    continue;
                }
                self.mob_effect_tick(&mut e);
                if e.health > 0 {
                    self.step_mob(&mut e);
                    let def = mobs::definition(e.kind).expect("mob validado");
                    if !def.flying {
                        let peak = self
                            .dynamics
                            .fall_peaks
                            .entry(id)
                            .or_insert(before.position[1]);
                        *peak = (*peak).max(before.position[1]).max(e.position[1]);
                        if e.motion[1] == 0.0 && before.motion[1] < 0.0 {
                            let distance = (*peak - e.position[1]).max(0.0);
                            *peak = e.position[1];
                            let (width, height) =
                                animals::dimensions(&e).unwrap_or((def.width, def.height));
                            if self.config.gameplay.agriculture_mob_trampling
                                && width * width * height > 0.512
                            {
                                let at = [
                                    e.position[0].floor() as i32,
                                    (e.position[1] - 0.01).floor() as i32,
                                    e.position[2].floor() as i32,
                                ];
                                if self.trample_entity_farmland(at, distance) {
                                    e.position[1] = (at[1] + 1) as f32;
                                }
                            }
                        }
                    }
                }
            } else if !self.step_projectile(&mut e) {
                self.remove_world_entity(id);
                continue;
            }
            if e.health == 0 && mobs::definition(e.kind).is_some() {
                self.kill_mob(e);
                continue;
            }
            if e != before {
                self.dynamics.entities.insert(id, e.clone());
                self.dynamics.dirty = true;
            }
            if e.position != before.position {
                self.entity_packet(id, game::move_entity(id, position(e.position), 0.0));
            }
            self.pickup_entity(id);
        }
        self.merge_items();
        self.natural_spawning();
        self.sync_entities();
    }
    fn merge_items(&mut self) {
        if !self.tick.is_multiple_of(20) {
            return;
        }
        let ids: Vec<_> = self
            .dynamics
            .entities
            .values()
            .filter(|e| e.kind == 0 && e.delay == 0)
            .map(|e| e.id)
            .collect();
        // Local bucket lookup keeps merging bounded even at the entity cap.
        type Bucket = (i32, i32, i32, u16, u16, [u8; 25], [u8; 32]);
        let mut buckets: BTreeMap<Bucket, u64> = BTreeMap::new();
        for id in ids {
            let Some(e) = self.dynamics.entities.get(&id).cloned() else {
                continue;
            };
            let cell = (
                e.position[0].floor() as i32,
                e.position[1].floor() as i32,
                e.position[2].floor() as i32,
                e.item.id,
                e.item.data,
                e.item.enchantments,
                e.item.name,
            );
            if let Some(other) = buckets.get(&cell).copied() {
                let a = &self.dynamics.entities[&other];
                if distance(a.position, e.position) < 0.5
                    && u16::from(a.item.count) + u16::from(e.item.count)
                        <= u16::from(catalog::max_stack(e.item.id))
                {
                    self.dynamics
                        .entities
                        .get_mut(&other)
                        .expect("pilha residente")
                        .item
                        .count += e.item.count;
                    self.remove_world_entity(id);
                    // Re-add changed stack on next interest update.
                    self.entity_packet(other, game::remove_entity(other));
                    for p in self.players.values_mut() {
                        p.seen_entities.remove(&other);
                    }
                    self.dynamics.dirty = true;
                    continue;
                }
            }
            buckets.insert(cell, id);
        }
    }
}
