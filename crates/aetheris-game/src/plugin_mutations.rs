//! Aplicação no proprietário, fora da pilha das decisões que originaram os pedidos.
use super::*;
use aetheris_plugin_api::mutations::Mutation;
fn item(bytes: &[u8]) -> Option<ItemStack> {
    let value = ItemStack {
        id: u16::from_le_bytes(bytes.get(..2)?.try_into().ok()?),
        count: *bytes.get(2)?,
        data: u16::from_le_bytes(bytes.get(3..5)?.try_into().ok()?),
        enchantments: bytes.get(5..30)?.try_into().ok()?,
        name: bytes.get(30..62)?.try_into().ok()?,
        repair_cost: u32::from_le_bytes(bytes.get(62..66)?.try_into().ok()?),
        properties: aetheris_items::ItemProperties::from_bytes(bytes.get(66..)?)?,
    };
    (catalog::allowed(value) && transactions::item(value).valid()).then_some(value)
}
impl Game {
    /// Aplica pedidos confirmados, retornando recusas explícitas. Não faz fsync.
    /// Deve ser executada pelo proprietário entre decisões, nunca por listeners reentrantes.
    pub fn flush_plugin_mutations(&mut self) -> Vec<String> {
        if self.portal_job.is_some() {
            return vec!["escritas adiadas durante viagem dimensional".into()];
        }
        let mut pending = self
            .plugins
            .as_mut()
            .map(|p| p.drain_mutations())
            .unwrap_or_default();
        if let Some(lua) = &self.lua {
            pending.extend(lua.drain_mutations());
        }
        let previous = self.active_realm.clone();
        let mut errors = Vec::new();
        for m in pending {
            let realm = self.realm_names().into_iter().find(|name| {
                (name
                    .bytes()
                    .fold(1u64, |n, b| n.wrapping_mul(131).wrapping_add(u64::from(b)))
                    | 1)
                    == m.world
            });
            let result = if let Some(realm) = realm {
                self.activate_realm(&realm);
                self.apply_plugin_mutation(&m)
            } else {
                Err("mundo de origem descarregado".into())
            };
            if let Err(error) = result {
                self.metrics.plugin_errors.inc();
                tracing::warn!(operation=m.code,world=m.world,%error,"plugin mutation refused");
                errors.push(format!("Escrita {} recusada: {error}", m.code));
            }
        }
        self.activate_realm(&previous);
        errors
    }
    fn apply_plugin_mutation(&mut self, m: &Mutation) -> Result<(), String> {
        let id = ConnectionId(m.target);
        let d = &m.data;
        let vector = || {
            std::array::from_fn(|i| {
                f32::from_le_bytes(d[i * 4..i * 4 + 4].try_into().expect("vetor validado"))
            })
        };
        if matches!(m.code, 1..=7 | 12 | 16 | 18)
            && !self
                .players
                .get(&id)
                .is_some_and(|p| p.phase == Phase::Spawned && p.vitals.health > 0)
        {
            return Err("jogador indisponível ou morto".into());
        }
        match m.code {
            1 => {
                let desired = m.health_value().ok_or("saúde inválida")?;
                let before = self.players[&id].vitals.precise_health();
                if desired > f32::from(effects::max_health(&self.players[&id].effects)) {
                    return Err("saúde excede máximo".into());
                }
                if desired < before {
                    let damage = before - desired;
                    let original = damage.ceil() as u8;
                    let mut event = EntityDamageEvent {
                        entity: id.0,
                        amount: original,
                        cause: DamageCause::Command,
                        cancelled: false,
                    };
                    let report = self.events.damage.dispatch(&mut event);
                    event.cancelled =
                        self.plugin_damage(&event, event.cancelled || !report.failures.is_empty());
                    self.report(report);
                    if event.cancelled || self.legacy_invulnerable(id.0) {
                        return Err("dano vetado".into());
                    }
                    self.commit_damage(
                        id,
                        if event.amount == original {
                            damage
                        } else {
                            f32::from(event.amount)
                        },
                    );
                } else {
                    self.players
                        .get_mut(&id)
                        .unwrap()
                        .vitals
                        .set_health(desired);
                    self.send_checked(id, self.health_packet(id));
                    self.checkpoint_inventory(id);
                }
            }
            2 => {
                let p = self.players.get_mut(&id).unwrap();
                p.vitals.food = d[0];
                p.vitals.saturation = p.vitals.saturation.min(u16::from(d[0]) * 100);
                self.send_checked(id, game::food(d[0]));
                self.checkpoint_inventory(id);
            }
            3 => {
                let p = self.players.get_mut(&id).unwrap();
                p.survival = d[0] == 0;
                p.mining = None;
                p.eating = None;
                p.using_item = None;
                p.checkpoint = None;
                let mut packet = vec![0x37];
                packet.extend(i32::from(d[0]).to_be_bytes());
                self.send_checked(id, packet);
                self.sync_effect_properties(id);
                self.checkpoint_inventory(id);
            }
            4 => {
                let [x, y, z] = vector();
                let mut event = PlayerMoveEvent {
                    player: id.0,
                    from: self.players[&id].position,
                    to: Position { x, y, z },
                    cancelled: false,
                };
                let report = self.events.movement.dispatch(&mut event);
                event.cancelled |= !report.failures.is_empty();
                self.report(report);
                if self.wasm_cancelled(
                    &GameplayEvent::Move {
                        player: PlayerHandle::new(id.0).unwrap(),
                        position: [event.to.x, event.to.y, event.to.z],
                    },
                    event.cancelled,
                ) {
                    return Err("teleporte vetado".into());
                }
                self.teleport(id, event.to)?;
            }

            5 => {
                let motion = vector();
                self.players.get_mut(&id).unwrap().impulse = motion;
                self.send_checked(id, game::entity_motion(0, motion));
                self.broadcast_others(id, game::entity_motion(id.0, motion));
            }
            6 => {
                if !self.apply_effect(
                    id,
                    d[0],
                    u32::from_le_bytes(d[2..6].try_into().unwrap()),
                    d[1],
                ) {
                    return Err("efeito inválido".into());
                }
            }
            7 => self.clear_effects(id),
            8..=11 => {
                let mut e = self
                    .dynamics
                    .entities
                    .get(&m.target)
                    .cloned()
                    .ok_or("entidade removida")?;
                match m.code {
                    8 => {
                        let desired = m.health_value().ok_or("saúde inválida")?;
                        if desired > f32::from(entities::creatures::maximum_health(&e)) {
                            return Err("saúde incompatível com espécie".into());
                        }
                        if desired < e.precise_health() {
                            let damage = e.precise_health() - desired;
                            let original = damage.ceil() as u8;
                            let mut event = EntityDamageEvent {
                                entity: e.id,
                                amount: original,
                                cause: DamageCause::Command,
                                cancelled: false,
                            };
                            let report = self.events.damage.dispatch(&mut event);
                            event.cancelled = self.plugin_damage(
                                &event,
                                event.cancelled || !report.failures.is_empty(),
                            );
                            self.report(report);
                            if event.cancelled || self.legacy_invulnerable(e.id) {
                                return Err("dano vetado".into());
                            }
                            let damage = if event.amount == original {
                                damage
                            } else {
                                f32::from(event.amount)
                            };
                            e.set_health((e.precise_health() - damage).max(0.));
                            if e.health == 0 {
                                self.kill_mob(e);
                                return Ok(());
                            }
                        } else {
                            e.set_health(desired);
                        }
                    }
                    9 => {
                        e.motion = vector();
                        self.entity_packet(e.id, game::entity_motion(e.id, e.motion));
                    }
                    10 => {
                        self.plugin_teleport_entity(&mut e, vector())?;
                    }
                    11 => {
                        self.remove_world_entity(e.id);
                        return Ok(());
                    }
                    _ => unreachable!(),
                }
                self.dynamics.entities.insert(e.id, e);
                self.dynamics.dirty = true;
            }
            12 => {
                let slots = m.inventory_slots().ok_or("lote inválido")?;
                let p = &self.players[&id];
                let mut inventory = p.inventory;
                let mut armor = p.armor;
                for (area, slot, before, after) in slots {
                    let target = if area == 0 {
                        &mut inventory[usize::from(slot)]
                    } else {
                        &mut armor[usize::from(slot)]
                    };
                    if transactions::item(*target).snapshot_bytes() != before {
                        return Err("slot alterado desde o callback".into());
                    }
                    let next = item(after).ok_or("item fora do catálogo/contrato")?;
                    if !self.dynamics.documents.contains(next.properties)
                        || (next.properties != Default::default()
                            && next.properties != target.properties)
                    {
                        return Err("referência de documento/propriedade não autorizada".into());
                    }
                    if area == 1
                        && next.id != 0
                        && catalog::armor_slot(next.id) != Some(usize::from(slot))
                    {
                        return Err("item incompatível com armadura".into());
                    }
                    *target = next;
                }
                self.commit_administrative_inventory(id, inventory, armor)?;
            }
            13 => {
                let position = m.block_position();
                let after = Block {
                    id: d[14],
                    data: d[15],
                };
                if after.id != 0
                    && !(aetheris_world::blocks::simple_placement(after.id)
                        || matches!(after.id, 8..=11 | 51))
                {
                    return Err("bloco desconhecido".into());
                }
                // Recipientes, mecanismos móveis e portais exigem operações próprias.
                if self.container_at(position).is_some()
                    || matches!(d[12], 36 | 90 | 119 | 120 | 199)
                {
                    return Err("bloco com custódia especializada".into());
                }
                if !self.farm_commit(
                    None,
                    aetheris_plugin_api::block_updates::BlockUpdateCause::Plugin,
                    vec![aetheris_plugin_api::block_updates::BlockChange {
                        position,
                        before: [d[12], d[13]],
                        after: [d[14], d[15]],
                    }],
                    None,
                    vec![],
                ) {
                    return Err("bloco desatualizado, ocupado ou vetado".into());
                }
            }
            14 => {
                self.dynamics.time = u32::from_le_bytes(d[..].try_into().unwrap());
                self.dynamics.dirty = true;
                self.broadcast(game::world_time(
                    self.dynamics.time,
                    self.config.gameplay.daylight_cycle,
                ));
            }
            15 => self.set_weather(
                aetheris_plugin_api::weather::WeatherKind::from_id(d[0]).unwrap(),
                u32::from_le_bytes(d[1..].try_into().unwrap()),
            )?,
            16 => self.reply(id, std::str::from_utf8(d).map_err(|_| "texto inválido")?),
            17 => {
                let pos: [f32; 3] = std::array::from_fn(|i| {
                    f32::from_le_bytes(d[1 + i * 4..5 + i * 4].try_into().unwrap())
                });
                self.spawn_mob(
                    d[0],
                    Position {
                        x: pos[0],
                        y: pos[1],
                        z: pos[2],
                    },
                )
                .ok_or("espécie/destino/cota de entidade inválidos")?;
                self.sync_plugin_entities();
            }
            18 => {
                self.plugin_edit_sign(
                    id,
                    m.block_position(),
                    m.sign_lines().ok_or("texto inválido")?,
                )?;
            }
            19 => {
                if !self.apply_mob_effect(
                    m.target,
                    d[0],
                    u32::from_le_bytes(d[2..].try_into().unwrap()),
                    d[1],
                ) {
                    return Err("efeito de entidade inválido".into());
                }
            }
            20 => {
                let e = self
                    .dynamics
                    .entities
                    .get_mut(&m.target)
                    .ok_or("entidade indisponível")?;
                let effects = std::mem::take(&mut e.effects);
                self.dynamics.dirty = true;
                for effect in effects {
                    self.entity_packet(m.target, game::mob_effect(m.target, 3, effect.id, 0, 0));
                }
            }
            _ => return Err("operação desconhecida".into()),
        }
        Ok(())
    }
}
