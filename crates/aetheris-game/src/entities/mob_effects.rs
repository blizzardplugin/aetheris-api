//! Mesmo catálogo de efeitos para mobs, com saúde e cronômetro autoritativos.
use super::*;
impl Game {
    /// Aplica efeito a mob residente; IDs e durações são validados como nos jogadores.
    pub fn apply_mob_effect(&mut self, entity: u64, id: u8, ticks: u32, amplifier: u8) -> bool {
        if !(1..=23).contains(&id) || !(1..=72000).contains(&ticks) || amplifier > 4 {
            return false;
        }
        let Some(e) = self.dynamics.entities.get(&entity) else {
            return false;
        };
        if mobs::definition(e.kind).is_none() || e.health == 0 {
            return false;
        }
        let undead = matches!(e.kind, 26 | 27 | 32 | 34 | 36 | 44 | 46..=48);
        if matches!(id, 6 | 7) {
            let healing = (id == 6) != undead;
            let amount = (if healing { 4u8 } else { 6u8 }).saturating_mul(1 << amplifier);
            if healing {
                let e = self
                    .dynamics
                    .entities
                    .get_mut(&entity)
                    .expect("mob residente");
                e.set_health(
                    (e.precise_health() + f32::from(amount))
                        .min(f32::from(creatures::maximum_health(e))),
                );
            } else {
                self.effect_hurt_mob(entity, id, amount);
            }
            self.dynamics.dirty = true;
            return true;
        }
        if undead && matches!(id, 10 | 19) {
            return true;
        }
        let e = self
            .dynamics
            .entities
            .get_mut(&entity)
            .expect("mob residente");
        if let Some(old) = e.effects.iter_mut().find(|effect| effect.id == id) {
            if old.amplifier > amplifier || (old.amplifier == amplifier && old.ticks >= ticks) {
                return true;
            }
            *old = aetheris_storage::StoredEffect {
                id,
                ticks,
                amplifier,
            };
        } else {
            e.effects.push(aetheris_storage::StoredEffect {
                id,
                ticks,
                amplifier,
            });
        }
        self.dynamics.dirty = true;
        self.entity_packet(entity, game::mob_effect(entity, 1, id, amplifier, ticks));
        true
    }
    fn effect_hurt_mob(&mut self, entity: u64, effect: u8, amount: u8) {
        let mut event = EntityDamageEvent {
            entity,
            amount,
            cause: DamageCause::Effect { effect },
            cancelled: false,
        };
        let report = self.events.damage.dispatch(&mut event);
        event.cancelled =
            self.plugin_damage(&event, event.cancelled || !report.failures.is_empty());
        event.cancelled |= !report.failures.is_empty();
        self.report(report);
        event.cancelled |= self.legacy_invulnerable(event.entity);
        if !event.cancelled
            && let Some(e) = self.dynamics.entities.get_mut(&entity)
        {
            e.set_health((e.precise_health() - f32::from(event.amount)).max(0.0));
            self.dynamics.dirty = true;
        }
    }
    pub(super) fn mob_effect_tick(&mut self, e: &mut StoredEntity) {
        if matches!(e.kind, 36 | 42 | 43 | 48) {
            e.fire_ticks = 0;
        }
        let effects = e.effects.clone();
        for effect in effects {
            if effect.id == 10 && e.age.is_multiple_of((50u32 >> effect.amplifier).max(1)) {
                e.set_health(
                    (e.precise_health() + 1.0).min(f32::from(creatures::maximum_health(e))),
                );
            }
            if matches!(effect.id, 19 | 20)
                && e.age.is_multiple_of(
                    ((if effect.id == 19 { 25u32 } else { 40u32 }) >> effect.amplifier).max(1),
                )
                && (effect.id == 20 || e.health > 1)
            {
                let mut event = EntityDamageEvent {
                    entity: e.id,
                    amount: 1,
                    cause: DamageCause::Effect { effect: effect.id },
                    cancelled: false,
                };
                let report = self.events.damage.dispatch(&mut event);
                event.cancelled =
                    self.plugin_damage(&event, event.cancelled || !report.failures.is_empty());
                event.cancelled |= !report.failures.is_empty();
                self.report(report);
                event.cancelled |= self.legacy_invulnerable(event.entity);
                if !event.cancelled {
                    e.set_health(
                        (e.precise_health() - f32::from(event.amount)).max(if effect.id == 19 {
                            1.0
                        } else {
                            0.0
                        }),
                    );
                }
            }
        }
        for effect in &mut e.effects {
            effect.ticks -= 1;
        }
        e.effects.retain(|effect| effect.ticks > 0);
        let (w, h) = self.redstone_entity_dimensions(e);
        let medium = self.world.medium_contact(e.position, w, h);
        let immune = matches!(e.kind, 36 | 41..=43) || e.effects.iter().any(|v| v.id == 12);
        if medium.water
            || self
                .world
                .rain_reaches(e.position.map(|v| v.floor() as i32))
            || immune
        {
            e.fire_ticks = 0;
        }
        if !immune && (medium.lava || medium.fire) {
            let level = e
                .armor
                .iter()
                .map(|i| i.enchantments[1].min(4))
                .max()
                .unwrap_or(0);
            e.fire_ticks =
                (if medium.lava { 300 } else { 160 }) * (100 - 15 * u16::from(level)) / 100;
        }
        if e.fire_ticks > 0 {
            e.fire_ticks -= 1;
            if self.tick.is_multiple_of(if medium.lava { 10 } else { 20 }) && !immune {
                let precise = crate::enchantments::mob_protection(
                    e,
                    if medium.lava { 4.0 } else { 1.0 },
                    Some(1),
                );
                let mut event = EntityDamageEvent {
                    entity: e.id,
                    amount: precise.ceil() as u8,
                    cause: DamageCause::Fire,
                    cancelled: false,
                };
                let original_amount = event.amount;
                let report = self.events.damage.dispatch(&mut event);
                event.cancelled =
                    self.plugin_damage(&event, event.cancelled || !report.failures.is_empty());
                event.cancelled |= !report.failures.is_empty();
                self.report(report);
                event.cancelled |= self.legacy_invulnerable(event.entity);
                if !event.cancelled {
                    let amount = if event.amount == original_amount {
                        precise
                    } else {
                        f32::from(event.amount)
                    };
                    e.set_health((e.precise_health() - amount).max(0.0));
                }
            }
        }
    }
}
