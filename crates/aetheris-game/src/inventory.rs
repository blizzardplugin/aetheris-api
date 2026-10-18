//! Checkpoints finitos e revisão de gravação; nenhum acesso ao filesystem na simulação.
use super::*;
use aetheris_auth::IdentityAuthority;
use aetheris_storage::{InventoryKey, InventorySnapshot, StoredItem};

#[derive(Default)]
pub(super) struct InventoryIo {
    pub(super) pending: BTreeMap<InventoryKey, (u64, InventorySnapshot)>,
    pub(super) saving: BTreeMap<InventoryKey, u64>,
    sequence: u64,
}
pub(super) fn key(identity: &Identity) -> InventoryKey {
    let mut result = [0; 17];
    result[0] = u8::from(identity.authority == IdentityAuthority::Trusted);
    result[1..].copy_from_slice(identity.uuid.as_bytes());
    result
}
pub(super) fn stored(item: ItemStack) -> StoredItem {
    StoredItem {
        properties: item.properties,
        repair_cost: item.repair_cost,
        name: item.name,
        enchantments: item.enchantments,
        id: item.id,
        count: item.count,
        data: item.data,
    }
}
pub(super) fn item(stored: StoredItem) -> ItemStack {
    ItemStack {
        properties: stored.properties,
        repair_cost: stored.repair_cost,
        name: stored.name,
        enchantments: stored.enchantments,
        id: stored.id,
        count: stored.count,
        data: stored.data,
    }
}
impl Player {
    pub(super) fn inventory_snapshot(&self) -> InventorySnapshot {
        InventorySnapshot {
            slots: self.inventory.map(stored),
            armor: self.armor.map(stored),
            hotbar: self.hotbar,
            selected: self.selected as u8,
            vitals: self.survival.then_some(self.vitals),
        }
    }
}
impl Game {
    pub(super) fn inventory_capacity_available(&self) -> bool {
        self.players.len()
            + self
                .realms
                .values()
                .map(|realm| realm.player_count())
                .sum::<usize>()
            + self.inventory_io.pending.len()
            < self.config.network.max_sessions * 2
    }
    pub(super) fn checkpoint_inventory(&mut self, id: ConnectionId) {
        let Some(player) = self.players.get_mut(&id) else {
            return;
        };
        if !matches!(player.phase, Phase::Streaming | Phase::Spawned) {
            return;
        }
        let Some(identity) = &player.identity else {
            return;
        };
        let snapshot = player.inventory_snapshot();
        if player.checkpoint.as_ref() != Some(&snapshot) {
            // Não se reinicia a sequência durante o processo; ACK antigo não confirma estado novo.
            self.inventory_io.sequence += 1;
            self.inventory_io.pending.insert(
                key(identity),
                (self.inventory_io.sequence, snapshot.clone()),
            );
            player.checkpoint = Some(snapshot);
        }
    }
    pub(super) fn inventory_pending_count(&self) -> usize {
        self.inventory_io.pending.len()
    }
    pub(super) fn inventory_pending(&self) -> bool {
        !self.inventory_io.pending.is_empty() || !self.inventory_io.saving.is_empty()
    }
    pub(super) fn checkpoint_realm_inventories(&mut self) {
        for id in self.players.keys().copied().collect::<Vec<_>>() {
            self.checkpoint_inventory(id);
        }
    }
    pub(super) fn checkpoint_all_inventories(&mut self) {
        let prior = self.active_realm.clone();
        for name in self.realm_names() {
            self.activate_realm(&name);
            self.checkpoint_realm_inventories();
        }
        self.activate_realm(&prior);
    }
    pub(super) fn inventory_requests(&mut self) {
        self.save_dirty();
        for (id, player) in &mut self.players {
            if player.phase != Phase::LoadingInventory || player.inventory_requested {
                continue;
            }
            let key = key(player.identity.as_ref().expect("identidade verificada"));
            // Uma reconexão aguarda o ACK do snapshot mais recente, inclusive quando a fila estava cheia.
            if self.inventory_io.pending.contains_key(&key) {
                continue;
            }
            if self
                .workers
                .world
                .try_send(WorldRequest::InventoryLoad { id: *id, key })
                .is_err()
            {
                break;
            }
            player.inventory_requested = true;
        }
    }
    pub(super) fn inventory_saved(
        &mut self,
        key: InventoryKey,
        revision: u64,
        result: Result<(), String>,
    ) -> Result<(), GameError> {
        self.inventory_io.saving.remove(&key);
        if let Err(error) = result {
            self.metrics.storage_errors.inc();
            // Falha de escrita encerra o serviço: não confirma durabilidade nem continua criando estado perdido.
            return Err(GameError::Service(format!(
                "falha ao persistir inventário: {error}"
            )));
        }
        if self
            .inventory_io
            .pending
            .get(&key)
            .is_some_and(|(r, _)| *r == revision)
        {
            self.inventory_io.pending.remove(&key);
        }
        Ok(())
    }
    pub(super) fn inventory_loaded(
        &mut self,
        id: ConnectionId,
        expected_key: InventoryKey,
        result: Result<Option<Box<InventorySnapshot>>, String>,
    ) {
        let Some(player) = self.players.get_mut(&id) else {
            return;
        };
        if player.phase != Phase::LoadingInventory
            || player.identity.as_ref().map(key) != Some(expected_key)
        {
            return;
        }
        let snapshot = match result {
            Ok(Some(snapshot))
                if snapshot.valid()
                    && snapshot
                        .slots
                        .iter()
                        .chain(&snapshot.armor)
                        .all(|i| self.dynamics.documents.contains(i.properties))
                    && snapshot
                        .slots
                        .iter()
                        .copied()
                        .map(item)
                        .all(catalog::allowed)
                    && snapshot
                        .armor
                        .iter()
                        .copied()
                        .enumerate()
                        .all(|(i, stored)| {
                            let value = item(stored);
                            value == ItemStack::default()
                                || (catalog::allowed(value)
                                    && catalog::armor_slot(value.id) == Some(i))
                        }) =>
            {
                Some(snapshot)
            }
            Ok(None) => None,
            _ => {
                self.metrics.storage_errors.inc();
                tracing::error!(
                    connection = id.0,
                    "{}",
                    self.locale.get("inventory_load_failed")
                );
                self.kick(id, "inventory_load_failed");
                return;
            }
        };
        if let Some(snapshot) = snapshot {
            player.inventory = snapshot.slots.map(item);
            player.armor = snapshot.armor.map(item);
            player.hotbar = snapshot.hotbar;
            player.selected = snapshot.selected as usize;
            player.vitals = if player.survival {
                snapshot.vitals.unwrap_or_default()
            } else {
                Default::default()
            };
            player.checkpoint = Some(*snapshot);
        }
        if let Some(extra) = self.dynamics.players.get(&expected_key) {
            player.effects = extra.effects.clone();
            player.absorption = extra.absorption;
            player.absorption_debt = extra.absorption_debt;
            player.fire_ticks = extra.fire_ticks;
            player.experience = extra.experience;
            if extra.enchanting_seed != 0 {
                player.enchanting_seed = extra.enchanting_seed;
            }
            player.station = extra.station.clone();
        } else if self.dynamics.players.len() >= 8192 {
            self.kick(id, "world_busy");
            return;
        }
        self.portal_route_hops.remove(&id);
        player.phase = Phase::Streaming;
        player.since = self.tick;
        player.refresh_view();
        let position = player.position;
        let mut packets = if player.dimension_switch {
            Vec::new()
        } else {
            vec![
                game::play_status(0),
                game::start_game_dimension(
                    self.config.world.seed,
                    position,
                    i32::from(!player.survival),
                    self.config.world.dimension.network_id(),
                )
                .expect("spawn validado"),
            ]
        };
        player.world_started = true;
        player.dimension_switch = false;
        let initial_index = packets.len();
        packets.extend(game::initial_state_mode(position, !player.survival));
        packets.push(game::dynamic_attribute(
            "generic.health",
            0.0,
            f32::from(effects::max_health(&player.effects)),
            player.vitals.precise_health(),
        ));
        packets.push(game::dynamic_attribute(
            "generic.absorption",
            0.0,
            20.0,
            aetheris_items::health::value(player.absorption, player.absorption_debt),
        ));
        packets.extend(
            player
                .effects
                .iter()
                .map(|e| game::mob_effect(0, 1, e.id, e.amplifier, e.ticks)),
        );
        if player.survival {
            packets.push(game::food(player.vitals.food));
        }
        packets.push(game::inventory_with_hotbar(
            &player.inventory,
            &player.hotbar,
        ));
        packets.push(game::equipment(
            0,
            player.held_item(),
            player.hotbar[player.selected],
            player.selected as u8,
        ));
        packets.push(game::armor_equipment(0, &player.armor));
        if !player.survival {
            packets.push(game::creative_items(&catalog::creative()).expect("catálogo limitado"));
        }
        packets.push(
            game::crafting_data_with_furnaces(&self.recipes, &containers::furnace::recipes())
                .expect("receitas limitadas"),
        );
        let state = self.initial_world_state(position);
        packets[initial_index] = state[0].clone();
        // Atualiza dificuldade sem substituir o modo autoritativo do jogador.
        if let Some(value) = self.admin.difficulty.get(&self.active_realm) {
            let mut difficulty = vec![0x35];
            difficulty.extend(value.to_be_bytes());
            packets.push(difficulty);
        }
        if !self.send_many(id, packets) {
            self.kick(id, "overloaded");
        }
    }
}
