//! Oferta legada enviada antes da escolha; depósito sozinho nunca encanta um item.
use super::*;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Offers {
    input: ItemStack,
    shelves: u8,
    choices: [game::EnchantmentOffer; 3],
}
fn choices(input: ItemStack, shelves: u8) -> Option<[game::EnchantmentOffer; 3]> {
    if input.count != 1 || input.enchantments != [0; 25] {
        return None;
    }
    let ids = if catalog::armor_slot(input.id).is_some() {
        [0, 1, 3]
    } else if matches!(input.id, 267 | 268 | 272 | 276 | 283 | 340) {
        [9, 10, 11]
    } else if input.id == 261 {
        [19, 20, 21]
    } else if matches!(input.id,256..=258|269..=271|273..=275|277..=279|284..=286) {
        [15, 17, 18]
    } else {
        return None;
    };
    let base = 1 + u32::from(shelves) / 2;
    let costs = [base, base * 2, (u32::from(shelves) * 2).max(3)];
    Some(std::array::from_fn(|i| {
        let cap = match ids[i] {
            0..=4 => 4,
            17 | 18 => 3,
            20 => 2,
            21 => 1,
            _ => 5,
        };
        let power = [1, 1 + shelves / 8, 1 + shelves / 5][i].min(cap);
        game::EnchantmentOffer {
            cost: costs[i],
            enchantment: ids[i],
            level: power,
        }
    }))
}
fn result(input: ItemStack, offer: game::EnchantmentOffer) -> ItemStack {
    let mut out = input;
    if out.id == 340 {
        out.id = 403;
    }
    out.enchantments[offer.enchantment as usize] = offer.level;
    out
}
impl Game {
    fn bookshelf_count(&mut self, position: [i32; 3]) -> u8 {
        let [x, y, z] = position;
        let mut count = 0;
        for dx in -2_i32..=2 {
            for dz in -2_i32..=2 {
                if dx.abs().max(dz.abs()) != 2 {
                    continue;
                }
                let gap = [x + dx.signum(), z + dz.signum()];
                if !(y..=y + 1).all(|h| {
                    h < 128
                        && self
                            .world
                            .block(gap[0], h as u8, gap[1])
                            .is_ok_and(|b| b.id == 0)
                }) {
                    continue;
                }
                for h in y..=y + 1 {
                    if h < 128
                        && self
                            .world
                            .block(x + dx, h as u8, z + dz)
                            .is_ok_and(|b| b.id == 47)
                    {
                        count += 1;
                    }
                }
            }
        }
        count.min(15)
    }
    pub(in crate::containers) fn refresh_enchantment_offers(
        &mut self,
        id: ConnectionId,
        force: bool,
    ) {
        let Some(position) = self
            .players
            .get(&id)
            .and_then(|p| p.container.as_ref())
            .and_then(|o| o.positions.first())
            .copied()
        else {
            return;
        };
        let Some(c) = self.station_container(id, position) else {
            return;
        };
        if c.kind != ContainerKind::Enchanting {
            return;
        }
        let input = inventory::item(c.items[0]);
        let shelves = self.bookshelf_count(position);
        let next = choices(input, shelves).map(|choices| Offers {
            input,
            shelves,
            choices,
        });
        let open = self
            .players
            .get_mut(&id)
            .expect("jogador residente")
            .container
            .as_mut()
            .expect("janela residente");
        if !force && open.offers == next {
            return;
        }
        open.offers = next;
        let choices = next.map(|o| o.choices.to_vec()).unwrap_or_default();
        if !self.send(
            id,
            game::enchantment_offers(&choices).expect("ofertas limitadas"),
        ) {
            self.pending_kicks.insert(id);
        }
    }
    pub(in crate::containers) fn select_enchantment(
        &mut self,
        id: ConnectionId,
        slot: game::ContainerSlot,
    ) -> bool {
        let Some(open) = self.players[&id].container.as_ref() else {
            return false;
        };
        if slot.window != open.window || slot.slot != 0 || slot.item.enchantments == [0; 25] {
            return false;
        }
        if open.entity.is_some() || open.vehicle.is_some() {
            return false;
        }
        let position = open.positions[0];
        let Some(c) = self.station_container(id, position) else {
            return false;
        };
        let input = inventory::item(c.items[0]);
        if c.kind != ContainerKind::Enchanting || input.id == 0 || input.enchantments != [0; 25] {
            return false;
        }
        let cached = open.offers;
        let shelves = self.bookshelf_count(position);
        let Some(offers) = cached.filter(|o| o.input == input && o.shelves == shelves) else {
            self.reject_transfer(id);
            self.refresh_enchantment_offers(id, true);
            return true;
        };
        let Some((index, offer)) = offers
            .choices
            .iter()
            .copied()
            .enumerate()
            .find(|(_, o)| result(input, *o) == slot.item)
        else {
            self.reject_transfer(id);
            return true;
        };
        let p = &self.players[&id];
        let old_level = stations::level(p.experience);
        let cost = index as u32 + 1;
        let lapis = inventory::item(c.items[1]);
        if p.transfer.is_some()
            || !catalog::allowed(slot.item)
            || lapis.id != 351
            || lapis.data != 4
            || lapis.count < cost as u8
            || (p.survival && old_level < offer.cost)
        {
            self.reject_transfer(id);
            return true;
        }
        let mut next = c.items.clone();
        next[0] = inventory::stored(slot.item);
        next[1].count -= cost as u8;
        if next[1].count == 0 {
            next[1] = Default::default();
        }
        let changes: Vec<_> = c
            .items
            .iter()
            .zip(&next)
            .enumerate()
            .filter(|(_, (a, b))| a != b)
            .map(|(slot, (a, b))| InventoryChange {
                area: InventoryArea::Container,
                slot: slot as u8,
                before: transactions::item(inventory::item(*a)),
                after: transactions::item(inventory::item(*b)),
            })
            .collect();
        if !self.authorize_inventory(id, InventoryAction::Crafting, &changes)
            || !self.commit_station_items(id, next)
        {
            self.reject_transfer(id);
            return true;
        }
        let p = self.players.get_mut(&id).expect("jogador residente");
        if p.survival {
            p.experience -= stations::xp_at(old_level) - stations::xp_at(old_level - cost);
        }
        self.checkpoint_extras();
        self.sync_experience(id);
        true
    }
}

#[cfg(test)]
mod tests;
