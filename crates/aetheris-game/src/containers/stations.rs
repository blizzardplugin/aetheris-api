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
    if kind == ContainerKind::Enchanting {
        let lapis = inventory::item(items[1]);
        if input.count != 1 || input.enchantments != [0; 25] || lapis.id != 351 || lapis.data != 4 {
            return None;
        }
        let enchant = if catalog::armor_slot(input.id).is_some() {
            0
        } else if matches!(input.id, 267 | 268 | 272 | 276 | 283) {
            9
        } else if input.id == 261 {
            19
        } else if matches!(input.id,256..=258|269..=271|273..=275|277..=279|284..=286) {
            15
        } else if input.id == 340 {
            9
        } else if catalog::durability(input.id).is_some() {
            17
        } else {
            return None;
        };
        if output.id == 340 {
            output.id = 403;
        }
        output.enchantments[enchant] = 1;
        next[0] = inventory::stored(output);
        next[1].count -= 1;
        if next[1].count == 0 {
            next[1] = Default::default();
        }
        return Some((next, 1));
    }
    if kind != ContainerKind::Anvil || items[2].id != 0 || input.count != 1 {
        return None;
    }
    let second = inventory::item(items[1]);
    if second.id == 0 {
        return None;
    }
    let mut cost = 1;
    let mut used = 1;
    if second.id == input.id {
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
        if other == 0 {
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
        if matches!(index, 9..=11) && (9..=11).any(|i| i != index && output.enchantments[i] != 0) {
            continue;
        }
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
    Some((next, cost.min(39)))
}
impl Game {
    pub(in crate::containers) fn tick_stations(&mut self) {
        let operators: Vec<_> = self
            .players
            .iter()
            .filter_map(|(id, p)| {
                p.container
                    .as_ref()
                    .filter(|_| p.phase == Phase::Spawned)
                    .and_then(|o| o.positions.first())
                    .copied()
                    .map(|position| (*id, position))
            })
            .take(64)
            .collect();
        let mut touched = BTreeSet::new();
        for (id, position) in operators {
            if !touched.insert(position) {
                continue;
            }
            let Some(c) = self.container_at(position).cloned() else {
                continue;
            };
            let Some((items, cost)) = operation(c.kind, &c.items) else {
                continue;
            };
            let p = &self.players[&id];
            let old_level = level(p.experience);
            if p.survival && old_level < cost {
                continue;
            }
            let changes: Vec<_> = c
                .items
                .iter()
                .zip(&items)
                .enumerate()
                .filter(|(_, (a, b))| a != b)
                .map(|(slot, (a, b))| InventoryChange {
                    area: InventoryArea::Container,
                    slot: slot as u8,
                    before: transactions::item(inventory::item(*a)),
                    after: transactions::item(inventory::item(*b)),
                })
                .collect();
            if !self.authorize_inventory(id, InventoryAction::Crafting, &changes) {
                continue;
            }
            if !self.commit_machine_items(&[(position, items)]) {
                continue;
            }
            let p = self.players.get_mut(&id).expect("operador residente");
            if p.survival {
                p.experience = p
                    .experience
                    .saturating_sub(xp_at(old_level) - xp_at(old_level - cost));
            }
            self.checkpoint_extras();
            self.sync_experience(id);
        }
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
    fn xp_boundaries_repair_cost_and_enchantment_output_are_derived() {
        for l in 0..100 {
            assert_eq!(level(xp_at(l)), l);
            assert_eq!(level(xp_at(l + 1) - 1), l);
        }
        let mut slots = vec![Default::default(); 3];
        slots[0] = inventory::stored(ItemStack {
            enchantments: [0; 25],
            id: 267,
            count: 1,
            data: 200,
        });
        slots[1] = inventory::stored(ItemStack {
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
                enchantments: [0; 25],
                id: 267,
                count: 1,
                data: 0,
            }),
            inventory::stored(ItemStack {
                enchantments: [0; 25],
                id: 351,
                count: 1,
                data: 4,
            }),
        ];
        let (out, cost) = operation(ContainerKind::Enchanting, &slots).unwrap();
        assert_eq!(cost, 1);
        assert_eq!(out[0].enchantments[9], 1);
        assert_eq!(out[1].id, 0);
    }
}
