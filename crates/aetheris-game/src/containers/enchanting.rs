//! Oferta legada enviada antes da escolha; depósito sozinho nunca encanta um item.
use super::*;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Offers {
    pub(super) input: ItemStack,
    shelves: u8,
    pub(super) choices: [game::EnchantmentOffer; 3],
}
fn choices(input: ItemStack, shelves: u8, seed: u64) -> Option<[game::EnchantmentOffer; 3]> {
    if input.properties.book_id != 0
        || input.count != 1
        || input.enchantments != [0; 25]
        || crate::enchantments::enchantability(input.id) == 0
    {
        return None;
    }
    let mut rng = crate::enchantments::Rng(seed);
    let costs = crate::enchantments::costs(shelves, &mut rng);
    let mut offers = Vec::new();
    for (index, cost) in costs.into_iter().enumerate() {
        let mut set = if cost > index as u32 {
            crate::enchantments::generate(input, cost, &mut rng)
        } else {
            [0; 25]
        };
        let Some(id) = set.iter().position(|l| *l > 0) else {
            offers.push(game::EnchantmentOffer {
                cost: 0,
                enchantment: 0,
                level: 0,
                additional: [0; 25],
            });
            continue;
        };
        let level = set[id];
        set[id] = 0;
        offers.push(game::EnchantmentOffer {
            additional: set,
            cost,
            enchantment: id as u8,
            level,
        });
    }
    offers.try_into().ok()
}
pub(super) fn result(input: ItemStack, offer: game::EnchantmentOffer) -> ItemStack {
    let mut out = input;
    if out.id == 340 {
        out.id = 403;
    }
    out.enchantments = offer.additional;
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
                    self.world
                        .resident_block([gap[0], h, gap[1]])
                        .is_some_and(|b| b.id == 0)
                }) {
                    continue;
                }
                for h in y..=y + 1 {
                    if h < 128
                        && self
                            .world
                            .resident_block([x + dx, h, z + dz])
                            .is_some_and(|b| b.id == 47)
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
        if !force
            && self.players[&id]
                .container
                .as_ref()
                .and_then(|o| o.offers)
                .is_some_and(|o| o.input == input && o.shelves == shelves)
        {
            return;
        }
        if self.players[&id].enchanting_seed == 0 {
            self.players.get_mut(&id).unwrap().enchanting_seed = crate::random::next().max(1);
            self.checkpoint_extras();
        }
        let next =
            choices(input, shelves, self.players[&id].enchanting_seed).map(|choices| Offers {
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
            || (p.survival
                && (lapis.id != 351
                    || lapis.data != 4
                    || lapis.count < cost as u8
                    || old_level < offer.cost))
        {
            self.reject_transfer(id);
            return true;
        }
        let mut next = c.items.clone();
        next[0] = inventory::stored(slot.item);
        if p.survival {
            next[1].count -= cost as u8;
            if next[1].count == 0 {
                next[1] = Default::default();
            }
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
        p.enchanting_seed = crate::random::next().max(1);
        if p.survival {
            p.experience =
                stations::spend_levels(p.experience, cost).expect("affordable level cost");
        }
        self.checkpoint_extras();
        self.sync_experience(id);
        true
    }
}

#[cfg(test)]
mod tests;
