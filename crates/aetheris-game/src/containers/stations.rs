//! Estações autoritativas: custo conhecido, receita derivada e XP no mesmo journal.
use super::*;
pub(crate) fn xp_at(level: u32) -> u32 {
    if level <= 16 {
        level * level + 6 * level
    } else if level <= 31 {
        (5 * level * level - 81 * level + 720) / 2
    } else {
        (9 * level * level + 4440 - 325 * level) / 2
    }
}
pub(crate) fn level(xp: u32) -> u32 {
    let mut low = 0;
    let mut high = 1024;
    while low + 1 < high {
        let middle = (low + high) / 2;
        if xp_at(middle) <= xp {
            low = middle;
        } else {
            high = middle;
        }
    }
    low
}
fn material(id: u16) -> u16 {
    match id {
        268..=271 | 290 => 5,
        272..=275 | 291 => 4,
        256..=258 | 267 | 292 | 302..=309 => 265,
        276..=279 | 293 | 310..=313 => 264,
        283..=286 | 294 | 314..=317 => 266,
        298..=301 => 334,
        _ => 0,
    }
}
fn applicable(id: u16, enchantment: usize) -> bool {
    if id == 403 {
        return true;
    }
    let armor = catalog::armor_slot(id);
    let sword = matches!(id, 267 | 268 | 272 | 276 | 283);
    let axe = matches!(id, 258 | 271 | 275 | 279 | 286);
    let tool = matches!(id,256..=258|269..=271|273..=275|277..=279|284..=286|359);
    match enchantment {
        0 | 1 | 3 | 4 | 5 => armor.is_some(),
        2 | 7 => armor == Some(3),
        6 | 8 => armor == Some(0),
        9..=11 => sword || axe,
        12..=14 => sword,
        15 | 16 | 18 => tool,
        17 => catalog::durability(id).is_some() || id == 346,
        19..=22 => id == 261,
        23 | 24 => id == 346,
        _ => false,
    }
}
fn conflict(levels: &[u8; 25], index: usize) -> bool {
    let group: &[usize] = match index {
        0 | 1 | 3 | 4 => &[0, 1, 3, 4],
        9..=11 => &[9, 10, 11],
        16 | 18 => &[16, 18],
        _ => &[],
    };
    group
        .iter()
        .any(|other| *other != index && levels[*other] != 0)
}
/// Retorna cópia de slots e custo em níveis, sem mutar nenhum participante.
fn operation(
    kind: ContainerKind,
    items: &[aetheris_storage::StoredItem],
) -> Option<(Vec<aetheris_storage::StoredItem>, u32)> {
    let input = inventory::item(items[0]);
    if input.id == 0 {
        return None;
    }
    let mut output = input;
    let mut next = items.to_vec();
    if kind != ContainerKind::Anvil || items[2].id != 0 || input.count != 1 {
        return None;
    }
    let second = inventory::item(items[1]);
    if second.id == 0 {
        return None;
    }
    let mut cost = 1;
    let mut used = 1;
    if second.id == input.id && second.id != 403 {
        let durability = catalog::durability(input.id)?;
        let repair = durability.saturating_sub(input.data)
            + durability.saturating_sub(second.data)
            + durability * 12 / 100;
        output.data = durability.saturating_sub(repair);
    } else if second.id == material(input.id) && input.data > 0 {
        let repair = (catalog::durability(input.id)? / 4).max(1);
        used = (input.data.div_ceil(repair) as u8).min(second.count);
        output.data = input.data.saturating_sub(repair * u16::from(used));
        cost += u32::from(used);
    } else if second.id != 403 {
        return None;
    }
    for (index, other) in second.enchantments.into_iter().enumerate() {
        if other == 0
            || !applicable(input.id, index)
            || (input.id != 403 && conflict(&output.enchantments, index))
        {
            continue;
        }
        let current = output.enchantments[index];
        let cap = match index {
            0..=4 => 4,
            5 | 6 | 14 | 17 | 18 | 23 | 24 => 3,
            9..=11 | 15 | 19 => 5,
            12 | 13 | 20 => 2,
            _ => 1,
        };
        let value = if current == other {
            current + 1
        } else {
            current.max(other)
        }
        .min(cap);
        output.enchantments[index] = value;
        cost += u32::from(value);
    }
    if output == input || !catalog::allowed(output) {
        return None;
    }
    next[0] = Default::default();
    next[1].count -= used;
    if next[1].count == 0 {
        next[1] = Default::default();
    }
    next[2] = inventory::stored(output);
    (cost < 40).then_some((next, cost))
}
fn named_operation(
    items: &[aetheris_storage::StoredItem],
    name: [u8; 32],
) -> Option<(Vec<aetheris_storage::StoredItem>, u32)> {
    let input = inventory::item(items[0]);
    if input.id == 0 {
        return None;
    }
    let (mut next, mut cost) = if let Some(op) = operation(ContainerKind::Anvil, items) {
        op
    } else if items[1].id == 0 && input.name != name {
        let mut next = items.to_vec();
        next[0] = Default::default();
        next[2] = items[0];
        (next, 0)
    } else {
        return None;
    };
    if input.name != name {
        next[2].name = name;
        cost += 1;
    }
    if cost >= 40 || !catalog::allowed(inventory::item(next[2])) {
        return None;
    }
    Some((next, cost))
}
impl Game {
    pub(in crate::containers) fn tick_stations(&mut self) {
        let ids: Vec<_> = self
            .players
            .iter()
            .filter(|(_, p)| p.phase == Phase::Spawned && p.container.is_some())
            .map(|(id, _)| *id)
            .collect();
        for id in ids {
            self.refresh_enchantment_offers(id, false);
        }
    }
    pub(in crate::containers) fn anvil_preview(&self, id: ConnectionId, items: &mut [ItemStack]) {
        let p = &self.players[&id];
        let Some(station) = p
            .station
            .as_ref()
            .filter(|s| s.kind == ContainerKind::Anvil as u8)
        else {
            return;
        };
        if let Some((next, cost)) = operation(ContainerKind::Anvil, &station.items)
            && (!p.survival || level(p.experience) >= cost)
        {
            items[2] = inventory::item(next[2]);
        }
    }
    /// CraftingEvent histórico; a janela 255 só é aceita com uma bigorna atual válida.
    pub(crate) fn craft_anvil(&mut self, id: ConnectionId, request: &game::CraftingEvent) -> bool {
        let p = &self.players[&id];
        let Some(open) = p.container.as_ref() else {
            return false;
        };
        let Some(station) = p
            .station
            .as_ref()
            .filter(|s| s.kind == ContainerKind::Anvil as u8)
        else {
            return false;
        };
        let valid_window = request.window == open.window || request.window == 255;
        let before = station.items.clone();
        let operation = request
            .output
            .first()
            .and_then(|item| named_operation(&before, item.name));
        let mut backpack = p.inventory;
        let old_level = level(p.experience);
        let survival = p.survival;
        let allowed_rate = self.players.get_mut(&id).is_some_and(|p| {
            p.actions.refill(self.now);
            p.actions.spend(1.0)
        });
        if !valid_window || !allowed_rate || !self.container_valid(id) {
            self.reject_transfer(id);
            return true;
        }
        let Some((mut next, cost)) = operation else {
            self.reject_transfer(id);
            return true;
        };
        let output = inventory::item(next[2]);
        if request.output.as_slice() != [output]
            || (survival && old_level < cost)
            || !insert(&mut backpack, output)
        {
            self.reject_transfer(id);
            return true;
        }
        // O resultado só existe na mochila depois da confirmação; nunca no snapshot da estação.
        next[2] = Default::default();
        let mut changes = transactions::differences(&self.players[&id].inventory, &backpack);
        changes.extend(
            before
                .iter()
                .zip(&next)
                .enumerate()
                .filter(|(_, (a, b))| a != b)
                .map(|(slot, (a, b))| InventoryChange {
                    area: InventoryArea::Container,
                    slot: slot as u8,
                    before: transactions::item(inventory::item(*a)),
                    after: transactions::item(inventory::item(*b)),
                }),
        );
        if !self.authorize_inventory(id, InventoryAction::Crafting, &changes) {
            self.reject_transfer(id);
            return true;
        }
        let p = self.players.get_mut(&id).expect("operador residente");
        p.transfer = None;
        p.inventory = backpack;
        p.station.as_mut().expect("custódia validada").items = next;
        if survival {
            p.experience -= xp_at(old_level) - xp_at(old_level - cost);
        }
        self.checkpoint_inventory(id);
        self.checkpoint_extras();
        self.sync_experience(id);
        self.resync_inventory(id);
        self.sync_container(id);
        true
    }
    pub(crate) fn sync_experience(&mut self, id: ConnectionId) {
        let Some(p) = self.players.get(&id) else {
            return;
        };
        let xp = p.experience;
        let level = level(xp);
        let progress = (xp - xp_at(level)) as f32 / (xp_at(level + 1) - xp_at(level)).max(1) as f32;
        self.send_checked(
            id,
            game::dynamic_attribute("player.level", 0.0, 1024.0, level as f32),
        );
        self.send_checked(
            id,
            game::dynamic_attribute("player.experience", 0.0, 1.0, progress),
        );
    }
    /// Acrescenta XP finito a um jogador e agenda persistência no mesmo journal.
    pub fn grant_experience(&mut self, id: ConnectionId, amount: u32) -> bool {
        let Some(p) = self.players.get_mut(&id) else {
            return false;
        };
        if p.phase != Phase::Spawned {
            return false;
        }
        p.experience = p.experience.saturating_add(amount).min(1_000_000);
        self.sync_experience(id);
        self.checkpoint_extras();
        true
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn anvil_combines_books_but_rejects_inapplicable_and_conflicting_enchantments() {
        let mut items = vec![aetheris_storage::StoredItem::default(); 3];
        items[0] = aetheris_storage::StoredItem {
            id: 403,
            count: 1,
            ..Default::default()
        };
        items[0].enchantments[9] = 1;
        items[1] = items[0];
        let (next, _) = operation(ContainerKind::Anvil, &items).unwrap();
        assert_eq!(next[2].enchantments[9], 2);
        items[0] = aetheris_storage::StoredItem {
            id: 267,
            count: 1,
            ..Default::default()
        };
        items[1].enchantments = [0; 25];
        items[1].enchantments[19] = 1;
        assert!(operation(ContainerKind::Anvil, &items).is_none());
        items[0].enchantments[9] = 2;
        items[1].enchantments = [0; 25];
        items[1].enchantments[10] = 2;
        assert!(operation(ContainerKind::Anvil, &items).is_none());
        items[0] = aetheris_storage::StoredItem {
            id: 310,
            count: 1,
            ..Default::default()
        };
        items[0].enchantments[0] = 1;
        items[1].enchantments = [0; 25];
        items[1].enchantments[1] = 2;
        assert!(operation(ContainerKind::Anvil, &items).is_none());
    }
    #[test]
    fn xp_boundaries_repair_cost_and_enchantment_output_are_derived() {
        for l in 0..100 {
            assert_eq!(level(xp_at(l)), l);
            assert_eq!(level(xp_at(l + 1) - 1), l);
        }
        let mut slots = vec![Default::default(); 3];
        slots[0] = inventory::stored(ItemStack {
            name: [0; 32],
            enchantments: [0; 25],
            id: 267,
            count: 1,
            data: 200,
        });
        slots[1] = inventory::stored(ItemStack {
            name: [0; 32],
            enchantments: [0; 25],
            id: 265,
            count: 4,
            data: 0,
        });
        let (out, cost) = operation(ContainerKind::Anvil, &slots).unwrap();
        assert_eq!(out[0].id, 0);
        assert_eq!(out[2].data, 0);
        assert_eq!(cost, 5);
        let slots = vec![
            inventory::stored(ItemStack {
                name: [0; 32],
                enchantments: [0; 25],
                id: 267,
                count: 1,
                data: 0,
            }),
            inventory::stored(ItemStack {
                name: [0; 32],
                enchantments: [0; 25],
                id: 351,
                count: 1,
                data: 4,
            }),
        ];
        assert!(operation(ContainerKind::Enchanting, &slots).is_none());
    }
}
