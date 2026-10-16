//! Decisões por espécie, apenas em chunks residentes e com decisões síncronas limitadas.
use super::*;
use aetheris_plugin_api::block_updates::{BlockChange, BlockUpdateCause};
impl Game {
    pub(super) fn creature_visible(&self, from: Position, to: Position) -> bool {
        let start = [from.x, from.y + 0.65, from.z];
        let end = [to.x, to.y + 0.65, to.z];
        let delta: [f32; 3] = std::array::from_fn(|i| end[i] - start[i]);
        let steps = (distance(start, end) / 0.1).ceil().clamp(1.0, 256.0) as usize;
        for n in 1..steps {
            let point: [f32; 3] =
                std::array::from_fn(|i| start[i] + delta[i] * n as f32 / steps as f32);
            let cell = point.map(|v| v.floor() as i32);
            let Some(block) = self.world.resident_block(cell) else {
                return false;
            };
            let local: [f32; 3] = std::array::from_fn(|i| point[i] - cell[i] as f32);
            if aetheris_world::blocks::collides(
                block,
                local.map(|v| v - 0.001),
                local.map(|v| v + 0.001),
            ) {
                return false;
            }
        }
        true
    }
    pub(super) fn provoke_mob(
        &mut self,
        entity: u64,
        attacker: u64,
        key: Option<aetheris_storage::InventoryKey>,
    ) {
        let Some(key) = key else {
            return;
        };
        let Some(e) = self.dynamics.entities.get_mut(&entity) else {
            return;
        };
        if mobs::definition(e.kind).is_none() {
            return;
        }
        e.owner = attacker;
        e.owner_key = Some(key);
        let kind = e.kind;
        let from = e.position;
        if matches!(kind, 14 | 20 | 35 | 36 | 38) {
            let state = e.mob.get_or_insert_default();
            if state.companion.is_none_or(|c| c.owner != key) {
                state.anger = Some(key);
                state.anger_ticks = 1200;
            }
        }
        if matches!(kind, 14 | 36) {
            for other in self.dynamics.entities.values_mut() {
                if other.kind == kind
                    && other.health > 0
                    && distance(from, other.position) <= 12.0
                    && other.mob.as_ref().is_none_or(|s| s.companion.is_none())
                {
                    let s = other.mob.get_or_insert_default();
                    s.anger = Some(key);
                    s.anger_ticks = 1200;
                }
            }
        }
        self.dynamics.dirty = true;
    }
    pub(crate) fn remember_mob_threat(&mut self, id: ConnectionId, attacker: u64) {
        if attacker < (1 << 63)
            || !self
                .dynamics
                .entities
                .get(&attacker)
                .is_some_and(|e| mobs::definition(e.kind).is_some())
        {
            return;
        }
        let Some(key) = self
            .players
            .get(&id)
            .and_then(|p| p.identity.as_ref())
            .map(inventory::key)
        else {
            return;
        };
        self.dynamics
            .mob_threats
            .retain(|_, (_, t)| self.tick.saturating_sub(*t) <= 200);
        if self.dynamics.mob_threats.len() < 1024 || self.dynamics.mob_threats.contains_key(&key) {
            self.dynamics.mob_threats.insert(key, (attacker, self.tick));
        }
    }
    pub(super) fn tick_species(&mut self, e: &mut StoredEntity) {
        if let Some(state) = &mut e.mob {
            state.anger_ticks = state.anger_ticks.saturating_sub(1);
            if state.anger_ticks == 0 {
                state.anger = None;
            }
        }
        if e.kind == 13
            && e.age.is_multiple_of(200)
            && e.mob
                .as_ref()
                .and_then(|m| m.fleece)
                .is_some_and(|f| f.sheared)
        {
            let feet = e.position.map(|v| v.floor() as i32);
            let below = [feet[0], feet[1] - 1, feet[2]];
            if self.world.resident_block(below) == Some(Block { id: 2, data: 0 })
                && self.farm_commit(
                    None,
                    BlockUpdateCause::Graze,
                    vec![BlockChange {
                        position: below,
                        before: [2, 0],
                        after: [3, 0],
                    }],
                    None,
                    Vec::new(),
                )
            {
                e.mob
                    .as_mut()
                    .expect("lã presente")
                    .fleece
                    .as_mut()
                    .expect("lã presente")
                    .sheared = false;
                self.creature_metadata(e);
            }
        }
        if e.kind == 38 && e.mob.as_ref().is_none_or(|m| m.anger_ticks == 0) {
            let key = self
                .players
                .values()
                .filter(|p| {
                    p.phase == Phase::Spawned
                        && p.survival
                        && p.vitals.health > 0
                        && p.armor[0].id != 86
                })
                .find(|p| {
                    let from = [p.position.x, p.position.y + EYE_HEIGHT, p.position.z];
                    let delta = [
                        e.position[0] - from[0],
                        e.position[1] + 2.5 - from[1],
                        e.position[2] - from[2],
                    ];
                    let len = delta.iter().map(|v| v * v).sum::<f32>().sqrt();
                    let yaw = p.rotation[0].to_radians();
                    let pitch = p.rotation[2].to_radians();
                    let look = [
                        -yaw.sin() * pitch.cos(),
                        -pitch.sin(),
                        yaw.cos() * pitch.cos(),
                    ];
                    len > 0.1
                        && len < 16.0
                        && delta.into_iter().zip(look).map(|(a, b)| a * b).sum::<f32>() / len > 0.99
                        && self.creature_visible(p.position, position(e.position))
                })
                .and_then(|p| p.identity.as_ref())
                .map(inventory::key);
            if let Some(key) = key {
                let m = e.mob.get_or_insert_default();
                m.anger = Some(key);
                m.anger_ticks = 1200;
            }
        }
        let cell = e.position.map(|v| v.floor() as i32);
        let water = self
            .world
            .resident_block(cell)
            .is_some_and(|b| matches!(b.id, 8 | 9));
        if matches!(e.kind, 32 | 34 | 44 | 46)
            && self.dynamics.time < 12000
            && !water
            && !self.world.rain_reaches(cell)
            && self.world.agriculture_sky(cell)
            && e.age.is_multiple_of(20)
        {
            e.fire_ticks = e.fire_ticks.max(100);
        }
        if matches!(e.kind, 36 | 42 | 43 | 48) {
            e.fire_ticks = 0;
        }
        if e.kind == 38 && (water || self.world.rain_reaches(cell)) && e.age.is_multiple_of(20) {
            self.species_hurt(e, 1, DamageCause::Drowning);
            self.enderman_evade(e);
        }
        // Animais aquáticos não vagam com gravidade de mobs terrestres dentro da água.
        if e.kind == 17
            && e.age.is_multiple_of(20)
            && !self
                .world
                .resident_block(e.position.map(|v| v.floor() as i32))
                .is_some_and(|b| matches!(b.id, 8 | 9))
        {
            self.species_hurt(e, 1, DamageCause::Drowning);
        }
    }
    pub(super) fn enderman_evade(&mut self, e: &mut StoredEntity) -> bool {
        for [dx, dz] in [
            [4.0, 0.0],
            [-4.0, 0.0],
            [0.0, 4.0],
            [0.0, -4.0],
            [8.0, 0.0],
            [-8.0, 0.0],
        ] {
            let to = [e.position[0] + dx, e.position[1], e.position[2] + dz];
            let foot = [
                to[0].floor() as i32,
                to[1].floor() as i32 - 1,
                to[2].floor() as i32,
            ];
            let ground = self.world.resident_block(foot).is_some_and(|b| {
                aetheris_world::blocks::collides(b, [0.2, 0.8, 0.2], [0.8, 1.0, 0.8])
            });
            if ground
                && self.entity_free(to, 0.6, 2.9)
                && !self
                    .world
                    .resident_block(to.map(|v| v.floor() as i32))
                    .is_some_and(|b| matches!(b.id, 8 | 9))
                && !self.world.rain_reaches(to.map(|v| v.floor() as i32))
            {
                e.position = to;
                e.motion = [0.0; 3];
                return true;
            }
        }
        false
    }
    pub(super) fn species_hurt(
        &mut self,
        e: &mut StoredEntity,
        raw: u8,
        cause: DamageCause,
    ) -> bool {
        if e.hurt_ticks > 0 || e.health == 0 {
            return false;
        }
        let mut event = EntityDamageEvent {
            entity: e.id,
            amount: if matches!(
                cause,
                DamageCause::PlayerAttack { .. }
                    | DamageCause::MobAttack { .. }
                    | DamageCause::Projectile { .. }
            ) {
                Self::mob_armor_damage(e, raw)
            } else {
                raw
            },
            cause,
            cancelled: false,
        };
        let report = self.events.damage.dispatch(&mut event);
        event.cancelled |= !report.failures.is_empty();
        self.report(report);
        if event.cancelled || event.amount == 0 {
            return false;
        }
        e.health = e.health.saturating_sub(event.amount.min(100));
        e.hurt_ticks = 10;
        self.entity_packet(e.id, game::entity_event(e.id, 2));
        true
    }
    pub(super) fn neutral_target(&self, e: &StoredEntity) -> Option<ConnectionId> {
        let state = e.mob.as_ref()?;
        let key = state.anger?;
        if state.companion.is_some() && !self.config.gameplay.pvp {
            return None;
        }
        if state.anger_ticks == 0 {
            return None;
        }
        self.players
            .iter()
            .find(|(_, p)| {
                p.phase == Phase::Spawned
                    && p.survival
                    && p.vitals.health > 0
                    && p.identity
                        .as_ref()
                        .is_some_and(|i| inventory::key(i) == key)
                    && distance(e.position, coordinates(p.position)) < 16.0
            })
            .map(|(id, _)| *id)
    }
    pub(super) fn guardian_direction(&mut self, e: &mut StoredEntity) -> Option<[f32; 2]> {
        let companion = e.mob.as_ref().and_then(|s| s.companion);
        let wolf = e.kind == 14 && companion.is_some_and(|c| !c.sitting);
        if !matches!(e.kind, 20 | 21) && !wolf {
            return None;
        }
        // Defesa por mobs: não ataca creepers (explosão) nem espécies neutras sem agressão.
        let target =
            self.dynamics
                .entities
                .values()
                .filter(|other| {
                    other.id != e.id
                        && other.health > 0
                        && if wolf {
                            let owner = companion.expect("lobo domesticado").owner;
                            mobs::definition(other.kind).is_some()
                                && !matches!(other.kind, 33 | 41)
                                && !other
                                    .mob
                                    .as_ref()
                                    .and_then(|s| s.companion)
                                    .is_some_and(|c| c.owner == owner)
                                && (other.kind == 34
                                    || (other.owner_key == Some(owner) && other.hurt_ticks > 0)
                                    || self.dynamics.mob_threats.get(&owner).is_some_and(
                                        |(id, t)| {
                                            *id == other.id && self.tick.saturating_sub(*t) <= 200
                                        },
                                    ))
                        } else {
                            matches!(other.kind, 32 | 34 | 35 | 39 | 40 | 43..=48)
                        }
                        && distance(e.position, other.position) <= 12.0
                        && self.creature_visible(position(e.position), position(other.position))
                })
                .min_by(|a, b| {
                    distance(e.position, a.position).total_cmp(&distance(e.position, b.position))
                })
                .cloned()?;
        let dist = distance(e.position, target.position);
        if e.kind != 21 && e.delay == 0 && dist < 2.5 {
            e.delay = if e.kind == 20 { 30 } else { 20 };
            let mut other = target.clone();
            if self.species_hurt(
                &mut other,
                if e.kind == 20 { 10 } else { 4 },
                DamageCause::MobAttack { attacker: e.id },
            ) {
                other.motion[1] = if e.kind == 20 { 0.6 } else { 0.2 };
                self.dynamics.entities.insert(other.id, other);
                self.dynamics.dirty = true;
            }
        } else if e.kind == 21 && e.delay == 0 && dist > 1.0 {
            e.delay = 30;
            let from = [e.position[0], e.position[1] + 1.3, e.position[2]];
            let v = std::array::from_fn(|i| {
                (target.position[i] + if i == 1 { 0.8 } else { 0.0 } - from[i]) / dist.max(0.1)
                    * 0.7
            });
            if let Some(id) = self.new_entity(81, from, v, ItemStack::default(), e.id) {
                // Snowballs are non-damaging except to blazes; collision decides the effect.
                self.dynamics
                    .entities
                    .get_mut(&id)
                    .expect("projétil criado")
                    .health = 0;
            }
        }
        Some(if dist < 1.5 {
            [0.0; 2]
        } else {
            [
                target.position[0] - e.position[0],
                target.position[2] - e.position[2],
            ]
        })
    }
    pub(super) fn creeper_direction(
        &mut self,
        e: &mut StoredEntity,
        target: Option<(ConnectionId, Position, f32)>,
    ) -> Option<[f32; 2]> {
        if e.kind != 33 {
            return None;
        }
        // Gatos domesticados e ocelotes afastam o creeper antes da decisão de fusível.
        let cat = self
            .dynamics
            .entities
            .values()
            .filter(|c| c.kind == 22 && c.health > 0 && distance(c.position, e.position) < 6.0)
            .min_by(|a, b| {
                distance(a.position, e.position).total_cmp(&distance(b.position, e.position))
            });
        if let Some(cat) = cat {
            e.mob.get_or_insert_default().fuse_ticks = 0;
            return Some([
                e.position[0] - cat.position[0],
                e.position[2] - cat.position[2],
            ]);
        }
        let ignite = target
            .is_some_and(|(_, at, d)| d < 3.0 && self.creature_visible(position(e.position), at));
        let state = e.mob.get_or_insert_default();
        state.fuse_ticks = if ignite {
            state.fuse_ticks.saturating_add(1).min(30)
        } else {
            state.fuse_ticks.saturating_sub(2)
        };
        if state.fuse_ticks == 30 {
            self.creeper_explode(e);
            e.health = 0;
            return Some([0.0; 2]);
        }
        if state.fuse_ticks > 0 {
            Some([0.0; 2])
        } else {
            None
        }
    }
    fn creeper_explode(&mut self, e: &StoredEntity) {
        self.mob_explosion(e, 6.0, 12.0);
    }
    pub(super) fn mob_explosion(&mut self, e: &StoredEntity, radius: f32, damage: f32) {
        let players: Vec<_> = self
            .players
            .iter()
            .filter(|(_, p)| {
                p.phase == Phase::Spawned
                    && p.survival
                    && distance(e.position, coordinates(p.position)) < radius
                    && self.creature_visible(position(e.position), p.position)
            })
            .map(|(id, p)| (*id, distance(e.position, coordinates(p.position))))
            .collect();
        for (id, d) in players {
            let amount = ((1.0 - d / radius) * damage).ceil().max(1.0) as u8;
            if matches!(e.kind, 85 | 94) {
                self.projectile_damage_player(id, amount, e.owner, e.owner_key, e.position);
            } else {
                self.hurt(id, amount, DamageCause::MobAttack { attacker: e.id });
            }
        }
        let targets: Vec<_> = self
            .dynamics
            .entities
            .values()
            .filter(|m| {
                m.id != e.id
                    && mobs::definition(m.kind).is_some()
                    && distance(m.position, e.position) < radius
                    && self.creature_visible(position(e.position), position(m.position))
            })
            .cloned()
            .collect();
        for mut target in targets {
            let mut raw = ((1.0 - distance(e.position, target.position) / radius) * damage)
                .ceil()
                .max(1.0) as u8;
            let cause = if matches!(e.kind, 85 | 94) {
                if target.kind == 41 && e.owner < (1 << 63) && e.owner_key.is_some() {
                    raw = 100;
                }
                DamageCause::Projectile { attacker: e.owner }
            } else {
                DamageCause::MobAttack { attacker: e.id }
            };
            if self.species_hurt(&mut target, raw, cause) {
                self.dynamics.entities.insert(target.id, target);
                self.dynamics.dirty = true;
            }
        }
        // Resistência conservadora: não explode contêineres, bedrock, estruturas ou blocos duros.
        // Nunca força carregamento de chunks; cada lote passa pelos vetos de mundo/WASM.
        let center = e.position.map(|v| v.floor() as i32);
        let mut changes = Vec::new();
        for dx in -2i32..=2 {
            for dy in -2i32..=2 {
                for dz in -2i32..=2 {
                    if dx * dx + dy * dy + dz * dz > 6 {
                        continue;
                    }
                    let p = [center[0] + dx, center[1] + dy, center[2] + dz];
                    if let Some(block) = self.world.resident_block(p)
                        && matches!(
                            block.id,
                            2 | 3 | 12 | 13 | 18 | 20 | 31 | 37 | 38 | 39 | 40 | 78 | 161
                        )
                        && self.creature_visible(
                            position(e.position),
                            Position {
                                x: p[0] as f32 + 0.5,
                                y: p[1] as f32,
                                z: p[2] as f32 + 0.5,
                            },
                        )
                    {
                        changes.push(BlockChange {
                            position: p,
                            before: [block.id, block.data],
                            after: [0, 0],
                        });
                    }
                }
            }
        }
        if !changes.is_empty() {
            self.farm_commit(
                None,
                BlockUpdateCause::MobExplosion,
                changes,
                None,
                Vec::new(),
            );
        }
        self.broadcast(game::creature_explosion(position(e.position)));
    }
}
