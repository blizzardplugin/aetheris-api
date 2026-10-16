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
fn loot(kind: u8) -> Vec<ItemStack> {
    let ids: &[(u16, u8)] = match kind {
        10 => &[(365, 1), (288, 1)],
        11 => &[(363, 1), (334, 1)],
        12 => &[(319, 1)],
        13 => &[(423, 1), (35, 1)],
        14 | 15 | 19 | 20 | 22 => &[],
        16 => &[(363, 1), (334, 1)],
        17 => &[(351, 1)],
        18 => &[(411, 1), (415, 1)],
        21 => &[(332, 1)],
        32 | 44 | 47 => &[(367, 1)],
        33 => &[(289, 1)],
        34 | 46 | 48 => &[(352, 1), (262, 1)],
        35 | 40 => &[(287, 1), (375, 1)],
        36 => &[(367, 1), (371, 1)],
        37 => &[(341, 1)],
        38 => &[(368, 1)],
        42 => &[(378, 1)],
        43 => &[(369, 1)],
        45 => &[(353, 1)],
        _ => &[],
    };
    ids.iter()
        .map(|(id, count)| ItemStack {
            name: [0; 32],
            enchantments: [0; 25],
            id: *id,
            count: *count,
            data: 0,
        })
        .filter(|i| catalog::allowed(*i))
        .collect()
}
impl Game {
    pub(crate) fn natural_spawning(&mut self) {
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
    pub(crate) fn step_mob(&mut self, e: &mut StoredEntity) {
        let d = definition(e.kind).expect("mob validado");
        self.tick_animal(e);
        let target = self
            .players
            .iter()
            .filter(|(_, p)| {
                p.phase == Phase::Spawned
                    && p.survival
                    && p.vitals.health > 0
                    && !p.effects.iter().any(|e| e.id == 14)
            })
            .filter_map(|(id, p)| {
                let dist = distance(e.position, coordinates(p.position));
                (dist < 16.0).then_some((*id, p.position, dist))
            })
            .min_by(|a, b| a.2.total_cmp(&b.2));
        let mut direction = self.animal_direction(e);
        if d.hostile
            && let Some((id, at, dist)) = target
        {
            direction = Some([at.x - e.position[0], at.z - e.position[2]]);
            if dist < 2.0 && e.delay == 0 && self.melee_visible(position(e.position), at) {
                e.delay = 20;
                let before = self
                    .players
                    .get(&id)
                    .map(|p| (p.vitals.health, p.absorption));
                self.hurt(id, d.damage, DamageCause::MobAttack { attacker: e.id });
                if self
                    .players
                    .get(&id)
                    .map(|p| (p.vitals.health, p.absorption))
                    != before
                    && self.players.contains_key(&id)
                {
                    self.knockback_player(id, e.position, 0.3);
                }
                if e.kind == 40 {
                    self.apply_effect(id, 19, 140, 0);
                }
                if e.kind == 47 {
                    self.apply_effect(id, 17, 140, 0);
                }
                if e.kind == 48 {
                    self.apply_effect(id, 20, 140, 0);
                }
                if e.kind == 33 {
                    e.health = 0;
                }
            } else if matches!(e.kind, 34 | 46)
                && dist > 3.0
                && e.delay == 0
                && self.melee_visible(position(e.position), at)
            {
                e.delay = 40;
                let mut v = [
                    at.x - e.position[0],
                    at.y + 1.0 - e.position[1] - 1.4,
                    at.z - e.position[2],
                ];
                let len = v.iter().map(|v| v * v).sum::<f32>().sqrt().max(0.1);
                for axis in &mut v {
                    *axis = *axis / len * 0.8;
                }
                let _ = self.new_entity(
                    80,
                    [e.position[0], e.position[1] + 1.4, e.position[2]],
                    v,
                    ItemStack {
                        name: [0; 32],
                        enchantments: [0; 25],
                        id: 262,
                        count: 1,
                        data: 0,
                    },
                    e.id,
                );
            }
        }
        if direction.is_none() {
            let angle = ((e.id.wrapping_mul(31) + u64::from(e.age / 80) * 17) % 360) as f32;
            direction = Some([angle.to_radians().sin(), angle.to_radians().cos()]);
        }
        let [dx, dz] = direction.expect("direção atribuída");
        let len = dx.hypot(dz).max(0.1);
        let speed = if d.hostile { 0.07 } else { 0.035 };
        e.motion[0] = dx / len * speed;
        e.motion[2] = dz / len * speed;
        if d.flying {
            e.motion[1] = ((e.age as f32 * 0.04).sin()) * 0.03 + 0.04;
        }
        let old = e.position;
        let (width, height) = animals::dimensions(e).expect("mob validado");
        let ground = self.integrate_entity(e, width, height);
        if ground && distance(old, e.position) < speed * 0.5 {
            e.motion[1] = 0.35;
        }
        if e.position[1] < 0.0 {
            e.health = 0;
        }
    }
    pub(crate) fn attack_mob(&mut self, attacker: ConnectionId, target: u64) {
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
        let p = &self.players[&attacker];
        let mut next = p.inventory;
        let (raw, wear) = crate::survival::combat::weapon(p.held_item().id);
        let raw = raw
            .saturating_add(self.effect_level(attacker, 5) * 3)
            .saturating_sub(self.effect_level(attacker, 18) * 4)
            .max(1);
        if p.survival
            && let Some(slot) = p.hotbar[p.selected]
        {
            crate::survival::combat::wear(&mut next[slot as usize], wear);
        }
        let mut event = EntityDamageEvent {
            entity: target,
            amount: raw,
            cause: DamageCause::PlayerAttack {
                attacker: attacker.0,
            },
            cancelled: false,
        };
        let report = self.events.damage.dispatch(&mut event);
        event.cancelled |= !report.failures.is_empty();
        self.report(report);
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
        let armor = e.armor.map(inventory::item);
        let damage = (u16::from(event.amount.min(100))
            * u16::from(25 - crate::survival::combat::armor_points(&armor)))
        .div_ceil(25) as u8;
        e.health = e.health.saturating_sub(damage);
        for slot in &mut e.armor {
            let mut i = inventory::item(*slot);
            crate::survival::combat::wear(&mut i, u16::from((event.amount / 4).max(1)));
            *slot = inventory::stored(i);
        }
        let armor_packet = game::armor_equipment(target, &e.armor.map(inventory::item));
        e.owner = attacker.0;
        e.hurt_ticks = 10;
        let dx = e.position[0] - from[0];
        let dz = e.position[2] - from[2];
        let len = dx.hypot(dz).max(0.01);
        e.motion = [dx / len * 0.4, 0.3, dz / len * 0.4];
        self.dynamics.dirty = true;
        self.checkpoint_inventory(attacker);
        self.resync_inventory(attacker);
        self.entity_packet(target, game::entity_event(target, 2));
        self.entity_packet(target, armor_packet);
        let _ = d;
    }
    pub(crate) fn kill_mob(&mut self, mut entity: StoredEntity) {
        let baby = animals::baby(&entity);
        let mut loot = if baby { Vec::new() } else { loot(entity.kind) };
        loot.extend(
            entity
                .armor
                .iter()
                .copied()
                .map(inventory::item)
                .filter(|i| i.id != 0),
        );
        let orb_slots = if baby { 0 } else { 1 };
        if self.dynamics.entities.len() + loot.len() + orb_slots > MAX_ENTITIES {
            entity.health = 1;
            self.dynamics.entities.insert(entity.id, entity);
            self.dynamics.dirty = true;
            return;
        }
        let at = position(entity.position);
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
