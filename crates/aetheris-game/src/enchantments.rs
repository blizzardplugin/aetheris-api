//! Legacy enchantment rules shared by the table, anvil and gameplay effects.
use crate::{ItemStack, catalog};
pub(crate) const MAX_LEVEL: [u8; 25] = [
    4, 4, 4, 4, 4, 3, 3, 3, 1, 5, 5, 5, 2, 2, 3, 5, 1, 3, 3, 5, 2, 1, 1, 3, 3,
];
pub(crate) const WEIGHT: [u8; 25] = [
    10, 5, 5, 2, 5, 1, 2, 2, 2, 10, 5, 5, 5, 2, 2, 10, 1, 5, 2, 10, 2, 2, 1, 2, 2,
];
pub(crate) fn applicable(id: u16, e: usize, table: bool) -> bool {
    if matches!(id, 340 | 403) {
        return true;
    }
    let armor = catalog::armor_slot(id).filter(|_| (298..=317).contains(&id));
    let sword = matches!(id, 267 | 268 | 272 | 276 | 283);
    let axe = matches!(id, 258 | 271 | 275 | 279 | 286);
    let dig = matches!(id,256..=258|269..=271|273..=275|277..=279|284..=286);
    match e {
        0 | 1 | 3 | 4 => armor.is_some(),
        5 => {
            if table {
                armor == Some(1)
            } else {
                armor.is_some()
            }
        }
        2 | 7 => armor == Some(3),
        6 | 8 => armor == Some(0),
        9..=11 => sword || (!table && axe),
        12..=14 => sword,
        15 | 16 | 18 => dig || (!table && id == 359),
        17 => catalog::durability(id).is_some() && (!table || enchantability(id) > 0),
        19..=22 => id == 261,
        23 | 24 => id == 346,
        _ => false,
    }
}
pub(crate) fn compatible(a: usize, b: usize) -> bool {
    a != b
        && !(matches!(a, 0 | 1 | 3 | 4) && matches!(b, 0 | 1 | 3 | 4)
            || (9..=11).contains(&a) && (9..=11).contains(&b)
            || matches!((a, b), (16, 18) | (18, 16)))
}
pub(crate) fn enchantability(id: u16) -> u32 {
    match id {
        340 | 261 | 346 => 1,
        298..=301 => 15,
        302..=305 => 12,
        306..=309 => 9,
        310..=313 => 10,
        314..=317 => 25,
        268..=271 | 290 => 15,
        272..=275 | 291 => 5,
        256..=258 | 267 | 292 => 14,
        276..=279 | 293 => 10,
        283..=286 | 294 => 22,
        _ => 0,
    }
}
pub(crate) fn range(id: usize, level: u8) -> (u32, u32) {
    let n = u32::from(level - 1);
    let (min, span) = match id {
        0 => (1 + 11 * n, 20),
        1 => (10 + 8 * n, 12),
        2 => (5 + 6 * n, 10),
        3 => (5 + 8 * n, 12),
        4 => (3 + 6 * n, 15),
        5 => (10 + 20 * n, 50),
        6 => (10 + 10 * n, 30),
        7 => (10 + 10 * n, 15),
        8 => (1, 40),
        9 => (1 + 11 * n, 20),
        10 | 11 => (5 + 8 * n, 20),
        12 => (5 + 20 * n, 50),
        13 => (10 + 20 * n, 50),
        14 | 18 | 23 | 24 => (15 + 9 * n, 50),
        15 => (1 + 10 * n, 50),
        16 => (15, 50),
        17 => (5 + 8 * n, 50),
        19 => (1 + 10 * n, 15),
        20 => (12 + 20 * n, 25),
        _ => (20, 30),
    };
    (min, min + span)
}
/// Independent deterministic stream; no client-selected seed is accepted.
pub(crate) struct Rng(pub u64);
impl Rng {
    pub fn next(&mut self) -> u64 {
        if self.0 == 0 {
            self.0 = 0x9e3779b97f4a7c15;
        }
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    pub fn below(&mut self, n: u32) -> u32 {
        (self.next() % u64::from(n)) as u32
    }
    fn unit(&mut self) -> f32 {
        (self.next() >> 40) as f32 / 16777216.0
    }
}
pub(crate) fn generate(input: ItemStack, cost: u32, rng: &mut Rng) -> [u8; 25] {
    let ability = enchantability(input.id);
    let mut chosen = [0; 25];
    if ability == 0 {
        return chosen;
    }
    let k = cost + 1 + rng.below(ability / 4 + 1) + rng.below(ability / 4 + 1);
    let mut power =
        ((k as f32 * (1.0 + (rng.unit() + rng.unit() - 1.0) * 0.15)).round() as u32).max(1);
    let mut candidates = Vec::new();
    for (id, cap) in MAX_LEVEL.iter().copied().enumerate() {
        if !applicable(input.id, id, true) {
            continue;
        }
        if let Some(level) = (1..=cap).rev().find(|l| {
            let (a, b) = range(id, *l);
            (a..=b).contains(&power)
        }) {
            candidates.push((id, level));
        }
    }
    loop {
        candidates.retain(|(id, _)| {
            chosen
                .iter()
                .enumerate()
                .all(|(other, l)| *l == 0 || compatible(*id, other))
        });
        let total = candidates
            .iter()
            .map(|(id, _)| u32::from(WEIGHT[*id]))
            .sum();
        if total == 0 {
            break;
        }
        let mut roll = rng.below(total);
        let Some(index) = candidates.iter().position(|(id, _)| {
            let w = u32::from(WEIGHT[*id]);
            if roll < w {
                true
            } else {
                roll -= w;
                false
            }
        }) else {
            break;
        };
        let (id, level) = candidates.remove(index);
        chosen[id] = level;
        if rng.below(50) > power {
            break;
        }
        power /= 2;
    }
    if input.id == 340 && chosen.iter().filter(|n| **n > 0).count() > 1 {
        let n = rng.below(chosen.iter().filter(|n| **n > 0).count() as u32);
        let id = chosen
            .iter()
            .enumerate()
            .filter(|(_, l)| **l > 0)
            .nth(n as usize)
            .unwrap()
            .0;
        chosen[id] = 0;
    }
    chosen
}
pub(crate) fn costs(shelves: u8, rng: &mut Rng) -> [u32; 3] {
    let n = u32::from(shelves.min(15));
    std::array::from_fn(|index| {
        let base = 1 + rng.below(8) + n / 2 + rng.below(n + 1);
        match index {
            0 => (base / 3).max(1),
            1 => base * 2 / 3 + 1,
            _ => base.max(n * 2),
        }
    })
}
/// Books store transferable powers; holding a book never activates those powers.
pub(crate) fn active(mut item: ItemStack) -> ItemStack {
    if matches!(item.id, 340 | 403) {
        item.enchantments = [0; 25];
    }
    item
}
pub(crate) fn attack_bonus(item: ItemStack, kind: Option<u8>) -> f32 {
    let item = active(item);
    let sharp = u16::from(item.enchantments[9].min(5)) * 5;
    let specific = if kind.is_some_and(|k| matches!(k, 26 | 27 | 32 | 34 | 36 | 44 | 46..=48)) {
        u16::from(item.enchantments[10].min(5)) * 10
    } else if kind.is_some_and(|k| matches!(k, 35 | 39 | 40)) {
        u16::from(item.enchantments[11].min(5)) * 10
    } else {
        0
    };
    f32::from(sharp.max(specific)) / 4.0
}

/// Reduções físicas compartilhadas, sem arredondar entre armadura, EPF e resistência.
pub(crate) fn mob_damage_precise(
    e: &aetheris_storage::StoredEntity,
    raw: f32,
    specific: Option<usize>,
) -> f32 {
    let armor = e.armor.map(crate::inventory::item);
    let points = crate::survival::combat::armor_points(&armor);
    let horse = crate::Game::mob_armor_damage(e, 25);
    let epf = e
        .armor
        .iter()
        .map(|i| {
            u16::from(i.enchantments[0].min(4))
                + specific.map_or(0, |n| u16::from(i.enchantments[n].min(4)) * 2)
        })
        .sum::<u16>()
        .min(20);
    let resistance = e
        .effects
        .iter()
        .find(|s| s.id == 11)
        .map_or(0, |s| (s.amplifier + 1).min(5));
    raw * f32::from(horse) / 25.0 * f32::from(25 - points) / 25.0 * f32::from(25 - epf) / 25.0
        * f32::from(5 - resistance)
        / 5.0
}

use crate::*;
use aetheris_plugin_api::InventoryAction;
impl Game {
    pub(crate) fn ignite_enchanted_player(&mut self, id: ConnectionId, ticks: u16) {
        if let Some(p) = self.players.get_mut(&id) {
            let protection = p
                .armor
                .iter()
                .map(|i| i.enchantments[1].min(4))
                .max()
                .unwrap_or(0);
            let reduced = u32::from(ticks) * (100 - 15 * u32::from(protection)) / 100;
            p.fire_ticks = p.fire_ticks.max(reduced as u16);
        }
    }
    #[cfg(test)]
    pub(crate) fn player_thorns(&mut self, defender: ConnectionId, attacker: u64) {
        let Some(source) = self.players.get(&defender).map(|p| p.armor) else {
            return;
        };
        self.player_thorns_from(defender, attacker, source);
    }
    pub(crate) fn player_thorns_from(
        &mut self,
        defender: ConnectionId,
        attacker: u64,
        source: [ItemStack; 4],
    ) {
        if attacker == 0 || attacker == defender.0 {
            return;
        }
        let Some(p) = self.players.get(&defender) else {
            return;
        };
        let old = p.armor;
        let eligible: Vec<_> = source
            .iter()
            .enumerate()
            .filter(|(_, i)| i.enchantments[5] > 0)
            .map(|(i, _)| i)
            .collect();
        if eligible.is_empty() {
            return;
        }
        let slot = eligible[random::next() as usize % eligible.len()];
        let level = source[slot].enchantments[5].min(3);
        if random::next() % 100 >= u64::from(level) * 15 {
            return;
        }
        let amount = 1 + (random::next() % 4) as u8;
        let mut armor = old;
        survival::combat::wear(&mut armor[slot], 2);
        let changes = vec![aetheris_plugin_api::InventoryChange {
            area: aetheris_plugin_api::InventoryArea::Armor,
            slot: slot as u8,
            before: transactions::item(old[slot]),
            after: transactions::item(armor[slot]),
        }];
        if changes[0].before != changes[0].after
            && !self.authorize_inventory(defender, InventoryAction::Combat, &changes)
        {
            return;
        }
        if attacker < (1 << 63) {
            let id = ConnectionId(attacker);
            let Some(damage) = self.prepare_damage(
                id,
                amount,
                DamageCause::Thorns {
                    attacker: defender.0,
                },
            ) else {
                return;
            };
            self.players.get_mut(&defender).unwrap().armor = armor;
            self.commit_damage(id, damage);
        } else {
            if !self.dynamics.entities.contains_key(&attacker) {
                return;
            }
            let mut event = EntityDamageEvent {
                entity: attacker,
                amount,
                cause: DamageCause::Thorns {
                    attacker: defender.0,
                },
                cancelled: false,
            };
            let report = self.events.damage.dispatch(&mut event);
            event.cancelled =
                self.plugin_damage(&event, event.cancelled || !report.failures.is_empty());
            event.cancelled |= !report.failures.is_empty();
            self.report(report);
            if event.cancelled {
                return;
            }
            self.players.get_mut(&defender).unwrap().armor = armor;
            if let Some(e) = self.dynamics.entities.get_mut(&attacker) {
                e.set_health((e.precise_health() - f32::from(event.amount)).max(0.0));
                self.dynamics.dirty = true;
            }
        }
        self.checkpoint_inventory(defender);
        self.send_checked(defender, game::armor_equipment(0, &armor));
        self.broadcast_others(defender, game::armor_equipment(defender.0, &armor));
    }
    pub(crate) fn mob_thorns_from(
        &mut self,
        defender: u64,
        attacker: ConnectionId,
        source: [aetheris_storage::StoredItem; 4],
    ) {
        let Some(e) = self.dynamics.entities.get(&defender) else {
            return;
        };
        let old = e.armor;
        let Some(slot) = source.iter().position(|i| i.enchantments[5] > 0) else {
            return;
        };
        if random::next() % 100 >= u64::from(source[slot].enchantments[5].min(3)) * 15 {
            return;
        }
        let Some(damage) = self.prepare_damage(
            attacker,
            1 + (random::next() % 4) as u8,
            DamageCause::Thorns { attacker: defender },
        ) else {
            return;
        };
        if let Some(e) = self.dynamics.entities.get_mut(&defender) {
            let mut piece = inventory::item(old[slot]);
            survival::combat::wear(&mut piece, 2);
            e.armor[slot] = inventory::stored(piece);
            self.dynamics.dirty = true;
        }
        self.commit_damage(attacker, damage);
    }
}

pub(crate) fn mob_protection(
    e: &aetheris_storage::StoredEntity,
    raw: f32,
    specific: Option<usize>,
) -> f32 {
    let epf = e
        .armor
        .iter()
        .map(|i| {
            u16::from(i.enchantments[0].min(4))
                + specific.map_or(0, |n| u16::from(i.enchantments[n].min(4)) * 2)
        })
        .sum::<u16>()
        .min(20);
    let resistance = e
        .effects
        .iter()
        .find(|s| s.id == 11)
        .map_or(0, |s| (s.amplifier + 1).min(5));
    raw * f32::from(25 - epf) / 25.0 * f32::from(5 - resistance) / 5.0
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn seeded_table_distribution_obeys_caps_slots_conflicts_and_rarity() {
        let mut rarities = [0usize; 25];
        let mut multiple = 0;
        for id in [
            267, 276, 258, 261, 346, 298, 299, 300, 301, 310, 311, 312, 313, 340,
        ] {
            for seed in 1..=1000 {
                let mut rng = Rng(seed);
                let costs = costs(15, &mut rng);
                assert_eq!(costs[2], 30);
                assert!((1..=10).contains(&costs[0]) && (1..=21).contains(&costs[1]));
                let set = generate(
                    ItemStack {
                        id,
                        count: 1,
                        ..Default::default()
                    },
                    30,
                    &mut rng,
                );
                assert!(set.iter().any(|v| *v > 0));
                multiple += usize::from(set.iter().filter(|v| **v > 0).count() > 1);
                for (e, level) in set.iter().copied().enumerate().filter(|(_, l)| *l > 0) {
                    assert!(level <= MAX_LEVEL[e] && applicable(id, e, true));
                    for (other, _) in set.iter().enumerate().filter(|(n, l)| *l > &0 && *n != e) {
                        assert!(compatible(e, other));
                    }
                    rarities[e] += 1;
                }
            }
        }
        assert!(multiple > 1000);
        assert!(rarities[17] > rarities[16] * 2);
        assert!(rarities[23] > 0 && rarities[24] > 0 && rarities[10] > 0 && rarities[11] > 0);
        assert!(applicable(258, 10, false) && !applicable(258, 10, true));
        assert!(applicable(298, 5, false) && !applicable(298, 5, true));
    }
    #[test]
    fn specific_damage_only_applies_to_the_right_mob_families() {
        let mut item = ItemStack {
            id: 267,
            count: 1,
            ..Default::default()
        };
        item.enchantments[10] = 5;
        assert_eq!(attack_bonus(item, None), 0.0);
        assert_eq!(attack_bonus(item, Some(32)), 12.5);
        assert_eq!(attack_bonus(item, Some(35)), 0.0);
        item.enchantments[10] = 0;
        item.enchantments[11] = 5;
        assert_eq!(attack_bonus(item, Some(35)), 12.5);
        assert_eq!(attack_bonus(item, Some(32)), 0.0);
    }
    #[test]
    fn unbreaking_is_probabilistic_per_durability_point_and_armor_is_less_protected() {
        let mut tool = ItemStack {
            id: 276,
            count: 1,
            ..Default::default()
        };
        tool.enchantments[17] = 3;
        let mut armor = ItemStack {
            id: 311,
            count: 1,
            ..Default::default()
        };
        armor.enchantments[17] = 3;
        let (mut td, mut ad) = (0u32, 0u32);
        for _ in 0..10000 {
            let mut t = tool;
            let mut a = armor;
            survival::combat::wear(&mut t, 1);
            survival::combat::wear(&mut a, 1);
            td += u32::from(t.data);
            ad += u32::from(a.data);
        }
        assert!((2100..2900).contains(&td));
        assert!((6500..7500).contains(&ad));
    }
    #[test]
    fn fire_protection_and_depth_strider_change_real_player_state_and_budget() {
        let (_dir, mut game, _side) = crate::tests::setup();
        let id = ConnectionId(1593);
        crate::tests::joined(&mut game, id);
        let p = game.players.get_mut(&id).unwrap();
        p.survival = true;
        p.position = Position {
            x: 0.5,
            y: 4.0,
            z: 0.5,
        };
        p.armor[1] = ItemStack {
            id: 311,
            count: 1,
            ..Default::default()
        };
        p.armor[1].enchantments[1] = 4;
        game.ignite_enchanted_player(id, 100);
        assert_eq!(game.players[&id].fire_ticks, 40);
        game.world
            .set_block(0, 4, 0, Block { id: 9, data: 0 })
            .unwrap();
        let from = game.players[&id].position;
        let to = Position {
            x: from.x + 0.1,
            ..from
        };
        let base = game.enchanted_movement_cost(id, from, to).0;
        let p = game.players.get_mut(&id).unwrap();
        p.armor[3] = ItemStack {
            id: 313,
            count: 1,
            ..Default::default()
        };
        p.armor[3].enchantments[7] = 3;
        let improved = game.enchanted_movement_cost(id, from, to).0;
        assert!(improved < base * 0.6);
        assert!(improved >= f64::from(0.1f32));
        game.shutdown().unwrap();
    }
    #[test]
    fn thorns_reflects_without_recursion_and_native_veto_prevents_damage_and_wear() {
        let (_dir, mut game, _side) = crate::tests::setup();
        let a = ConnectionId(1594);
        let b = ConnectionId(1595);
        crate::tests::joined(&mut game, a);
        crate::tests::joined(&mut game, b);
        for id in [a, b] {
            let p = game.players.get_mut(&id).unwrap();
            p.survival = true;
            p.armor[1] = ItemStack {
                id: 311,
                count: 1,
                ..Default::default()
            };
            p.armor[1].enchantments[5] = 3;
        }
        game.tick = 100;
        game.events
            .damage
            .register(aetheris_plugin_api::PluginId(903), 0, false, |event| {
                if matches!(event.cause, DamageCause::Thorns { .. }) {
                    event.cancelled = true;
                }
                Ok(())
            })
            .unwrap();
        for _ in 0..100 {
            game.player_thorns(a, b.0);
        }
        assert_eq!(game.players[&b].vitals.health, 20);
        assert_eq!(game.players[&a].armor[1].data, 0);
        game.events
            .damage
            .remove_owner(aetheris_plugin_api::PluginId(903));
        for _ in 0..100 {
            game.player_thorns(a, b.0);
            if game.players[&b].vitals.health < 20 {
                break;
            }
        }
        assert!(game.players[&b].vitals.health < 20);
        assert_eq!(game.players[&a].vitals.health, 20);
        assert_eq!(game.players[&a].armor[1].data, 2);
        assert_eq!(game.players[&b].armor[1].data, 0);
        game.shutdown().unwrap();
    }
    #[test]
    fn books_preserve_stored_enchantments_without_activating_combat_or_harvest_powers() {
        let mut book = ItemStack {
            id: 403,
            count: 1,
            repair_cost: 7,
            ..Default::default()
        };
        book.enchantments[9] = 5;
        book.enchantments[13] = 2;
        book.enchantments[16] = 1;
        book.enchantments[18] = 3;
        assert_eq!(attack_bonus(book, None), 0.0);
        assert_eq!(active(book).enchantments, [0; 25]);
        assert_eq!(active(book).repair_cost, 7);
        assert_eq!(book.enchantments[9], 5);
        assert_eq!(
            survival::drop_for(Block { id: 2, data: 0 }, book)
                .unwrap()
                .id,
            3
        );
    }
}
