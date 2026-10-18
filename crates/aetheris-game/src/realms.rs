//! Mundos isolados no mesmo proprietário. Troca de contexto preserva cache, revisões e workers.
use super::*;
pub(super) struct Realm {
    inventory_io: inventory::InventoryIo,
    dynamics: entities::Dynamics,
    persisting: bool,
    containers: BTreeMap<ChunkPos, Vec<aetheris_storage::BlockContainer>>,
    furnace_clock: BTreeMap<[i32; 3], u64>,
    furnace_positions: BTreeSet<[i32; 3]>,
    furnace_cursor: Option<[i32; 3]>,
    machine_cursor: Option<[i32; 3]>,
    gameplay: aetheris_core::config::GameplayConfig,

    players: BTreeMap<ConnectionId, Box<Player>>,
    world: World,
    water: aetheris_world::water::WaterSimulation,
    workers: Workers,
    loading: BTreeSet<ChunkPos>,
    preparing: BTreeSet<ChunkPos>,
    saving: BTreeMap<ChunkPos, u64>,
    blocked: BTreeSet<ChunkPos>,
    wire: BTreeMap<ChunkPos, (u64, Arc<[u8]>)>,
    config: aetheris_core::config::WorldConfig,
}
impl Realm {
    pub(super) fn dimension(&self) -> aetheris_core::config::Dimension {
        self.config.dimension
    }
    pub(super) fn player_count(&self) -> usize {
        self.players.len()
    }
    pub(super) fn shutdown_workers(&mut self) -> Result<(), String> {
        self.workers.shutdown()
    }

    fn from_game(g: Game) -> Self {
        Self {
            inventory_io: g.inventory_io,
            dynamics: g.dynamics,
            persisting: g.persisting,
            containers: g.containers,
            furnace_clock: g.furnace_clock,
            furnace_positions: g.furnace_positions,
            furnace_cursor: g.furnace_cursor,
            machine_cursor: g.machine_cursor,
            gameplay: g.config.gameplay,
            players: g.players,
            world: g.world,
            water: g.water,
            workers: g.workers,
            loading: g.loading,
            preparing: g.preparing,
            saving: g.saving,
            blocked: g.blocked,
            wire: g.wire,
            config: g.config.world,
        }
    }
    fn swap(&mut self, g: &mut Game) {
        macro_rules! swap {($($f:ident),*)=>{$(std::mem::swap(&mut self.$f,&mut g.$f);)*};}
        swap!(
            players,
            world,
            water,
            workers,
            loading,
            preparing,
            saving,
            blocked,
            wire,
            inventory_io,
            dynamics,
            persisting,
            containers,
            furnace_clock,
            furnace_positions,
            furnace_cursor,
            machine_cursor
        );
        std::mem::swap(&mut self.config, &mut g.config.world);
        std::mem::swap(&mut self.gameplay, &mut g.config.gameplay);
    }
}
impl Game {
    pub(super) fn all_player_names(&self) -> Vec<String> {
        let mut names = self
            .players
            .values()
            .chain(self.realms.values().flat_map(|r| r.players.values()))
            .filter_map(|p| p.identity.as_ref().map(|i| i.name.clone()))
            .collect::<Vec<_>>();
        names.sort();
        names
    }

    pub(super) fn lookup_player(&self, name: &str) -> Option<ConnectionId> {
        self.players
            .iter()
            .chain(self.realms.values().flat_map(|r| r.players.iter()))
            .find(|(_, p)| {
                p.identity
                    .as_ref()
                    .is_some_and(|i| i.name.eq_ignore_ascii_case(name))
            })
            .map(|(id, _)| *id)
    }

    pub(super) fn total_online(&self) -> usize {
        self.online()
            + self
                .realms
                .values()
                .map(|r| r.players.values().filter(|p| p.identity.is_some()).count())
                .sum::<usize>()
    }
    pub(super) fn update_world_metrics(&self) {
        let loaded_chunks = self.world.loaded()
            + self
                .realms
                .values()
                .map(|r| r.world.loaded())
                .sum::<usize>();
        let inventory_pending = self.inventory_pending_count()
            + self
                .realms
                .values()
                .map(|r| r.inventory_io.pending.len())
                .sum::<usize>();
        let water_pending = self.water.pending()
            + self
                .realms
                .values()
                .map(|r| r.water.pending())
                .sum::<usize>();
        self.metrics.loaded_chunks.set(loaded_chunks as i64);
        self.metrics.inventory_pending.set(inventory_pending as i64);
        self.metrics.water_pending.set(water_pending as i64);
        self.metrics.players_online.set(self.total_online() as i64);
    }

    pub(super) fn expire_loading_players(&mut self) {
        let timed_out: Vec<_> = self
            .players
            .iter()
            .filter(|(_, p)| p.phase != Phase::Spawned && self.tick.saturating_sub(p.since) > 400)
            .map(|(id, _)| *id)
            .collect();
        for id in timed_out {
            self.kick(id, "login_timeout");
        }
    }

    pub(super) fn disconnect_overloaded_players(&mut self) {
        let prior = self.active_realm.clone();
        for id in std::mem::take(&mut self.pending_kicks) {
            self.activate_player(id);
            if self.players.contains_key(&id) {
                self.kick(id, "overloaded");
            }
        }
        self.activate_realm(&prior);
    }

    pub(super) fn other_identity_exists(&self, i: &Identity) -> bool {
        self.realms.values().any(|r| {
            r.players
                .values()
                .filter_map(|p| p.identity.as_ref())
                .any(|other| other.uuid == i.uuid || other.name.eq_ignore_ascii_case(&i.name))
        })
    }

    pub(super) fn activate_realm(&mut self, name: &str) -> bool {
        if name == self.active_realm {
            return true;
        }
        self.commit_legacy_plugins();
        let Some(mut next) = self.realms.remove(name) else {
            return false;
        };
        next.swap(self);
        self.realms
            .insert(std::mem::replace(&mut self.active_realm, name.into()), next);
        self.prepare_legacy_plugins();
        true
    }
    pub(super) fn activate_player(&mut self, id: ConnectionId) {
        if self.players.contains_key(&id) {
            return;
        }
        let name = self
            .realms
            .iter()
            .find(|(_, r)| r.players.contains_key(&id))
            .map(|(n, _)| n.clone());
        if let Some(name) = name {
            self.activate_realm(&name);
        }
    }
    pub(super) fn realm_names(&self) -> Vec<String> {
        std::iter::once(self.active_realm.clone())
            .chain(self.realms.keys().cloned())
            .collect()
    }
    pub(super) fn load_realm(&mut self, name: &str) -> Result<String, String> {
        if self.realm_names().iter().any(|n| n == name)
            || self.realm_jobs.iter().any(|(n, _)| n == name)
        {
            return Err("mundo já carregado ou em carregamento".into());
        }
        let path = self
            .config
            .management
            .worlds
            .get(name)
            .ok_or("mundo não configurado em aetheris.yml")?
            .config
            .clone();
        let template = self.config.clone();
        let metrics = self.metrics.clone();
        self.realm_jobs.push((
            name.into(),
            std::thread::spawn(move || {
                let loaded = Config::load(&path).map_err(|e| e.to_string())?;
                let mut config = template;
                config.world = loaded.world;
                config.gameplay = loaded.gameplay;
                config.lua_plugins.clear();
                config.management.worlds.clear();
                config.management.built_in_plugins.backup = false;
                let (_, side) = aetheris_network::bridge::bridge();
                Game::new(config, side, metrics)
                    .map(Realm::from_game)
                    .map_err(|e| e.to_string())
            }),
        ));
        Ok(format!(
            "Carregamento solicitado: {name}; consulte /worldinfo"
        ))
    }
    pub(super) fn poll_realm_jobs(&mut self) {
        let mut i = 0;
        while i < self.realm_jobs.len() {
            if !self.realm_jobs[i].1.is_finished() {
                i += 1;
                continue;
            }
            let (name, job) = self.realm_jobs.remove(i);
            match job.join() {
                Ok(Ok(r)) => {
                    self.realms.insert(name.clone(), r);
                    self.admin.last_world_result = format!("{name}: carregado");
                }
                Ok(Err(e)) => {
                    self.admin.last_world_result = format!("{name}: {e}");
                }
                Err(_) => {
                    self.admin.last_world_result = format!("{name}: worker falhou");
                }
            }
        }
    }
    pub(super) fn finish_other_realms(&mut self) -> Result<(), GameError> {
        for name in self.realm_names() {
            if name == "default" {
                continue;
            }
            if self.realm_errors.contains_key(&name) {
                continue;
            }
            self.activate_realm(&name);
            let result = if self.workers.healthy() {
                self.results()
            } else {
                Err(GameError::Service("worker encerrou".into()))
            };
            if let Err(e) = result {
                self.admin.last_world_result = format!("{name}: {e}");
                self.realm_errors.insert(name, e.to_string());
                for id in self.players.keys().copied().collect::<Vec<_>>() {
                    self.kick(id, "storage_failed");
                }
                continue;
            }
            if self.admin.unload_pending.contains(&name) {
                // Freeze all owners while the final joint checkpoint drains.
                self.save_dirty();
                if !self.persisting
                    && !self.inventory_pending()
                    && self.saving.is_empty()
                    && self.world.dirty().is_empty()
                    && !self.dynamics.dirty
                {
                    let _ = self.unload_realm(&name);
                }
                continue;
            }
            self.expire_loading_players();
            self.stream();
            self.tick_weather();
            self.step_water();
            self.step_lighting();
            self.tick_containers();
            self.tick_agriculture();
            self.tick_survival();
            self.tick_effects();
            self.tick_entities();
            self.tick_legacy();
            self.tick_documents();
            self.tick_fluid_currents();
            self.tick_impulses();
            self.tick_neighbor_updates();
            self.tick_portals();
            self.inventory_requests();
            if self.tick.is_multiple_of(100) {
                self.checkpoint_realm_inventories();
            }
            if self.admin.saving_enabled {
                self.save_dirty();
            }
        }
        self.activate_realm("default");
        Ok(())
    }
    pub(super) fn transfer(&mut self, id: ConnectionId, name: &str) -> Result<String, String> {
        if self.portal_job.is_some() {
            return Err("viagem dimensional em confirmação".into());
        }
        if self.realm_errors.contains_key(name) {
            return Err("mundo isolado após falha; consulte /worldinfo".into());
        }
        if self.admin.unload_pending.contains(name) {
            return Err("mundo em descarregamento".into());
        }
        self.activate_player(id);
        if !self
            .players
            .get(&id)
            .is_some_and(|p| matches!(p.phase, Phase::Streaming | Phase::Spawned))
        {
            return Err("inventário do jogador ainda não carregado".into());
        }
        self.checkpoint_inventory(id);
        self.checkpoint_extras();
        self.save_dirty();
        let source = self.active_realm.clone();
        if !self.activate_realm(name) {
            return Err("mundo não carregado".into());
        }
        let [x, y, z] = self.config.world.spawn;
        let target = Position { x, y, z };
        if !self.collision_free(target) {
            self.activate_realm(&source);
            return Err("spawn ainda não residente ou inseguro; tente novamente".into());
        }
        self.activate_realm(&source);
        if source == name {
            return self
                .teleport(id, target)
                .map(|_| "Teleporte para o spawn".into());
        }
        self.relocate_player(id, name, target, None)
    }
    pub(super) fn relocate_player(
        &mut self,
        id: ConnectionId,
        name: &str,
        target: Position,
        survival: Option<bool>,
    ) -> Result<String, String> {
        let old_dimension = self.config.world.dimension;
        self.leave_vehicle(id, true);
        self.dismount(id);
        self.close_container(id, true);
        self.checkpoint_inventory(id);
        self.checkpoint_extras();
        // Retira entidades visíveis da origem antes de trocar de mundo.
        for entity in self.players[&id].seen_entities.clone() {
            self.send_checked(id, game::remove_entity(entity));
        }
        let old_entities: Vec<_> = self
            .players
            .keys()
            .copied()
            .filter(|other| *other != id)
            .collect();
        for other in old_entities {
            self.send(id, game::remove_entity(other.0));
        }
        self.broadcast_others(id, game::remove_entity(id.0));
        self.clear_weather_for_player(id);
        let mut p = self.players.remove(&id).ok_or("jogador indisponível")?;
        p.position = target;
        p.workbench = None;
        p.sign_editor = None;
        p.container = None;
        p.seen_entities.clear();
        p.sent.clear();
        p.pending.clear();
        p.since = self.tick;
        self.activate_realm(name);
        p.dimension_switch = p.world_started && old_dimension != self.config.world.dimension;
        if p.dimension_switch {
            self.send_checked(
                id,
                game::change_dimension(self.config.world.dimension.network_id(), target)
                    .map_err(|e| e.to_string())?,
            );
        }
        // Perfil por mundo: nunca confirmar inventário de outro journal/diretório.
        let fresh = Player::new(
            self.tick,
            self.config.world.view_distance,
            self.now,
            &self.config.gameplay,
        );
        p.inventory = fresh.inventory;
        p.armor = fresh.armor;
        p.hotbar = fresh.hotbar;
        p.selected = fresh.selected;
        p.survival = survival.unwrap_or(fresh.survival);
        p.vitals = fresh.vitals;
        p.effects.clear();
        p.experience = 0;
        p.enchanting_seed = fresh.enchanting_seed;
        p.absorption = 0;
        p.absorption_debt = 0;
        p.fire_ticks = 0;
        p.portal_ticks = 0;
        p.portal_cooldown = 300;
        p.station = None;
        p.impulse = [0.0; 3];
        p.using_item = None;
        p.transfer = None;
        p.mining = None;
        p.eating = None;
        p.flags = 0;
        p.fall_peak = target.y;
        p.jump_base = target.y;
        p.checkpoint = None;
        p.inventory_requested = false;
        p.phase = Phase::LoadingInventory;
        p.radius = p.radius.min(self.config.world.view_distance);
        p.refresh_view();
        self.players.insert(id, p);
        self.inventory_requests();
        Ok(format!("Teleporte para {name}"))
    }
    pub(super) fn unload_realm(&mut self, name: &str) -> Result<String, String> {
        if name == "default" {
            return Err("mundo principal não pode ser descarregado".into());
        }
        if self.admin.save_all_pending.contains(name)
            || !self.admin.backup_replies.is_empty()
            || self
                .admin
                .backup_pending
                .as_ref()
                .is_some_and(|(_, n)| n == name)
        {
            return Err("mundo ocupado com manutenção pendente".into());
        }
        let prior = self.active_realm.clone();
        if !self.activate_realm(name) {
            return Err("mundo não carregado".into());
        }
        if !self.players.is_empty() {
            self.activate_realm(&prior);
            return Err("mundo ocupado por jogadores".into());
        }
        if !self.world.dirty().is_empty()
            || !self.saving.is_empty()
            || self.inventory_pending()
            || self.persisting
            || self.dynamics.dirty
        {
            self.admin.unload_pending.insert(name.into());
            self.save_dirty();
            self.activate_realm(&prior);
            return Ok(format!(
                "Descarregamento solicitado: {name}; aguardando checkpoint final"
            ));
        }
        self.activate_realm("default");
        let mut r = self.realms.remove(name).ok_or("mundo não carregado")?;
        self.realm_errors.remove(name);
        self.admin.unload_pending.remove(name);
        // Join e liberação de locks acontecem fora do tick.
        std::thread::spawn(move || {
            let _ = r.workers.shutdown();
            drop(r);
        });
        Ok(format!("Mundo descarregado: {name}"))
    }
}
