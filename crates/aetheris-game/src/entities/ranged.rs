//! Carga, rajadas e consumo defensivo sem trabalho pendente ilimitado.
use super::*;
use aetheris_storage::{MobAttackState, StoredEffect};
/// Resolve a trajetória discreta com o mesmo arrasto/gravidade do integrador de projéteis.
pub(super) fn ballistic(
    from: [f32; 3],
    to: [f32; 3],
    speed: f32,
    gravity: f32,
) -> Option<[f32; 3]> {
    const MAX_FLIGHT_TICKS: i32 = 80;
    const DRAG: f32 = 0.99;
    let delta: [f32; 3] = std::array::from_fn(|i| to[i] - from[i]);
    for ticks in 1..=MAX_FLIGHT_TICKS {
        let sum = (1.0 - DRAG.powi(ticks)) / (1.0 - DRAG);
        let v = [
            delta[0] / sum,
            (delta[1] + gravity / (1.0 - DRAG) * (ticks as f32 - sum)) / sum,
            delta[2] / sum,
        ];
        if v.iter().all(|x| x.is_finite()) && v.iter().map(|v| v * v).sum::<f32>() <= speed * speed
        {
            return Some(v);
        }
    }
    None
}
impl Game {
    pub(super) fn ranged_attack(
        &mut self,
        e: &mut StoredEntity,
        target: Option<(ConnectionId, Position, f32)>,
    ) -> bool {
        if !matches!(e.kind, 41 | 43 | 45) {
            return false;
        }
        let mut state = e.mob.as_ref().and_then(|m| m.attack).unwrap_or_default();
        if e.kind == 45 {
            if state.drink != 0 {
                if e.delay == 0 {
                    match state.drink {
                        21 => {
                            e.set_health(
                                (e.precise_health() + 4.0)
                                    .min(f32::from(creatures::maximum_health(e))),
                            );
                        }
                        meta => {
                            if let Some((id, ticks, amplifier)) =
                                crate::effects::potion(u16::from(meta))
                            {
                                if let Some(old) = e.effects.iter_mut().find(|v| v.id == id) {
                                    old.ticks = old.ticks.max(ticks);
                                } else {
                                    e.effects.push(StoredEffect {
                                        id,
                                        ticks,
                                        amplifier,
                                    });
                                }
                                self.entity_packet(
                                    e.id,
                                    game::mob_effect(e.id, 1, id, amplifier, ticks),
                                );
                            }
                        }
                    }
                    state.drink = 0;
                    e.delay = 20;
                }
                e.mob.get_or_insert_default().attack = Some(state);
                return true;
            }
            if e.delay == 0 {
                let feet = self
                    .world
                    .resident_block(e.position.map(|v| v.floor() as i32));
                let has = |id| e.effects.iter().any(|v| v.id == id);
                let drink = if e.fire_ticks > 0 && !has(12) {
                    12
                } else if feet.is_some_and(|b| matches!(b.id, 8 | 9)) && !has(13) {
                    19
                } else if e.precise_health() < f32::from(creatures::maximum_health(e)) {
                    21
                } else if target.is_some_and(|(_, _, d)| d > 11.0) && !has(1) {
                    14
                } else {
                    0
                };
                if drink != 0 {
                    e.mob.get_or_insert_default().attack = Some(MobAttackState { phase: 0, drink });
                    e.delay = 32;
                    return true;
                }
            }
            return false;
        }
        let Some((_, at, _dist)) =
            target.filter(|(_, at, _)| self.creature_visible(position(e.position), *at))
        else {
            state.phase = 0;
            e.mob.get_or_insert_default().attack = Some(state);
            return true;
        };
        if e.kind == 43 && _dist < 2.0 {
            if state.phase != 0 {
                e.delay = 0;
            }
            state.phase = 0;
            e.mob.get_or_insert_default().attack = Some(state);
            return false;
        }
        if e.delay > 0 {
            return true;
        }
        if state.phase == 0 {
            state.phase = 1;
            e.delay = if e.kind == 41 { 20 } else { 60 };
        } else {
            let height = if e.kind == 41 { 1.5 } else { 1.4 };
            let mut from = [e.position[0], e.position[1] + height, e.position[2]];
            let delta = [at.x - from[0], at.y + 0.8 - from[1], at.z - from[2]];
            let length = delta.iter().map(|v| v * v).sum::<f32>().sqrt().max(0.1);
            let speed = if e.kind == 41 { 0.45 } else { 0.6 };
            let motion = std::array::from_fn(|i| delta[i] / length * speed);
            // Partida fora do volume do lançador evita colisão imediata.
            let offset = if e.kind == 41 { 1.7 } else { 0.5 };
            for i in 0..3 {
                from[i] += delta[i] / length * offset;
            }
            if self
                .new_entity(
                    if e.kind == 41 { 85 } else { 94 },
                    from,
                    motion,
                    ItemStack::default(),
                    e.id,
                )
                .is_some()
            {
                if e.kind == 41 || state.phase == 3 {
                    state.phase = 0;
                    e.delay = if e.kind == 41 { 40 } else { 100 };
                } else {
                    state.phase += 1;
                    e.delay = 6;
                }
            } else {
                e.delay = 10;
            }
        }
        e.mob.get_or_insert_default().attack = Some(state);
        true
    }
    pub(super) fn fireball_impact(
        &mut self,
        e: &StoredEntity,
        target: Option<ConnectionId>,
        mob: Option<u64>,
    ) -> bool {
        if e.kind == 85 {
            if !self.mob_explosion(e, 1.0) {
                return false;
            }
            self.ghast_ignite(e.position);
        } else if e.kind == 94 {
            if let Some(id) = target {
                let before = self.players.get(&id).map(|p| {
                    (
                        p.vitals.precise_health(),
                        aetheris_items::health::value(p.absorption, p.absorption_debt),
                    )
                });
                self.projectile_damage_player(id, 5, e.owner, e.owner_key, e.position);
                if self.players.get(&id).map(|p| {
                    (
                        p.vitals.precise_health(),
                        aetheris_items::health::value(p.absorption, p.absorption_debt),
                    )
                }) != before
                    && let Some(p) = self.players.get_mut(&id)
                {
                    p.fire_ticks = p.fire_ticks.max(100);
                }
            }
            if let Some(id) = mob
                && let Some(mut victim) = self.dynamics.entities.get(&id).cloned()
                && !matches!(victim.kind, 36 | 42 | 43 | 48)
                && self.species_hurt(
                    &mut victim,
                    5,
                    DamageCause::Projectile { attacker: e.owner },
                )
            {
                victim.fire_ticks = 100;
                self.dynamics.entities.insert(id, victim);
                self.dynamics.dirty = true;
            }
        }
        true
    }
    pub(super) fn deflect_fireball(&mut self, attacker: ConnectionId, target: u64) -> bool {
        let Some(e) = self
            .dynamics
            .entities
            .get(&target)
            .cloned()
            .filter(|e| e.kind == 85)
        else {
            return false;
        };
        let p = &self.players[&attacker];
        if !self.creature_access(attacker, &e)
            || p.last_attack
                .is_some_and(|t| self.now.saturating_duration_since(t) < Duration::from_millis(500))
        {
            return true;
        }
        let mut next = p.inventory;
        if p.survival
            && let Some(slot) = p.hotbar[p.selected]
        {
            crate::survival::combat::wear(&mut next[slot as usize], 1);
        }
        let mut event = EntityDamageEvent {
            entity: target,
            amount: 1,
            cause: DamageCause::PlayerAttack {
                attacker: attacker.0,
            },
            cancelled: false,
        };
        let report = self.events.damage.dispatch(&mut event);
        event.cancelled =
            self.plugin_damage(&event, event.cancelled || !report.failures.is_empty());
        event.cancelled |= !report.failures.is_empty();
        self.report(report);
        event.cancelled |= self.legacy_invulnerable(event.entity);
        if event.cancelled
            || event.amount == 0
            || !self.authorize_inventory(
                attacker,
                InventoryAction::Combat,
                &transactions::differences(&self.players[&attacker].inventory, &next),
            )
        {
            return true;
        }
        let p = self.players.get_mut(&attacker).expect("jogador validado");
        p.inventory = next;
        p.last_attack = Some(self.now);
        let yaw = p.rotation[0].to_radians();
        let pitch = p.rotation[2].to_radians();
        let e = self
            .dynamics
            .entities
            .get_mut(&target)
            .expect("projétil residente");
        e.owner = attacker.0;
        e.owner_key = p.identity.as_ref().map(inventory::key);
        e.motion = [
            -yaw.sin() * pitch.cos() * 0.7,
            -pitch.sin() * 0.7,
            yaw.cos() * pitch.cos() * 0.7,
        ];
        e.age = 0;
        let motion = e.motion;
        self.dynamics.dirty = true;
        self.entity_packet(target, game::entity_motion(target, motion));
        self.checkpoint_inventory(attacker);
        self.resync_inventory(attacker);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::setup;

    #[test]
    fn witch_heals_a_fractional_wound_below_the_integer_ceiling() {
        let (_dir, mut g, _) = setup();
        let id = g
            .spawn_mob(
                45,
                Position {
                    x: 2.5,
                    y: 4.0,
                    z: 2.5,
                },
            )
            .unwrap();
        let mut e = g.dynamics.entities[&id].clone();
        e.set_health(25.875);
        e.delay = 0;
        assert!(g.ranged_attack(&mut e, None));
        assert_eq!(e.mob.as_ref().unwrap().attack.unwrap().drink, 21);
        e.delay = 0;
        assert!(g.ranged_attack(&mut e, None));
        assert_eq!(e.precise_health(), 26.0);
    }
}
