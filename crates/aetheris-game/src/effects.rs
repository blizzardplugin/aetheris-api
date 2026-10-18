//! Efeitos reais: autoritativos, temporizados e preservados junto com o inventário.
use super::*;
use aetheris_storage::StoredEffect;
/// Tabela independente dos números de poção históricos 0..35.
pub(super) fn potion(meta: u16) -> Option<(u8, u32, u8)> {
    Some(match meta {
        5 => (16, 3600, 0),
        6 => (16, 9600, 0),
        7 => (14, 3600, 0),
        8 => (14, 9600, 0),
        9 => (8, 3600, 0),
        10 => (8, 9600, 0),
        11 => (8, 1800, 1),
        12 => (12, 3600, 0),
        13 => (12, 9600, 0),
        14 => (1, 3600, 0),
        15 => (1, 9600, 0),
        16 => (1, 1800, 1),
        17 => (2, 1800, 0),
        18 => (2, 4800, 0),
        19 => (13, 3600, 0),
        20 => (13, 9600, 0),
        21 => (6, 1, 0),
        22 => (6, 1, 1),
        23 => (7, 1, 0),
        24 => (7, 1, 1),
        25 => (19, 900, 0),
        26 => (19, 2400, 0),
        27 => (19, 440, 1),
        28 => (10, 900, 0),
        29 => (10, 2400, 0),
        30 => (10, 440, 1),
        31 => (5, 3600, 0),
        32 => (5, 9600, 0),
        33 => (5, 1800, 1),
        34 => (18, 1800, 0),
        35 => (18, 4800, 0),
        _ => return None,
    })
}
pub(super) fn max_health(effects: &[StoredEffect]) -> u8 {
    20 + effects
        .iter()
        .find(|e| e.id == 21)
        .map_or(0, |e| (e.amplifier + 1) * 4)
        .min(20)
}
impl Game {
    pub(crate) fn health_packet(&self, id: ConnectionId) -> Vec<u8> {
        let p = &self.players[&id];
        game::dynamic_attribute(
            "generic.health",
            0.0,
            f32::from(max_health(&p.effects)),
            p.vitals.precise_health(),
        )
    }
    pub(crate) fn absorption_packet(&self, id: ConnectionId) -> Vec<u8> {
        let p = &self.players[&id];
        game::dynamic_attribute(
            "generic.absorption",
            0.0,
            20.0,
            aetheris_items::health::value(p.absorption, p.absorption_debt),
        )
    }
    pub(super) fn effect_level(&self, id: ConnectionId, effect: u8) -> u8 {
        self.players
            .get(&id)
            .and_then(|p| p.effects.iter().find(|e| e.id == effect))
            .map_or(0, |e| e.amplifier + 1)
    }
    /// Aplica efeito validado; retorna falso para alvo/ID/duração inválidos.
    pub fn apply_effect(
        &mut self,
        id: ConnectionId,
        effect: u8,
        ticks: u32,
        amplifier: u8,
    ) -> bool {
        if !(1..=23).contains(&effect)
            || !(1..=72000).contains(&ticks)
            || amplifier > 4
            || !self
                .players
                .get(&id)
                .is_some_and(|p| p.phase == Phase::Spawned && p.vitals.health > 0)
        {
            return false;
        }
        if effect == 6 {
            self.heal_player(id, 4u8.saturating_mul(1 << amplifier));
            return true;
        }
        if effect == 7 {
            self.hurt(
                id,
                6u8.saturating_mul(1 << amplifier),
                DamageCause::Effect { effect },
            );
            return true;
        }
        if effect == 23 {
            let p = self.players.get_mut(&id).expect("jogador existe");
            p.vitals.food = (p.vitals.food + amplifier + 1).min(20);
            p.vitals.saturation = (p.vitals.saturation + u16::from(amplifier + 1) * 200)
                .min(u16::from(p.vitals.food) * 100);
            let food = p.vitals.food;
            self.send_checked(id, game::food(food));
            self.checkpoint_inventory(id);
            return true;
        }
        let p = self.players.get_mut(&id).expect("jogador existe");
        let existing = p.effects.iter().position(|e| e.id == effect);
        if let Some(index) = existing {
            let old = p.effects[index];
            if old.amplifier > amplifier || (old.amplifier == amplifier && old.ticks >= ticks) {
                return true;
            }
            p.effects[index] = StoredEffect {
                id: effect,
                ticks,
                amplifier,
            };
        } else {
            p.effects.push(StoredEffect {
                id: effect,
                ticks,
                amplifier,
            });
        }
        if effect == 22 {
            p.absorption = (4 * (amplifier + 1)).min(20);
            p.absorption_debt = 0;
        }
        self.send_checked(
            id,
            game::mob_effect(
                0,
                if existing.is_some() { 2 } else { 1 },
                effect,
                amplifier,
                ticks,
            ),
        );
        self.broadcast_others(
            id,
            game::mob_effect(
                id.0,
                if existing.is_some() { 2 } else { 1 },
                effect,
                amplifier,
                ticks,
            ),
        );
        self.sync_effect_properties(id);
        self.checkpoint_extras();
        true
    }
    /// Remove todos os efeitos (leite e morte); nenhum tempo offline é descontado.
    pub fn clear_effects(&mut self, id: ConnectionId) {
        let Some(p) = self.players.get_mut(&id) else {
            return;
        };
        let effects = std::mem::take(&mut p.effects);
        p.absorption = 0;
        p.absorption_debt = 0;
        for effect in effects {
            self.send_checked(id, game::mob_effect(0, 3, effect.id, 0, 0));
            self.broadcast_others(id, game::mob_effect(id.0, 3, effect.id, 0, 0));
        }
        self.sync_effect_properties(id);
        self.checkpoint_extras();
    }
    pub(crate) fn sync_effect_properties(&mut self, id: ConnectionId) {
        if let Some(p) = self.players.get_mut(&id) {
            p.vitals.set_health(
                p.vitals
                    .precise_health()
                    .min(f32::from(max_health(&p.effects))),
            );
        }
        self.send_checked(id, self.health_packet(id));
        self.send_checked(id, self.absorption_packet(id));
        let speed = (0.1
            * (1.0 + 0.2 * f32::from(self.effect_level(id, 1)))
            * (1.0 - 0.15 * f32::from(self.effect_level(id, 2))))
        .max(0.01);
        self.send_checked(
            id,
            game::dynamic_attribute("generic.movementSpeed", 0.0, 1.0, speed),
        );
        let invisible = self.effect_level(id, 14) > 0;
        let base_flags = self.players[&id].flags | u8::from(self.players[&id].fire_ticks > 0);
        self.send_checked(
            id,
            game::entity_flags(0, base_flags | if invisible { 1 << 5 } else { 0 }),
        );
        self.broadcast_others(
            id,
            game::entity_flags(id.0, base_flags | if invisible { 1 << 5 } else { 0 }),
        );
    }
    fn heal_player(&mut self, id: ConnectionId, amount: u8) {
        let Some(p) = self.players.get_mut(&id) else {
            return;
        };
        if p.vitals.health == 0 {
            return;
        }
        p.vitals.set_health(
            (p.vitals.precise_health() + f32::from(amount)).min(f32::from(max_health(&p.effects))),
        );
        self.send_checked(id, self.health_packet(id));
        self.checkpoint_inventory(id);
    }
    pub(super) fn consumed_effects(&mut self, id: ConnectionId, item: ItemStack) {
        if item.id == 325 && item.data == 1 {
            self.clear_effects(id);
            return;
        }
        if item.id == 373 {
            if let Some((effect, ticks, amp)) = potion(item.data) {
                self.apply_effect(id, effect, ticks, amp);
            }
            return;
        }
        let chance = random::next() % 100;
        match (item.id, item.data) {
            (349, 3) => {
                self.apply_effect(id, 19, 1200, 3);
                self.apply_effect(id, 17, 300, 2);
                self.apply_effect(id, 9, 300, 1);
            }
            (367, 0) if chance < 80 => {
                self.apply_effect(id, 17, 600, 0);
            }
            (365, 0) if chance < 30 => {
                self.apply_effect(id, 17, 600, 0);
            }
            (375, 0) => {
                self.apply_effect(id, 19, 100, 0);
            }
            (394, 0) if chance < 60 => {
                self.apply_effect(id, 19, 100, 0);
            }
            (322, 0) => {
                self.apply_effect(id, 10, 100, 1);
                self.apply_effect(id, 22, 2400, 0);
            }
            (466, 0) => {
                self.apply_effect(id, 10, 600, 4);
                self.apply_effect(id, 22, 2400, 0);
                self.apply_effect(id, 11, 6000, 0);
                self.apply_effect(id, 12, 6000, 0);
            }
            _ => {}
        }
    }
    pub(super) fn tick_effects(&mut self) {
        let ids: Vec<_> = self
            .players
            .iter()
            .filter(|(_, p)| p.phase == Phase::Spawned && p.vitals.health > 0)
            .map(|(id, _)| *id)
            .collect();
        for id in ids {
            let effects = self.players[&id].effects.clone();
            for e in effects {
                let level = u32::from(e.amplifier) + 1;
                if e.id == 10 && self.tick.is_multiple_of((50 >> e.amplifier).max(1) as u64) {
                    self.heal_player(id, 1);
                }
                if matches!(e.id, 19 | 20)
                    && self.tick.is_multiple_of(
                        ((if e.id == 19 { 25 } else { 40 }) >> e.amplifier).max(1) as u64,
                    )
                    && (e.id == 20 || self.players[&id].vitals.health > 1)
                {
                    self.hurt(id, 1, DamageCause::Effect { effect: e.id });
                }
                if e.id == 17 && self.tick.is_multiple_of(20) {
                    self.exhaust_player(id, (level * 50) as u16);
                    self.checkpoint_inventory(id);
                }
                let Some(p) = self.players.get_mut(&id) else {
                    break;
                };
                if let Some(effect) = p.effects.iter_mut().find(|f| f.id == e.id) {
                    effect.ticks = effect.ticks.saturating_sub(1);
                }
                if e.ticks == 1 {
                    p.effects.retain(|f| f.id != e.id);
                    if e.id == 22 {
                        p.absorption = 0;
                        p.absorption_debt = 0;
                    }
                    self.send_checked(id, game::mob_effect(0, 3, e.id, 0, 0));
                    self.broadcast_others(id, game::mob_effect(id.0, 3, e.id, 0, 0));
                    self.sync_effect_properties(id);
                }
            }
            let Some(current) = self.players.get(&id) else {
                continue;
            };
            let at = current.position;
            let medium = self.world.medium_contact([at.x, at.y, at.z], 0.6, 1.8);
            if medium.water
                || self.world.rain_reaches([
                    at.x.floor() as i32,
                    at.y.floor() as i32,
                    at.z.floor() as i32,
                ])
            {
                self.players
                    .get_mut(&id)
                    .expect("jogador existe")
                    .fire_ticks = 0;
            }
            if self.players[&id].survival && (medium.lava || medium.fire) {
                self.players
                    .get_mut(&id)
                    .expect("jogador existe")
                    .fire_ticks = {
                    let level = self.players[&id]
                        .armor
                        .iter()
                        .map(|i| i.enchantments[1].min(4))
                        .max()
                        .unwrap_or(0);
                    (if medium.lava { 300u16 } else { 160 }) * (100 - 15 * u16::from(level)) / 100
                };
            }
            let p = self.players.get_mut(&id).expect("jogador existe");
            p.fire_ticks = p.fire_ticks.saturating_sub(1);
            if p.survival
                && p.fire_ticks > 0
                && self.tick.is_multiple_of(if medium.lava { 10 } else { 20 })
                && self.effect_level(id, 12) == 0
            {
                self.hurt(id, if medium.lava { 4 } else { 1 }, DamageCause::Fire);
            }
        }
    }
}
#[cfg(test)]
mod tests;
