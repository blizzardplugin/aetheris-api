//! Checkpoints finitos e revisão de gravação; nenhum acesso ao filesystem na simulação.
use super::*;
use aetheris_auth::IdentityAuthority;
use aetheris_storage::{InventoryKey, InventorySnapshot, StoredItem};

#[derive(Default)]
pub(super) struct InventoryIo {
    pending: BTreeMap<InventoryKey, (u64, InventorySnapshot)>,
    saving: BTreeMap<InventoryKey, u64>,
    sequence: u64,
}
fn key(identity: &Identity) -> InventoryKey {
    let mut result = [0; 17];
    result[0] = u8::from(identity.authority == IdentityAuthority::Trusted);
    result[1..].copy_from_slice(identity.uuid.as_bytes());
    result
}
fn stored(item: ItemStack) -> StoredItem {
    StoredItem {
        id: item.id,
        count: item.count,
        data: item.data,
    }
}
fn item(stored: StoredItem) -> ItemStack {
    ItemStack {
        id: stored.id,
        count: stored.count,
        data: stored.data,
    }
}
impl Player {
    fn inventory_snapshot(&self) -> InventorySnapshot {
        InventorySnapshot {
            slots: self.inventory.map(stored),
            armor: self.armor.map(stored),
            hotbar: self.hotbar,
            selected: self.selected as u8,
        }
    }
}
impl Game {
    pub(super) fn inventory_capacity_available(&self) -> bool {
        self.players.len() + self.inventory_io.pending.len() < self.config.network.max_sessions * 2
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
    pub(super) fn inventory_requests(&mut self) {
        for (key, (revision, snapshot)) in &self.inventory_io.pending {
            if !self.inventory_io.saving.contains_key(key) {
                if self
                    .workers
                    .world
                    .try_send(WorldRequest::InventorySave {
                        key: *key,
                        revision: *revision,
                        snapshot: Box::new(snapshot.clone()),
                    })
                    .is_err()
                {
                    break;
                }
                self.inventory_io.saving.insert(*key, *revision);
            }
        }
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
            player.checkpoint = Some(*snapshot);
        }
        player.phase = Phase::Streaming;
        player.since = self.tick;
        player.refresh_view();
        let position = player.position;
        let mut packets = vec![
            game::play_status(0),
            game::start_game(self.config.world.seed, position, 1).expect("spawn validado"),
        ];
        packets.extend(game::initial_state(position));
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
        packets.push(game::creative_items(&catalog::creative()).expect("catálogo limitado"));
        packets.push(game::crafting_data(&self.recipes).expect("receitas limitadas"));
        if !self.send_many(id, packets) {
            self.kick(id, "overloaded");
        }
    }
}
