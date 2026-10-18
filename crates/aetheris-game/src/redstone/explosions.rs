//! Preflight every terrain/inventory batch before applying a complete blast.
use super::*;
impl Game {
    pub(crate) fn rs_explode(&mut self, point: [f32; 3]) -> bool {
        self.blast(point, 4.0, None, false)
    }
    pub(crate) fn rs_mob_explode(
        &mut self,
        source: &aetheris_storage::StoredEntity,
        strength: f32,
    ) -> bool {
        self.blast(source.position, strength, Some(source), false)
    }
    pub(crate) fn rs_bed_explode(&mut self, at: [i32; 3]) -> bool {
        self.blast(
            [at[0] as f32 + 0.5, at[1] as f32 + 0.5, at[2] as f32 + 0.5],
            5.0,
            None,
            true,
        )
    }
    fn blast(
        &mut self,
        point: [f32; 3],
        strength: f32,
        source: Option<&aetheris_storage::StoredEntity>,
        ignite: bool,
    ) -> bool {
        if !(0.1..=5.0).contains(&strength) || point.iter().any(|v| !v.is_finite()) {
            return false;
        }
        let cause = if source.is_some() {
            Cause::MobExplosion
        } else {
            Cause::Explosion
        };
        let damage_cause = source.map_or(DamageCause::Explosion, |e| DamageCause::MobExplosion {
            attacker: if e.kind == 85 { e.owner } else { e.id },
        });
        if !self.rs_reserve_action(true) {
            return false;
        }
        let mut event = ExplosionEvent {
            world: self.active_world_handle().0.get(),
            center: point,
            strength,
            cancelled: false,
        };
        let report = self.events.explosion.dispatch(&mut event);
        event.cancelled |= !report.failures.is_empty();
        self.report(report);
        if self.wasm_cancelled(
            &GameplayEvent::Explosion {
                world: self.active_world_handle(),
                center: point,
                strength,
            },
            event.cancelled,
        ) {
            return false;
        }
        let seed = self.config.world.seed as u64 ^ self.tick.rotate_left(17) ^ random::next();
        let affected = if ignite {
            self.world.explosion_fire_cells(point, strength, seed)
        } else {
            self.world.explosion_blocks(point, strength, seed)
        };
        let Ok(affected) = affected else {
            return false;
        };
        let fire_candidates: Vec<_> = if ignite {
            affected.iter().map(|(p, _)| *p).collect()
        } else {
            Vec::new()
        };
        let mut changes = Vec::new();
        let mut tnt = Vec::new();
        let mut tiles = Vec::new();
        let mut slots = Vec::new();
        let mut drops = Vec::new();
        let mut affected: BTreeMap<_, _> =
            affected.into_iter().filter(|(_, b)| b.id != 0).collect();
        let doors: Vec<_> = affected
            .iter()
            .filter(|(_, b)| matches!(b.id, 64 | 71 | 193..=197))
            .map(|(p, b)| (*p, *b))
            .collect();
        for (p, b) in doors {
            let q = [p[0], p[1] + if b.data & 8 == 0 { 1 } else { -1 }, p[2]];
            let Some(other) = self.world.resident_block(q) else {
                return false;
            };
            if other.id == b.id && (other.data & 8 != 0) != (b.data & 8 != 0) {
                affected.insert(q, other);
            }
        }
        if affected.len() > 4096 {
            return false;
        }
        for (p, b) in affected {
            if b.id == 46 {
                tnt.push(p);
            } else if let Some(c) = self.container_at(p) {
                tiles.push(p);
                for (slot, i) in c.items.iter().enumerate().filter(|(_, i)| i.id != 0) {
                    drops.push((p, inventory::item(*i)));
                    slots.push(aetheris_plugin_api::WorldInventoryChange {
                        position: p,
                        slot: slot as u8,
                        before: transactions::item(inventory::item(*i)),
                        after: transactions::item(ItemStack::default()),
                    });
                }
            }
            if b.id != 46
                && !(ignite && b.id == 26)
                && !(matches!(b.id, 64 | 71 | 193..=197) && b.data & 8 != 0)
                && random::next().is_multiple_of(strength.ceil() as u64)
            {
                let drop = self
                    .agricultural_drops(p, b, ItemStack::default())
                    .unwrap_or_else(|| {
                        crate::survival::drop_for(b, ItemStack::default())
                            .into_iter()
                            .collect()
                    });
                drops.extend(drop.into_iter().map(|i| (p, i)));
            }
            changes.push(self.rs_change(p, air()).unwrap());
        }
        if !self.rs_entity_room(tnt.len() + drops.len())
            || !slots.chunks(16).all(|b| self.world_inventory_allowed(b))
        {
            return false;
        }
        if !changes
            .chunks(128)
            .all(|b| self.authorize_block_changes(None, cause, b))
        {
            return false;
        }
        // Exposure MUST use the intact terrain. Damage and knockback are applied
        // only after the entire terrain decision has passed authorization.
        let players: Vec<_> = self
            .players
            .iter()
            .filter(|(_, p)| p.phase == Phase::Spawned)
            .filter(|_| {
                source.is_none_or(|e| {
                    e.kind != 85
                        || (e.owner == 0 && e.owner_key.is_none())
                        || e.owner >= (1 << 63)
                        || (self.config.gameplay.pvp
                            && e.owner_key.is_some()
                            && self
                                .players
                                .get(&ConnectionId(e.owner))
                                .and_then(|p| p.identity.as_ref())
                                .map(inventory::key)
                                == e.owner_key)
                })
            })
            .map(|(id, p)| (*id, [p.position.x, p.position.y, p.position.z], 0.6, 1.8))
            .collect();
        let entities: Vec<_> = self
            .dynamics
            .entities
            .values()
            .filter(|e| {
                source.is_none_or(|s| s.id != e.id)
                    && (self.redstone_mob_dimensions(e.kind).is_some()
                        || e.vehicle.is_some()
                        || matches!(e.kind, 0 | 65))
            })
            .map(|e| {
                let (w, h) = self.redstone_entity_dimensions(e);
                (e.id, e.position, w, h)
            })
            .collect();
        let player_hits: Vec<_> = players
            .into_iter()
            .filter_map(|(id, p, w, h)| {
                self.blast_hit(point, p, w, h, strength)
                    .map(|hit| (id, hit))
            })
            .collect();
        let entity_hits: Vec<_> = entities
            .into_iter()
            .filter_map(|(id, p, w, h)| {
                self.blast_hit(point, p, w, h, strength)
                    .map(|hit| (id, hit))
            })
            .collect();
        let batch: Vec<_> = changes
            .iter()
            .map(|c| {
                (
                    c.position,
                    Block {
                        id: c.before[0],
                        data: c.before[1],
                    },
                    Block {
                        id: c.after[0],
                        data: c.after[1],
                    },
                )
            })
            .collect();
        if !batch.is_empty() && self.world.apply_bulk_blocks(&batch).is_err() {
            return false;
        }
        for p in tiles {
            self.remove_container(p);
        }
        for c in &changes {
            self.wire
                .remove(&ChunkPos::from_block(c.position[0], c.position[2]));
            self.schedule_fluid_change(
                c.position[0],
                c.position[1] as u8,
                c.position[2],
                air(),
                Some(Block {
                    id: c.before[0],
                    data: c.before[1],
                }),
            );
        }
        for (p, i) in drops {
            self.spawn_item(
                i,
                at([p[0] as f32 + 0.5, p[1] as f32 + 0.5, p[2] as f32 + 0.5]),
            )
            .expect("blast drops preflighted");
        }
        for p in tnt {
            let angle = (random::next() % 62832) as f32 / 10000.0;
            let id = self
                .new_entity(
                    65,
                    [p[0] as f32 + 0.5, p[1] as f32, p[2] as f32 + 0.5],
                    [-angle.sin() * 0.02, 0.2, -angle.cos() * 0.02],
                    ItemStack::default(),
                    0,
                )
                .expect("blast TNT preflighted");
            self.dynamics.entities.get_mut(&id).unwrap().delay = 10 + (random::next() % 21) as u16;
        }
        for (id, (damage, motion)) in player_hits {
            let protection = self.players[&id]
                .armor
                .iter()
                .map(|i| i.enchantments[3].min(4))
                .max()
                .unwrap_or(0);
            let motion = motion.map(|v| v * (1.0 - 0.15 * f32::from(protection)));
            if let Some(amount) = self.prepare_damage(id, damage, damage_cause) {
                if !self.wear_damage_armor(id, damage) {
                    continue;
                }
                self.commit_damage(id, amount);
                if let Some(source) = source {
                    self.remember_mob_threat(
                        id,
                        if source.kind == 85 {
                            source.owner
                        } else {
                            source.id
                        },
                    );
                }
                if let Some(p) = self.players.get_mut(&id).filter(|p| p.vitals.health > 0) {
                    p.impulse = motion;
                    p.jump_base = p.position.y;
                }
                self.send_checked(id, game::entity_motion(0, motion));
                self.broadcast_others(id, game::entity_motion(id.0, motion));
            }
        }
        for (id, (damage, motion)) in entity_hits {
            let reflected = source
                .is_some_and(|s| s.kind == 85 && s.owner < (1 << 63) && s.owner_key.is_some())
                && self
                    .dynamics
                    .entities
                    .get(&id)
                    .is_some_and(|e| e.kind == 41);
            let damage = if reflected { 100 } else { damage };
            let mut event = EntityDamageEvent {
                entity: id,
                amount: damage,
                cause: damage_cause,
                cancelled: false,
            };
            let report = self.events.damage.dispatch(&mut event);
            event.cancelled =
                self.plugin_damage(&event, event.cancelled || !report.failures.is_empty());
            event.cancelled |= !report.failures.is_empty();
            self.report(report);
            event.cancelled |= self.legacy_invulnerable(event.entity);
            if event.cancelled || event.amount == 0 {
                continue;
            }
            let Some(target) = self.dynamics.entities.get(&id).cloned() else {
                continue;
            };
            if target.vehicle.is_some() {
                self.blast_vehicle(id, event.amount.min(200), motion);
            } else if target.kind == 0 {
                if target.item.id != 399 {
                    self.remove_world_entity(id);
                }
            } else if target.kind == 65 {
                let e = self.dynamics.entities.get_mut(&id).unwrap();
                e.motion = motion;
                e.delay = e.delay.min(10 + (random::next() % 21) as u16);
                self.dynamics.dirty = true;
            } else if let Some(e) = self.dynamics.entities.get_mut(&id) {
                let armor = e.armor.map(inventory::item);
                let amount = (u16::from(crate::enchantments::mob_protection(
                    e,
                    Self::mob_armor_damage(e, event.amount.min(200)),
                    Some(3),
                )) * u16::from(25 - crate::survival::combat::armor_points(&armor)))
                .div_ceil(25) as u8;
                e.health = e.health.saturating_sub(amount);
                e.motion = motion;
                self.dynamics.dirty = true;
            }
        }
        let viewers: Vec<_> = self
            .players
            .iter()
            .filter(|(_, p)| matches!(p.phase, Phase::Streaming | Phase::Spawned))
            .map(|(id, _)| *id)
            .collect();
        for id in viewers {
            let records: Vec<_> = changes
                .iter()
                .filter(|c| {
                    self.players[&id]
                        .sent
                        .contains(&ChunkPos::from_block(c.position[0], c.position[2]))
                })
                .map(|c| c.position)
                .collect();
            let center_loaded = self.players[&id].sent.contains(&ChunkPos::from_block(
                point[0].floor() as i32,
                point[2].floor() as i32,
            ));
            if center_loaded || !records.is_empty() {
                self.send_checked(
                    id,
                    game::explosion_effect_strength(at(point), strength, &records)
                        .expect("bounded TNT ray records"),
                );
            }
        }
        if ignite {
            let fires: Vec<_> = fire_candidates
                .into_iter()
                .filter(|p| {
                    random::next().is_multiple_of(3)
                        && p[1] > 0
                        && self.world.resident_block(*p).is_some_and(|b| b.id == 0)
                        && self
                            .world
                            .resident_block([p[0], p[1] - 1, p[2]])
                            .is_some_and(aetheris_world::redstone::conductor)
                })
                .map(|position| BlockChange {
                    position,
                    before: [0, 0],
                    after: [51, 0],
                })
                .collect();
            for batch in fires.chunks(aetheris_plugin_api::block_updates::MAX_BLOCK_CHANGES) {
                self.farm_commit(None, Cause::Fire, batch.to_vec(), None, vec![]);
            }
        }
        true
    }
    fn blast_hit(
        &self,
        center: [f32; 3],
        p: [f32; 3],
        width: f32,
        height: f32,
        strength: f32,
    ) -> Option<(u8, [f32; 3])> {
        let distance = (0..3)
            .map(|i| (p[i] - center[i]).powi(2))
            .sum::<f32>()
            .sqrt();
        if distance > strength * 2.0 {
            return None;
        }
        let min = [p[0] - width / 2.0, p[1], p[2] - width / 2.0];
        let max = [p[0] + width / 2.0, p[1] + height, p[2] + width / 2.0];
        let exposure = self.world.explosion_exposure(center, min, max);
        let impact = (1.0 - distance / (strength * 2.0)) * exposure;
        if impact <= 0.0 {
            return None;
        }
        let amount = (((impact * impact + impact) / 2.0) * (strength * 16.0) + 1.0).floor() as u8;
        let d = [
            p[0] - center[0],
            p[1] + height * 0.85 - center[1],
            p[2] - center[2],
        ];
        let length = d.iter().map(|v| v * v).sum::<f32>().sqrt().max(0.001);
        Some((amount, d.map(|v| v / length * impact)))
    }
}
