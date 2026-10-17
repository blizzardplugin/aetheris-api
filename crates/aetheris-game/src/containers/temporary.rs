//! Custódia por jogador; fechar uma interface nunca descarta itens por falta de espaço.
use super::*;
impl Game {
    pub(in crate::containers) fn station_container(
        &self,
        id: ConnectionId,
        position: [i32; 3],
    ) -> Option<BlockContainer> {
        let mut c = self.container_at(position)?.clone();
        if let Some(station) = self.players.get(&id)?.station.as_ref() {
            if station.kind != c.kind as u8 {
                return None;
            }
            c.items.clone_from(&station.items);
        }
        Some(c)
    }
    pub(in crate::containers) fn begin_station(
        &mut self,
        id: ConnectionId,
        position: [i32; 3],
        kind: ContainerKind,
    ) -> bool {
        let legacy = self
            .container_at(position)
            .expect("estação residente")
            .items
            .clone();
        let mut items = legacy.clone();
        let mut backpack = self.players[&id].inventory;
        // Resultado das versões antigas já era item real, não um preview descartável.
        if kind == ContainerKind::Anvil && !insert(&mut backpack, inventory::item(items[2])) {
            return false;
        }
        if kind == ContainerKind::Anvil {
            items[2] = Default::default();
        }
        let p = self.players.get_mut(&id).expect("jogador residente");
        p.inventory = backpack;
        p.station = Some(aetheris_storage::StationInventory {
            kind: kind as u8,
            items,
        });
        if legacy.iter().any(|item| item.id != 0) {
            self.container_at_mut(position)
                .expect("estação residente")
                .items
                .fill(Default::default());
            self.touch_container(position);
        }
        self.checkpoint_inventory(id);
        self.checkpoint_extras();
        true
    }
    /// Devolução obrigatória de propriedade, não uma nova ação opcional de plugin.
    /// Mochila cheia conserva toda a custódia para recuperação posterior, sem drop inseguro.
    pub(super) fn return_station_items(&mut self, id: ConnectionId) -> bool {
        let Some(p) = self.players.get(&id) else {
            return true;
        };
        let Some(station) = p.station.as_ref() else {
            return true;
        };
        let mut next = p.inventory;
        if !station
            .items
            .iter()
            .copied()
            .all(|i| insert(&mut next, inventory::item(i)))
        {
            return false;
        }
        let p = self.players.get_mut(&id).expect("dono residente");
        p.inventory = next;
        p.station = None;
        self.checkpoint_inventory(id);
        self.checkpoint_extras();
        self.resync_inventory(id);
        true
    }
    // A autorização de InventoryTransaction com o dono é feita pelo chamador.
    pub(in crate::containers) fn commit_station_items(
        &mut self,
        id: ConnectionId,
        items: Vec<aetheris_storage::StoredItem>,
    ) -> bool {
        let Some(station) = self.players.get_mut(&id).and_then(|p| p.station.as_mut()) else {
            return false;
        };
        let next = aetheris_storage::StationInventory {
            kind: station.kind,
            items,
        };
        if !next.valid()
            || next
                .items
                .iter()
                .any(|i| !catalog::allowed(inventory::item(*i)))
        {
            return false;
        }
        *station = next;
        self.checkpoint_extras();
        self.sync_container(id);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::{joined, setup};
    const POS: [i32; 3] = [2, 4, 2];
    fn item(id: u16, count: u8, data: u16) -> ItemStack {
        ItemStack {
            properties: Default::default(),
            repair_cost: 0,
            id,
            count,
            data,
            name: [0; 32],
            enchantments: [0; 25],
        }
    }
    fn station(game: &mut Game, kind: ContainerKind) {
        game.world
            .set_block(
                2,
                4,
                2,
                Block {
                    id: if kind == ContainerKind::Anvil {
                        145
                    } else {
                        116
                    },
                    data: 0,
                },
            )
            .unwrap();
        game.add_container(POS, kind);
    }
    fn put(game: &mut Game, id: ConnectionId, from: usize, to: u16) {
        let window = game.players[&id].container.as_ref().unwrap().window;
        let item = game.players[&id].inventory[from];
        for slot in [
            game::ContainerSlot {
                window: 0,
                slot: from as u16,
                hotbar_hint: 65535,
                item: ItemStack::default(),
            },
            game::ContainerSlot {
                window,
                slot: to,
                hotbar_hint: 65535,
                item,
            },
        ] {
            assert!(game.conservative_slot(id, slot));
        }
    }
    fn request(game: &Game, id: ConnectionId) -> game::CraftingEvent {
        let (_, mut view) = game.session_items(id).unwrap();
        game.anvil_preview(id, &mut view);
        game::CraftingEvent {
            window: 255,
            kind: 0,
            uuid: [0; 16],
            input: Vec::new(),
            output: vec![view[2]],
        }
    }
    #[test]
    fn simultaneous_viewers_have_private_slots_and_close_returns_only_the_owners_items() {
        let (_dir, mut game, _side) = setup();
        station(&mut game, ContainerKind::Enchanting);
        let (a, b) = (ConnectionId(1501), ConnectionId(1502));
        for (id, sword) in [(a, 267), (b, 276)] {
            joined(&mut game, id);
            game.players.get_mut(&id).unwrap().inventory = [ItemStack::default(); 36];
            game.players.get_mut(&id).unwrap().inventory[0] = item(sword, 1, 0);
            game.open_container(id, POS);
            put(&mut game, id, 0, 0);
        }
        assert_eq!(game.session_items(a).unwrap().1[0].id, 267);
        assert_eq!(game.session_items(b).unwrap().1[0].id, 276);
        assert!(
            game.container_at(POS)
                .unwrap()
                .items
                .iter()
                .all(|i| i.id == 0)
        );
        game.close_container(a, false);
        assert_eq!(game.players[&a].inventory[0].id, 267);
        assert_eq!(game.session_items(b).unwrap().1[0].id, 276);
        game.close_container(b, false);
        assert_eq!(game.players[&b].inventory[0].id, 276);
        game.shutdown().unwrap();
    }
    #[test]
    fn full_backpack_keeps_escrow_across_disconnect_restart_and_recovery_without_duplication() {
        let (dir, mut game, _side) = setup();
        station(&mut game, ContainerKind::Enchanting);
        let id = ConnectionId(1503);
        joined(&mut game, id);
        game.players.get_mut(&id).unwrap().inventory[0] = item(267, 1, 0);
        game.open_container(id, POS);
        put(&mut game, id, 0, 0);
        game.players.get_mut(&id).unwrap().inventory = [item(264, 64, 0); 36];
        let key = inventory::key(game.players[&id].identity.as_ref().unwrap());
        game.cleanup(id);
        assert_eq!(
            game.dynamics.players[&key].station.as_ref().unwrap().items[0].id,
            267
        );
        game.shutdown().unwrap();
        drop(game);
        let store = ChunkStore::open(&dir.path().join("world"), 0).unwrap();
        let state = store.load_simulation().unwrap();
        let escrow = state
            .players
            .iter()
            .find(|p| p.key == key)
            .unwrap()
            .station
            .clone();
        let snapshot = store.load_inventory(key).unwrap().unwrap();
        assert_eq!(snapshot.slots[0].count, 64);
        assert_eq!(escrow.as_ref().unwrap().items[0].id, 267);
        drop(store);
        // Recuperação usa exatamente o snapshot persistido, sem estado da conexão anterior.
        let (_new_dir, mut fresh, _side) = setup();
        joined(&mut fresh, id);
        let p = fresh.players.get_mut(&id).unwrap();
        p.inventory = snapshot.slots.map(inventory::item);
        p.station = escrow;
        assert!(!fresh.return_station_items(id));
        fresh.players.get_mut(&id).unwrap().inventory[0] = ItemStack::default();
        assert!(fresh.return_station_items(id));
        assert!(fresh.return_station_items(id));
        assert_eq!(
            fresh.players[&id]
                .inventory
                .iter()
                .filter(|i| i.id == 267)
                .count(),
            1
        );
        assert!(fresh.players[&id].station.is_none());
        fresh.shutdown().unwrap();
    }
    #[test]
    fn recovered_custody_is_cleared_in_the_same_checkpoint_even_while_streaming() {
        let (_dir, mut game, _side) = setup();
        station(&mut game, ContainerKind::Enchanting);
        let id = ConnectionId(1508);
        joined(&mut game, id);
        game.players.get_mut(&id).unwrap().inventory[0] = item(267, 1, 0);
        game.open_container(id, POS);
        put(&mut game, id, 0, 0);
        let key = inventory::key(game.players[&id].identity.as_ref().unwrap());
        assert!(game.dynamics.players[&key].station.is_some());
        game.players.get_mut(&id).unwrap().phase = Phase::Streaming;
        game.close_container(id, false);
        assert!(game.dynamics.players[&key].station.is_none());
        assert_eq!(game.players[&id].inventory[0].id, 267);
        assert_eq!(game.inventory_io.pending[&key].1.slots[0].id, 267);
        game.shutdown().unwrap();
    }
    #[test]
    fn legacy_result_is_preserved_and_private_inputs_are_not_accessible_to_hoppers() {
        let (_dir, mut game, _side) = setup();
        station(&mut game, ContainerKind::Anvil);
        let id = ConnectionId(1504);
        joined(&mut game, id);
        game.container_at_mut(POS).unwrap().items[0] = inventory::stored(item(267, 1, 100));
        game.container_at_mut(POS).unwrap().items[2] = inventory::stored(item(276, 1, 0));
        game.players.get_mut(&id).unwrap().inventory = [item(264, 64, 0); 36];
        game.open_container(id, POS);
        assert!(game.players[&id].container.is_none());
        assert_eq!(game.container_at(POS).unwrap().items[2].id, 276);
        game.players.get_mut(&id).unwrap().inventory[0] = ItemStack::default();
        game.open_container(id, POS);
        assert_eq!(game.players[&id].inventory[0].id, 276);
        assert_eq!(game.session_items(id).unwrap().1[0].id, 267);
        game.world
            .set_block(2, 3, 2, Block { id: 154, data: 0 })
            .unwrap();
        game.add_container([2, 3, 2], ContainerKind::Hopper);
        game.tick_containers();
        assert!(
            game.container_at([2, 3, 2])
                .unwrap()
                .items
                .iter()
                .all(|i| i.id == 0)
        );
        game.remove_container(POS);
        assert_eq!(game.players[&id].station.as_ref().unwrap().items[0].id, 267);
        game.players.get_mut(&id).unwrap().inventory[1] = ItemStack::default();
        assert!(game.return_station_items(id));
        assert!(game.players[&id].inventory.iter().any(|i| i.id == 267));
        game.shutdown().unwrap();
    }
    #[test]
    fn anvil_preview_is_virtual_and_window_255_confirmation_charges_exactly_once() {
        let (dir, mut game, _side) = setup();
        station(&mut game, ContainerKind::Anvil);
        let id = ConnectionId(1505);
        joined(&mut game, id);
        let p = game.players.get_mut(&id).unwrap();
        p.survival = true;
        p.inventory = [ItemStack::default(); 36];
        p.inventory[0] = item(267, 1, 100);
        p.inventory[1] = item(265, 4, 0);
        game.grant_experience(id, 1000);
        game.open_container(id, POS);
        put(&mut game, id, 0, 0);
        put(&mut game, id, 1, 1);
        let xp = game.players[&id].experience;
        for _ in 0..20 {
            game.tick_containers();
        }
        assert_eq!(game.players[&id].experience, xp);
        let req = request(&game, id);
        assert_eq!(req.output[0].data, 0);
        assert_eq!(game.session_items(id).unwrap().1[2], ItemStack::default());
        game.craft(id, req.clone());
        let charged = game.players[&id].experience;
        assert!(charged < xp);
        assert_eq!(
            game.players[&id].inventory[0],
            ItemStack {
                repair_cost: 1,
                ..item(267, 1, 0)
            }
        );
        assert_eq!(
            game.players[&id].station.as_ref().unwrap().items[1].count,
            2
        );
        game.craft(id, req);
        assert_eq!(game.players[&id].experience, charged);
        let key = inventory::key(game.players[&id].identity.as_ref().unwrap());
        game.shutdown().unwrap();
        drop(game);
        let store = ChunkStore::open(&dir.path().join("world"), 0).unwrap();
        assert_eq!(
            store.load_inventory(key).unwrap().unwrap().slots[0],
            inventory::stored(ItemStack {
                repair_cost: 1,
                ..item(267, 1, 0)
            })
        );
        let state = store.load_simulation().unwrap();
        let p = state.players.iter().find(|p| p.key == key).unwrap();
        assert_eq!(p.experience, charged);
        assert!(p.station.is_none());
        assert!(
            store
                .load_inventory(key)
                .unwrap()
                .unwrap()
                .slots
                .iter()
                .any(|i| i.id == 265 && i.count == 2)
        );
    }
    #[test]
    fn rename_is_server_priced_preserves_identity_in_drops_and_survives_restart() {
        let (dir, mut game, _side) = setup();
        station(&mut game, ContainerKind::Anvil);
        let id = ConnectionId(1507);
        joined(&mut game, id);
        let original = item(267, 1, 100);
        let p = game.players.get_mut(&id).unwrap();
        p.survival = true;
        p.inventory = [ItemStack::default(); 36];
        p.inventory[0] = original;
        game.grant_experience(id, 1000);
        game.open_container(id, POS);
        put(&mut game, id, 0, 0);
        let mut named = original;
        let name = "Espada do Brasil".as_bytes();
        named.name[..name.len()].copy_from_slice(name);
        let req = game::CraftingEvent {
            window: 255,
            kind: 0,
            uuid: [0; 16],
            input: Vec::new(),
            output: vec![named],
        };
        let xp = game.players[&id].experience;
        game.craft(id, req.clone());
        assert_eq!(game.players[&id].inventory[0], named);
        let charged = stations::spend_levels(xp, 1).unwrap();
        assert_eq!(game.players[&id].experience, charged);
        game.craft(id, req);
        assert_eq!(game.players[&id].experience, charged);
        // Nome faz parte da identidade conservativa: uma transferência não pode apagá-lo.
        game.conservative_slot(
            id,
            game::ContainerSlot {
                window: 0,
                slot: 0,
                hotbar_hint: 65535,
                item: ItemStack::default(),
            },
        );
        game.conservative_slot(
            id,
            game::ContainerSlot {
                window: 0,
                slot: 1,
                hotbar_hint: 65535,
                item: original,
            },
        );
        assert_eq!(game.players[&id].inventory[0], named);
        game.close_container(id, false);
        game.input(id, ClientPacket::DropItem(named));
        assert_eq!(
            game.entity_snapshots()
                .iter()
                .find(|e| e.kind == 0)
                .unwrap()
                .item
                .name,
            named.name
        );
        game.shutdown().unwrap();
        drop(game);
        let store = ChunkStore::open(&dir.path().join("world"), 0).unwrap();
        let state = store.load_simulation().unwrap();
        assert_eq!(state.entities[0].item.name, named.name);
    }
    #[test]
    fn forged_output_wrong_window_plugin_veto_insufficient_xp_and_full_inventory_are_atomic() {
        let (_dir, mut game, _side) = setup();
        station(&mut game, ContainerKind::Anvil);
        let id = ConnectionId(1506);
        joined(&mut game, id);
        let p = game.players.get_mut(&id).unwrap();
        p.survival = true;
        p.inventory[0] = item(267, 1, 100);
        p.inventory[1] = item(265, 4, 0);
        game.grant_experience(id, 1000);
        game.open_container(id, POS);
        put(&mut game, id, 0, 0);
        put(&mut game, id, 1, 1);
        let before = game.players[&id].station.clone();
        let xp = game.players[&id].experience;
        let valid = request(&game, id);
        let mut forged = valid.clone();
        forged.output[0] = item(276, 1, 0);
        game.craft(id, forged);
        let mut stale = valid.clone();
        stale.window = 77;
        game.craft(id, stale);
        game.events
            .inventory
            .register(aetheris_plugin_api::PluginId(600), 0, false, |event| {
                event.cancelled = true;
                Ok(())
            })
            .unwrap();
        game.craft(id, valid.clone());
        game.events
            .inventory
            .remove_owner(aetheris_plugin_api::PluginId(600));
        assert_eq!(game.players[&id].experience, xp);
        assert_eq!(game.players[&id].station, before);
        game.players.get_mut(&id).unwrap().experience = 0;
        game.craft(id, valid.clone());
        assert_eq!(game.players[&id].station, before);
        game.players.get_mut(&id).unwrap().experience = xp;
        game.players.get_mut(&id).unwrap().inventory = [item(264, 64, 0); 36];
        game.craft(id, valid);
        assert_eq!(game.players[&id].experience, xp);
        assert_eq!(game.players[&id].station, before);
        game.shutdown().unwrap();
    }
    #[test]
    fn forty_level_limit_is_survival_only_and_forged_work_is_refused() {
        let (_dir, mut game, _side) = setup();
        station(&mut game, ContainerKind::Anvil);
        let id = ConnectionId(1590);
        joined(&mut game, id);
        game.open_container(id, POS);
        let p = game.players.get_mut(&id).unwrap();
        p.survival = true;
        p.station.as_mut().unwrap().items = vec![
            inventory::stored(ItemStack {
                repair_cost: 63,
                ..item(267, 1, 100)
            }),
            inventory::stored(item(265, 4, 0)),
            Default::default(),
        ];
        game.grant_experience(id, 10000);
        let before = game.players[&id].station.clone();
        let xp = game.players[&id].experience;
        let mut output = ItemStack {
            repair_cost: 127,
            ..item(267, 1, 0)
        };
        let req = |out| game::CraftingEvent {
            window: 255,
            kind: 0,
            uuid: [0; 16],
            input: vec![],
            output: vec![out],
        };
        game.craft(id, req(output));
        assert_eq!(game.players[&id].station, before);
        assert_eq!(game.players[&id].experience, xp);
        game.players.get_mut(&id).unwrap().survival = false;
        output.repair_cost = 0;
        game.craft(id, req(output));
        assert_eq!(game.players[&id].station, before);
        output.repair_cost = 127;
        game.craft(id, req(output));
        assert!(game.players[&id].inventory.contains(&output));
        assert_eq!(game.players[&id].experience, xp);
        game.shutdown().unwrap();
    }
    #[test]
    fn anvil_wear_preserves_orientation_breaks_and_removes_the_container() {
        let (_dir, mut game, _side) = setup();
        let id = ConnectionId(1591);
        joined(&mut game, id);
        game.players.get_mut(&id).unwrap().survival = true;
        game.grant_experience(id, 1_000_000);
        let mut uses = 0;
        let mut damage = 0;
        for _ in 0..300 {
            if game.container_at(POS).is_none() {
                station(&mut game, ContainerKind::Anvil);
                game.world
                    .set_block(2, 4, 2, Block { id: 145, data: 3 })
                    .unwrap();
                damage = 0;
            }
            game.open_container(id, POS);
            game.players
                .get_mut(&id)
                .unwrap()
                .station
                .as_mut()
                .unwrap()
                .items = vec![
                inventory::stored(item(267, 1, 100)),
                inventory::stored(item(265, 4, 0)),
                Default::default(),
            ];
            game.players.get_mut(&id).unwrap().inventory = [ItemStack::default(); 36];
            let req = request(&game, id);
            game.now += Duration::from_secs(1);
            game.craft(id, req);
            uses += 1;
            let b = game.world.resident_block(POS).unwrap();
            if b.id == 0 {
                assert!(game.container_at(POS).is_none());
                assert!(game.players[&id].container.is_none());
                assert!(
                    game.players[&id]
                        .inventory
                        .iter()
                        .any(|i| i.id == 267 && i.repair_cost == 1)
                );
                assert!(uses >= 3);
                game.shutdown().unwrap();
                return;
            }
            assert_eq!(b.data & 3, 3);
            assert!(b.data >> 2 >= damage);
            damage = b.data >> 2;
            game.close_container(id, false);
        }
        panic!("anvil did not wear in 300 confirmed uses");
    }
}
