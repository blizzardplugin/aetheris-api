//! Entidades autoritativas finitas; snapshots de mundo e jogadores compartilham journal.
use super::*;
use aetheris_plugin_api::InventoryAction;
use aetheris_storage::{MAX_ENTITIES, PlayerExtras, SimulationSnapshot, StoredEntity};
mod animals;
mod bats;
mod curing;
mod doors;
#[cfg(test)]
mod ecology_tests;
mod enderman;
mod fishing;
mod villages;
pub(crate) fn is_baby(e: &StoredEntity) -> bool {
    animals::baby(e)
}
pub(super) mod creatures;
mod mob_effects;
#[cfg(test)]
mod mobility_tests;
mod mobs;
mod navigation;
mod projectiles;
mod ranged;
mod relations;
mod riding;
mod species;
#[cfg(test)]
mod tests;
pub(super) struct Dynamics {
    fishing_targets: BTreeMap<u64, fishing::FishingTarget>,
    pub historical_nbt: aetheris_plugin_wasm::LegacyData,
    pub plugin_data: aetheris_plugin_wasm::LegacyData,
    pub legacy: aetheris_storage::LegacyState,
    pub legacy_tick: Option<u64>,
    pub legacy_spawner_cursor: usize,
    pub spawner_clocks: BTreeMap<[i32; 3], u64>,
    pub npc_command_tick: u64,
    pub npc_command_budget: usize,
    pub npc_cooldowns: BTreeMap<ConnectionId, u64>,
    pub signs: Vec<aetheris_storage::StoredSign>,
    pub scheduled_ticks: Vec<aetheris_storage::ScheduledBlockTick>,
    pub historical_tick: Option<u64>,
    pub documents: aetheris_storage::Documents,
    pub map_requests: BTreeMap<ConnectionId, VecDeque<(u64, u8)>>,
    pub map_cooldowns: BTreeMap<(ConnectionId, u64), u64>,
    pub map_turn: usize,
    pub map_send_cursor: Option<ConnectionId>,
    pub block_updates: Vec<[i32; 3]>,
    pub mob_doors: Vec<aetheris_storage::MobDoorClose>,
    pub(super) village_houses: BTreeMap<[i32; 3], [i32; 3]>,
    pub(super) relation_tick: Option<u64>,
    pub(super) relation_cursor: u64,
    pub(super) relation_due: BTreeSet<u64>,
    pub(super) ecology_tick: Option<u64>,
    pub(super) ecology_budget: usize,
    pub(super) ecology_after: u64,
    pub(super) ecology_floor: u64,
    pub circuit_frame: Option<u64>,
    pub circuit_advanced: BTreeSet<[i32; 3]>,
    pub circuit_started: BTreeSet<[i32; 3]>,
    pub fluid_random: Option<u64>,
    pub entities: BTreeMap<u64, StoredEntity>,
    pub pistons: Vec<aetheris_storage::StoredPistonMotion>,
    pub fluid_ticks: Vec<aetheris_storage::StoredFluidTick>,
    pub circuits: BTreeMap<[i32; 3], aetheris_storage::StoredCircuit>,
    pub players: BTreeMap<aetheris_storage::InventoryKey, PlayerExtras>,
    pub dirty: bool,
    pub(super) next_id: u64,
    fall_peaks: BTreeMap<u64, f32>,
    /// Ameaças recentes em runtime; UUID/domínio impede reutilizar conexão como dono.
    pub(super) mob_threats: BTreeMap<aetheris_storage::InventoryKey, (u64, u64)>,
    rides: BTreeMap<ConnectionId, riding::Ride>,
    paths: BTreeMap<u64, navigation::Path>,
    navigation_tick: u64,
    navigation_budget: usize,
    pub(super) time: u32,
    pub(super) weather: aetheris_storage::StoredWeather,
    pub(super) weather_last_tick: Option<u64>,
    pub(super) weather_flash: Option<crate::weather::Flash>,
    pub(super) mechanism_tick: u64,
    pub(super) piston_actions: u8,
    pub(super) piston_last_tick: Option<u64>,
    pub(super) blast_actions: u8,
}
impl Dynamics {
    pub fn load(state: SimulationSnapshot) -> Result<Self, String> {
        if !state.valid()
            || state
                .legacy
                .npcs
                .iter()
                .flat_map(|n| n.equipment.iter().chain(&n.inventory))
                .any(|i| !catalog::allowed(inventory::item(*i)))
            || state.players.iter().any(|p| {
                p.station.as_ref().is_some_and(|s| {
                    s.items
                        .iter()
                        .any(|i| !catalog::allowed(inventory::item(*i)))
                })
            })
            || state.entities.iter().any(|e| {
                (e.item.id != 0 && !catalog::allowed(inventory::item(e.item)))
                    || e.armor
                        .iter()
                        .any(|i| !catalog::allowed(inventory::item(*i)))
                    || e.vehicle.as_ref().is_some_and(|v| {
                        v.items
                            .iter()
                            .any(|i| !catalog::allowed(inventory::item(*i)))
                    })
                    || !supported(e.kind)
                    || e.mob
                        .as_ref()
                        .and_then(|m| m.equipment.as_ref())
                        .is_some_and(|eq| {
                            eq.items()
                                .into_iter()
                                .any(|i| !catalog::allowed(inventory::item(i)))
                        })
            })
        {
            return Err("entidades persistentes fora do catálogo/simulador".into());
        }
        let next_id = state
            .entities
            .iter()
            .map(|e| e.id)
            .chain(state.legacy.npcs.iter().map(|n| n.id))
            .max()
            .unwrap_or(1 << 63)
            .checked_add(1)
            .ok_or("EIDs esgotados")?;
        let mut state = state;
        for e in &mut state.entities {
            if e.kind == 0 && e.health == 0 {
                e.health = 5;
            }
            if e.vehicle.is_none() {
                e.vehicle = aetheris_storage::VehicleState::new(e.kind);
            }
        }
        Ok(Self {
            fishing_targets: BTreeMap::new(),
            historical_nbt: crate::legacy::indexed_nbt(&state),
            plugin_data: std::sync::Arc::new(
                state
                    .legacy
                    .plugins
                    .iter()
                    .map(|f| (f.path.clone(), std::sync::Arc::from(f.bytes.as_slice())))
                    .collect(),
            ),
            legacy: state.legacy,
            legacy_tick: None,
            npc_cooldowns: BTreeMap::new(),
            npc_command_tick: u64::MAX,
            npc_command_budget: 32,
            legacy_spawner_cursor: 0,
            spawner_clocks: BTreeMap::new(),
            signs: state.signs,
            scheduled_ticks: state.scheduled_ticks,
            historical_tick: None,
            documents: state.documents,
            map_requests: BTreeMap::new(),
            map_cooldowns: BTreeMap::new(),
            map_turn: 0,
            map_send_cursor: None,
            block_updates: state.block_updates,
            mob_doors: state.mob_doors,
            village_houses: BTreeMap::new(),
            relation_tick: None,
            relation_cursor: 0,
            relation_due: BTreeSet::new(),
            ecology_tick: None,
            ecology_budget: 0,
            ecology_after: 0,
            ecology_floor: 0,
            circuit_frame: None,
            circuit_advanced: BTreeSet::new(),
            circuit_started: BTreeSet::new(),
            fluid_random: state.fluid_random,
            pistons: state.pistons,
            fluid_ticks: state.fluid_ticks,
            circuits: state
                .circuits
                .into_iter()
                .map(|c| (c.position, c))
                .collect(),
            entities: state.entities.into_iter().map(|e| (e.id, e)).collect(),
            players: state.players.into_iter().map(|p| (p.key, p)).collect(),
            dirty: false,
            next_id,
            fall_peaks: BTreeMap::new(),
            mob_threats: BTreeMap::new(),
            rides: BTreeMap::new(),
            paths: BTreeMap::new(),
            navigation_tick: 0,
            navigation_budget: 0,
            time: state.time,
            weather: state.weather.unwrap_or(aetheris_storage::StoredWeather {
                kind: 0,
                remaining_ticks: 6000,
            }),
            weather_last_tick: None,
            weather_flash: None,
            mechanism_tick: u64::MAX,
            piston_actions: 0,
            piston_last_tick: None,
            blast_actions: 0,
        })
    }
    pub fn snapshot(&self) -> SimulationSnapshot {
        SimulationSnapshot {
            legacy: self.legacy.clone(),
            signs: self.signs.clone(),
            scheduled_ticks: self.scheduled_ticks.clone(),
            mob_doors: self.mob_doors.clone(),
            documents: self.documents.clone(),
            block_updates: self.block_updates.clone(),
            fluid_random: self.fluid_random,
            pistons: self.pistons.clone(),
            fluid_ticks: self.fluid_ticks.clone(),
            circuits: self.circuits.values().cloned().collect(),
            weather: Some(self.weather),
            time: self.time,
            entities: self.entities.values().cloned().collect(),
            players: self.players.values().cloned().collect(),
        }
    }
}
fn supported(kind: u8) -> bool {
    kind == 0
        || mobs::definition(kind).is_some()
        || matches!(kind, 65 | 66 | 68 | 69 | 77 | 80..=82 | 84 | 85 | 86 | 90 | 94 | 96..=98)
}
/// Todas as famílias de projétil compartilham a mesma cota, inclusive automação.
pub(crate) fn projectile_kind(kind: u8) -> bool {
    matches!(kind, 68 | 80..=82 | 85 | 86 | 94)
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
            || !self.dynamics.documents.contains(item.properties)
            || (projectile_kind(kind)
                && self
                    .dynamics
                    .entities
                    .values()
                    .filter(|e| projectile_kind(e.kind))
                    .count()
                    >= 64)
        {
            return None;
        }
        let id = self.dynamics.next_id;
        let next = id.checked_add(1)?;
        let entity = StoredEntity {
            health_debt: 0,
            id,
            kind,
            position: at,
            motion,
            health: mobs::definition(kind).map_or(
                if kind == 0 {
                    5
                } else {
                    u8::from(matches!(kind, 85 | 94))
                },
                |d| d.health,
            ),
            age: 0,
            item: inventory::stored(item),
            experience: None,
            owner,
            portal_cooldown: 0,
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
            armor: Default::default(),
            vehicle: aetheris_storage::VehicleState::new(kind),
            mob: None,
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
                enchanting_seed: p.enchanting_seed,
                absorption: p.absorption,
                absorption_debt: p.absorption_debt,
                fire_ticks: p.fire_ticks,
                station: p.station.clone(),
            };
            if self.dynamics.players.get(&key) != Some(&state) {
                self.dynamics.players.insert(key, state);
                self.dynamics.dirty = true;
            }
        }
    }
    pub(super) fn entity_free(&mut self, at: [f32; 3], width: f32, height: f32) -> bool {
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
                    if self.world.collides_at([x, y, z], lo, hi) != Some(false) {
                        return false;
                    }
                }
            }
        }
        true
    }
    pub(super) fn integrate_entity(
        &mut self,
        e: &mut StoredEntity,
        width: f32,
        height: f32,
    ) -> bool {
        let medium = self.world.medium_contact(e.position, width, height);
        let flying = matches!(e.kind, 19 | 41 | 43);
        let gravity = if flying {
            0.0
        } else if e.kind == 10 && e.motion[1] < 0.0 {
            0.02
        } else if e.kind == 0 {
            0.04
        } else if medium.water || medium.lava {
            0.02
        } else {
            0.08
        };
        e.motion[1] = (e.motion[1] - gravity).max(if e.kind == 10 { -0.125 } else { -1.5 });
        let impact = e.motion[1];
        if self
            .world
            .resident_block(e.position.map(|v| v.floor() as i32))
            .is_some_and(|b| b.id == 30)
        {
            e.motion[0] *= 0.25;
            e.motion[1] *= 0.05;
            e.motion[2] *= 0.25;
        }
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
        let below = self.world.resident_block([
            e.position[0].floor() as i32,
            (e.position[1] - 0.01).floor() as i32,
            e.position[2].floor() as i32,
        ]);
        let drag = if medium.water {
            0.8
        } else if medium.lava {
            0.5
        } else if e.kind == 0 {
            0.98
        } else {
            0.91
        };
        let friction = if grounded && below.is_some_and(|b| matches!(b.id, 79 | 174)) {
            0.98
        } else if grounded && below.is_some_and(|b| b.id == 165) {
            0.8
        } else if grounded {
            0.6
        } else {
            1.0
        };
        e.motion[0] *= drag * friction;
        e.motion[2] *= drag * friction;
        e.motion[1] *= if medium.water || medium.lava {
            drag
        } else {
            0.98
        };
        if grounded && below.is_some_and(|b| b.id == 88) {
            e.motion[0] *= 0.4;
            e.motion[2] *= 0.4;
        }
        if grounded && impact < -0.1 && below.is_some_and(|b| b.id == 165) {
            e.motion[1] = -impact * if e.kind == 0 { 0.8 } else { 1.0 };
        }
        grounded
    }
    pub(crate) fn sync_plugin_entities(&mut self) {
        self.sync_entities();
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
                .chain(
                    self.dynamics
                        .legacy
                        .npcs
                        .iter()
                        .filter(|n| {
                            self.players[&id].sent.contains(&ChunkPos::from_block(
                                n.position[0].floor() as i32,
                                n.position[2].floor() as i32,
                            ))
                        })
                        .map(|n| n.id),
                )
                .collect();
            let old = self.players[&id].seen_entities.clone();
            for entity in old.difference(&wanted) {
                if !self.send_checked(id, game::remove_entity(*entity)) {
                    self.pending_kicks.insert(id);
                }
            }
            for entity in wanted.difference(&old) {
                if let Some(npc) = self
                    .dynamics
                    .legacy
                    .npcs
                    .iter()
                    .find(|n| n.id == *entity)
                    .cloned()
                {
                    self.spawn_legacy_npc(id, &npc);
                    continue;
                }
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
                if self.dynamics.entities[entity].kind == 66 {
                    let falling = &self.dynamics.entities[entity];
                    let mut metadata = vec![0x22];
                    metadata.extend(entity.to_be_bytes());
                    metadata.push(0x54);
                    metadata.extend(
                        (i32::from(falling.item.id) | (i32::from(falling.item.data) << 8))
                            .to_le_bytes(),
                    );
                    metadata.push(0x7f);
                    self.send_checked(id, metadata);
                }
                if self.dynamics.entities[entity].kind == 77 {
                    self.send_checked(
                        id,
                        game::projectile_owner(*entity, self.dynamics.entities[entity].owner),
                    );
                }
                let armor = self.dynamics.entities[entity].armor.map(inventory::item);
                if armor.iter().any(|i| i.id != 0)
                    && !self.send_checked(id, game::armor_equipment(*entity, &armor))
                {
                    self.pending_kicks.insert(id);
                }
                if self.dynamics.entities[entity].kind == 90 {
                    self.send_checked(
                        id,
                        game::boat_wood(*entity, self.dynamics.entities[entity].item.data as u8),
                    );
                }
                if let Some(packet) = creatures::metadata(&self.dynamics.entities[entity])
                    && !self.send_checked(id, packet)
                {
                    self.pending_kicks.insert(id);
                }
                if let Some(packet) = animals::metadata(&self.dynamics.entities[entity])
                    && !self.send_checked(id, packet)
                {
                    self.pending_kicks.insert(id);
                }
                // Conversion and reconnect create a fresh client entity. Restore
                // its effects after AddEntity as well as its equipment/metadata.
                for effect in self.dynamics.entities[entity].effects.clone() {
                    self.send_checked(
                        id,
                        game::mob_effect(*entity, 1, effect.id, effect.amplifier, effect.ticks),
                    );
                }
            }
            // Links must follow all AddEntity packets, including a restored mob passenger.
            if old != wanted {
                self.sync_imported_links(id, &wanted);
                for entity in &wanted {
                    self.sync_vehicle_links(id, *entity);
                }
            }
            for entity in wanted.difference(&old) {
                let Some(e) = self.dynamics.entities.get(entity).cloned() else {
                    continue;
                };
                self.sync_legacy_entity(id, *entity);
                self.sync_equine_equipment_for(id, &e);
                self.sync_ride_for(id, *entity);
            }
            self.players
                .get_mut(&id)
                .expect("jogador residente")
                .seen_entities = wanted;
        }
    }
    pub(super) fn entity_packet(&mut self, entity: u64, packet: Vec<u8>) {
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
    pub(crate) fn plugin_teleport_entity(
        &mut self,
        e: &mut StoredEntity,
        pos: [f32; 3],
    ) -> Result<(), String> {
        let (width, height) = self.redstone_entity_dimensions(e);
        if pos[0].abs() > 29_999_999.
            || pos[2].abs() > 29_999_999.
            || !self.entity_free(pos, width, height)
        {
            return Err("destino de entidade inseguro".into());
        }
        self.detach_imported_links(e.id);
        self.detach_vehicle(e.id);
        self.unseat_entity(e.id);
        self.dynamics.paths.remove(&e.id);
        e.vehicle = self
            .dynamics
            .entities
            .get(&e.id)
            .and_then(|e| e.vehicle.clone());
        e.position = pos;
        e.motion = [0.; 3];
        self.entity_packet(
            e.id,
            game::move_entity(
                e.id,
                Position {
                    x: pos[0],
                    y: pos[1],
                    z: pos[2],
                },
                0.,
            ),
        );
        Ok(())
    }
    pub(crate) fn remove_world_entity(&mut self, id: u64) {
        self.dynamics.fishing_targets.remove(&id);
        self.detach_imported_links(id);
        self.detach_vehicle(id);
        let carriers: Vec<_> = self
            .dynamics
            .entities
            .values()
            .filter(|e| e.vehicle.as_ref().is_some_and(|v| v.passenger == Some(id)))
            .map(|e| e.id)
            .collect();
        for carrier in carriers {
            self.dynamics
                .entities
                .get_mut(&carrier)
                .unwrap()
                .vehicle
                .as_mut()
                .unwrap()
                .passenger = None;
            self.entity_packet(carrier, game::entity_link(carrier, id, 0));
        }
        self.close_equine_viewers(id);
        self.unseat_entity(id);
        self.dynamics.paths.remove(&id);
        self.dynamics.entities.remove(&id);
        self.dynamics.legacy.entities.retain(|state| state.id != id);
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
        if !(matches!(e.kind, 0 | 69) || (e.kind == 80 && e.flags & 3 == 2)) || e.delay > 0 {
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
                p.experience = p
                    .experience
                    .saturating_add(e.experience.unwrap_or(u32::from(e.health.max(1))))
                    .min(1_000_000);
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
        self.cleanup_rides();
        self.tick_mob_doors();
        self.discover_village_houses();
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
            .mob_threats
            .retain(|_, (_, tick)| self.tick.saturating_sub(*tick) <= 200);
        self.dynamics
            .fall_peaks
            .retain(|id, _| self.dynamics.entities.contains_key(id));
        let mut mounted: BTreeSet<_> = self
            .dynamics
            .entities
            .values()
            .filter_map(|e| e.vehicle.as_ref().and_then(|v| v.passenger))
            .collect();
        mounted.extend(
            self.dynamics
                .legacy
                .entities
                .iter()
                .filter(|state| state.riding.is_some())
                .map(|state| state.id),
        );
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
                if e.age >= 6000
                    || e.position[1] < 0.0
                    || (e.kind == 0 && !self.item_environment(&mut e))
                {
                    self.remove_world_entity(id);
                    continue;
                }
            } else if e.kind == 66 {
                if !self.step_legacy_falling(&mut e) {
                    self.remove_world_entity(id);
                    continue;
                }
            } else if matches!(e.kind, 65 | 84 | 90 | 96..=98) {
                if !self.rs_step_mechanism_entity(&mut e) {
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
                self.tick_zombie_cure(&mut e);
                if e.health > 0 && !mounted.contains(&e.id) {
                    let before_counter = self
                        .dynamics
                        .entities
                        .get(&id)
                        .map_or(e.precise_health(), |v| v.precise_health());
                    self.step_mob(&mut e);
                    let after_counter = self
                        .dynamics
                        .entities
                        .get(&id)
                        .map_or(before_counter, |v| v.precise_health());
                    e.set_health(
                        (e.precise_health() - (before_counter - after_counter).max(0.0)).max(0.0),
                    );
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
            } else if e.kind == 77 {
                if !self.step_fishing(&mut e) {
                    self.remove_world_entity(id);
                    continue;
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
            if let Some(passenger) = e.vehicle.as_ref().and_then(|v| v.passenger) {
                mounted.insert(passenger);
            }
            if e.vehicle.is_some() {
                self.sync_vehicle_occupants(&e);
            }
            if e.vehicle.as_ref().map(|v| &v.items) != before.vehicle.as_ref().map(|v| &v.items) {
                self.notify_vehicle(id);
            }
            if e.position != before.position {
                let yaw = self
                    .dynamics
                    .rides
                    .iter()
                    .find(|(_, r)| r.entity == id)
                    .and_then(|(rider, _)| self.players.get(rider))
                    .map_or_else(
                        || (-e.motion[0]).atan2(e.motion[2]).to_degrees(),
                        |p| p.rotation[0],
                    );
                self.entity_packet(
                    id,
                    game::move_entity(
                        id,
                        position(e.position),
                        e.vehicle.as_ref().map_or(yaw, |v| v.yaw),
                    ),
                );
            }
            self.pickup_entity(id);
        }
        self.sync_imported_mounts();
        self.merge_items();
        self.natural_spawning();
        self.sync_entities();
    }
    fn item_environment(&mut self, e: &mut StoredEntity) -> bool {
        let medium = self.world.medium_contact(e.position, 0.25, 0.25);
        if medium.water {
            e.fire_ticks = 0;
        }
        if medium.lava || medium.fire {
            e.fire_ticks = if medium.lava { 300 } else { 160 };
        }
        e.fire_ticks = e.fire_ticks.saturating_sub(1);
        if e.fire_ticks > 0 && self.tick.is_multiple_of(if medium.lava { 10 } else { 20 }) {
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
            if !event.cancelled {
                e.health = e.health.max(1).saturating_sub(event.amount);
                return e.health > 0;
            }
        }
        true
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

impl Game {
    pub(super) fn redstone_entity_dimensions(&self, e: &StoredEntity) -> (f32, f32) {
        animals::dimensions(e).unwrap_or({
            if matches!(e.kind, 84 | 90 | 96..=98) {
                (0.98, 0.6)
            } else {
                (0.25, 0.25)
            }
        })
    }
    pub(super) fn redstone_mob_dimensions(&self, kind: u8) -> Option<(f32, f32)> {
        mobs::definition(kind).map(|d| (d.width, d.height))
    }
}

/// Seat height uses the same body geometry as creature movement.
pub(crate) fn imported_mount_height(entity: &StoredEntity) -> f32 {
    animals::dimensions(entity)
        .map(|(_, height)| height)
        .or_else(|| mobs::definition(entity.kind).map(|d| d.height))
        .unwrap_or(1.)
        * 0.75
}
