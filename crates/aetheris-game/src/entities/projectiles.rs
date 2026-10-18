//! Projéteis são percorridos em segmentos finitos; não existe hit concedido pelo cliente.
use super::*;
impl Game {
    pub(crate) fn start_projectile(&mut self, id: ConnectionId) -> bool {
        let held = self.players[&id].held_item();
        if !matches!(held.id, 261 | 332 | 344 | 438) {
            return false;
        }
        if self.players[&id].using_item.is_none() {
            self.players
                .get_mut(&id)
                .expect("jogador existe")
                .using_item = Some((held, self.now));
        }
        if held.id != 261 {
            self.release_projectile(id);
        }
        true
    }
    pub(crate) fn release_projectile(&mut self, id: ConnectionId) {
        let p = self.players.get_mut(&id).expect("jogador existe");
        let Some((held, since)) = p.using_item.take() else {
            return;
        };
        if p.held_item() != held
            || p.phase != Phase::Spawned
            || p.vitals.health == 0
            || self.dynamics.entities.len() >= MAX_ENTITIES
            || self
                .dynamics
                .entities
                .values()
                .filter(|e| matches!(e.kind, 80..=82 | 86))
                .count()
                >= 64
        {
            self.resync_inventory(id);
            return;
        }
        let p = &self.players[&id];
        let mut next = p.inventory;
        let slot = p.hotbar[p.selected];
        let (kind, speed) = if held.id == 261 {
            let charge = self.now.saturating_duration_since(since).as_secs_f32();
            let power = ((charge * charge + 2.0 * charge) / 3.0).min(1.0);
            if power < 0.1 {
                return;
            }
            if p.survival {
                let Some(ammo) = next.iter().position(|i| i.id == 262 && i.data == 0) else {
                    self.resync_inventory(id);
                    return;
                };
                if held.enchantments[22] == 0 {
                    next[ammo].count -= 1;
                }
                if next[ammo].count == 0 {
                    next[ammo] = ItemStack::default();
                }
                if let Some(slot) = slot {
                    crate::survival::combat::wear(&mut next[slot as usize], 1);
                }
            }
            (80, 3.0 * power)
        } else {
            if p.survival
                && let Some(slot) = slot
            {
                next[slot as usize].count -= 1;
                if next[slot as usize].count == 0 {
                    next[slot as usize] = ItemStack::default();
                }
            }
            (
                match held.id {
                    332 => 81,
                    344 => 82,
                    438 => 86,
                    _ => return,
                },
                if held.id == 438 { 0.5 } else { 1.5 },
            )
        };
        let yaw = p.rotation[0].to_radians();
        let pitch = p.rotation[2].to_radians();
        let motion = [
            -yaw.sin() * pitch.cos() * speed,
            -pitch.sin() * speed,
            yaw.cos() * pitch.cos() * speed,
        ];
        let at = [p.position.x, p.position.y + EYE_HEIGHT - 0.1, p.position.z];
        let item = if kind == 80 {
            ItemStack {
                properties: Default::default(),
                repair_cost: 0,
                name: [0; 32],
                enchantments: [0; 25],
                id: 262,
                count: 1,
                data: 0,
            }
        } else {
            ItemStack { count: 1, ..held }
        };
        if !self.authorize_inventory(
            id,
            InventoryAction::Projectile,
            &transactions::differences(&self.players[&id].inventory, &next),
        ) {
            self.resync_inventory(id);
            return;
        }
        if let Some(entity) = self.new_entity(kind, at, motion, item, id.0) {
            self.players.get_mut(&id).expect("jogador existe").inventory = next;
            let e = self
                .dynamics
                .entities
                .get_mut(&entity)
                .expect("projétil criado");
            e.health = if kind == 80 {
                (speed
                    * 2.0
                    * (1.0
                        + if held.enchantments[19] > 0 {
                            0.25 * (f32::from(held.enchantments[19].min(5)) + 1.0)
                        } else {
                            0.0
                        }))
                .ceil() as u8
            } else {
                0
            };
            e.flags = u8::from(!self.players[&id].survival || held.enchantments[22] > 0)
                | (held.enchantments[20].min(2) << 2);
            if held.enchantments[21] > 0 {
                e.fire_ticks = 100;
            }
            self.checkpoint_inventory(id);
        }
        self.resync_inventory(id);
    }
    pub(crate) fn step_projectile(&mut self, e: &mut StoredEntity) -> bool {
        if e.owner < (1u64 << 63)
            && let Some(key) = e.owner_key
        {
            e.owner = self
                .players
                .iter()
                .find(|(_, p)| p.identity.as_ref().map(inventory::key) == Some(key))
                .map_or(0, |(id, _)| id.0);
        }
        if e.flags & 2 != 0 {
            if e.age > 1200 {
                return false;
            }
            if !self.rs_arrow_button(e.position) {
                if e.flags & 1 != 0 {
                    return false;
                }
                e.flags = 0;
                e.kind = 0;
                e.age = 0;
            }
            return true;
        }
        if e.age > if matches!(e.kind, 85 | 94) { 200 } else { 1200 } {
            return false;
        }
        let steps = (e.motion.iter().map(|v| v * v).sum::<f32>().sqrt() / 0.1)
            .ceil()
            .max(1.0) as usize;
        for _ in 0..steps {
            let point = std::array::from_fn(|i| e.position[i] + e.motion[i] / steps as f32);
            if point[1] < 0.0 || point[1] > 127.0 {
                return false;
            }
            if e.kind == 80 && self.rs_arrow_button(point) {
                e.position = point;
                e.motion = [0.0; 3];
                e.flags |= 2;
                e.delay = 10;
                return true;
            }
            if !self.entity_free(point, 0.1, 0.1) {
                if matches!(e.kind, 85 | 94) {
                    if !self.fireball_impact(e, None, None) {
                        e.motion = [0.0; 3];
                        return true;
                    }
                    if e.kind == 94 {
                        let _ = self.rs_projectile_impact(e);
                    }
                    return false;
                }
                if let Some(alive) = self.rs_projectile_impact(e) {
                    return alive;
                }
                if e.kind == 80 && e.flags & 1 == 0 {
                    let _ = self.spawn_item(
                        ItemStack {
                            properties: Default::default(),
                            repair_cost: 0,
                            name: [0; 32],
                            enchantments: [0; 25],
                            id: 262,
                            count: 1,
                            data: 0,
                        },
                        position(e.position),
                    );
                }
                if e.kind == 86 {
                    self.splash_potion(e);
                }
                if e.kind == 82 && (e.id ^ u64::from(e.age)).is_multiple_of(8) {
                    let _ = self.spawn_mob(10, position(e.position));
                }
                return false;
            }
            e.position = point;
            let target = self
                .players
                .iter()
                .find(|(id, p)| {
                    p.phase == Phase::Spawned
                        && p.survival
                        && p.vitals.health > 0
                        && (id.0 != e.owner || e.age > 5)
                        && (point[0] - p.position.x).abs() < 0.4
                        && (point[2] - p.position.z).abs() < 0.4
                        && (p.position.y..=p.position.y + 1.8).contains(&point[1])
                })
                .map(|(id, _)| *id);
            if let Some(target) = target {
                if e.kind == 68 {
                    return self.rs_projectile_impact(e).unwrap_or(false);
                }
                if matches!(e.kind, 85 | 94) {
                    if !self.fireball_impact(e, Some(target), None) {
                        e.motion = [0.0; 3];
                        return true;
                    }
                    return false;
                }
                if e.kind == 86 {
                    self.splash_potion(e);
                } else if e.kind == 80 {
                    let before = self.players.get(&target).map(|p| {
                        (
                            p.vitals.precise_health(),
                            aetheris_items::health::value(p.absorption, p.absorption_debt),
                        )
                    });
                    self.projectile_damage_player(
                        target,
                        e.health.max(1),
                        e.owner,
                        e.owner_key,
                        e.position,
                    );
                    if self.players.get(&target).map(|p| {
                        (
                            p.vitals.precise_health(),
                            aetheris_items::health::value(p.absorption, p.absorption_debt),
                        )
                    }) != before
                        && self.players.contains_key(&target)
                    {
                        if e.fire_ticks > 0 {
                            self.ignite_enchanted_player(target, 100);
                        }
                        self.knockback_player(
                            target,
                            [
                                self.players[&target].position.x - e.motion[0],
                                self.players[&target].position.y,
                                self.players[&target].position.z - e.motion[2],
                            ],
                            0.4 + 0.6 * f32::from((e.flags >> 2) & 3),
                        );
                        for effect in &e.effects {
                            self.apply_effect(target, effect.id, effect.ticks, effect.amplifier);
                        }
                    }
                }
                return false;
            }
            let target = self
                .dynamics
                .entities
                .values()
                .find(|target| {
                    target.id != e.id
                        && target.id != e.owner
                        && animals::dimensions(target).is_some_and(|(width, height)| {
                            (point[0] - target.position[0]).abs() < width / 2.0 + 0.1
                                && (point[2] - target.position[2]).abs() < width / 2.0 + 0.1
                                && (target.position[1]..=target.position[1] + height)
                                    .contains(&point[1])
                        })
                })
                .map(|target| target.id);
            if let Some(target) = target {
                if e.kind == 68 {
                    return self.rs_projectile_impact(e).unwrap_or(false);
                }
                if self.dynamics.entities[&target].kind == 38 {
                    let mut enderman = self.dynamics.entities[&target].clone();
                    if self.enderman_evade(&mut enderman) {
                        self.entity_packet(
                            target,
                            game::move_entity(target, position(enderman.position), 0.0),
                        );
                        self.dynamics.entities.insert(target, enderman);
                        self.dynamics.dirty = true;
                        return false;
                    }
                }
                if matches!(e.kind, 85 | 94) {
                    if !self.fireball_impact(e, None, Some(target)) {
                        e.motion = [0.0; 3];
                        return true;
                    }
                    return false;
                }
                if e.kind == 86 {
                    self.splash_potion(e);
                } else {
                    let damage = if e.kind == 80 {
                        e.health.max(1)
                    } else if e.kind == 81 && self.dynamics.entities[&target].kind == 43 {
                        3
                    } else {
                        0
                    };
                    if self.dynamics.entities[&target].hurt_ticks > 0 {
                        return false;
                    }
                    let original_armor = self.dynamics.entities[&target].armor;
                    let precise = crate::enchantments::mob_damage_precise(
                        &self.dynamics.entities[&target],
                        f32::from(damage),
                        Some(4),
                    );
                    let mut event = EntityDamageEvent {
                        entity: target,
                        amount: precise.ceil() as u8,
                        cause: DamageCause::Projectile { attacker: e.owner },
                        cancelled: false,
                    };
                    let original_amount = event.amount;
                    let report = self.events.damage.dispatch(&mut event);
                    event.cancelled =
                        self.plugin_damage(&event, event.cancelled || !report.failures.is_empty());
                    event.cancelled |= !report.failures.is_empty();
                    self.report(report);
                    event.cancelled |= self.legacy_invulnerable(event.entity);
                    if !event.cancelled
                        && event.amount > 0
                        && let Some(mob) = self.dynamics.entities.get_mut(&target)
                    {
                        let damage = if event.amount == original_amount {
                            precise
                        } else {
                            f32::from(event.amount)
                        };
                        mob.set_health((mob.precise_health() - damage).max(0.0));
                        for slot in &mut mob.armor {
                            let mut it = inventory::item(*slot);
                            crate::survival::combat::wear(
                                &mut it,
                                u16::from((event.amount / 4).max(1)),
                            );
                            *slot = inventory::stored(it);
                        }
                        let equipment =
                            game::armor_equipment(target, &mob.armor.map(inventory::item));
                        let length = e.motion[0].hypot(e.motion[2]).max(0.01);
                        let punch = 0.6 * f32::from((e.flags >> 2) & 3);
                        mob.motion[0] += e.motion[0] / length * punch;
                        mob.motion[2] += e.motion[2] / length * punch;
                        mob.hurt_ticks = 10;
                        if e.fire_ticks > 0 {
                            mob.fire_ticks = 100;
                        }
                        self.dynamics.dirty = true;
                        self.entity_packet(target, game::entity_event(target, 2));
                        self.entity_packet(target, equipment);
                        if e.owner < (1 << 63)
                            && e.owner_key.is_some()
                            && self.players.get(&ConnectionId(e.owner)).is_some_and(|p| {
                                p.identity.as_ref().map(inventory::key) == e.owner_key
                            })
                        {
                            self.mob_thorns_from(target, ConnectionId(e.owner), original_armor);
                        }
                        self.provoke_mob(target, e.owner, e.owner_key);
                        for effect in &e.effects {
                            self.apply_mob_effect(
                                target,
                                effect.id,
                                effect.ticks,
                                effect.amplifier,
                            );
                        }
                    }
                }
                return false;
            }
        }
        if matches!(e.kind, 85 | 94) {
            return true;
        }
        for v in &mut e.motion {
            *v *= 0.99;
        }
        e.motion[1] = (e.motion[1]
            - if e.kind == 80 {
                0.05
            } else if e.kind == 94 {
                0.0
            } else {
                0.03
            })
        .max(-3.0);
        true
    }
    fn splash_potion(&mut self, e: &StoredEntity) {
        let Some((effect, ticks, amp)) = crate::effects::potion(e.item.data) else {
            return;
        };
        let targets: Vec<_> = self
            .players
            .iter()
            .filter(|(_, p)| p.phase == Phase::Spawned && p.vitals.health > 0)
            .map(|(id, p)| (*id, distance(coordinates(p.position), e.position)))
            .filter(|(_, d)| *d < 4.0)
            .collect();
        for (id, d) in targets {
            if matches!(effect, 7 | 19 | 18 | 2) && e.owner == 0 && e.owner_key.is_some() {
                continue;
            }
            if matches!(effect, 7 | 19 | 18 | 2)
                && e.owner != 0
                && e.owner < (1 << 63)
                && (e.owner_key.is_none()
                    || self
                        .players
                        .get(&ConnectionId(e.owner))
                        .and_then(|p| p.identity.as_ref())
                        .map(inventory::key)
                        != e.owner_key
                    || (id.0 != e.owner && !self.config.gameplay.pvp))
            {
                continue;
            }
            let duration = ((ticks as f32) * (1.0 - d / 4.0)).round().max(1.0) as u32;
            self.apply_effect(id, effect, duration, amp);
        }
        let mobs: Vec<_> = self
            .dynamics
            .entities
            .values()
            .filter(|mob| {
                mobs::definition(mob.kind).is_some() && distance(mob.position, e.position) < 4.0
            })
            .map(|mob| (mob.id, distance(mob.position, e.position)))
            .collect();
        for (id, d) in mobs {
            self.apply_mob_effect(
                id,
                effect,
                ((ticks as f32) * (1.0 - d / 4.0)).max(1.0) as u32,
                amp,
            );
        }
        self.broadcast(game::level_event(
            2002,
            position(e.position),
            i32::from(e.item.data),
        ));
    }
    pub(crate) fn projectile_damage_player(
        &mut self,
        target: ConnectionId,
        raw: u8,
        owner: u64,
        owner_key: Option<aetheris_storage::InventoryKey>,
        from: [f32; 3],
    ) {
        if owner == 0 && owner_key.is_some() {
            return;
        }
        if owner != 0
            && owner < (1 << 63)
            && (!self.config.gameplay.pvp
                || owner_key.is_none()
                || self
                    .players
                    .get(&ConnectionId(owner))
                    .and_then(|p| p.identity.as_ref())
                    .map(inventory::key)
                    != owner_key)
        {
            return;
        }
        let original_armor = self.players[&target].armor;
        let mut armor = original_armor;
        let reduced = raw;
        for item in &mut armor {
            crate::survival::combat::wear(item, u16::from((raw / 4).max(1)));
        }
        let changes: Vec<_> = self.players[&target]
            .armor
            .iter()
            .zip(armor)
            .enumerate()
            .filter(|(_, (a, b))| **a != *b)
            .map(|(slot, (a, b))| aetheris_plugin_api::InventoryChange {
                area: aetheris_plugin_api::InventoryArea::Armor,
                slot: slot as u8,
                before: transactions::item(*a),
                after: transactions::item(b),
            })
            .collect();
        let Some(amount) =
            self.prepare_damage(target, reduced, DamageCause::Projectile { attacker: owner })
        else {
            return;
        };
        if !self.authorize_inventory(target, InventoryAction::Combat, &changes) {
            return;
        }
        self.players.get_mut(&target).expect("jogador existe").armor = armor;
        self.player_thorns_from(target, owner, original_armor);
        self.commit_damage(target, amount);
        self.remember_mob_threat(target, owner);
        self.knockback_player(target, from, 0.4);
        let armor = self.players[&target].armor;
        self.send_checked(target, game::armor_equipment(0, &armor));
        self.broadcast_others(target, game::armor_equipment(target.0, &armor));
    }
    pub(crate) fn knockback_player(&mut self, id: ConnectionId, from: [f32; 3], strength: f32) {
        self.dismount(id);
        let Some(p) = self.players.get_mut(&id) else {
            return;
        };
        if !p.survival || p.vitals.health == 0 {
            return;
        }
        let dx = p.position.x - from[0];
        let dz = p.position.z - from[2];
        let length = dx.hypot(dz).max(0.01);
        p.impulse = [dx / length * strength, 0.3, dz / length * strength];
        p.jump_base = p.position.y;
        let motion = p.impulse;
        self.send_checked(id, game::entity_motion(0, motion));
        self.broadcast_others(id, game::entity_motion(id.0, motion));
    }
    pub(crate) fn tick_impulses(&mut self) {
        let ids: Vec<_> = self
            .players
            .iter()
            .filter(|(_, p)| {
                p.phase == Phase::Spawned
                    && p.vitals.health > 0
                    && p.impulse.iter().any(|v| v.abs() > 0.01)
            })
            .map(|(id, _)| *id)
            .collect();
        for id in ids {
            let from = self.players[&id].position;
            let mut at = from;
            let mut impulse = self.players[&id].impulse;
            for (axis, component) in impulse.iter_mut().enumerate() {
                let mut to = at;
                match axis {
                    0 => to.x += *component,
                    1 => to.y += *component,
                    _ => to.z += *component,
                };
                if self.collision_free(to) {
                    at = to;
                } else {
                    *component = 0.0;
                }
            }
            let p = self.players.get_mut(&id).expect("jogador existe");
            p.position = at;
            let contact = self.world.medium_contact([at.x, at.y, at.z], 0.6, 1.8);
            p.impulse = if contact.water || contact.lava {
                let drag = if contact.lava { 0.5 } else { 0.8 };
                [
                    impulse[0] * drag,
                    (impulse[1] - 0.02) * drag,
                    impulse[2] * drag,
                ]
            } else {
                [
                    impulse[0] * 0.6,
                    (impulse[1] - 0.08) * 0.98,
                    impulse[2] * 0.6,
                ]
            };
            if (at.y - from.y).abs() < 0.001 {
                p.impulse[1] = 0.0;
            }
            let packet = game::movement(Movement {
                entity: 0,
                position: Position {
                    y: at.y + EYE_HEIGHT,
                    ..at
                },
                yaw: p.rotation[0],
                body_yaw: p.rotation[0],
                pitch: p.rotation[2],
                mode: 1,
                on_ground: false,
            });
            self.send_checked(id, packet);
            self.broadcast_others(
                id,
                game::movement(Movement {
                    entity: id.0,
                    position: Position {
                        y: at.y + EYE_HEIGHT,
                        ..at
                    },
                    yaw: 0.0,
                    body_yaw: 0.0,
                    pitch: 0.0,
                    mode: 0,
                    on_ground: false,
                }),
            );
        }
    }
}
