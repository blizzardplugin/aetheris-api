//! Aldeias por portas/casas, alimento, famílias e defensores; sem camas/comércio modernos.
use super::*;
use aetheris_plugin_api::block_updates::{BlockChange, BlockUpdateCause as Cause};
use aetheris_storage::VillagerState;
const HOUSE_LIMIT: usize = 1024;
const VILLAGE_RADIUS: f32 = 32.0;
const ADULT_TICKS: u32 = 24000;
fn delta(from: [f32; 3], to: [f32; 3]) -> [f32; 2] {
    [to[0] - from[0], to[2] - from[2]]
}
fn food_value(item: ItemStack) -> u8 {
    if item.data != 0 || item.name != [0; 32] || item.enchantments != [0; 25] {
        return 0;
    }
    match item.id {
        297 => 4,
        391 | 392 | 457 => 1,
        _ => 0,
    }
}
impl Game {
    /// Uma casa requer porta inteira, apoio e exposição ao céu assimétrica nos dois lados.
    pub(super) fn village_house(&self, p: [i32; 3]) -> Option<[i32; 3]> {
        let (p, lo, _) = self.mob_door_pair(p)?;
        let below = self.world.resident_block([p[0], p[1] - 1, p[2]])?;
        if !aetheris_world::redstone::conductor(below) {
            return None;
        }
        let d = if lo.data & 1 == 0 {
            [1, 0, 0]
        } else {
            [0, 0, 1]
        };
        let mut sky = [0; 2];
        for (side, sign) in [-1, 1].into_iter().enumerate() {
            for n in 1..=5 {
                let q = [p[0] + d[0] * n * sign, p[1], p[2] + d[2] * n * sign];
                self.world.resident_block(q)?;
                sky[side] += u8::from(self.world.agriculture_sky(q));
            }
        }
        if sky[0] == sky[1] {
            return None;
        }
        let sign = if sky[0] < sky[1] { -1 } else { 1 };
        let inside = [p[0] + d[0] * sign, p[1], p[2] + d[2] * sign];
        (self.world.resident_block(inside)?.id == 0
            && self
                .world
                .resident_block([inside[0], inside[1] + 1, inside[2]])?
                .id
                == 0)
            .then_some(inside)
    }
    pub(super) fn discover_village_houses(&mut self) {
        if !self.tick.is_multiple_of(20) {
            return;
        }
        let existing: Vec<_> = self.dynamics.village_houses.keys().copied().collect();
        for p in existing {
            if let Some(inside) = self.village_house(p) {
                self.dynamics.village_houses.insert(p, inside);
            } else {
                self.dynamics.village_houses.remove(&p);
            }
        }
        for p in self.world.mob_component_cells(64) {
            if self.dynamics.village_houses.len() >= HOUSE_LIMIT {
                break;
            }
            if self
                .world
                .resident_block(p)
                .is_some_and(|b| b.data & 8 == 0)
                && let Some(inside) = self.village_house(p)
            {
                self.dynamics.village_houses.insert(p, inside);
            }
        }
    }
    fn village_doors(&self, home: [i32; 3]) -> Vec<[i32; 3]> {
        let at = home.map(|v| v as f32);
        self.dynamics
            .village_houses
            .keys()
            .copied()
            .filter(|p| distance(at, p.map(|v| v as f32)) <= VILLAGE_RADIUS)
            .collect()
    }
    fn village_members(&self, home: [i32; 3]) -> Vec<u64> {
        let doors = self.village_doors(home);
        self.dynamics
            .entities
            .values()
            .filter(|e| {
                e.kind == 15
                    && e.health > 0
                    && self.world.contains(ChunkPos::from_block(
                        e.position[0].floor() as i32,
                        e.position[2].floor() as i32,
                    ))
                    && e.mob
                        .as_ref()
                        .and_then(|m| m.villager.as_ref())
                        .and_then(|v| v.home)
                        .is_some_and(|h| doors.contains(&h))
            })
            .map(|e| e.id)
            .collect()
    }
    pub(super) fn village_reputation(
        &mut self,
        at: [f32; 3],
        key: aetheris_storage::InventoryKey,
        change: i8,
    ) {
        for e in self
            .dynamics
            .entities
            .values_mut()
            .filter(|e| e.kind == 15 && e.health > 0 && distance(e.position, at) <= 32.0)
        {
            let state = e
                .mob
                .get_or_insert_default()
                .villager
                .get_or_insert_default();
            if let Some((_, r)) = state.reputation.iter_mut().find(|(k, _)| *k == key) {
                *r = r.saturating_add(change).clamp(-30, 10);
            } else if state.reputation.len() < 16 {
                state.reputation.push((key, change.clamp(-30, 10)));
            }
            // Saturação não perdoa um agressor já registrado nem toma memória ilimitada.
            self.dynamics.dirty = true;
        }
        for golem in self
            .dynamics
            .entities
            .values_mut()
            .filter(|e| e.kind == 20 && distance(e.position, at) <= 32.0)
        {
            let m = golem.mob.get_or_insert_default();
            m.anger = Some(key);
            m.anger_ticks = 1200;
            self.dynamics.dirty = true;
        }
    }
    fn villager_food(&mut self, e: &mut StoredEntity, v: &mut VillagerState) {
        if v.growth_ticks > 0 {
            return;
        }
        let farmer = self
            .dynamics
            .legacy
            .entities
            .iter()
            .find(|s| s.id == e.id)
            .and_then(|s| s.variant)
            .is_none_or(|profession| profession == 0);
        let pickups: Vec<_> = self
            .dynamics
            .entities
            .values()
            .filter(|i| i.kind == 0 && i.delay == 0 && distance(i.position, e.position) < 1.5)
            .map(|i| (i.id, inventory::item(i.item)))
            .collect();
        for (id, item) in pickups {
            let value = food_value(item);
            let wheat = farmer
                && item.id == 296
                && item.data == 0
                && item.name == [0; 32]
                && item.enchantments == [0; 25];
            if value == 0 && !wheat {
                continue;
            }
            let count = item.count.min(if wheat {
                12 - v.wheat
            } else {
                (24 - v.food) / value
            });
            if count == 0 {
                continue;
            }
            let mut event = EntityItemPickupEvent {
                collector: e.id,
                item_entity: id,
                count,
                cancelled: false,
            };
            let report = self.events.entity_item_pickup.dispatch(&mut event);
            event.cancelled =
                self.plugin_pickup(&event, event.cancelled || !report.failures.is_empty());
            event.cancelled |= !report.failures.is_empty();
            self.report(report);
            if event.cancelled {
                continue;
            }
            if wheat {
                v.wheat += count;
            } else {
                v.food += count * value;
            }
            if count == item.count {
                self.entity_packet(id, game::take_item(id, e.id));
                self.remove_world_entity(id);
            } else if let Some(i) = self.dynamics.entities.get_mut(&id) {
                i.item.count -= count;
                self.refresh_entity_view(id);
            }
            self.dynamics.dirty = true;
        }
        // Agricultor (profissão padrão): colhe/replanta uma lavoura madura por decisão.
        if v.food < 12 && farmer {
            let base = e.position.map(|v| v.floor() as i32);
            for d in [[1, 0], [-1, 0], [0, 1], [0, -1]] {
                let p = [base[0] + d[0], base[1], base[2] + d[1]];
                if let Some(b) = self.world.resident_block(p)
                    && matches!(b.id, 59 | 141 | 142 | 244)
                    && b.data == if b.id == 244 { 3 } else { 7 }
                    && (b.id != 59 || v.wheat <= 10)
                    && self
                        .world
                        .resident_block([p[0], p[1] - 1, p[2]])
                        .is_some_and(|b| b.id == 60)
                    && self.farm_commit(
                        None,
                        Cause::Grow,
                        vec![BlockChange {
                            position: p,
                            before: [b.id, b.data],
                            after: [b.id, 0],
                        }],
                        None,
                        vec![],
                    )
                {
                    if b.id == 59 {
                        v.wheat += 2;
                    } else {
                        v.food = (v.food + 2).min(24);
                    }
                    self.dynamics.dirty = true;
                    break;
                }
            }
        }
        while v.wheat >= 3 && v.food <= 20 {
            v.wheat -= 3;
            v.food += 4;
            self.dynamics.dirty = true;
        }
        // Partilha conserva unidades: não cria itens nem usa inventário de jogador.
        if v.food >= 18 {
            let mate = self
                .dynamics
                .entities
                .values()
                .find(|m| {
                    m.id != e.id
                        && m.kind == 15
                        && m.health > 0
                        && distance(m.position, e.position) < 3.0
                        && m.mob
                            .as_ref()
                            .and_then(|s| s.villager.as_ref())
                            .is_some_and(|v| v.food <= 6 && v.growth_ticks == 0)
                })
                .map(|m| m.id);
            if let Some(id) = mate {
                self.dynamics
                    .entities
                    .get_mut(&id)
                    .unwrap()
                    .mob
                    .as_mut()
                    .unwrap()
                    .villager
                    .as_mut()
                    .unwrap()
                    .food += 6;
                v.food -= 6;
                self.dynamics.dirty = true;
            }
        }
    }
    fn village_birth(&mut self, e: &mut StoredEntity, v: &mut VillagerState, home: [i32; 3]) {
        let members = self.village_members(home);
        let capacity = self.village_doors(home).len() * 35 / 100;
        if v.growth_ticks > 0
            || v.breed_ticks > 0
            || v.food < 12
            || members.len() >= capacity
            || self.dynamics.entities.len() >= MAX_ENTITIES
        {
            v.courtship_ticks = 0;
            return;
        }
        let mate = members
            .into_iter()
            .filter(|id| *id > e.id)
            .filter_map(|id| self.dynamics.entities.get(&id))
            .find(|m| {
                distance(m.position, e.position) < 3.0
                    && self.creature_visible(position(e.position), position(m.position))
                    && m.mob
                        .as_ref()
                        .and_then(|s| s.villager.as_ref())
                        .is_some_and(|v| v.growth_ticks == 0 && v.breed_ticks == 0 && v.food >= 12)
            })
            .cloned();
        let Some(mate) = mate else {
            v.courtship_ticks = 0;
            return;
        };
        v.courtship_ticks = (v.courtship_ticks + 20).min(300);
        if v.courtship_ticks < 300 {
            return;
        }
        let at = [
            (e.position[0] + mate.position[0]) * 0.5,
            e.position[1],
            (e.position[2] + mate.position[2]) * 0.5,
        ];
        let Some(at) = [at, e.position, mate.position]
            .into_iter()
            .find(|at| self.entity_free(*at, 0.3, 0.9))
        else {
            return;
        };
        let mut event = EntityBreedEvent {
            parents: [e.id, mate.id],
            kind: 15,
            cancelled: false,
        };
        let report = self.events.entity_breed.dispatch(&mut event);
        event.cancelled = self.plugin_breed(&event, event.cancelled || !report.failures.is_empty());
        event.cancelled |= !report.failures.is_empty();
        self.report(report);
        if event.cancelled {
            return;
        }
        let Some(child) = self.new_entity(15, at, [0.0; 3], ItemStack::default(), 0) else {
            return;
        };
        self.dynamics
            .entities
            .get_mut(&child)
            .unwrap()
            .mob
            .get_or_insert_default()
            .villager = Some(VillagerState {
            home: Some(home),
            growth_ticks: ADULT_TICKS,
            ..Default::default()
        });
        let other = self
            .dynamics
            .entities
            .get_mut(&mate.id)
            .unwrap()
            .mob
            .as_mut()
            .unwrap()
            .villager
            .as_mut()
            .unwrap();
        other.food -= 12;
        other.breed_ticks = 6000;
        other.courtship_ticks = 0;
        v.food -= 12;
        v.breed_ticks = 6000;
        v.courtship_ticks = 0;
        self.dynamics.dirty = true;
    }
    fn village_golem(&mut self, e: &StoredEntity, home: [i32; 3]) {
        if !e.age.is_multiple_of(200) || !self.config.gameplay.mob_spawning {
            return;
        }
        let members = self.village_members(home);
        if members.len() < 10
            || members.first() != Some(&e.id)
            || self.village_doors(home).len() < 21
        {
            return;
        }
        let center = home.map(|v| v as f32 + 0.5);
        let count = self
            .dynamics
            .entities
            .values()
            .filter(|m| m.kind == 20 && m.health > 0 && distance(m.position, center) <= 32.0)
            .count();
        if count >= members.len() / 10 {
            return;
        }
        for [dx, dz] in [[2.0, 0.0], [-2.0, 0.0], [0.0, 2.0], [0.0, -2.0]] {
            let at = [center[0] + dx, home[1] as f32, center[2] + dz];
            let ground = at.map(|v| v.floor() as i32);
            if self
                .world
                .resident_block([ground[0], ground[1] - 1, ground[2]])
                .is_some_and(aetheris_world::redstone::conductor)
                && self.entity_free(at, 1.4, 2.7)
                && self.spawn_mob(20, position(at)).is_some()
            {
                break;
            }
        }
    }
    pub(super) fn village_direction(&mut self, e: &mut StoredEntity) -> Option<[f32; 2]> {
        if e.kind == 20 {
            if e.age.is_multiple_of(20) && self.ecology_work(e.id, 1) {
                let target = self
                    .dynamics
                    .entities
                    .values()
                    .filter(|v| v.kind == 15 && distance(v.position, e.position) < 32.0)
                    .filter_map(|v| v.mob.as_ref()?.villager.as_ref())
                    .flat_map(|v| v.reputation.iter())
                    .filter(|(_, r)| *r <= -15)
                    .map(|(k, _)| *k)
                    .min();
                if let Some(key) = target {
                    let m = e.mob.get_or_insert_default();
                    m.anger = Some(key);
                    m.anger_ticks = 1200;
                }
            }
            return None;
        }
        if e.kind != 15 {
            return None;
        }
        let mut v = e
            .mob
            .as_mut()
            .and_then(|m| m.villager.take())
            .unwrap_or_default();
        let was_baby = v.growth_ticks > 0;
        v.growth_ticks = v.growth_ticks.saturating_sub(1);
        v.breed_ticks = v.breed_ticks.saturating_sub(1);
        if was_baby && v.growth_ticks == 0 {
            self.entity_packet(e.id, game::animal_age(e.id, false));
        }
        if e.age.is_multiple_of(20) && self.ecology_work(e.id, 2) {
            if v.home.is_some_and(|h| {
                self.village_house(h).is_none() || distance(e.position, h.map(|v| v as f32)) > 48.0
            }) {
                v.home = None;
            }
            if v.home.is_none() {
                v.home = self
                    .dynamics
                    .village_houses
                    .keys()
                    .filter(|h| distance(e.position, h.map(|v| v as f32)) <= 32.0)
                    .min_by(|a, b| {
                        distance(e.position, a.map(|v| v as f32))
                            .total_cmp(&distance(e.position, b.map(|v| v as f32)))
                    })
                    .copied();
            }
            self.villager_food(e, &mut v);
            if let Some(home) = v.home {
                self.village_birth(e, &mut v, home);
                self.village_golem(e, home);
            }
        }
        let threat = self
            .dynamics
            .entities
            .values()
            .filter(|m| {
                matches!(m.kind, 32 | 44 | 47)
                    && m.health > 0
                    && distance(m.position, e.position) < 8.0
            })
            .min_by(|a, b| {
                distance(a.position, e.position).total_cmp(&distance(b.position, e.position))
            });
        let direction = if let Some(threat) = threat {
            Some(delta(threat.position, e.position))
        } else if (self.dynamics.time >= 12000 || self.dynamics.weather.kind != 0)
            && let Some(home) = v.home.and_then(|h| self.dynamics.village_houses.get(&h))
        {
            let target = [home[0] as f32 + 0.5, home[1] as f32, home[2] as f32 + 0.5];
            Some(if distance(e.position, target) < 0.5 {
                [0.0; 2]
            } else {
                delta(e.position, target)
            })
        } else if let Some(home) = v.home
            && distance(e.position, home.map(|v| v as f32 + 0.5)) > 16.0
        {
            Some(delta(e.position, home.map(|v| v as f32 + 0.5)))
        } else {
            self.dynamics
                .entities
                .values()
                .find(|m| {
                    m.id != e.id
                        && m.kind == 15
                        && m.health > 0
                        && distance(e.position, m.position) > 3.0
                        && distance(e.position, m.position) < 8.0
                })
                .filter(|_| e.age % 200 < 40)
                .map(|m| delta(e.position, m.position))
        };
        e.mob.get_or_insert_default().villager = Some(v);
        direction
    }
}
impl Game {
    /// Zumbis perseguem o aldeão mais próximo e exigem visibilidade para golpear; nenhuma busca carrega terreno.
    pub(super) fn village_raid(
        &mut self,
        e: &mut StoredEntity,
        player_distance: Option<f32>,
    ) -> Option<[f32; 2]> {
        if !matches!(e.kind, 32 | 44 | 47) || self.world_difficulty() == 0 {
            return None;
        }
        let victim = self
            .dynamics
            .entities
            .values()
            .filter(|v| {
                v.kind == 15
                    && v.health > 0
                    && distance(v.position, e.position) < player_distance.unwrap_or(16.0)
            })
            .min_by(|a, b| {
                distance(a.position, e.position).total_cmp(&distance(b.position, e.position))
            })
            .cloned()?;
        let victim_at = victim.position;
        let dist = distance(e.position, victim_at);
        if dist < 2.0
            && e.delay == 0
            && self.creature_visible(position(e.position), position(victim_at))
        {
            e.delay = 20;
            let mut victim = victim;
            if self.species_hurt(&mut victim, 3, DamageCause::MobAttack { attacker: e.id }) {
                let old = victim.kind;
                if victim.health == 0
                    && (self.world_difficulty() == 3
                        || (self.world_difficulty() == 2 && random::next().is_multiple_of(2)))
                {
                    victim.kind = 44;
                    victim.set_health(20.0);
                    let villager = victim.mob.take().and_then(|m| m.villager);
                    victim.mob = Some(aetheris_storage::MobState {
                        villager,
                        ..Default::default()
                    });
                    victim.animal = None;
                }
                if old != victim.kind {
                    self.refresh_entity_view(victim.id);
                }
                self.dynamics.entities.insert(victim.id, victim);
                self.dynamics.dirty = true;
            }
        }
        Some(if dist < 1.5 {
            [0.0; 2]
        } else {
            delta(e.position, victim_at)
        })
    }
}
