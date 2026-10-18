//! Resident Slapper NPCs and spawners; data is owned by the normal world journal.
use super::*;
use aetheris_storage::LegacyNpc;
pub(super) fn indexed_nbt(
    state: &aetheris_storage::SimulationSnapshot,
) -> aetheris_plugin_wasm::LegacyData {
    let mut records: BTreeMap<String, Arc<[u8]>> = state
        .legacy
        .nbt_records
        .iter()
        .map(|r| (r.key.clone(), Arc::from(r.bytes.as_slice())))
        .collect();
    for doc in &state.documents.item_nbt {
        let key = format!(
            "item/{}",
            doc.key
                .iter()
                .map(|b| format!("{b:02x}"))
                .collect::<String>()
        );
        records.insert(key, Arc::from(doc.bytes.as_slice()));
    }
    Arc::new(records)
}
fn uuid(entity: u64) -> [u8; 16] {
    let mut out = *b"AETHNPC000000000";
    out[8..].copy_from_slice(&entity.to_be_bytes());
    out
}
fn metadata(entity: u64, name: &str, visible: bool, air: u16, immobile: bool) -> Vec<u8> {
    let mut out = vec![0x22];
    out.extend(entity.to_be_bytes());
    out.push(0x82);
    out.extend((name.len() as u16).to_le_bytes());
    out.extend(name.as_bytes());
    out.extend([3, u8::from(visible), 0x21]);
    out.extend(air.to_le_bytes());
    if immobile {
        out.extend([15, 1]);
    }
    out.push(0x7f);
    out
}
fn oriented(id: u64, p: Position, rotation: [f32; 2]) -> Vec<u8> {
    let mut packet = game::move_entity(id, p, rotation[0]);
    packet[21] = (rotation[1].rem_euclid(360.) * 256. / 360.) as u8;
    packet
}
impl Game {
    pub(super) fn register_generated_spawners(
        &mut self,
        positions: &[[i32; 3]],
    ) -> Result<(), GameError> {
        let missing: BTreeSet<_> = positions
            .iter()
            .copied()
            .filter(|p| {
                !self
                    .dynamics
                    .legacy
                    .spawners
                    .iter()
                    .any(|s| s.position == *p)
            })
            .collect();
        if self.dynamics.legacy.spawners.len() + missing.len() > 1024 {
            return Err(GameError::Service(
                "limite persistente de 1024 spawners por mundo atingido; dados preservados".into(),
            ));
        }
        for position in missing {
            self.dynamics
                .legacy
                .spawners
                .push(aetheris_storage::LegacySpawner {
                    position,
                    kind: 43,
                    delay: 20,
                    min_delay: 200,
                    max_delay: 800,
                    count: 4,
                    nearby: 6,
                    player_range: 16,
                    spawn_range: 4,
                });
            self.dynamics.dirty = true;
        }
        Ok(())
    }
    /// Exact historical plugin data for an explicitly converted host plugin.
    /// Reading this data does not execute PHP or grant commands/permissions.
    pub fn legacy_plugin_data(&self, path: &str) -> Option<&[u8]> {
        self.dynamics
            .legacy
            .plugins
            .iter()
            .find(|f| f.path == path)
            .map(|f| f.bytes.as_slice())
    }
    /// Replace or create a historical plugin file within the normal world transaction.
    pub fn set_legacy_plugin_data(&mut self, path: &str, bytes: Vec<u8>) -> Result<(), String> {
        self.commit_legacy_plugins();
        let mut candidate = self.dynamics.legacy.clone();
        if let Some(file) = candidate.plugins.iter_mut().find(|f| f.path == path) {
            file.bytes = bytes;
        } else {
            candidate.plugins.push(aetheris_storage::LegacyPluginFile {
                path: path.to_owned(),
                bytes,
            });
        }
        if !candidate.valid() {
            return Err("historical plugin data quota/path".into());
        }
        self.dynamics.plugin_data = Arc::new(
            candidate
                .plugins
                .iter()
                .map(|f| (f.path.clone(), Arc::from(f.bytes.as_slice())))
                .collect(),
        );
        self.dynamics.legacy = candidate;
        self.dynamics.dirty = true;
        Ok(())
    }
    pub(super) fn prepare_legacy_plugins(&mut self) {
        if let Some(lua) = &self.lua {
            lua.set_data(aetheris_plugin_lua::data::DataContext {
                world: self.active_world_handle().0.get(),
                legacy: self.dynamics.plugin_data.clone(),
                nbt: self.dynamics.historical_nbt.clone(),
            });
        }
        if let Some(plugins) = &mut self.plugins {
            plugins.set_legacy_data(self.dynamics.plugin_data.clone());
            plugins.set_historical_nbt(self.dynamics.historical_nbt.clone());
        }
    }
    pub(super) fn commit_legacy_plugins(&mut self) {
        let mut writes = self
            .plugins
            .as_mut()
            .map(|p| p.drain_legacy_data())
            .unwrap_or_default();
        if let Some(lua) = &self.lua {
            writes.extend(
                lua.drain_data(self.active_world_handle().0.get())
                    .into_iter()
                    .map(|w| aetheris_plugin_wasm::LegacyDataWrite {
                        path: w.path,
                        bytes: w.bytes,
                    }),
            );
        }
        if !writes.is_empty() {
            let mut candidate = self.dynamics.legacy.clone();
            for write in writes {
                if let Some(file) = candidate.plugins.iter_mut().find(|f| f.path == write.path) {
                    file.bytes = write.bytes;
                } else {
                    candidate.plugins.push(aetheris_storage::LegacyPluginFile {
                        path: write.path,
                        bytes: write.bytes,
                    });
                }
            }
            if candidate.valid() {
                self.dynamics.plugin_data = Arc::new(
                    candidate
                        .plugins
                        .iter()
                        .map(|f| (f.path.clone(), Arc::from(f.bytes.as_slice())))
                        .collect(),
                );
                self.dynamics.legacy = candidate;
                self.dynamics.dirty = true;
            } else {
                tracing::error!("historical plugin write transaction invalid");
                self.metrics.plugin_errors.inc();
            }
        }
        self.prepare_legacy_plugins();
    }
    /// Read canonical additional NBT by entity/tile/player/map/book/world key or item/<128-bit hex hash>.
    pub fn historical_nbt(&self, key: &str) -> Option<&[u8]> {
        self.dynamics.historical_nbt.get(key).map(|b| b.as_ref())
    }
    /// Historical additional tile fields in the active world, independent of the source archive.
    pub fn legacy_tile_nbt(&self, position: [i32; 3]) -> Option<&[u8]> {
        self.dynamics
            .legacy
            .tiles
            .iter()
            .find(|t| {
                t.position == position
                    && self
                        .world
                        .resident_block(position)
                        .is_some_and(|b| b.id == t.block)
            })
            .map(|t| t.nbt.as_slice())
    }
    pub(super) fn legacy_tile_number(&self, position: [i32; 3], name: &str) -> Option<f64> {
        aetheris_items::opaque_nbt::fields(self.legacy_tile_nbt(position)?)
            .find(|f| f.name == name)?
            .number()
    }
    pub(super) fn legacy_frame_drop(&self, position: [i32; 3]) -> bool {
        let chance = self
            .legacy_tile_number(position, "ItemDropChance")
            .unwrap_or(1.);
        chance >= 1. || (chance > 0. && (random::next() as f64 / u64::MAX as f64) < chance)
    }
    pub(super) fn legacy_plant(&self, position: [i32; 3]) -> Option<ItemStack> {
        let id = self.legacy_tile_number(position, "item")? as u16;
        if id == 0 {
            return None;
        }
        let data = self
            .legacy_tile_number(position, "mData")
            .or_else(|| self.legacy_tile_number(position, "data"))
            .unwrap_or(0.) as u16;
        Some(ItemStack {
            id,
            count: 1,
            data,
            ..Default::default()
        })
    }
    pub(super) fn step_legacy_falling(&mut self, e: &mut aetheris_storage::StoredEntity) -> bool {
        if e.age >= 6000 || e.position[1] < 0. {
            return false;
        }
        if !self.integrate_entity(e, 0.98, 0.98) {
            return true;
        }
        let position = e.position.map(|v| v.floor() as i32);
        let Some(before) = self.world.resident_block(position) else {
            return true;
        };
        if before.id == 0 {
            let changes = vec![aetheris_plugin_api::block_updates::BlockChange {
                position,
                before: [0, 0],
                after: [e.item.id as u8, e.item.data as u8],
            }];
            return !self.farm_commit(
                None,
                aetheris_plugin_api::block_updates::BlockUpdateCause::Support,
                changes,
                None,
                Vec::new(),
            );
        }
        self.spawn_item(
            inventory::item(e.item),
            Position {
                x: e.position[0],
                y: e.position[1],
                z: e.position[2],
            },
        )
        .is_none()
    }
    pub(crate) fn legacy_invulnerable(&self, id: u64) -> bool {
        self.dynamics
            .legacy
            .entities
            .iter()
            .any(|e| e.id == id && e.invulnerable)
            || self.dynamics.legacy.npcs.iter().any(|e| e.id == id)
    }
    fn legacy_display_name(&self, viewer: ConnectionId, name: &str) -> String {
        let player = &self.players[&viewer]
            .identity
            .as_ref()
            .expect("spawned identity")
            .name;
        let mut out = name.to_owned();
        for key in ["{name}", "{display_name}", "{nametag}", "{player}"] {
            out = out.replace(key, player);
        }
        out
    }
    pub(crate) fn spawn_legacy_npc(&mut self, viewer: ConnectionId, npc: &LegacyNpc) {
        let name = self.legacy_display_name(viewer, &npc.name);
        let p = Position {
            x: npc.position[0],
            y: npc.position[1],
            z: npc.position[2],
        };
        if npc.kind == 63 {
            let uid = uuid(npc.id);
            self.send_checked(
                viewer,
                game::player_list(&uid, npc.id, &npc.menu_name, &npc.skin_id, &npc.skin)
                    .expect("validated NPC"),
            );
            self.send_checked(
                viewer,
                game::add_player(&uid, npc.id, "", p).expect("validated NPC"),
            );
            self.send_checked(
                viewer,
                game::equipment(npc.id, inventory::item(npc.equipment[0]), Some(0), 0),
            );
            let armor: [aetheris_storage::StoredItem; 4] =
                npc.equipment[1..].try_into().expect("four");
            self.send_checked(
                viewer,
                game::armor_equipment(npc.id, &armor.map(inventory::item)),
            );
            if npc.menu_name.is_empty() {
                self.send_checked(viewer, game::remove_player(&uid));
            }
        } else {
            self.send_checked(viewer, game::add_entity(npc.id, npc.kind, p, [0.; 3]));
        }
        self.send_checked(viewer, oriented(npc.id, p, npc.rotation));
        self.send_checked(
            viewer,
            metadata(npc.id, &name, npc.visibility > 0, 300, true),
        );
    }
    pub(crate) fn sync_legacy_entity(&mut self, viewer: ConnectionId, id: u64) {
        let Some(state) = self
            .dynamics
            .legacy
            .entities
            .iter()
            .find(|e| e.id == id)
            .cloned()
        else {
            return;
        };
        if let Some(e) = self.dynamics.entities.get(&id) {
            self.send_checked(
                viewer,
                oriented(
                    id,
                    Position {
                        x: e.position[0],
                        y: e.position[1],
                        z: e.position[2],
                    },
                    state.rotation,
                ),
            );
        }
        if let Some(variant) = state.variant
            && let Some(entity) = self.dynamics.entities.get(&id)
            && let Ok(packet) =
                game::creature_byte(id, if entity.kind == 15 { 16 } else { 18 }, variant)
        {
            self.send_checked(viewer, packet);
        }
        self.send_checked(
            viewer,
            metadata(id, &state.name, state.name_visible, state.air, false),
        );
    }
    pub(crate) fn interact_legacy_npc(&mut self, player: ConnectionId, target: u64) -> bool {
        let Some(npc) = self
            .dynamics
            .legacy
            .npcs
            .iter()
            .find(|e| e.id == target)
            .cloned()
        else {
            return false;
        };
        let p = &self.players[&player];
        if !p.seen_entities.contains(&target)
            || p.position.distance_squared(Position {
                x: npc.position[0],
                y: npc.position[1],
                z: npc.position[2],
            }) > 36.
            || self
                .dynamics
                .npc_cooldowns
                .get(&player)
                .is_some_and(|t| self.tick.saturating_sub(*t) < 20)
        {
            return true;
        }
        if self.dynamics.npc_command_tick != self.tick {
            self.dynamics.npc_command_tick = self.tick;
            self.dynamics.npc_command_budget = 32;
        }
        if npc.commands.len() > self.dynamics.npc_command_budget {
            return true;
        }
        self.dynamics.npc_command_budget -= npc.commands.len();
        self.dynamics.npc_cooldowns.insert(player, self.tick);
        let name = p.identity.as_ref().expect("spawned").name.clone();
        // Slapper uses console commands; rca explicitly routes to the clicking player.
        // Commands still pass the existing registry, permission checks and plugin runtime.
        for source in npc.commands.iter().take(32) {
            let source = source.trim_start_matches('/');
            let Ok(mut inv) = aetheris_plugin_api::commands::Invocation::parse(source) else {
                self.reply(player, "Comando histórico inválido");
                continue;
            };
            let sender = if inv.name == "rca" {
                if inv.args.len() < 2
                    || inv.args[0]
                        .replace("{player}", &name)
                        .replace("{name}", &name)
                        != name
                {
                    self.reply(player, "NPC: rca requer o próprio jogador");
                    continue;
                }
                let nested = inv.args[1..].join(" ");
                let Ok(parsed) = aetheris_plugin_api::commands::Invocation::parse(
                    nested.trim_start_matches('/'),
                ) else {
                    continue;
                };
                inv = parsed;
                Some(player)
            } else {
                None
            };
            for arg in &mut inv.args {
                *arg = arg.replace("{player}", &name).replace("{name}", &name);
            }
            let result = self.execute_command(sender, inv);
            for message in result.unwrap_or_else(|e| vec![e]) {
                self.reply(player, &message);
            }
        }
        true
    }
    pub(super) fn tick_legacy(&mut self) {
        if self.dynamics.legacy_tick == Some(self.tick) {
            return;
        }
        self.dynamics.legacy_tick = Some(self.tick);
        self.dynamics
            .npc_cooldowns
            .retain(|p, _| self.players.contains_key(p));
        let mut spawners = std::mem::take(&mut self.dynamics.legacy.spawners);
        let len = spawners.len();
        let start = self.dynamics.legacy_spawner_cursor % len.max(1);
        for n in 0..len.min(32) {
            let i = (start + n) % len;
            let s = &mut spawners[i];
            let Some(block) = self.world.resident_block(s.position) else {
                self.dynamics.spawner_clocks.remove(&s.position);
                continue;
            };
            if block.id != 52 {
                s.kind = 0;
                self.dynamics.dirty = true;
                continue;
            }
            let last = self
                .dynamics
                .spawner_clocks
                .insert(s.position, self.tick)
                .unwrap_or(self.tick.saturating_sub(1));
            let elapsed = self.tick.saturating_sub(last).min(32) as u16;
            if s.kind == 0
                || !self.players.values().any(|p| {
                    p.phase == Phase::Spawned
                        && p.position.distance_squared(Position {
                            x: s.position[0] as f32 + 0.5,
                            y: s.position[1] as f32 + 0.5,
                            z: s.position[2] as f32 + 0.5,
                        }) <= f32::from(s.player_range).powi(2)
                })
            {
                continue;
            }
            if s.delay > elapsed {
                s.delay -= elapsed;
                self.dynamics.dirty = true;
                continue;
            }
            let near = self
                .dynamics
                .entities
                .values()
                .filter(|e| {
                    e.kind == s.kind
                        && (e.position[0] - s.position[0] as f32).abs()
                            <= f32::from(s.spawn_range) * 2.
                        && (e.position[2] - s.position[2] as f32).abs()
                            <= f32::from(s.spawn_range) * 2.
                        && (e.position[1] - s.position[1] as f32).abs() <= 4.
                })
                .count();
            let mut remaining = usize::from(s.nearby).saturating_sub(near);
            for _ in 0..s.count {
                if remaining == 0 {
                    break;
                }
                let width = 2 * u64::from(s.spawn_range) + 1;
                let at = Position {
                    x: s.position[0] as f32 + 0.5 + (random::next() % width) as f32
                        - f32::from(s.spawn_range),
                    y: s.position[1] as f32 + (random::next() % 3) as f32 - 1.,
                    z: s.position[2] as f32 + 0.5 + (random::next() % width) as f32
                        - f32::from(s.spawn_range),
                };
                if self.spawn_mob(s.kind, at).is_some() {
                    remaining -= 1;
                }
            }
            s.delay =
                s.min_delay + (random::next() % (u64::from(s.max_delay - s.min_delay) + 1)) as u16;
            self.dynamics.dirty = true;
        }
        self.dynamics.legacy_spawner_cursor = (start + len.min(32)) % len.max(1);
        spawners.retain(|s| {
            s.kind != 0
                || self
                    .world
                    .resident_block(s.position)
                    .is_none_or(|b| b.id == 52)
        });
        self.dynamics.legacy.spawners = spawners;
        let mut states = std::mem::take(&mut self.dynamics.legacy.entities);
        for state in &mut states {
            let Some(entity) = self.dynamics.entities.get(&state.id).cloned() else {
                continue;
            };
            if !self.world.contains(ChunkPos::from_block(
                entity.position[0].floor() as i32,
                entity.position[2].floor() as i32,
            )) {
                continue;
            }
            if !matches!(entity.kind, 10..=48) {
                continue;
            }
            let before = state.clone();
            let (width, height) = self
                .redstone_mob_dimensions(entity.kind)
                .unwrap_or((0.5, 1.4));
            let wet = self
                .world
                .medium_contact(
                    [
                        entity.position[0],
                        entity.position[1] + height * 0.85,
                        entity.position[2],
                    ],
                    0.2,
                    0.2,
                )
                .water;
            let old_air = state.air;
            state.air = if wet {
                state.air.saturating_sub(1)
            } else {
                300
            };
            if state.air != old_air {
                self.dynamics.dirty = true;
                self.entity_packet(state.id, game::entity_air(state.id, state.air));
            }
            let ground = !self.entity_free(
                [
                    entity.position[0],
                    entity.position[1] - 0.05,
                    entity.position[2],
                ],
                width,
                height,
            );
            state.on_ground = ground;
            if entity.motion[0].hypot(entity.motion[2]) > 0.001 {
                state.rotation[0] = (-entity.motion[0]).atan2(entity.motion[2]).to_degrees();
            }
            let mut damage = 0;
            let mut cause = DamageCause::Drowning;
            if wet && state.air == 0 && self.tick.is_multiple_of(20) {
                damage = 2;
            }
            if !ground && entity.motion[1] < 0. {
                state.fall_distance = (state.fall_distance - entity.motion[1]).min(144.);
            }
            if ground {
                if state.fall_distance > 3. {
                    damage = (state.fall_distance - 3.).ceil().min(100.) as u8;
                    cause = DamageCause::Fall;
                }
                state.fall_distance = 0.;
            }
            if damage > 0 && !state.invulnerable {
                let mut event = EntityDamageEvent {
                    entity: state.id,
                    amount: damage,
                    cause,
                    cancelled: false,
                };
                let report = self.events.damage.dispatch(&mut event);
                event.cancelled =
                    self.plugin_damage(&event, event.cancelled || !report.failures.is_empty());
                event.cancelled |= !report.failures.is_empty();
                self.report(report);
                if !event.cancelled {
                    if let Some(e) = self.dynamics.entities.get_mut(&state.id) {
                        e.set_health((e.precise_health() - f32::from(event.amount)).max(0.0));
                        self.dynamics.dirty = true;
                    }
                    if self
                        .dynamics
                        .entities
                        .get(&state.id)
                        .is_some_and(|e| e.health == 0)
                        && let Some(e) = self.dynamics.entities.remove(&state.id)
                    {
                        self.kill_mob(e);
                    }
                }
            }
            if *state != before {
                self.dynamics.dirty = true;
            }
        }
        // All active attributes remain inside the same checkpoint boundary.
        states.retain(|e| self.dynamics.entities.contains_key(&e.id));
        self.dynamics.legacy.entities = states;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::{joined, setup};
    use aetheris_plugin_api::commands::Invocation;
    use aetheris_storage::{ChunkStore, LegacyEntityState, LegacyPluginFile, LegacySpawner};
    #[test]
    fn generated_blaze_spawner_registration_preserves_clock_and_respects_quota_atomically() {
        let (_dir, mut g, _side) = setup();
        let at = [0, 65, 0];
        g.register_generated_spawners(&[at, at]).unwrap();
        assert_eq!(g.dynamics.legacy.spawners.len(), 1);
        g.dynamics.legacy.spawners[0].delay = 317;
        g.register_generated_spawners(&[at]).unwrap();
        assert_eq!(g.dynamics.legacy.spawners[0].delay, 317);
        for x in 1..1024 {
            let mut s = g.dynamics.legacy.spawners[0].clone();
            s.position = [x, 65, 0];
            g.dynamics.legacy.spawners.push(s);
        }
        assert!(g.dynamics.snapshot().valid());
        assert!(g.register_generated_spawners(&[[1025, 65, 0], at]).is_err());
        assert_eq!(g.dynamics.legacy.spawners.len(), 1024);
        assert_eq!(g.dynamics.legacy.spawners[0].delay, 317);
    }
    fn npc() -> LegacyNpc {
        LegacyNpc {
            id: (1 << 63) + 100,
            kind: 63,
            position: [2.5, 4., 2.5],
            rotation: [90., 15.],
            name: "Olá {player}".into(),
            menu_name: String::new(),
            visibility: 2,
            skin_id: "Standard_Custom".into(),
            skin: vec![128; 8192],
            equipment: [Default::default(); 5],
            inventory: vec![],
            hotbar: [None; 9],
            selected: 0,
            commands: vec!["rca {player} op {player}".into()],
        }
    }
    #[test]
    fn slapper_skin_spawn_reach_player_permissions_cooldown_and_joint_restart() {
        let (dir, mut g, _side) = setup();
        let id = ConnectionId(1809);
        joined(&mut g, id);
        let n = npc();
        let eid = n.id;
        g.dynamics.legacy.npcs.push(n);
        g.tick_entities();
        assert!(g.players[&id].seen_entities.contains(&eid));
        assert!(g.output.iter().any(
            |c| matches!(c,NetworkCommand::Send{packet,..}if packet[0]==0x38&&packet.len()>8192)
        ));
        assert!(
            g.output
                .iter()
                .any(|c| matches!(c,NetworkCommand::Send{packet,..}if packet[0]==0x0a))
        );
        let before = g
            .execute_command(
                None,
                Invocation {
                    name: "oplist".into(),
                    args: vec![],
                },
            )
            .unwrap();
        assert!(g.interact_legacy_npc(id, eid));
        assert_eq!(
            g.execute_command(
                None,
                Invocation {
                    name: "oplist".into(),
                    args: vec![]
                }
            )
            .unwrap(),
            before
        );
        assert_eq!(g.dynamics.npc_command_budget, 31);
        let budget = g.dynamics.npc_command_budget;
        assert!(g.interact_legacy_npc(id, eid));
        assert_eq!(g.dynamics.npc_command_budget, budget);
        g.dynamics.legacy.plugins.push(LegacyPluginFile {
            path: "Slapper/config.yml".into(),
            bytes: b"cooldown: 1".to_vec(),
        });
        assert_eq!(
            g.legacy_plugin_data("Slapper/config.yml"),
            Some(&b"cooldown: 1"[..])
        );
        g.shutdown().unwrap();
        drop(g);
        let store = ChunkStore::open_existing(&dir.path().join("world")).unwrap();
        let state = store.load_simulation().unwrap();
        assert_eq!(state.legacy.npcs[0].skin, vec![128; 8192]);
        assert_eq!(state.legacy.npcs[0].commands[0], "rca {player} op {player}");
    }
    #[test]
    fn spawner_pauses_without_players_and_spawns_with_limits_once_per_tick() {
        let (_dir, mut g, _side) = setup();
        let p = [3, 4, 3];
        g.world
            .set_block(3, 4, 3, Block { id: 52, data: 0 })
            .unwrap();
        g.dynamics.legacy.spawners.push(LegacySpawner {
            position: p,
            kind: 13,
            delay: 1,
            min_delay: 20,
            max_delay: 20,
            count: 2,
            nearby: 2,
            player_range: 15,
            spawn_range: 1,
        });
        g.tick = 1;
        g.tick_legacy();
        assert_eq!(g.dynamics.legacy.spawners[0].delay, 1);
        let id = ConnectionId(1810);
        joined(&mut g, id);
        for t in 2..=100 {
            g.tick = t;
            g.tick_legacy();
        }
        assert!(!g.dynamics.entities.is_empty());
        assert!(
            g.dynamics
                .entities
                .values()
                .filter(|e| e.kind == 13)
                .count()
                <= 2
        );
        let state = g.dynamics.snapshot();
        g.tick_legacy();
        assert_eq!(g.dynamics.snapshot(), state);
        let delay = g.dynamics.legacy.spawners[0].delay;
        g.players.clear();
        g.tick += 1;
        g.tick_legacy();
        assert_eq!(g.dynamics.legacy.spawners[0].delay, delay);
        g.shutdown().unwrap();
    }
    #[test]
    fn imported_invulnerability_blocks_damage_and_typed_state_survives_snapshot() {
        let (_dir, mut g, _side) = setup();
        let id = ConnectionId(1811);
        joined(&mut g, id);
        let e = g
            .spawn_mob(
                13,
                Position {
                    x: 2.5,
                    y: 4.,
                    z: 2.5,
                },
            )
            .unwrap();
        g.dynamics.legacy.entities.push(LegacyEntityState {
            riding: None,
            variant: None,
            id: e,
            rotation: [90., 15.],
            air: 120,
            on_ground: true,
            fall_distance: 5.,
            name: "Companhia".into(),
            name_visible: true,
            invulnerable: true,
        });
        g.players.get_mut(&id).unwrap().seen_entities.insert(e);
        let health = g.dynamics.entities[&e].health;
        g.attack_mob(id, e);
        assert_eq!(g.dynamics.entities[&e].health, health);
        g.tick_legacy();
        assert_eq!(g.dynamics.entities[&e].health, health);
        assert!(g.dynamics.snapshot().legacy.entities[0].invulnerable);
        g.shutdown().unwrap();
    }
}

#[cfg(test)]
mod completion_tests {
    use super::*;
    use crate::tests::{joined, setup};
    use aetheris_storage::{BlockContainer, ChunkStore, ContainerKind, LegacyTile};
    #[test]
    fn php_plugin_files_read_write_and_disable_changes_survive_the_world_journal() {
        let (dir, mut g, _network) = setup();
        g.set_legacy_plugin_data("Compat/state.bin", b"old".to_vec())
            .unwrap();
        assert!(g.set_legacy_plugin_data("../escape", vec![]).is_err());
        let mut manifest: aetheris_plugin_api::Manifest =
            toml::from_str(include_str!("../../../plugins/hello-world/plugin.toml")).unwrap();
        manifest.name = "Compat".into();
        manifest.permissions.legacy_data = true;
        let wasm=br#"(module
        (import "aetheris" "register_command" (func $register (param i32 i32) (result i32)))
        (import "aetheris" "legacy_data_write" (func $write (param i32 i32 i32 i32) (result i32)))
        (import "aetheris" "legacy_data_read" (func $read (param i32 i32 i32 i32 i32) (result i32)))
        (memory (export "memory") 1)
        (data (i32.const 0) "historic") (data (i32.const 32) "state.bin")
        (data (i32.const 64) "new") (data (i32.const 96) "closed.bin") (data (i32.const 128) "done")
        (func (export "on_load"))
        (func (export "on_enable") i32.const 0 i32.const 8 call $register drop
            i32.const 32 i32.const 9 i32.const 0 i32.const 256 i32.const 3 call $read i32.const 3 i32.ne if unreachable end
            i32.const 256 i32.load8_u i32.const 111 i32.ne if unreachable end)
        (func (export "on_command") (param i32) i32.const 32 i32.const 9 i32.const 64 i32.const 3 call $write i32.const 0 i32.ne if unreachable end)
        (func (export "on_disable") i32.const 96 i32.const 10 i32.const 128 i32.const 4 call $write i32.const 0 i32.ne if unreachable end)
        (func (export "on_unload")) (func (export "on_error")))"#;
        let mut manager = PluginManager::new().unwrap();
        manager.set_legacy_data(g.dynamics.plugin_data.clone());
        manager.install(manifest, wasm).unwrap();
        g.install_plugins(manager).unwrap();
        g.execute_command(
            None,
            aetheris_plugin_api::commands::Invocation::parse("historic").unwrap(),
        )
        .unwrap();
        assert_eq!(
            g.legacy_plugin_data("Compat/state.bin"),
            Some(b"new".as_slice())
        );
        g.shutdown().unwrap();
        let store = ChunkStore::open_existing(&dir.path().join("world")).unwrap();
        let state = store.load_simulation().unwrap();
        assert_eq!(
            state
                .legacy
                .plugins
                .iter()
                .find(|f| f.path == "Compat/state.bin")
                .unwrap()
                .bytes,
            b"new"
        );
        assert_eq!(
            state
                .legacy
                .plugins
                .iter()
                .find(|f| f.path == "Compat/closed.bin")
                .unwrap()
                .bytes,
            b"done"
        );
        store.check_integrity().unwrap();
    }
    #[test]
    fn falling_sand_lands_as_a_block_and_xp_orbs_credit_their_own_value() {
        let (_dir, mut g, _n) = setup();
        let eid = g
            .new_entity(
                66,
                [6.5, 7., 6.5],
                [0.; 3],
                ItemStack {
                    id: 12,
                    count: 1,
                    data: 1,
                    ..Default::default()
                },
                0,
            )
            .unwrap();
        for _ in 0..100 {
            g.tick_entities();
            if !g.dynamics.entities.contains_key(&eid) {
                break;
            }
        }
        assert!(!g.dynamics.entities.contains_key(&eid));
        assert_eq!(g.world.block(6, 4, 6).unwrap(), Block { id: 12, data: 1 });
        let id = ConnectionId(1901);
        joined(&mut g, id);
        let p = g.players[&id].position;
        let orb = g
            .new_entity(69, [p.x, p.y, p.z], [0.; 3], ItemStack::default(), 0)
            .unwrap();
        g.dynamics.entities.get_mut(&orb).unwrap().experience = Some(5000);
        g.tick_entities();
        assert_eq!(g.players[&id].experience, 5000);
        assert!(!g.dynamics.entities.contains_key(&orb));
        g.shutdown().unwrap();
    }
    #[test]
    fn historical_frame_drop_chance_and_passive_tile_packets_use_active_fields() {
        let (_dir, mut g, _n) = setup();
        let id = ConnectionId(1902);
        joined(&mut g, id);
        let pos = [2, 4, 2];
        g.world
            .set_block(2, 4, 2, Block { id: 199, data: 0 })
            .unwrap();
        let mut frame = BlockContainer::empty(pos, ContainerKind::ItemFrame);
        frame.items[0] = aetheris_storage::StoredItem {
            id: 264,
            count: 1,
            ..Default::default()
        };
        frame.burn = 7;
        g.containers
            .entry(ChunkPos { x: 0, z: 0 })
            .or_default()
            .push(frame);
        let mut nbt = vec![10, 0, 0, 5, 14, 0];
        nbt.extend(b"ItemDropChance");
        nbt.extend(0f32.to_le_bytes());
        nbt.push(0);
        g.dynamics.legacy.tiles.push(LegacyTile {
            position: pos,
            block: 199,
            kind: "ItemFrame".into(),
            nbt,
        });
        let packet = g.tile_packet(pos).unwrap();
        assert!(packet.windows(14).any(|b| b == b"ItemDropChance"));
        assert!(g.container_break_items(pos).is_empty());
        g.drop_frame_item(
            id,
            pos,
            ItemStack {
                id: 264,
                count: 1,
                ..Default::default()
            },
        );
        assert_eq!(g.container_at(pos).unwrap().items[0].id, 0);
        assert!(
            !g.dynamics
                .entities
                .values()
                .any(|e| e.kind == 0 && e.item.id == 264)
        );
        let pot = [3, 4, 2];
        g.world
            .set_block(3, 4, 2, Block { id: 140, data: 0 })
            .unwrap();
        let mut nbt = vec![10, 0, 0, 2, 4, 0];
        nbt.extend(b"item");
        nbt.extend(38i16.to_le_bytes());
        nbt.extend([3, 5, 0]);
        nbt.extend(b"mData");
        nbt.extend(4i32.to_le_bytes());
        nbt.push(0);
        g.dynamics.legacy.tiles.push(LegacyTile {
            position: pot,
            block: 140,
            kind: "FlowerPot".into(),
            nbt,
        });
        assert_eq!(g.legacy_plant(pot).unwrap().data, 4);
        assert!(
            g.tile_packet(pot)
                .unwrap()
                .windows(9)
                .any(|b| b == b"FlowerPot")
        );
        g.world.set_block(3, 4, 2, Block::default()).unwrap();
        g.publish_block(3, 4, 2, Block::default(), Some(Block { id: 140, data: 0 }));
        assert!(g.legacy_tile_nbt(pot).is_none());
        assert!(g.dynamics.snapshot().valid());
        g.shutdown().unwrap();
    }
}
