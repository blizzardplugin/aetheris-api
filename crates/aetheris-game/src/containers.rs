//! Janelas de bloco e propostas legadas: só lotes conservativos alteram slots reais.
use super::*;
use aetheris_plugin_api::{InventoryAction, InventoryArea, InventoryChange};
use aetheris_storage::{BlockContainer, ContainerKind, MAX_CONTAINERS};
mod enchanting;
mod equines;
#[cfg(test)]
mod equines_tests;
pub(super) mod furnace;
mod machines;
pub(crate) mod stations;
mod temporary;

const TRANSFER_TIMEOUT: Duration = Duration::from_secs(1);
const MAX_TRANSFERS: usize = 16;
pub(super) struct OpenContainer {
    pub entity: Option<u64>,
    pub window: u8,
    pub positions: Vec<[i32; 3]>,
    pub offers: Option<enchanting::Offers>,
    pub vehicle: Option<u64>,
}
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Address {
    Backpack(u8),
    Armor(u8),
    Container(u8),
}
pub(super) struct PendingTransfer {
    since: Instant,
    changes: BTreeMap<Address, (ItemStack, ItemStack)>,
}
pub(super) fn validate_chunk(world: &mut World, pos: ChunkPos, entries: &[BlockContainer]) -> bool {
    world.chunk(pos).is_ok_and(|chunk| {
        chunk.columns()[..aetheris_world::BLOCKS]
            .iter()
            .filter(|id| ContainerKind::from_block(**id).is_some())
            .count()
            == entries.len()
    }) && entries.len() <= MAX_CONTAINERS
        && entries.iter().all(|entry| {
            let [x, y, z] = entry.position;
            ChunkPos::from_block(x, z) == pos
                && (1..128).contains(&y)
                && world
                    .block(x, y as u8, z)
                    .is_ok_and(|b| ContainerKind::from_block(b.id) == Some(entry.kind))
                && entry
                    .items
                    .iter()
                    .copied()
                    .map(inventory::item)
                    .all(catalog::allowed)
        })
}
/// Insere integralmente uma pilha; o chamador trabalha sobre cópia e só confirma após sucesso.
pub(super) fn insert(slots: &mut [ItemStack], item: ItemStack) -> bool {
    if item.id == 0 {
        return true;
    }
    let mut remaining = item.count;
    for slot in slots.iter_mut() {
        if slot.identity() == item.identity() {
            let take = remaining.min(catalog::stack_limit(item).saturating_sub(slot.count));
            slot.count += take;
            remaining -= take;
        }
        if remaining == 0 {
            return true;
        }
    }
    for slot in slots {
        if slot.id == 0 {
            let take = remaining.min(catalog::stack_limit(item));
            *slot = ItemStack {
                count: take,
                ..item
            };
            remaining -= take;
        }
        if remaining == 0 {
            return true;
        }
    }
    false
}
impl Game {
    pub(super) fn container_at(&self, position: [i32; 3]) -> Option<&BlockContainer> {
        self.containers
            .get(&ChunkPos::from_block(position[0], position[2]))?
            .iter()
            .find(|c| c.position == position)
    }
    pub(super) fn container_at_mut(&mut self, position: [i32; 3]) -> Option<&mut BlockContainer> {
        self.containers
            .get_mut(&ChunkPos::from_block(position[0], position[2]))?
            .iter_mut()
            .find(|c| c.position == position)
    }
    pub(super) fn container_capacity(&self, position: [i32; 3]) -> bool {
        self.containers
            .get(&ChunkPos::from_block(position[0], position[2]))
            .is_none_or(|c| c.len() < MAX_CONTAINERS)
    }
    fn chest_neighbors(&self, position: [i32; 3]) -> Vec<[i32; 3]> {
        let [x, y, z] = position;
        [(-1, 0), (1, 0), (0, -1), (0, 1)]
            .into_iter()
            .filter_map(|(dx, dz)| {
                let p = [x.checked_add(dx)?, y, z.checked_add(dz)?];
                self.container_at(p)
                    .filter(|c| {
                        c.kind == ContainerKind::Chest
                            && self.world.resident_block(position).is_none_or(|own| {
                                !matches!(own.id, 54 | 146)
                                    || self.world.resident_block(p).is_some_and(|b| b.id == own.id)
                            })
                    })
                    .map(|_| p)
            })
            .collect()
    }
    pub(super) fn chest_placement_valid(&self, position: [i32; 3], block: u8) -> bool {
        if [(-1, 0), (1, 0), (0, -1), (0, 1)]
            .into_iter()
            .any(|(dx, dz)| {
                !self
                    .world
                    .contains(ChunkPos::from_block(position[0] + dx, position[2] + dz))
            })
        {
            return false;
        }
        let neighbors: Vec<_> = self
            .chest_neighbors(position)
            .into_iter()
            .filter(|p| self.world.resident_block(*p).is_some_and(|b| b.id == block))
            .collect();
        neighbors.is_empty()
            || (neighbors.len() == 1 && self.chest_neighbors(neighbors[0]).is_empty())
    }
    pub(super) fn chest_pair(&self, position: [i32; 3]) -> Option<[i32; 3]> {
        let neighbors = self.chest_neighbors(position);
        if neighbors.len() == 1 && self.chest_neighbors(neighbors[0]) == [position] {
            Some(neighbors[0])
        } else {
            None
        }
    }
    pub(super) fn add_container(&mut self, position: [i32; 3], kind: ContainerKind) {
        let pos = ChunkPos::from_block(position[0], position[2]);
        self.containers
            .entry(pos)
            .or_default()
            .push(BlockContainer::empty(position, kind));
        if kind == ContainerKind::Furnace {
            self.furnace_positions.insert(position);
        }
        self.refresh_container_topology(position);
    }
    pub(super) fn refresh_container_topology(&mut self, position: [i32; 3]) {
        if let Some(pair) = self.chest_pair(position) {
            let ids: Vec<_> = self
                .players
                .iter()
                .filter(|(_, p)| {
                    p.container.as_ref().is_some_and(|open| {
                        open.positions.len() == 1
                            && (open.positions.contains(&position)
                                || open.positions.contains(&pair))
                    })
                })
                .map(|(id, _)| *id)
                .collect();
            for id in ids {
                self.close_container(id, true);
            }
            self.publish_container_tile(pair);
        }
        self.publish_container_tile(position);
    }
    pub(crate) fn tile_packet(&self, position: [i32; 3]) -> Option<Vec<u8>> {
        if self.piston_motion_busy(position) {
            return None;
        }
        if let Some(sign) = self.dynamics.signs.iter().find(|s| s.position == position)
            && self
                .world
                .resident_block(position)
                .is_some_and(|b| b.id == sign.block)
        {
            return game::block_entity_sign(
                position,
                std::array::from_fn(|n| sign.lines[n].as_str()),
            );
        }
        let legacy = self
            .dynamics
            .legacy
            .tiles
            .iter()
            .find(|t| t.position == position)
            .filter(|t| {
                self.world
                    .resident_block(position)
                    .is_some_and(|b| b.id == t.block)
            });
        if let Some(tile) = legacy {
            let mut packet = if let Some(c) = self.container_at(position) {
                if c.kind == ContainerKind::ItemFrame {
                    game::item_frame(position, inventory::item(c.items[0]), c.burn as u8)
                } else {
                    let pair = self.chest_pair(position).map(|p| [p[0], p[2]]);
                    game::block_entity_named(position, c.kind.tile(), pair)
                }
            } else {
                game::block_entity_named(position, &tile.kind, None)
            };
            packet.pop();
            packet.extend(&tile.nbt[3..]);
            return Some(packet);
        }
        if let Some(spawner) = self
            .dynamics
            .legacy
            .spawners
            .iter()
            .find(|s| s.position == position)
            && self
                .world
                .resident_block(position)
                .is_some_and(|b| b.id == 52)
        {
            return Some(game::block_entity_spawner(position, spawner.kind));
        }
        let c = self.container_at(position)?;
        if c.kind == ContainerKind::ItemFrame {
            return Some(game::item_frame(
                position,
                inventory::item(c.items[0]),
                c.burn as u8,
            ));
        }
        let pair = (c.kind == ContainerKind::Chest)
            .then(|| self.chest_pair(position))
            .flatten()
            .map(|p| [p[0], p[2]]);
        Some(game::block_entity_named(position, c.kind.tile(), pair))
    }
    pub(super) fn publish_container_tile(&mut self, position: [i32; 3]) {
        let Some(packet) = self.tile_packet(position) else {
            return;
        };
        let pos = ChunkPos::from_block(position[0], position[2]);
        let ids: Vec<_> = self
            .players
            .iter()
            .filter(|(_, p)| p.sent.contains(&pos))
            .map(|(id, _)| *id)
            .collect();
        for id in ids {
            if !self.send(id, packet.clone()) {
                self.pending_kicks.insert(id);
            }
        }
    }
    pub(super) fn stream_containers(&mut self, id: ConnectionId, pos: ChunkPos) {
        let mut packets: Vec<_> = self
            .containers
            .get(&pos)
            .into_iter()
            .flatten()
            .filter_map(|c| self.tile_packet(c.position))
            .collect();
        packets.extend(
            self.dynamics
                .signs
                .iter()
                .filter(|s| ChunkPos::from_block(s.position[0], s.position[2]) == pos)
                .filter_map(|s| self.tile_packet(s.position)),
        );
        packets.extend(
            self.dynamics
                .legacy
                .tiles
                .iter()
                .filter(|t| {
                    ChunkPos::from_block(t.position[0], t.position[2]) == pos
                        && self.container_at(t.position).is_none()
                })
                .filter_map(|t| self.tile_packet(t.position)),
        );
        packets.extend(
            self.dynamics
                .legacy
                .spawners
                .iter()
                .filter(|s| {
                    ChunkPos::from_block(s.position[0], s.position[2]) == pos
                        && !self
                            .dynamics
                            .legacy
                            .tiles
                            .iter()
                            .any(|t| t.position == s.position)
                })
                .filter_map(|s| self.tile_packet(s.position)),
        );
        for packet in packets {
            if !self.send(id, packet) {
                self.pending_kicks.insert(id);
                break;
            }
        }
    }
    fn container_valid(&mut self, id: ConnectionId) -> bool {
        let Some(open) = self.players.get(&id).and_then(|p| p.container.as_ref()) else {
            return false;
        };
        if let Some(entity) = open.vehicle {
            return self.dynamics.entities.get(&entity).is_some_and(|e| {
                let p = &self.players[&id];
                p.seen_entities.contains(&entity)
                    && p.position.distance_squared(Position {
                        x: e.position[0],
                        y: e.position[1],
                        z: e.position[2],
                    }) <= 36.0
                    && e.vehicle.as_ref().is_some_and(|v| !v.items.is_empty())
            });
        }
        if let Some(entity) = open.entity {
            return self
                .dynamics
                .entities
                .get(&entity)
                .is_some_and(|e| self.equine_access(id, e));
        }
        let positions = open.positions.clone();
        positions.into_iter().all(|p| {
            let kind = self.container_at(p).map(|c| c.kind);
            !self.piston_motion_busy(p)
                && self.action_in_range(id, p[0], p[1] as u8, p[2])
                && self
                    .world
                    .block(p[0], p[1] as u8, p[2])
                    .is_ok_and(|b| kind.is_some() && ContainerKind::from_block(b.id) == kind)
        })
    }
    fn publish_lid(&mut self, position: [i32; 3]) {
        if !self
            .container_at(position)
            .is_some_and(|c| c.kind == ContainerKind::Chest)
        {
            return;
        }
        let open = self.players.values().any(|p| {
            p.container
                .as_ref()
                .is_some_and(|o| o.positions.contains(&position))
        });
        let pos = ChunkPos::from_block(position[0], position[2]);
        let ids: Vec<_> = self
            .players
            .iter()
            .filter(|(_, p)| p.sent.contains(&pos))
            .map(|(id, _)| *id)
            .collect();
        for id in ids {
            if !self.send(id, game::chest_lid(position, open)) {
                self.pending_kicks.insert(id);
            }
        }
    }
    pub(super) fn open_container(&mut self, id: ConnectionId, position: [i32; 3]) -> bool {
        let Some(kind) = self.container_at(position).map(|c| c.kind) else {
            return false;
        };
        if kind == ContainerKind::ItemFrame {
            return false;
        }
        if !self.action_allowed(id, position[0], position[1] as u8, position[2]) {
            return true;
        }
        let mut positions = vec![position];
        if kind == ContainerKind::Chest {
            if let Some(pair) = self.chest_pair(position) {
                positions.push(pair);
                positions.sort();
            }
            if positions.iter().any(|p| {
                p[1] >= 127
                    || !self
                        .world
                        .block(p[0], (p[1] + 1) as u8, p[2])
                        .is_ok_and(|b| !aetheris_world::blocks::collides(b, [0.0; 3], [1.0; 3]))
            }) {
                return true;
            }
        }
        if positions
            .iter()
            .any(|p| !self.action_in_range(id, p[0], p[1] as u8, p[2]))
        {
            return true;
        }
        self.close_container(id, true);
        if !self.return_station_items(id) {
            let message = self.locale.get("station_inventory_full").to_owned();
            self.reply(id, &message);
            return true;
        }
        if matches!(kind, ContainerKind::Anvil | ContainerKind::Enchanting)
            && !self.begin_station(id, position, kind)
        {
            let message = self.locale.get("station_inventory_full").to_owned();
            self.reply(id, &message);
            return true;
        }
        let player = self.players.get_mut(&id).expect("jogador existe");
        let window = player.next_window;
        player.next_window = if window == 99 { 2 } else { window + 1 };
        player.workbench = None;
        player.container = Some(OpenContainer {
            entity: None,
            window,
            positions: positions.clone(),
            offers: None,
            vehicle: None,
        });
        let slots = if kind == ContainerKind::Chest {
            27 * positions.len()
        } else {
            kind.slots()
        };
        let mut packets: Vec<_> = positions
            .iter()
            .filter_map(|p| self.tile_packet(*p))
            .collect();
        packets.push(
            game::container_open(window, kind.window(), slots as u16, positions[0])
                .expect("interface validada"),
        );
        if !self.send_many(id, packets) {
            self.kick(id, "overloaded");
            return true;
        }
        self.refresh_enchantment_offers(id, true);
        self.sync_container(id);
        if matches!(kind, ContainerKind::Anvil | ContainerKind::Enchanting) {
            self.send(
                id,
                game::text(self.locale.get(if kind == ContainerKind::Anvil {
                    "anvil_rule"
                } else {
                    "enchant_rule"
                }))
                .expect("mensagem interna"),
            );
        }
        for position in positions {
            self.publish_lid(position);
        }
        true
    }
    pub(super) fn close_container(&mut self, id: ConnectionId, notify: bool) {
        let Some(player) = self.players.get_mut(&id) else {
            return;
        };
        player.transfer = None;
        if let Some(open) = player.container.take() {
            if notify && !self.send(id, vec![0x2b, open.window]) {
                self.pending_kicks.insert(id);
            }
            for position in open.positions {
                self.publish_lid(position);
            }
        }
        self.return_station_items(id);
    }
    pub(super) fn session_items(&self, id: ConnectionId) -> Option<(u8, Vec<ItemStack>)> {
        let open = self.players.get(&id)?.container.as_ref()?;
        if let Some(entity) = open.entity {
            let items = equines::equipment(self.dynamics.entities.get(&entity)?)
                .items()
                .into_iter()
                .map(inventory::item)
                .collect();
            return Some((open.window, items));
        }
        if let Some(station) = &self.players.get(&id)?.station {
            return Some((
                open.window,
                station.items.iter().copied().map(inventory::item).collect(),
            ));
        }
        if let Some(entity) = open.vehicle {
            return Some((open.window, self.vehicle_items(entity)?));
        }
        let mut items = Vec::new();
        for position in &open.positions {
            items.extend(
                self.container_at(*position)?
                    .items
                    .iter()
                    .copied()
                    .map(inventory::item),
            );
        }
        Some((open.window, items))
    }
    pub(super) fn sync_container(&mut self, id: ConnectionId) {
        let Some((window, mut items)) = self.session_items(id) else {
            return;
        };
        self.anvil_preview(id, &mut items);
        let mut packets = vec![game::container_content(window, &items).expect("conteúdo limitado")];
        if let Some(cost) = self.anvil_cost(id) {
            packets.push(game::container_data(window, 0, cost));
        }
        if let Some(position) = self.players[&id]
            .container
            .as_ref()
            .and_then(|o| o.positions.first())
            && let Some(c) = self.container_at(*position)
            && c.kind == ContainerKind::Furnace
        {
            packets.push(game::container_data(window, 0, c.cook));
            packets.push(game::container_data(
                window,
                1,
                if c.burn_total == 0 {
                    0
                } else {
                    (u32::from(c.burn) * 200 / u32::from(c.burn_total)) as u16
                },
            ));
        }
        if let Some(c) = self.players[&id]
            .container
            .as_ref()
            .and_then(|open| open.positions.first())
            .and_then(|p| self.container_at(*p))
            && c.kind == ContainerKind::Brewing
        {
            packets.push(game::container_data(window, 0, 400 - c.cook));
        }
        if !self.send_many(id, packets) {
            self.pending_kicks.insert(id);
        }
        self.refresh_enchantment_offers(id, false);
    }
    pub(super) fn notify_container(&mut self, position: [i32; 3]) {
        let viewers: Vec<_> = self
            .players
            .iter()
            .filter(|(_, p)| {
                p.container
                    .as_ref()
                    .is_some_and(|o| o.positions.contains(&position))
            })
            .map(|(id, _)| *id)
            .collect();
        for id in viewers {
            self.sync_container(id);
        }
    }
    fn read_address(&self, id: ConnectionId, address: Address) -> Option<ItemStack> {
        let p = self.players.get(&id)?;
        match address {
            Address::Backpack(i) => p.inventory.get(i as usize).copied(),
            Address::Armor(i) => p.armor.get(i as usize).copied(),
            Address::Container(i) => self.session_items(id)?.1.get(i as usize).copied(),
        }
    }
    fn reject_transfer(&mut self, id: ConnectionId) {
        if let Some(p) = self.players.get_mut(&id) {
            p.transfer = None;
        } else {
            return;
        }
        self.metrics.packets_rejected.inc();
        self.resync_inventory(id);
        if self.players.contains_key(&id) {
            self.sync_container(id);
            let armor = self.players[&id].armor;
            if !self.send(id, game::armor_equipment(0, &armor)) {
                self.pending_kicks.insert(id);
            }
        }
    }
    pub(super) fn conservative_slot(
        &mut self,
        id: ConnectionId,
        slot: game::ContainerSlot,
    ) -> bool {
        let p = &self.players[&id];
        if slot.window == 0x7a || (!p.survival && p.container.is_none()) {
            return false;
        }
        if p.container.is_some() && !self.container_valid(id) {
            self.close_container(id, true);
            self.reject_transfer(id);
            return true;
        }
        if self.select_enchantment(id, slot) {
            return true;
        }
        let p = &self.players[&id];
        let address = match (slot.window, slot.slot) {
            (0, 0..=35) => Address::Backpack(slot.slot as u8),
            (0x78, 0..=3) => Address::Armor(slot.slot as u8),
            (window, index)
                if p.container.as_ref().is_some_and(|o| o.window == window)
                    && self
                        .session_items(id)
                        .is_some_and(|(_, v)| (index as usize) < v.len()) =>
            {
                Address::Container(index as u8)
            }
            _ => {
                self.reject_transfer(id);
                return true;
            }
        };
        if !catalog::allowed(slot.item)
            || matches!(address,Address::Armor(i) if slot.item.id!=0 && catalog::armor_slot(slot.item.id)!=Some(i as usize))
        {
            self.reject_transfer(id);
            return true;
        }
        let before = self.read_address(id, address).expect("endereço validado");
        let vehicle = self.players[&id].container.as_ref().and_then(|o| o.vehicle);
        let equine = self.players[&id].container.as_ref().and_then(|o| o.entity);
        if let Address::Container(index) = address
            && equine.is_some()
            && !self.equine_slot_allowed(id, index as usize, slot.item)
        {
            self.reject_transfer(id);
            return true;
        }
        if equine.is_none() && vehicle.is_none() {
            if let Address::Container(index) = address {
                let open = self.players[&id]
                    .container
                    .as_ref()
                    .expect("janela validada");
                let c = self
                    .container_at(open.positions[0])
                    .expect("recipiente residente");
                if c.kind == ContainerKind::Furnace
                    && slot.item.id != 0
                    && match index {
                        0 => furnace::smelt(slot.item).is_none(),
                        1 => furnace::fuel(slot.item).is_none(),
                        2 => {
                            slot.item.id != before.id
                                || slot.item.data != before.data
                                || slot.item.count > before.count
                        }
                        _ => true,
                    }
                {
                    self.reject_transfer(id);
                    return true;
                }
            }
            if let Address::Container(index) = address {
                let c = self
                    .container_at(
                        self.players[&id]
                            .container
                            .as_ref()
                            .expect("janela válida")
                            .positions[0],
                    )
                    .expect("tile residente");
                if !machines::accepts(c.kind, index as usize, slot.item, before) {
                    self.reject_transfer(id);
                    return true;
                }
            }
        }
        let player = self.players.get_mut(&id).expect("jogador existe");
        let transfer = player.transfer.get_or_insert_with(|| PendingTransfer {
            since: self.now,
            changes: BTreeMap::new(),
        });
        if transfer.changes.len() >= MAX_TRANSFERS && !transfer.changes.contains_key(&address) {
            self.reject_transfer(id);
            return true;
        }
        transfer
            .changes
            .entry(address)
            .and_modify(|v| v.1 = slot.item)
            .or_insert((before, slot.item));
        transfer.changes.retain(|_, (a, b)| a != b);
        let mut balance: BTreeMap<_, i32> = BTreeMap::new();
        for (before, after) in transfer.changes.values() {
            for (item, sign) in [(*before, -1), (*after, 1)] {
                if item.id != 0 {
                    *balance.entry(item.identity()).or_default() += sign * i32::from(item.count);
                }
            }
        }
        if balance.values().any(|value| *value != 0) {
            return true;
        }
        let transfer = player.transfer.take().expect("lote completo");
        if transfer
            .changes
            .iter()
            .any(|(address, (before, _))| self.read_address(id, *address) != Some(*before))
        {
            self.reject_transfer(id);
            return true;
        }
        let changes: Vec<_> = transfer
            .changes
            .iter()
            .map(|(address, (before, after))| InventoryChange {
                area: match address {
                    Address::Backpack(_) => InventoryArea::Backpack,
                    Address::Armor(_) => InventoryArea::Armor,
                    Address::Container(_) => InventoryArea::Container,
                },
                slot: match address {
                    Address::Backpack(i) | Address::Armor(i) | Address::Container(i) => *i,
                },
                before: transactions::item(*before),
                after: transactions::item(*after),
            })
            .collect();
        let vehicle = self.players[&id].container.as_ref().and_then(|o| o.vehicle);
        if let Some(entity) = vehicle {
            let before = self.dynamics.entities[&entity]
                .vehicle
                .as_ref()
                .unwrap()
                .items
                .clone();
            let mut after = before.clone();
            for (address, (_, item)) in &transfer.changes {
                if let Address::Container(i) = address {
                    after[*i as usize] = inventory::stored(*item);
                }
            }
            if !self.authorize_vehicle_inventory(Some(id), entity, &before, &after) {
                self.reject_transfer(id);
                return true;
            }
        }
        if !self.authorize_inventory(id, InventoryAction::Transfer, &changes) {
            self.reject_transfer(id);
            return true;
        }
        let positions = self.players[&id]
            .container
            .as_ref()
            .map(|o| o.positions.clone())
            .unwrap_or_default();
        let furnace_extraction = if equine.is_none()
            && vehicle.is_none()
            && positions.len() == 1
            && self
                .container_at(positions[0])
                .is_some_and(|c| c.kind == ContainerKind::Furnace)
        {
            transfer
                .changes
                .get(&Address::Container(2))
                .and_then(|(before, after)| {
                    (before.count > after.count).then_some((*before, before.count - after.count))
                })
        } else {
            None
        };
        for (address, (_, after)) in transfer.changes {
            match address {
                Address::Backpack(i) => {
                    self.players.get_mut(&id).expect("jogador existe").inventory[i as usize] = after
                }
                Address::Armor(i) => {
                    self.players.get_mut(&id).expect("jogador existe").armor[i as usize] = after
                }
                Address::Container(i) => {
                    if let Some(entity) = vehicle {
                        self.dynamics
                            .entities
                            .get_mut(&entity)
                            .unwrap()
                            .vehicle
                            .as_mut()
                            .unwrap()
                            .items[i as usize] = inventory::stored(after);
                        self.dynamics.dirty = true;
                        continue;
                    }
                    if let Some(entity) = equine {
                        self.commit_equine_slot(entity, i as usize, after);
                        continue;
                    }
                    let index = i as usize;
                    let (part, slot) = if positions.len() == 2 {
                        (index / 27, index % 27)
                    } else {
                        (0, index)
                    };
                    let position = positions[part];
                    if let Some(station) =
                        self.players.get_mut(&id).and_then(|p| p.station.as_mut())
                    {
                        station.items[slot] = inventory::stored(after);
                        continue;
                    }
                    let c = self
                        .container_at_mut(position)
                        .expect("recipiente residente");
                    if c.kind == ContainerKind::Furnace
                        && slot == 0
                        && (c.items[0].id != after.id || c.items[0].data != after.data)
                    {
                        c.cook = 0;
                    }
                    c.items[slot] = inventory::stored(after);
                    self.touch_container(position);
                }
            }
        }
        if let Some((output, count)) = furnace_extraction {
            let xp = furnace::extracted_experience(output, count, (random::next() % 1000) as u16);
            if xp > 0 && self.players[&id].survival {
                self.grant_experience(id, xp);
            }
        }
        self.checkpoint_inventory(id);
        self.checkpoint_extras();
        if let Some(entity) = vehicle {
            self.notify_vehicle(entity);
        }
        if let Some(entity) = equine {
            let e = self.dynamics.entities[&entity].clone();
            self.publish_equine_equipment(&e);
            self.sync_container(id);
        }
        for position in positions {
            self.notify_container(position);
        }
        if self.players.contains_key(&id) {
            self.resync_inventory(id);
        }
        if let Some(p) = self.players.get(&id) {
            let armor = p.armor;
            let held = game::equipment(id.0, p.held_item(), p.hotbar[p.selected], p.selected as u8);
            self.broadcast_others(id, held);
            self.broadcast_others(id, game::armor_equipment(id.0, &armor));
            if !self.send(id, game::armor_equipment(0, &armor)) {
                self.pending_kicks.insert(id);
            }
        }
        true
    }
    pub(super) fn touch_container(&mut self, position: [i32; 3]) {
        let pos = ChunkPos::from_block(position[0], position[2]);
        let revision = self
            .world
            .touch(pos)
            .expect("recipiente só muda em chunk residente");
        // Somente a tile mudou; o buffer comprimido de terreno permanece válido.
        if let Some((rev, _)) = self.wire.get_mut(&pos)
            && *rev == revision - 1
        {
            *rev = revision;
        }
    }
    pub(super) fn remove_container(&mut self, position: [i32; 3]) {
        let count = self.dynamics.legacy.tiles.len();
        self.dynamics
            .legacy
            .tiles
            .retain(|t| t.position != position);
        self.dynamics.dirty |= count != self.dynamics.legacy.tiles.len();
        self.furnace_positions.remove(&position);
        self.furnace_clock.remove(&position);
        let pair = self.chest_pair(position);
        let viewers: Vec<_> = self
            .players
            .iter()
            .filter(|(_, p)| {
                p.container
                    .as_ref()
                    .is_some_and(|o| o.positions.contains(&position))
            })
            .map(|(id, _)| *id)
            .collect();
        for id in viewers {
            self.close_container(id, true);
            if self.players.contains_key(&id) {
                self.resync_inventory(id);
            }
        }
        if let Some(entries) = self
            .containers
            .get_mut(&ChunkPos::from_block(position[0], position[2]))
        {
            entries.retain(|c| c.position != position);
        }
        if let Some(pair) = pair {
            self.publish_container_tile(pair);
        }
    }
    pub(super) fn container_break_items(&self, position: [i32; 3]) -> Vec<ItemStack> {
        if self
            .container_at(position)
            .is_some_and(|c| c.kind == aetheris_storage::ContainerKind::ItemFrame)
            && !self.legacy_frame_drop(position)
        {
            return Vec::new();
        }
        self.container_at(position).map_or_else(Vec::new, |c| {
            c.items
                .iter()
                .copied()
                .map(inventory::item)
                .filter(|i| i.id != 0)
                .collect()
        })
    }
    pub(super) fn tick_containers(&mut self) {
        let ids: Vec<_> = self.players.keys().copied().collect();
        for id in ids {
            if self.players[&id].phase == Phase::Spawned && self.players[&id].container.is_none() {
                self.return_station_items(id);
            }
            if self.players[&id].container.is_some() && !self.container_valid(id) {
                self.close_container(id, true);
                self.reject_transfer(id);
            }
            if self.players.get(&id).is_some_and(|p| {
                p.transfer.as_ref().is_some_and(|t| {
                    self.now.saturating_duration_since(t.since) >= TRANSFER_TIMEOUT
                })
            }) {
                self.reject_transfer(id);
            }
        }
        self.tick_redstone();
        self.tick_furnaces();
        self.tick_machines();
        self.tick_stations();
    }
}

#[cfg(test)]
mod machine_tests;
