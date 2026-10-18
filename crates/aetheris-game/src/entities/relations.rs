//! Predação e fuga locais com seleção circular limitada, sem carregar terreno.
use super::*;
impl Game {
    pub(super) fn species_relation(&mut self, e: &mut StoredEntity) -> Option<[f32; 2]> {
        if !matches!(e.kind, 10 | 13 | 14 | 18 | 22 | 34 | 46 | 48) {
            return None;
        }
        if self.dynamics.relation_tick != Some(self.tick) {
            self.dynamics.relation_tick = Some(self.tick);
            let eligible: Vec<_> = self
                .dynamics
                .entities
                .values()
                .filter(|n| n.health > 0 && matches!(n.kind, 10 | 13 | 14 | 18 | 22 | 34 | 46 | 48))
                .map(|n| n.id)
                .collect();
            self.dynamics.relation_due = eligible
                .iter()
                .filter(|id| **id > self.dynamics.relation_cursor)
                .chain(
                    eligible
                        .iter()
                        .filter(|id| **id <= self.dynamics.relation_cursor),
                )
                .take(32)
                .copied()
                .collect();
            // O último ID da ordem circular, não o máximo, determina a próxima seleção.
            if let Some(id) = eligible
                .iter()
                .filter(|id| **id > self.dynamics.relation_cursor)
                .chain(
                    eligible
                        .iter()
                        .filter(|id| **id <= self.dynamics.relation_cursor),
                )
                .take(32)
                .last()
            {
                self.dynamics.relation_cursor = *id;
            }
        }
        if !self.dynamics.relation_due.remove(&e.id) {
            return None;
        }
        let wild = e.mob.as_ref().is_none_or(|m| m.companion.is_none());
        if e.mob.as_ref().is_some_and(|m| m.anger_ticks > 0) {
            return None;
        }
        let predator = wild && matches!(e.kind, 14 | 22);
        let target = self
            .dynamics
            .entities
            .values()
            .filter(|n| n.id != e.id && n.health > 0)
            .filter(|n| match e.kind {
                14 if predator => matches!(n.kind, 13 | 18),
                22 if predator => n.kind == 10,
                10 => n.kind == 22,
                13 => n.kind == 14 && n.mob.as_ref().is_none_or(|m| m.companion.is_none()),
                18 => matches!(n.kind, 14 | 22),
                34 | 46 | 48 => n.kind == 14,
                _ => false,
            })
            .filter(|n| distance(e.position, n.position) < if predator { 12.0 } else { 8.0 })
            .filter(|n| self.creature_visible(position(e.position), position(n.position)))
            .min_by(|a, b| {
                distance(e.position, a.position).total_cmp(&distance(e.position, b.position))
            })
            .cloned()?;
        let delta = [
            target.position[0] - e.position[0],
            target.position[2] - e.position[2],
        ];
        if predator {
            if distance(e.position, target.position) < 1.8 && e.delay == 0 {
                let mut prey = target;
                if self.species_hurt(
                    &mut prey,
                    if e.kind == 14 { 4 } else { 3 },
                    DamageCause::MobAttack { attacker: e.id },
                ) {
                    prey.motion[1] = 0.2;
                    self.dynamics.entities.insert(prey.id, prey);
                    self.dynamics.dirty = true;
                }
                e.delay = 20;
            }
            Some(delta)
        } else {
            Some([-delta[0], -delta[1]])
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::setup;
    use aetheris_plugin_api::PluginId;
    fn at(x: f32) -> Position {
        Position { x, y: 4.0, z: 2.5 }
    }
    #[test]
    fn wild_predators_and_skeleton_flight_obey_damage_veto() {
        let (_dir, mut g, _) = setup();
        g.tick = 100;
        let wolf = g.spawn_mob(14, at(2.5)).unwrap();
        let sheep = g.spawn_mob(13, at(3.5)).unwrap();
        let skeleton = g.spawn_mob(34, at(5.5)).unwrap();
        let mut e = g.dynamics.entities[&wolf].clone();
        assert!(g.species_relation(&mut e).unwrap()[0] > 0.0);
        assert_eq!(g.dynamics.entities[&sheep].health, 4);
        g.events
            .damage
            .register(PluginId(6300), 0, false, |e| {
                e.cancelled = true;
                Ok(())
            })
            .unwrap();
        g.tick += 1;
        e.delay = 0;
        g.dynamics.entities.get_mut(&sheep).unwrap().hurt_ticks = 0;
        g.species_relation(&mut e);
        assert_eq!(g.dynamics.entities[&sheep].health, 4);
        let mut s = g.dynamics.entities[&skeleton].clone();
        assert!(g.species_relation(&mut s).unwrap()[0] > 0.0);
    }
    #[test]
    fn relation_budget_rotates_instead_of_starving_later_entities() {
        let (_dir, mut g, _) = setup();
        let mut ids = Vec::new();
        for _ in 0..65 {
            ids.push(g.spawn_mob(14, at(2.5)).unwrap());
        }
        g.spawn_mob(13, at(6.5)).unwrap();
        let mut seen = BTreeSet::new();
        for tick in 100..103 {
            g.tick = tick;
            let mut called = 0;
            for id in &ids {
                let mut e = g.dynamics.entities[id].clone();
                if g.species_relation(&mut e).is_some() {
                    called += 1;
                    seen.insert(*id);
                }
            }
            assert!(called <= 32);
        }
        assert!(seen.contains(ids.last().unwrap()));
    }
}
