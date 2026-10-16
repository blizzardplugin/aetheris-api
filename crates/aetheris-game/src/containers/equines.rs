//! Janela de equino: custódia na entidade, propostas conservativas e autorização antes do commit.
use super::*;
use aetheris_storage::{EquineEquipment, StoredEntity};

pub(super) fn equipment(e: &StoredEntity) -> EquineEquipment {
    e.mob
        .as_ref()
        .and_then(|m| m.equipment.clone())
        .unwrap_or_else(|| EquineEquipment {
            saddle: if e.mob.as_ref().and_then(|m| m.saddled) == Some(true) {
                inventory::stored(ItemStack {
                    id: 329,
                    count: 1,
                    ..Default::default()
                })
            } else {
                Default::default()
            },
            ..Default::default()
        })
}
impl Game {
    pub(crate) fn is_entity_equipment_open(&self, entity: u64) -> bool {
        self.players.values().any(|p| {
            p.container
                .as_ref()
                .is_some_and(|o| o.entity == Some(entity))
        })
    }
    pub(crate) fn equine_equipment_advisory(&mut self, id: ConnectionId, entity: u64) -> bool {
        let Some(e) = self.dynamics.entities.get(&entity).cloned() else {
            return false;
        };
        if !self.equine_access(id, &e)
            || !(self.players[&id]
                .container
                .as_ref()
                .is_some_and(|o| o.entity == Some(entity))
                || self.ridden_entity(id) == Some(entity))
        {
            return false;
        }
        // Espelho visual nunca concede sela/armadura nem substitui a transação de slots.
        self.sync_equine_equipment_for(id, &e);
        self.sync_container(id);
        true
    }

    pub(crate) fn equine_access(&self, id: ConnectionId, e: &StoredEntity) -> bool {
        matches!(e.kind, 23..=25)
            && !crate::entities::is_baby(e)
            && self.creature_access(id, e)
            && e.mob.as_ref().and_then(|m| m.companion).is_some_and(|c| {
                self.players[&id]
                    .identity
                    .as_ref()
                    .is_some_and(|i| inventory::key(i) == c.owner)
            })
    }
    pub(crate) fn equine_interaction(&mut self, id: ConnectionId, target: u64) -> bool {
        let Some(e) = self
            .dynamics
            .entities
            .get(&target)
            .cloned()
            .filter(|e| matches!(e.kind, 23..=25))
        else {
            return false;
        };
        let p = &self.players[&id];
        // Alimentar montado conserva o pipeline de cura/criação já existente.
        let riding = self.ridden_entity(id) == Some(target);
        let feeding = matches!(p.held_item().id, 260 | 296 | 353 | 322 | 396);
        if (p.flags & game::ENTITY_FLAG_SNEAKING != 0 || (riding && !feeding))
            && e.mob.as_ref().is_some_and(|m| m.companion.is_some())
        {
            self.open_equine(id, target);
            return true;
        }
        match p.held_item().id {
            416..=419 | 54 => {
                self.equip_equine_item(id, target);
                true
            }
            _ => false,
        }
    }
    pub(crate) fn equip_equine_item(&mut self, id: ConnectionId, target: u64) {
        let Some(mut e) = self.dynamics.entities.get(&target).cloned() else {
            return;
        };
        if !self.equine_access(id, &e) {
            return;
        }
        let p = &self.players[&id];
        let held = p.held_item();
        let mut next = p.inventory;
        let mut eq = equipment(&e);
        let operation = match held.id {
            329 if eq.saddle.id == 0 && held.data == 0 => AnimalInteraction::Saddle,
            416..=419 if e.kind == 23 && held.data == 0 => AnimalInteraction::Equipment,
            54 if matches!(e.kind, 24 | 25) && !eq.chested && held.data == 0 => {
                AnimalInteraction::Chest
            }
            _ => return,
        };
        if p.survival {
            let Some(slot) = p.hotbar[p.selected] else {
                return;
            };
            next[slot as usize].count -= 1;
            if next[slot as usize].count == 0 {
                next[slot as usize] = ItemStack::default();
            }
        }
        if held.id == 54 {
            eq.chested = true;
            eq.chest = Some(inventory::stored(ItemStack { count: 1, ..held }));
            eq.cargo = vec![Default::default(); 15];
        } else {
            let incoming = inventory::stored(ItemStack { count: 1, ..held });
            let previous = if held.id == 329 {
                std::mem::replace(&mut eq.saddle, incoming)
            } else {
                std::mem::replace(&mut eq.armor, incoming)
            };
            if previous.id != 0 && !insert(&mut next, inventory::item(previous)) {
                self.resync_inventory(id);
                return;
            }
        }
        if !eq.valid(e.kind) || !self.creature_authorize(id, &e, operation, &next) {
            self.resync_inventory(id);
            return;
        }
        self.close_equine_viewers(target);
        let m = e.mob.get_or_insert_default();
        m.saddled = (eq.saddle.id != 0).then_some(true);
        m.equipment = Some(eq);
        self.players.get_mut(&id).expect("dono validado").inventory = next;
        self.dynamics.entities.insert(target, e.clone());
        self.dynamics.dirty = true;
        self.checkpoint_inventory(id);
        self.resync_inventory(id);
        self.publish_equine_equipment(&e);
    }
    pub(crate) fn open_equine(&mut self, id: ConnectionId, target: u64) {
        let Some(e) = self.dynamics.entities.get(&target).cloned() else {
            return;
        };
        if !self.equine_access(id, &e)
            || self.players.iter().any(|(other, p)| {
                *other != id
                    && p.container
                        .as_ref()
                        .is_some_and(|o| o.entity == Some(target))
            })
        {
            return;
        }
        let next = self.players[&id].inventory;
        if !self.creature_authorize(id, &e, AnimalInteraction::Equipment, &next) {
            return;
        }
        self.close_container(id, true);
        if !self.players.contains_key(&id) {
            return;
        }
        if !self.return_station_items(id) {
            return;
        }
        let p = self.players.get_mut(&id).expect("dono presente");
        let window = p.next_window;
        p.next_window = if window == 99 { 2 } else { window + 1 };
        p.workbench = None;
        p.container = Some(OpenContainer {
            vehicle: None,
            window,
            positions: Vec::new(),
            offers: None,
            entity: Some(target),
        });
        let slots = equipment(&e).items().len();
        if !self.send_checked(
            id,
            game::equine_open(window, target, slots as u16).expect("equino validado"),
        ) {
            self.pending_kicks.insert(id);
            return;
        }
        self.sync_container(id);
    }
    pub(crate) fn close_equine_viewers(&mut self, entity: u64) {
        let ids: Vec<_> = self
            .players
            .iter()
            .filter(|(_, p)| {
                p.container
                    .as_ref()
                    .is_some_and(|o| o.entity == Some(entity))
            })
            .map(|(id, _)| *id)
            .collect();
        for id in ids {
            self.close_container(id, true);
        }
    }
    pub(super) fn equine_slot_allowed(
        &self,
        id: ConnectionId,
        index: usize,
        item: ItemStack,
    ) -> bool {
        let Some(entity) = self.players[&id].container.as_ref().and_then(|o| o.entity) else {
            return false;
        };
        let Some(e) = self.dynamics.entities.get(&entity) else {
            return false;
        };
        let eq = equipment(e);
        EquineEquipment::accepts(e.kind, eq.chested, index, inventory::stored(item))
            && !(index == 0 && self.is_entity_ridden(entity) && item.id == 0)
    }
    pub(super) fn commit_equine_slot(&mut self, entity: u64, index: usize, item: ItemStack) {
        let e = self
            .dynamics
            .entities
            .get_mut(&entity)
            .expect("equino validado");
        let mut eq = equipment(e);
        match index {
            0 => eq.saddle = inventory::stored(item),
            1 => eq.armor = inventory::stored(item),
            _ => eq.cargo[index - 2] = inventory::stored(item),
        }
        let m = e.mob.get_or_insert_default();
        m.saddled = (eq.saddle.id != 0).then_some(true);
        m.equipment = Some(eq);
        self.dynamics.dirty = true;
    }
    pub(crate) fn publish_equine_equipment(&mut self, e: &StoredEntity) {
        self.creature_metadata(e);
        let ids: Vec<_> = self
            .players
            .iter()
            .filter(|(_, p)| p.seen_entities.contains(&e.id))
            .map(|(id, _)| *id)
            .collect();
        for id in ids {
            self.sync_equine_equipment_for(id, e);
        }
    }
    pub(crate) fn sync_equine_equipment_for(&mut self, id: ConnectionId, e: &StoredEntity) {
        if !matches!(e.kind, 23..=25) {
            return;
        }
        let eq = equipment(e);
        let mut armor = [ItemStack::default(); 4];
        armor[1] = inventory::item(eq.armor);
        if !self.send_checked(id, game::armor_equipment(e.id, &armor)) {
            self.pending_kicks.insert(id);
        }
    }
    pub(crate) fn mob_armor_damage(e: &StoredEntity, raw: u8) -> u8 {
        let points = match e
            .mob
            .as_ref()
            .and_then(|m| m.equipment.as_ref())
            .map(|eq| eq.armor.id)
        {
            Some(416) => 3,
            Some(417) => 5,
            Some(418) => 7,
            Some(419) => 11,
            _ => 0,
        };
        (u16::from(raw) * (25 - points)).div_ceil(25) as u8
    }
    pub(crate) fn equine_death_items(e: &StoredEntity) -> Vec<ItemStack> {
        if !matches!(e.kind, 23..=25) {
            return Vec::new();
        }
        let eq = equipment(e);
        let mut items: Vec<_> = eq
            .items()
            .into_iter()
            .filter(|i| i.id != 0)
            .map(inventory::item)
            .collect();
        if let Some(chest) = eq.chest {
            items.push(inventory::item(chest));
        }
        items
    }
}
