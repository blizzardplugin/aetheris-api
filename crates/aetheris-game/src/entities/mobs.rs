//! Mobs antigos com AI limitada por entidade: andar, perseguir, atacar, morrer e soltar loot.
use super::*;
pub(super) struct Definition {
    pub health: u8,
    pub width: f32,
    pub height: f32,
    pub damage: u8,
    pub hostile: bool,
    pub flying: bool,
}
pub(super) fn definition(kind: u8) -> Option<Definition> {
    let (health, width, height, damage, hostile, flying) = match kind {
        10 => (4, 0.4, 0.7, 0, false, false),
        11 | 16 => (10, 0.9, 1.4, 0, false, false),
        12 => (10, 0.9, 0.9, 0, false, false),
        13 => (8, 0.9, 1.3, 0, false, false),
        14 => (8, 0.6, 0.8, 4, false, false),
        15 => (20, 0.6, 1.8, 0, false, false),
        17 => (10, 0.8, 0.8, 0, false, false),
        18 => (3, 0.4, 0.5, 0, false, false),
        19 => (6, 0.5, 0.9, 0, false, true),
        20 => (100, 1.4, 2.7, 10, false, false),
        21 => (4, 0.7, 1.9, 1, false, false),
        22 => (10, 0.6, 0.7, 0, false, false),
        23..=27 => (30, 1.4, 1.6, 0, false, false),
        32 | 36 | 44 | 47 => (20, 0.6, 1.8, 3, true, false),
        33 => (20, 0.6, 1.7, 6, true, false),
        34 | 46 | 48 => (20, 0.6, 1.8, 2, true, false),
        35 => (16, 1.4, 0.9, 2, true, false),
        37 | 42 => (4, 0.6, 0.6, 2, true, false),
        38 => (40, 0.6, 2.9, 7, true, false),
        39 => (8, 0.4, 0.3, 1, true, false),
        40 => (12, 0.7, 0.5, 2, true, false),
        41 => (10, 3.0, 3.0, 6, true, true),
        43 => (20, 0.6, 1.8, 6, true, true),
        45 => (26, 0.6, 1.8, 3, true, false),
        _ => return None,
    };
    Some(Definition {
        health,
        width,
        height,
        damage,
        hostile,
        flying,
    })
}
fn loot(kind: u8, level: u8) -> Vec<ItemStack> {
    loot_roll(kind, random::next(), level)
}
fn loot_roll(kind: u8, mut draw: u64, level: u8) -> Vec<ItemStack> {
    let entries: &[(u16, u8, u8, u16)] = match kind {
        10 => &[(365, 1, 1, 0), (288, 0, 2, 0)],
        11 | 16 => &[(363, 1, 3, 0), (334, 0, 2, 0)],
        12 => &[(319, 1, 3, 0)],
        13 => &[(423, 1, 2, 0), (35, 1, 1, 0)],
        17 => &[(351, 1, 3, 0)],
        18 => &[(411, 0, 1, 0), (415, 0, 1, 0)],
        20 => &[(265, 3, 5, 0), (38, 0, 2, 0)],
        21 => &[(332, 0, 15, 0)],
        23..=25 => &[(334, 0, 2, 0)],
        26 => &[(352, 0, 2, 0)],
        27 => &[(367, 0, 2, 0)],
        32 | 44 | 47 => &[(367, 0, 2, 0)],
        33 => &[(289, 0, 2, 0)],
        34 | 46 => &[(352, 0, 2, 0), (262, 0, 2, 0)],
        35 | 40 => &[(287, 0, 2, 0)],
        36 => &[(367, 0, 1, 0), (371, 0, 1, 0)],
        37 => &[(341, 0, 2, 0)],
        38 => &[(368, 0, 1, 0)],
        41 => &[(289, 0, 2, 0), (370, 0, 1, 0)],
        42 => &[(378, 0, 1, 0)],
        43 => &[(369, 0, 1, 0)],
        48 => &[(352, 0, 2, 0), (263, 0, 1, 0)],
        _ => &[],
    };
    let mut out = Vec::new();
    for &(id, min, max, data) in entries {
        draw = draw
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        let mut count = min + ((draw >> 32) % u64::from(max - min + 1)) as u8;
        if !matches!(id, 35 | 332) {
            count += ((draw >> 48) % u64::from(level + 1)) as u8;
        }
        if count > 0 {
            let item = ItemStack {
                id,
                count,
                data,
                ..Default::default()
            };
            if catalog::allowed(item) {
                out.push(item)
            }
        }
    }
    if kind == 45 {
        let ids = [348, 353, 331, 280, 374, 375, 289, 280];
        for n in 0..1 + draw % 3 {
            draw = draw.rotate_left(17).wrapping_add(1442695040888963407 + n);
            let item = ItemStack {
                id: ids[(draw as usize) % ids.len()],
                count: ((draw >> 32) % 3) as u8,
                data: 0,
                ..Default::default()
            };
            if item.count > 0 && catalog::allowed(item) {
                out.push(item)
            }
        }
    }
    out
}

impl Game {
    pub(crate) fn natural_spawning(&mut self) {
        if self.world.is_nether() {
            self.nether_spawning();
            return;
        }
        if !self.config.gameplay.mob_spawning
            || !self.tick.is_multiple_of(200)
            || self.dynamics.entities.len() > MAX_ENTITIES - 16
        {
            return;
        }
        if self
            .dynamics
            .entities
            .values()
            .filter(|e| definition(e.kind).is_some())
            .count()
            >= 64
        {
            return;
        }
        let players: Vec<_> = self
            .players
            .values()
            .filter(|p| p.phase == Phase::Spawned && p.survival)
            .map(|p| p.position)
            .take(4)
            .collect();
        for (index, p) in players.into_iter().enumerate() {
            let hash = self
                .tick
                .wrapping_mul(6364136223846793005)
                .wrapping_add(index as u64 * 31)
                .wrapping_add(self.config.world.seed as u64);
            let x = p.x.floor() as i32 + if hash & 1 == 0 { 8 } else { -8 };
            let z = p.z.floor() as i32 + ((hash >> 8) % 13) as i32 - 6;
            for y in ((p.y as i32 - 4).max(1)..=(p.y as i32 + 4).min(126)).rev() {
                if self.world.block(x, y as u8, z).is_ok_and(|b| b.id == 2) {
                    let kind = if self.dynamics.time >= 13000 && self.world_difficulty() != 0 {
                        [32, 33, 34, 35][((hash >> 12) % 4) as usize]
                    } else {
                        [10, 11, 12, 13][((hash >> 12) % 4) as usize]
                    };
                    if self
                        .spawn_mob(
                            kind,
                            Position {
                                x: x as f32 + 0.5,
                                y: y as f32 + 1.0,
                                z: z as f32 + 0.5,
                            },
                        )
                        .is_some()
                    {
                        break;
                    }
                }
            }
        }
    }
    fn nether_spawning(&mut self) {
        if !self.config.gameplay.mob_spawning
            || self.world_difficulty() == 0
            || !self.tick.is_multiple_of(200)
            || self.dynamics.entities.len() >= MAX_ENTITIES - 16
            || self
                .dynamics
                .entities
                .values()
                .filter(|e| definition(e.kind).is_some())
                .count()
                >= 64
        {
            return;
        }
        let players: Vec<_> = self
            .players
            .values()
            .filter(|p| p.phase == Phase::Spawned && p.survival && p.vitals.health > 0)
            .map(|p| p.position)
            .take(4)
            .collect();
        for p in players {
            for _ in 0..4 {
                let r = random::next();
                let x =
                    p.x.floor() as i32 + (24 + (r % 8) as i32) * if r & 8 == 0 { 1 } else { -1 };
                let z = p.z.floor() as i32 + ((r >> 8) % 33) as i32 - 16;
                let kind = match (r >> 16) % 152 {
                    0..=99 => 36,
                    100..=149 => 41,
                    _ => 42,
                };
                if kind == 41 && !(r >> 32).is_multiple_of(20) {
                    continue;
                }
                for y in ((p.y as i32 - 8).max(1)..=(p.y as i32 + 8).min(124)).rev() {
                    let floor = self.world.resident_block([x, y - 1, z]);
                    if floor.is_some_and(|b| {
                        b.id != 7
                            && !matches!(b.id, 8..=11 | 51)
                            && aetheris_world::blocks::collides(
                                b,
                                [0.0, 0.99, 0.0],
                                [1.0, 1.0, 1.0],
                            )
                    }) && self
                        .spawn_mob(
                            kind,
                            Position {
                                x: x as f32 + 0.5,
                                y: y as f32,
                                z: z as f32 + 0.5,
                            },
                        )
                        .is_some()
                    {
                        break;
                    }
                }
            }
        }
    }
    pub(crate) fn step_mob(&mut self, e: &mut StoredEntity) {
        let d = definition(e.kind).expect("mob validado");
        self.tick_animal(e);
        self.tick_species(e);
        self.tick_enderman(e);
        if e.health == 0 {
            return;
        }
        if let Some(mob) = &mut e.mob
            && mob.fishing_pull_ticks > 0
        {
            mob.fishing_pull_ticks -= 1;
            let (w, h) = animals::dimensions(e).expect("mob validado");
            self.integrate_entity(e, w, h);
            return;
        }
        if self.rest_bat(e) {
            return;
        }
        if self.step_ridden(e) {
            return;
        }
        if self.is_entity_equipment_open(e.id) {
            e.motion[0] = 0.0;
            e.motion[2] = 0.0;
            let (w, h) = animals::dimensions(e).expect("equino validado");
            self.integrate_entity(e, w, h);
            return;
        }
        let neutral = self.neutral_target(e);
        let target = self
            .players
            .iter()
            .filter(|(id, p)| {
                p.phase == Phase::Spawned
                    && p.survival
                    && p.vitals.health > 0
                    && !p.effects.iter().any(|e| e.id == 14)
                    && (neutral.is_none() || neutral == Some(**id))
            })
            .filter_map(|(id, p)| {
                let dist = distance(e.position, coordinates(p.position));
                (dist < if e.kind == 41 { 64.0 } else { 16.0 }).then_some((*id, p.position, dist))
            })
            .min_by(|a, b| a.2.total_cmp(&b.2));
        let ranged = self.ranged_attack(e, target);
        let special = self.creeper_direction(e, target);
        let relation = self.species_relation(e);
        if e.health == 0 {
            return;
        }
        let raid = self.village_raid(e, target.map(|(_, _, d)| d));
        let mut direction = special
            .or(relation)
            .or(raid)
            .or_else(|| self.guardian_direction(e))
            .or_else(|| self.companion_direction(e))
            .or_else(|| self.village_direction(e))
            .or_else(|| self.animal_direction(e));
        // Pigzombies/endermen are neutral until actually attacked. Spiders are neutral by daylight.
        let hostile = d.hostile
            && !matches!(e.kind, 36 | 38)
            && (e.kind != 35 || self.dynamics.time >= 13000);
        if special.is_none()
            && relation.is_none()
            && e.kind != 33
            && raid.is_none()
            && (hostile || neutral.is_some())
            && let Some((id, at, dist)) = target
        {
            direction = Some([at.x - e.position[0], at.z - e.position[2]]);
            if !ranged
                && !matches!(e.kind, 34 | 41 | 45 | 46)
                && dist < 2.0
                && e.delay == 0
                && self.melee_visible(position(e.position), at)
            {
                e.delay = 20;
                let before = self.players.get(&id).map(|p| {
                    (
                        p.vitals.precise_health(),
                        aetheris_items::health::value(p.absorption, p.absorption_debt),
                    )
                });
                let damage = if matches!(e.kind, 37 | 42) {
                    let size = e.mob.as_ref().and_then(|s| s.slime_size).unwrap_or(2);
                    if e.kind == 37 && size == 1 { 0 } else { size }
                } else {
                    d.damage
                };
                self.hurt(id, damage, DamageCause::MobAttack { attacker: e.id });
                if self.players.get(&id).map(|p| {
                    (
                        p.vitals.precise_health(),
                        aetheris_items::health::value(p.absorption, p.absorption_debt),
                    )
                }) != before
                    && self.players.contains_key(&id)
                {
                    self.knockback_player(id, e.position, 0.3);
                    if e.kind == 40 {
                        self.apply_effect(id, 19, 140, 0);
                    }
                    if e.kind == 47 {
                        self.apply_effect(id, 17, 140, 0);
                    }
                    if e.kind == 48 {
                        self.apply_effect(id, 20, 140, 0);
                    }
                }
            } else if !ranged
                && e.kind == 45
                && dist > 0.5
                && e.delay == 0
                && self.melee_visible(position(e.position), at)
            {
                let from = [e.position[0], e.position[1] + 1.4, e.position[2]];
                let Some(motion) = ranged::ballistic(from, [at.x, at.y + 0.8, at.z], 0.55, 0.03)
                else {
                    e.delay = 10;
                    return;
                };
                if self
                    .new_entity(
                        86,
                        from,
                        motion,
                        ItemStack {
                            id: 438,
                            count: 1,
                            data: if dist > 8.0 {
                                17
                            } else if self.players[&id].vitals.precise_health() >= 8.0
                                && !self.players[&id].effects.iter().any(|v| v.id == 19)
                            {
                                25
                            } else if dist <= 3.0
                                && !self.players[&id].effects.iter().any(|v| v.id == 18)
                            {
                                34
                            } else {
                                23
                            },
                            ..Default::default()
                        },
                        e.id,
                    )
                    .is_some()
                {
                    e.delay = 60;
                }
            } else if matches!(e.kind, 34 | 46)
                && dist > 0.5
                && e.delay == 0
                && self.melee_visible(position(e.position), at)
            {
                e.delay = 40;
                let from = [e.position[0], e.position[1] + 1.4, e.position[2]];
                let Some(v) = ranged::ballistic(from, [at.x, at.y + 1.0, at.z], 0.8, 0.05) else {
                    e.delay = 10;
                    return;
                };
                let arrow = self.new_entity(
                    80,
                    [e.position[0], e.position[1] + 1.4, e.position[2]],
                    v,
                    ItemStack {
                        properties: Default::default(),
                        repair_cost: 0,
                        name: [0; 32],
                        enchantments: [0; 25],
                        id: 262,
                        count: 1,
                        data: 0,
                    },
                    e.id,
                );
                if let Some(id) = arrow {
                    self.dynamics
                        .entities
                        .get_mut(&id)
                        .expect("flecha criada")
                        .health = 2;
                    if e.kind == 46 {
                        self.dynamics
                            .entities
                            .get_mut(&id)
                            .expect("flecha criada")
                            .effects
                            .push(aetheris_storage::StoredEffect {
                                id: 2,
                                ticks: 600,
                                amplifier: 0,
                            });
                    }
                }
            }
        }
        if e.kind == 33
            && special.is_none()
            && let Some((_, at, _)) = target
        {
            direction = Some([at.x - e.position[0], at.z - e.position[2]]);
        }
        if special.is_none()
            && relation.is_none()
            && let Some((_, at, dist)) = target
        {
            if ((matches!(e.kind, 34 | 45 | 46) && dist < 4.0) || (e.kind == 41 && dist < 10.0))
                && self.creature_visible(position(e.position), at)
            {
                direction = Some([e.position[0] - at.x, e.position[2] - at.z]);
            } else if matches!(e.kind, 34 | 46)
                && dist < 12.0
                && dist > 4.0
                && self.creature_visible(position(e.position), at)
            {
                let side = if (e.age / 60).is_multiple_of(2) {
                    1.0
                } else {
                    -1.0
                };
                direction = Some([
                    (at.z - e.position[2]) * side,
                    -(at.x - e.position[0]) * side,
                ]);
            }
        }
        if direction.is_none() {
            let angle = ((e.id.wrapping_mul(31) + u64::from(e.age / 80) * 17) % 360) as f32;
            direction = Some([angle.to_radians().sin(), angle.to_radians().cos()]);
        }
        let desired = direction.expect("direção atribuída");
        let mut flying_vertical = 0.04;
        let (direction, step_up) = if d.flying {
            let (direction, vertical) = self.navigate_flying(
                e,
                desired,
                if d.hostile {
                    target.map(|(_, at, _)| at.y + 2.0)
                } else {
                    None
                },
            );
            flying_vertical = vertical;
            (direction, false)
        } else {
            self.navigate_mob(e, desired)
        };
        let [dx, dz] = direction;
        let len = dx.hypot(dz).max(0.1);
        let mut speed = if relation.is_some() {
            0.1
        } else if d.hostile {
            0.07
        } else {
            0.035
        };
        if e.effects.iter().any(|v| v.id == 1) {
            speed *= 1.2;
        }
        if e.effects.iter().any(|v| v.id == 2) {
            speed *= 0.85;
        }
        if e.kind == 45
            && e.mob
                .as_ref()
                .and_then(|m| m.attack)
                .is_some_and(|a| a.drink != 0)
        {
            speed *= 0.25;
        }
        e.motion[0] = dx / len * speed;
        e.motion[2] = dz / len * speed;
        if d.flying {
            e.motion[1] = flying_vertical;
        }
        let swimming = e.kind == 17
            && self
                .world
                .resident_block(e.position.map(|v| v.floor() as i32))
                .is_some_and(|b| matches!(b.id, 8 | 9));
        if swimming {
            e.motion[1] = 0.04 + (e.age as f32 * 0.04).sin() * 0.03;
        }
        if e.kind == 18 && e.age.is_multiple_of(10) && e.motion[1].abs() < 0.05 {
            e.motion[1] = if relation.is_some() { 0.4 } else { 0.3 };
        }
        if step_up && e.motion[1].abs() < 0.05 {
            e.motion[1] = 0.35;
        }
        if matches!(e.kind, 37 | 42)
            && !self.entity_free(
                [e.position[0], e.position[1] - 0.05, e.position[2]],
                animals::dimensions(e).expect("slime").0,
                animals::dimensions(e).expect("slime").1,
            )
        {
            if e.age.is_multiple_of(if e.kind == 42 { 20 } else { 30 }) {
                e.motion[1] = if e.kind == 42 { 0.5 } else { 0.4 };
            } else {
                e.motion = [0.0; 3];
            }
        }
        let old = e.position;
        let (width, height) = animals::dimensions(e).expect("mob validado");
        let ground = self.integrate_entity(e, width, height);
        if matches!(e.kind, 35 | 40)
            && desired[0].hypot(desired[1]) > 0.01
            && distance(old, e.position) < speed * 0.5
        {
            let up = [e.position[0], e.position[1] + 0.15, e.position[2]];
            if self.entity_free(up, width, height) {
                e.motion[1] = 0.18;
            }
        }
        if ground && dx.hypot(dz) > 0.01 && !swimming && distance(old, e.position) < speed * 0.5 {
            e.motion[1] = 0.35;
        }
        if e.position[1] < 0.0 {
            e.set_health(0.0);
        }
    }
    pub(crate) fn attack_mob(&mut self, attacker: ConnectionId, target: u64) {
        if self.deflect_fireball(attacker, target) {
            return;
        }
        let Some(e) = self.dynamics.entities.get(&target).cloned() else {
            return;
        };
        let Some(d) = definition(e.kind) else {
            return;
        };
        let Some(p) = self.players.get(&attacker) else {
            return;
        };
        if p.phase != Phase::Spawned
            || p.vitals.health == 0
            || !p.seen_entities.contains(&target)
            || distance(coordinates(p.position), e.position) > 3.5
            || p.last_attack.is_some_and(|last| {
                self.now.saturating_duration_since(last) < Duration::from_millis(500)
            })
            || e.hurt_ticks > 0
            || !self.melee_visible(p.position, position(e.position))
        {
            return;
        }
        let original_armor = e.armor;
        let p = &self.players[&attacker];
        let mut next = p.inventory;
        let (_, wear) = crate::survival::combat::weapon(p.held_item().id);
        let weapon = crate::enchantments::active(self.players[&attacker].held_item());
        let raw = self.melee_power(attacker, Some(e.kind));
        let precise = crate::enchantments::mob_damage_precise(&e, raw, None);
        if p.survival
            && let Some(slot) = p.hotbar[p.selected]
        {
            crate::survival::combat::wear(&mut next[slot as usize], wear);
        }
        let mut event = EntityDamageEvent {
            entity: target,
            amount: precise.ceil() as u8,
            cause: DamageCause::PlayerAttack {
                attacker: attacker.0,
            },
            cancelled: false,
        };
        let original_amount = event.amount;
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
            self.resync_inventory(attacker);
            return;
        }
        let from = coordinates(self.players[&attacker].position);
        let p = self.players.get_mut(&attacker).expect("jogador existe");
        p.last_attack = Some(self.now);
        p.inventory = next;
        let e = self
            .dynamics
            .entities
            .get_mut(&target)
            .expect("mob residente");
        let damage = if event.amount == original_amount {
            precise
        } else {
            f32::from(event.amount.min(100))
        };
        e.set_health((e.precise_health() - damage).max(0.0));
        for slot in &mut e.armor {
            let mut i = inventory::item(*slot);
            crate::survival::combat::wear(&mut i, u16::from((event.amount / 4).max(1)));
            *slot = inventory::stored(i);
        }
        let armor_packet = game::armor_equipment(target, &e.armor.map(inventory::item));
        e.owner = attacker.0;
        e.owner_key = p.identity.as_ref().map(inventory::key);
        e.hurt_ticks = 10;
        let dx = e.position[0] - from[0];
        let dz = e.position[2] - from[2];
        let len = dx.hypot(dz).max(0.01);
        e.motion = [dx / len * 0.4, 0.3, dz / len * 0.4];
        let kind = e.kind;
        if weapon.enchantments[13] > 0 {
            e.fire_ticks = e.fire_ticks.max(u16::from(weapon.enchantments[13]) * 80);
        }
        let knock = 0.4 + 0.2 * f32::from(weapon.enchantments[12]);
        e.motion[0] *= knock / 0.4;
        e.motion[2] *= knock / 0.4;
        let key = e.owner_key;
        if weapon.enchantments[11] > 0 && matches!(kind, 35 | 39 | 40) {
            let ticks =
                20 + (random::next() % (10 * u64::from(weapon.enchantments[11]) + 1)) as u32;
            self.apply_mob_effect(target, 2, ticks, 3);
        }
        self.mob_thorns_from(target, attacker, original_armor);
        self.provoke_mob(target, attacker.0, key);
        self.dynamics.dirty = true;
        self.checkpoint_inventory(attacker);
        self.resync_inventory(attacker);
        self.entity_packet(target, game::entity_event(target, 2));
        self.entity_packet(target, armor_packet);
        let _ = d;
    }
    pub(crate) fn kill_mob(&mut self, mut entity: StoredEntity) {
        if entity.kind == 33 && entity.mob.as_ref().is_some_and(|s| s.fuse_ticks == 30) {
            self.remove_world_entity(entity.id);
            return;
        }
        let baby = animals::baby(&entity);
        let killer = self
            .players
            .get(&ConnectionId(entity.owner))
            .filter(|p| p.identity.as_ref().map(inventory::key) == entity.owner_key);
        let level = killer.map_or(0, |p| {
            crate::enchantments::active(p.held_item()).enchantments[14].min(3)
        });
        let mut loot = if baby {
            Vec::new()
        } else {
            loot(entity.kind, level)
        };
        if entity.kind == 43 && killer.is_none() {
            loot.clear();
        }
        if let Some(killer) = self
            .players
            .get(&ConnectionId(entity.owner))
            .filter(|p| p.identity.as_ref().map(inventory::key) == entity.owner_key)
        {
            let level = crate::enchantments::active(killer.held_item()).enchantments[14].min(3);
            let draw = random::next();
            let rare = if matches!(entity.kind, 32 | 44 | 47)
                && draw % 1000 < 25 + u64::from(level) * 10
            {
                Some(([265, 391, 392][((draw >> 16) % 3) as usize], 0))
            } else if entity.kind == 18 && draw % 1000 < 100 + u64::from(level) * 30 {
                Some((414, 0))
            } else if matches!(entity.kind, 35 | 40) && draw.is_multiple_of(3) {
                Some((375, 0))
            } else if entity.kind == 36 && draw % 1000 < 25 + u64::from(level) * 10 {
                Some((266, 0))
            } else if entity.kind == 48 && draw % 1000 < 25 + u64::from(level) * 10 {
                Some((397, 1))
            } else {
                None
            };
            if !baby && let Some((id, data)) = rare {
                loot.push(ItemStack {
                    id,
                    data,
                    count: 1,
                    ..Default::default()
                });
            }
        }
        if entity.fire_ticks > 0 {
            for item in &mut loot {
                item.id = match item.id {
                    365 => 366,
                    363 => 364,
                    319 => 320,
                    411 => 412,
                    423 => 424,
                    id => id,
                };
            }
        }
        loot.extend(
            entity
                .armor
                .iter()
                .copied()
                .map(inventory::item)
                .filter(|i| i.id != 0),
        );
        if entity.kind == 13 {
            let fleece = entity
                .mob
                .as_ref()
                .and_then(|s| s.fleece)
                .unwrap_or_default();
            loot.retain(|i| i.id != 35 || !fleece.sheared);
            for item in &mut loot {
                if item.id == 35 {
                    item.data = u16::from(fleece.color);
                }
            }
        }
        let slime_size = entity.mob.as_ref().and_then(|s| s.slime_size).unwrap_or(2);
        let split = if matches!(entity.kind, 37 | 42) && slime_size > 1 {
            2 + (entity.id % 3) as usize
        } else {
            0
        };
        if (entity.kind == 37 && slime_size > 1) || (entity.kind == 42 && slime_size == 1) {
            loot.clear();
        }
        loot.extend(Self::equine_death_items(&entity));
        if let Some([id, data]) = entity.mob.as_ref().and_then(|m| m.carried) {
            loot.push(ItemStack {
                id: u16::from(id),
                data: u16::from(data),
                count: 1,
                ..Default::default()
            });
        }
        if entity.kind == 12 && entity.mob.as_ref().and_then(|m| m.saddled) == Some(true) {
            loot.push(ItemStack {
                id: 329,
                count: 1,
                ..Default::default()
            });
        }
        let orb_slots = if baby { 0 } else { 1 };
        if self.dynamics.entities.len() + loot.len() + orb_slots + split > MAX_ENTITIES
            || self
                .dynamics
                .next_id
                .checked_add((loot.len() + orb_slots + split) as u64)
                .is_none()
        {
            entity.set_health(1.0);
            self.dynamics.entities.insert(entity.id, entity);
            self.dynamics.dirty = true;
            return;
        }
        let at = position(entity.position);
        for _ in 0..split {
            if let Some(id) = self.new_entity(
                entity.kind,
                entity.position,
                [0.0, 0.2, 0.0],
                ItemStack::default(),
                0,
            ) {
                let child = self.dynamics.entities.get_mut(&id).expect("slime criado");
                child.mob = Some(aetheris_storage::MobState {
                    slime_size: Some(slime_size / 2),
                    ..Default::default()
                });
                child.health = (slime_size / 2).pow(2);
            }
        }
        for item in loot {
            let _ = self.spawn_item(item, at);
        }
        if !baby
            && let Some(id) = self.new_entity(
                69,
                entity.position,
                [0.0, 0.1, 0.0],
                ItemStack::default(),
                0,
            )
        {
            self.dynamics
                .entities
                .get_mut(&id)
                .expect("orb criado")
                .health = if definition(entity.kind).is_some_and(|d| d.hostile) {
                5
            } else {
                1
            };
        }
        self.entity_packet(entity.id, game::entity_event(entity.id, 3));
        self.remove_world_entity(entity.id);
    }
    pub(crate) fn use_spawn_egg(&mut self, id: ConnectionId, at: Position) -> bool {
        let p = &self.players[&id];
        let held = p.held_item();
        if held.id != 383 {
            return false;
        }
        let mut next = p.inventory;
        if p.survival
            && let Some(slot) = p.hotbar[p.selected]
        {
            next[slot as usize].count -= 1;
            if next[slot as usize].count == 0 {
                next[slot as usize] = ItemStack::default();
            }
        }
        if definition(held.data as u8).is_none()
            || !self.action_allowed(
                id,
                at.x.floor() as i32,
                at.y.floor().clamp(1.0, 127.0) as u8,
                at.z.floor() as i32,
            )
            || self.dynamics.entities.len() >= MAX_ENTITIES
        {
            return true;
        }
        if !self.authorize_inventory(
            id,
            InventoryAction::Projectile,
            &transactions::differences(&self.players[&id].inventory, &next),
        ) {
            self.resync_inventory(id);
            return true;
        }
        if self.spawn_mob(held.data as u8, at).is_some() {
            self.players.get_mut(&id).expect("jogador existe").inventory = next;
            self.checkpoint_inventory(id);
            self.resync_inventory(id);
        }
        true
    }
}
#[cfg(test)]
mod drop_profile_tests {
    use super::*;
    #[test]
    fn native_drop_ranges_include_zero_and_every_generated_stack_is_valid() {
        let mut saw_zero = false;
        let mut saw_positive = false;
        for draw in 0..512 {
            for kind in 10..=48 {
                for level in [0, 3] {
                    let drops = loot_roll(kind, draw, level);
                    assert!(drops.iter().all(|i| catalog::allowed(*i)));
                    if kind == 37 && level == 0 {
                        let count = drops.iter().map(|i| i.count).sum::<u8>();
                        assert!(count <= 2);
                        saw_zero |= count == 0;
                        saw_positive |= count > 0;
                    }
                    if kind == 41 {
                        assert!(drops.iter().all(|i| matches!(i.id, 289 | 370)));
                    }
                }
            }
        }
        assert!(saw_zero && saw_positive);
    }
    #[test]
    fn burning_animals_drop_cooked_meat_without_duplicating_raw_meat() {
        let (_dir, mut g, _) = crate::tests::setup();
        let id = g
            .spawn_mob(
                11,
                Position {
                    x: 2.5,
                    y: 4.0,
                    z: 2.5,
                },
            )
            .unwrap();
        let mut e = g.dynamics.entities[&id].clone();
        e.fire_ticks = 100;
        e.set_health(0.0);
        g.kill_mob(e);
        assert!(!g.dynamics.entities.contains_key(&id));
        assert!(
            g.dynamics
                .entities
                .values()
                .any(|e| e.kind == 0 && e.item.id == 364)
        );
        assert!(
            !g.dynamics
                .entities
                .values()
                .any(|e| e.kind == 0 && e.item.id == 363)
        );
    }
}
