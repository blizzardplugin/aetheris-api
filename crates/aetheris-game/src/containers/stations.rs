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
/// Remove levels while preserving fractional progress; point subtraction can spill back a level.
pub(in crate::containers) fn spend_levels(xp: u32, cost: u32) -> Option<u32> {
    let old = level(xp);
    let new = old.checked_sub(cost)?;
    let progress = u64::from(xp - xp_at(old));
    let old_span = u64::from(xp_at(old + 1) - xp_at(old));
    let new_span = u64::from(xp_at(new + 1) - xp_at(new));
    Some(xp_at(new) + (progress * new_span / old_span) as u32)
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
/// Pure plan: the server derives all costs from authoritative inputs and work history.
fn anvil_operation(
    items: &[aetheris_storage::StoredItem],
    name: Option<[u8; 32]>,
) -> Option<(Vec<aetheris_storage::StoredItem>, u32)> {
    if items.len() != 3 || items[2].id != 0 {
        return None;
    }
    let input = inventory::item(items[0]);
    let donor = inventory::item(items[1]);
    if input.id == 0 {
        return None;
    }
    let mut output = input;
    let mut extra = 0u32;
    let mut used = 0u8;
    let mut meaningful = false;
    let mut rename_only = true;
    if donor.id != 0 {
        if input.count != 1 {
            return None;
        }
        let book = donor.id == 403 && donor.enchantments.iter().any(|l| *l > 0);
        if donor.id == material(input.id) && input.data > 0 {
            let repair = (catalog::durability(input.id)?.saturating_sub(1) / 4).max(1);
            used = (input.data.div_ceil(repair)).min(u16::from(donor.count)) as u8;
            output.data = input.data.saturating_sub(repair * u16::from(used));
            extra = u32::from(used);
            meaningful = true;
            rename_only = false;
        } else {
            if !book && donor.id != input.id {
                return None;
            }
            if !book {
                let durability = catalog::durability(input.id)?.saturating_sub(1);
                let repair = durability.saturating_sub(input.data)
                    + durability.saturating_sub(donor.data)
                    + durability * 12 / 100;
                let damage = durability.saturating_sub(repair);
                if damage < input.data {
                    output.data = damage;
                    extra = 2;
                    meaningful = true;
                    rename_only = false;
                }
            }
            let mut accepted = false;
            let mut rejected = false;
            for (id, level) in donor
                .enchantments
                .into_iter()
                .enumerate()
                .filter(|(_, l)| *l > 0)
            {
                if !crate::enchantments::applicable(input.id, id, false) {
                    rejected = true;
                    continue;
                }
                let conflicts = output
                    .enchantments
                    .iter()
                    .enumerate()
                    .filter(|(other, l)| {
                        **l > 0 && *other != id && !crate::enchantments::compatible(id, *other)
                    })
                    .count() as u32;
                if conflicts > 0 {
                    extra = extra.saturating_add(conflicts);
                    rejected = true;
                    continue;
                }
                let current = output.enchantments[id];
                let value = if current == level {
                    current.saturating_add(1)
                } else {
                    current.max(level)
                }
                .min(crate::enchantments::MAX_LEVEL[id]);
                let factor = match crate::enchantments::WEIGHT[id] {
                    10 => 1,
                    5 => 2,
                    2 => 4,
                    _ => 8,
                };
                let factor = if book { (factor / 2).max(1) } else { factor };
                extra = extra.saturating_add(factor * u32::from(value));
                output.enchantments[id] = value;
                accepted = true;
                meaningful = true;
                rename_only = false;
            }
            if rejected && !accepted && !meaningful {
                return None;
            }
            if !meaningful {
                return None;
            }
            used = 1;
        }
    }
    if let Some(name) = name
        && name != input.name
    {
        output.name = name;
        extra = extra.saturating_add(1);
        meaningful = true;
    }
    if !meaningful || extra == 0 {
        return None;
    }
    let prior = input.repair_cost.saturating_add(donor.repair_cost);
    let mut cost = prior.saturating_add(extra);
    if rename_only {
        cost = cost.min(39);
    } else {
        output.repair_cost = input
            .repair_cost
            .max(donor.repair_cost)
            .saturating_mul(2)
            .saturating_add(1)
            .min(i32::MAX as u32);
    }
    if !catalog::allowed(output) {
        return None;
    }
    let mut next = items.to_vec();
    next[0] = Default::default();
    if used > 0 {
        next[1].count -= used;
        if next[1].count == 0 {
            next[1] = Default::default();
        }
    }
    next[2] = inventory::stored(output);
    Some((next, cost))
}
fn operation(
    kind: ContainerKind,
    items: &[aetheris_storage::StoredItem],
) -> Option<(Vec<aetheris_storage::StoredItem>, u32)> {
    if kind != ContainerKind::Anvil {
        return None;
    }
    anvil_operation(items, None)
}
fn named_operation(
    items: &[aetheris_storage::StoredItem],
    name: [u8; 32],
) -> Option<(Vec<aetheris_storage::StoredItem>, u32)> {
    anvil_operation(items, Some(name))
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
    pub(in crate::containers) fn anvil_cost(&self, id: ConnectionId) -> Option<u16> {
        let station = self
            .players
            .get(&id)?
            .station
            .as_ref()
            .filter(|s| s.kind == ContainerKind::Anvil as u8)?;
        Some(
            operation(ContainerKind::Anvil, &station.items)
                .map_or(0, |(_, cost)| cost.min(u32::from(u16::MAX)) as u16),
        )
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
            && (!p.survival || cost < 40)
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
            || (survival && (cost >= 40 || old_level < cost))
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
        let position = self.players[&id]
            .container
            .as_ref()
            .and_then(|o| o.positions.first())
            .copied()
            .expect("open anvil");
        let wear = if survival && crate::random::next() % 100 < 12 {
            let Some(old) = self.world.resident_block(position).filter(|b| b.id == 145) else {
                self.reject_transfer(id);
                return true;
            };
            let damage = (old.data >> 2) + 1;
            let after = if damage >= 3 {
                Block::default()
            } else {
                Block {
                    id: 145,
                    data: (old.data & 3) | (damage << 2),
                }
            };
            Some(aetheris_plugin_api::block_updates::BlockChange {
                position,
                before: [old.id, old.data],
                after: [after.id, after.data],
            })
        } else {
            None
        };
        if !self.authorize_inventory(id, InventoryAction::Crafting, &changes)
            || wear.is_some_and(|c| {
                !self.authorize_block_changes(
                    Some(id),
                    aetheris_plugin_api::block_updates::BlockUpdateCause::Anvil,
                    &[c],
                )
            })
        {
            self.reject_transfer(id);
            return true;
        }
        if let Some(c) = wear
            && self
                .world
                .apply_blocks(&[(
                    position,
                    Block {
                        id: c.before[0],
                        data: c.before[1],
                    },
                    Block {
                        id: c.after[0],
                        data: c.after[1],
                    },
                )])
                .is_err()
        {
            self.reject_transfer(id);
            return true;
        }
        let p = self.players.get_mut(&id).expect("operador residente");
        p.transfer = None;
        p.inventory = backpack;
        p.station.as_mut().expect("custódia validada").items = next;
        if survival {
            p.experience = spend_levels(p.experience, cost).expect("affordable level cost");
        }
        if let Some(c) = wear {
            self.wire
                .remove(&ChunkPos::from_block(position[0], position[2]));
            self.publish_block(
                position[0],
                position[1] as u8,
                position[2],
                Block {
                    id: c.after[0],
                    data: c.after[1],
                },
                None,
            );
        }
        self.checkpoint_inventory(id);
        self.checkpoint_extras();
        self.sync_experience(id);
        self.resync_inventory(id);
        self.sync_container(id);
        if wear.is_some_and(|c| c.after[0] == 0) {
            self.close_container(id, true);
            self.remove_container(position);
        }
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
            properties: Default::default(),
            repair_cost: 0,
            name: [0; 32],
            enchantments: [0; 25],
            id: 267,
            count: 1,
            data: 200,
        });
        slots[1] = inventory::stored(ItemStack {
            properties: Default::default(),
            repair_cost: 0,
            name: [0; 32],
            enchantments: [0; 25],
            id: 265,
            count: 4,
            data: 0,
        });
        let (out, cost) = operation(ContainerKind::Anvil, &slots).unwrap();
        assert_eq!(out[0].id, 0);
        assert_eq!(out[2].data, 0);
        assert_eq!(cost, 4);
        let slots = vec![
            inventory::stored(ItemStack {
                properties: Default::default(),
                repair_cost: 0,
                name: [0; 32],
                enchantments: [0; 25],
                id: 267,
                count: 1,
                data: 0,
            }),
            inventory::stored(ItemStack {
                properties: Default::default(),
                repair_cost: 0,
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

#[cfg(test)]
mod rule_tests {
    use super::*;
    fn item(id: u16, data: u16, work: u32) -> aetheris_storage::StoredItem {
        aetheris_storage::StoredItem {
            id,
            count: 1,
            data,
            repair_cost: work,
            ..Default::default()
        }
    }
    #[test]
    fn material_repair_consumes_only_used_units_and_accumulates_prior_work() {
        let mut input = item(267, 100, 0);
        let donor = aetheris_storage::StoredItem {
            count: 4,
            ..item(265, 0, 0)
        };
        for (cost, next_work) in [(2, 1), (3, 3), (5, 7), (9, 15), (17, 31), (33, 63)] {
            let (out, actual) = anvil_operation(&[input, donor, Default::default()], None).unwrap();
            assert_eq!(actual, cost);
            assert_eq!(out[2].repair_cost, next_work);
            assert_eq!(out[2].data, 0);
            assert_eq!(out[1].count, 2);
            input = out[2];
            input.data = 100;
        }
        let (_, cost) = anvil_operation(&[input, donor, Default::default()], None).unwrap();
        assert_eq!(cost, 65);
    }
    #[test]
    fn books_use_half_rarity_cost_and_equal_levels_upgrade_with_caps() {
        let mut target = item(276, 0, 3);
        target.enchantments[9] = 3;
        let mut donor = item(403, 0, 7);
        donor.enchantments[9] = 3;
        let (next, cost) = anvil_operation(&[target, donor, Default::default()], None).unwrap();
        assert_eq!(cost, 14);
        assert_eq!(next[2].enchantments[9], 4);
        assert_eq!(next[2].repair_cost, 15);
        donor.enchantments = [0; 25];
        donor.enchantments[16] = 1;
        assert!(anvil_operation(&[target, donor, Default::default()], None).is_none());
    }
    #[test]
    fn incompatible_damage_and_silk_fortune_books_do_not_destroy_inputs() {
        let mut target = item(276, 0, 0);
        target.enchantments[9] = 2;
        let mut donor = item(403, 0, 0);
        donor.enchantments[10] = 3;
        assert!(anvil_operation(&[target, donor, Default::default()], None).is_none());
        target = item(278, 0, 0);
        target.enchantments[16] = 1;
        donor.enchantments = [0; 25];
        donor.enchantments[18] = 3;
        assert!(anvil_operation(&[target, donor, Default::default()], None).is_none());
        donor.enchantments[17] = 3;
        let (next, cost) = anvil_operation(&[target, donor, Default::default()], None).unwrap();
        assert_eq!(next[2].enchantments[16], 1);
        assert_eq!(next[2].enchantments[18], 0);
        assert_eq!(next[2].enchantments[17], 3);
        assert_eq!(cost, 4);
    }
    #[test]
    fn rename_only_caps_at_39_preserves_history_and_combination_adds_both_histories() {
        let mut name = [0; 32];
        name[..6].copy_from_slice(b"Brasil");
        let target = item(267, 200, 127);
        let (out, cost) = anvil_operation(
            &[target, Default::default(), Default::default()],
            Some(name),
        )
        .unwrap();
        assert_eq!(cost, 39);
        assert_eq!(out[2].repair_cost, 127);
        assert_eq!(out[2].data, 200);
        assert_eq!(out[2].name, name);
        let (out, cost) = anvil_operation(
            &[item(267, 200, 3), item(267, 200, 7), Default::default()],
            None,
        )
        .unwrap();
        assert_eq!(cost, 12);
        assert_eq!(out[2].repair_cost, 15);
        assert!(out[2].data < 200);
    }
    #[test]
    fn paying_levels_preserves_fraction_and_cannot_spill_into_an_extra_level() {
        for level_before in 1..80 {
            for cost in 1..=level_before {
                let span = xp_at(level_before + 1) - xp_at(level_before);
                let xp = xp_at(level_before) + span - 1;
                let paid = spend_levels(xp, cost).unwrap();
                assert_eq!(level(paid), level_before - cost);
                let new_span = xp_at(level_before - cost + 1) - xp_at(level_before - cost);
                let before_fraction = f64::from(span - 1) / f64::from(span);
                let after_fraction =
                    f64::from(paid - xp_at(level_before - cost)) / f64::from(new_span);
                assert!((before_fraction - after_fraction).abs() <= 1.0 / f64::from(new_span));
            }
        }
        assert_eq!(spend_levels(0, 1), None);
    }
    #[test]
    fn lower_book_level_still_charges_the_result_level_and_accumulates_work() {
        let mut target = item(267, 0, 0);
        target.enchantments[9] = 5;
        let mut donor = item(403, 0, 0);
        donor.enchantments[9] = 1;
        let (next, cost) = anvil_operation(&[target, donor, Default::default()], None).unwrap();
        assert_eq!(cost, 5);
        assert_eq!(next[2].enchantments[9], 5);
        assert_eq!(next[2].repair_cost, 1);
        assert_eq!(next[1].id, 0);
    }
}
