//! Melee de jogador para jogador: servidor deriva alcance, arma, defesa e desgaste.
use super::*;
use aetheris_plugin_api::{InventoryArea, InventoryChange};
const ATTACK_INTERVAL: Duration = Duration::from_millis(500);
pub(crate) fn weapon(id: u16) -> (u8, u16) {
    match id {
        268 | 283 => (5, 1),
        272 => (6, 1),
        267 => (7, 1),
        276 => (8, 1),
        271 | 286 => (4, 2),
        275 => (5, 2),
        258 => (6, 2),
        279 => (7, 2),
        270 | 285 => (3, 2),
        274 => (4, 2),
        257 => (5, 2),
        278 => (6, 2),
        269 | 284 => (2, 2),
        273 => (3, 2),
        256 => (4, 2),
        277 => (5, 2),
        290..=294 => (1, 1),
        _ => (1, 0),
    }
}
pub(crate) fn armor_points(items: &[ItemStack; 4]) -> u8 {
    items
        .iter()
        .enumerate()
        .map(|(slot, item)| {
            if catalog::armor_slot(item.id) != Some(slot) {
                return 0;
            }
            match item.id {
                298 => 1,
                299 => 3,
                300 => 2,
                301 => 1,
                302 | 306 | 314 => 2,
                303 | 315 => 5,
                304 => 4,
                305 => 1,
                307 => 6,
                308 => 5,
                309 => 2,
                310 => 3,
                311 => 8,
                312 => 6,
                313 => 3,
                316 => 3,
                317 => 1,
                _ => 0,
            }
        })
        .sum::<u8>()
        .min(20)
}
pub(crate) fn wear(item: &mut ItemStack, amount: u16) {
    if item.properties.unbreakable {
        return;
    }
    if amount == 0 {
        return;
    }
    let level = item.enchantments[17].min(3);
    let armor = catalog::armor_slot(item.id).is_some();
    let amount = (0..amount)
        .filter(|_| {
            level == 0
                || (armor && random::next() % 100 < 60)
                || random::next().is_multiple_of(u64::from(level) + 1)
        })
        .count() as u16;

    if let Some(limit) = catalog::durability(item.id) {
        item.data = item.data.saturating_add(amount);
        if item.data >= limit {
            *item = ItemStack::default();
        }
    }
}
impl Game {
    pub(crate) fn melee_power(&self, id: ConnectionId, kind: Option<u8>) -> f32 {
        let p = &self.players[&id];
        let held = p.held_item();
        let base = (f32::from(weapon(held.id).0) + f32::from(self.effect_level(id, 5)) * 3.0
            - f32::from(self.effect_level(id, 18)) * 4.0)
            .max(0.0);
        let medium =
            self.world
                .medium_contact([p.position.x, p.position.y, p.position.z], 0.6, 1.8);
        let critical = !p.last_ground
            && p.fall_peak > p.position.y + 0.05
            && p.flags & game::ENTITY_FLAG_SPRINTING == 0
            && p.riding.is_none()
            && !medium.water
            && !medium.lava
            && !medium.climbable
            && !medium.web
            && !p.effects.iter().any(|e| e.id == 15);
        base * if critical { 1.5 } else { 1.0 } + crate::enchantments::attack_bonus(held, kind)
    }
    pub(crate) fn melee_visible(&mut self, from: Position, to: Position) -> bool {
        let start = [from.x, from.y + EYE_HEIGHT, from.z];
        let end = [to.x, to.y + 0.9, to.z];
        let dx = [end[0] - start[0], end[1] - start[1], end[2] - start[2]];
        let steps = ((dx.iter().map(|x| x * x).sum::<f32>()).sqrt() / 0.05)
            .ceil()
            .clamp(1.0, 128.0) as usize;
        for step in 1..steps {
            let factor = step as f32 / steps as f32;
            let point = [
                start[0] + dx[0] * factor,
                start[1] + dx[1] * factor,
                start[2] + dx[2] * factor,
            ];
            let cell = [
                point[0].floor() as i32,
                point[1].floor() as i32,
                point[2].floor() as i32,
            ];
            if !(0..128).contains(&cell[1]) {
                return false;
            }
            if self
                .world
                .collides_at(cell, point.map(|v| v - 0.001), point.map(|v| v + 0.001))
                != Some(false)
            {
                return false;
            }
        }
        true
    }
    fn resync_cancelled_melee(&mut self, attacker: ConnectionId, target: ConnectionId) {
        if self.players.contains_key(&attacker) {
            self.resync_inventory(attacker);
        }
        if let Some(player) = self.players.get(&target) {
            let armor = player.armor;
            if !self.send(target, game::armor_equipment(0, &armor)) {
                self.pending_kicks.insert(target);
            }
        }
    }
    pub(crate) fn attack_player(&mut self, attacker: ConnectionId, target: ConnectionId) {
        let Some(a) = self.players.get(&attacker) else {
            return;
        };
        let Some(t) = self.players.get(&target) else {
            self.metrics.packets_rejected.inc();
            return;
        };
        if !self.config.gameplay.pvp
            || attacker == target
            || !a.survival
            || !t.survival
            || a.phase != Phase::Spawned
            || t.phase != Phase::Spawned
            || a.vitals.health == 0
            || t.vitals.health == 0
            || !a.sent.contains(&t.center())
            || a.last_attack
                .is_some_and(|last| self.now.saturating_duration_since(last) < ATTACK_INTERVAL)
        {
            self.metrics.packets_rejected.inc();
            return;
        }
        let from = a.position;
        let to = t.position;
        let eye = [from.x, from.y + EYE_HEIGHT, from.z];
        let nearest = [
            eye[0].clamp(to.x - 0.3, to.x + 0.3),
            eye[1].clamp(to.y, to.y + 1.8),
            eye[2].clamp(to.z - 0.3, to.z + 0.3),
        ];
        if (0..3).map(|i| (eye[i] - nearest[i]).powi(2)).sum::<f32>() > 9.0
            || !self.melee_visible(from, to)
        {
            self.metrics.packets_rejected.inc();
            return;
        }
        self.players
            .get_mut(&attacker)
            .expect("agressor validado")
            .last_attack = Some(self.now);
        let a = &self.players[&attacker];
        let t = &self.players[&target];
        let original_weapon = crate::enchantments::active(a.held_item());
        let (_, weapon_wear) = weapon(original_weapon.id);
        let raw = self.melee_power(attacker, None);
        let mut inventory = a.inventory;
        let original_armor = t.armor;
        let mut armor = original_armor;
        if let Some(slot) = a.hotbar[a.selected] {
            wear(&mut inventory[slot as usize], weapon_wear);
        }
        let damage = raw;
        for piece in &mut armor {
            wear(piece, (raw / 4.0).floor().max(1.0) as u16);
        }
        let weapon_changes = transactions::differences(&a.inventory, &inventory);
        let armor_changes = t
            .armor
            .iter()
            .zip(armor)
            .enumerate()
            .filter(|(_, (before, after))| **before != *after)
            .map(|(slot, (before, after))| InventoryChange {
                area: InventoryArea::Armor,
                slot: slot as u8,
                before: transactions::item(*before),
                after: transactions::item(after),
            })
            .collect::<Vec<_>>();
        let Some(damage) = self.prepare_damage_precise(
            target,
            damage,
            DamageCause::PlayerAttack {
                attacker: attacker.0,
            },
        ) else {
            self.resync_cancelled_melee(attacker, target);
            return;
        };
        if !self.authorize_inventory(attacker, InventoryAction::Combat, &weapon_changes)
            || !self.authorize_inventory(target, InventoryAction::Combat, &armor_changes)
        {
            self.resync_cancelled_melee(attacker, target);
            return;
        }
        self.players
            .get_mut(&attacker)
            .expect("agressor validado")
            .inventory = inventory;
        self.players.get_mut(&target).expect("alvo validado").armor = armor;
        self.exhaust_player(attacker, 30);
        self.checkpoint_inventory(attacker);
        self.player_thorns_from(target, attacker.0, original_armor);
        self.commit_damage(target, damage);
        let flame = original_weapon.enchantments[13];
        if flame > 0
            && self
                .players
                .get(&target)
                .is_some_and(|p| p.vitals.health > 0)
        {
            self.ignite_enchanted_player(target, u16::from(flame) * 80);
        }
        self.knockback_player(
            target,
            [from.x, from.y, from.z],
            0.4 + 0.2 * f32::from(original_weapon.enchantments[12]),
        );
        if self.players.contains_key(&attacker) {
            self.resync_inventory(attacker);
        }
        let armor = self.players.get(&target).map_or(armor, |p| p.armor);
        if self.players.contains_key(&target)
            && !self.send(target, game::armor_equipment(0, &armor))
        {
            self.pending_kicks.insert(target);
        }
        self.broadcast_others(target, game::armor_equipment(target.0, &armor));
    }
}
