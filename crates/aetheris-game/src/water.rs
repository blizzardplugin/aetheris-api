//! Baldes de água/lava sobre os mesmos eventos, inventário e scheduler de fluidos.
use super::*;
impl Game {
    pub(super) fn water_bucket(
        &mut self,
        id: ConnectionId,
        request: game::BlockUse,
        held: ItemStack,
    ) {
        let (mut x, mut y, mut z) = (request.x, request.y, request.z);
        let Ok(clicked) = self.world.block(x, y as u8, z) else {
            return;
        };
        let collect = held.data == 0;
        let fluid_id = if held.data == 10 { 10 } else { 8 };
        let result_data = if collect {
            if aetheris_world::water::is_lava(clicked) {
                10
            } else {
                8
            }
        } else {
            0
        };
        if !collect
            && !aetheris_world::blocks::replaceable(clicked.id)
            && !aetheris_world::water::is_fluid(clicked)
        {
            let (dx, dy, dz) = match request.face {
                0 => (0, -1, 0),
                1 => (0, 1, 0),
                2 => (0, 0, -1),
                3 => (0, 0, 1),
                4 => (-1, 0, 0),
                _ => (1, 0, 0),
            };
            let (Some(nx), Some(nz)) = (x.checked_add(dx), z.checked_add(dz)) else {
                return;
            };
            x = nx;
            y += dy;
            z = nz;
        }
        if !(0..128).contains(&y) || !self.action_allowed(id, x, y as u8, z) {
            self.resync_inventory(id);
            return;
        }
        let Ok(old) = self.world.block(x, y as u8, z) else {
            self.resync_inventory(id);
            return;
        };
        let valid = if collect {
            aetheris_world::water::is_fluid(old) && old.data == 0
        } else {
            aetheris_world::blocks::replaceable(old.id) || aetheris_world::water::is_fluid(old)
        };
        if !valid {
            self.restore_block(id, x, y as u8, z);
            self.resync_inventory(id);
            return;
        }
        let position = [x, y, z];
        let handle = PlayerHandle::new(id.0).expect("ConnectionId válido");
        let cancelled = if collect {
            let mut event = BlockBreakEvent {
                player: id.0,
                position,
                cancelled: false,
            };
            let report = self.events.block_break.dispatch(&mut event);
            event.cancelled |= !report.failures.is_empty();
            self.report(report);
            self.wasm_cancelled(
                &GameplayEvent::BlockBreak {
                    player: handle,
                    position,
                },
                event.cancelled,
            )
        } else {
            let mut event = BlockPlaceEvent {
                player: id.0,
                position,
                block: fluid_id,
                cancelled: false,
            };
            let report = self.events.block_place.dispatch(&mut event);
            event.cancelled |= !report.failures.is_empty();
            self.report(report);
            self.wasm_cancelled(
                &GameplayEvent::BlockPlace {
                    player: handle,
                    position,
                    block: fluid_id,
                },
                event.cancelled,
            )
        };
        if cancelled {
            self.restore_block(id, x, y as u8, z);
            self.resync_inventory(id);
            return;
        }
        if collect || self.players[&id].survival {
            let player = &self.players[&id];
            let Some(slot) = player.hotbar[player.selected] else {
                self.resync_inventory(id);
                return;
            };
            let changes = [aetheris_plugin_api::InventoryChange {
                area: aetheris_plugin_api::InventoryArea::Backpack,
                slot,
                before: transactions::item(held),
                after: transactions::item(ItemStack {
                    properties: Default::default(),
                    repair_cost: 0,
                    name: [0; 32],
                    enchantments: [0; 25],
                    id: 325,
                    count: 1,
                    data: result_data,
                }),
            }];
            if !self.authorize_inventory(id, aetheris_plugin_api::InventoryAction::Bucket, &changes)
            {
                self.restore_block(id, x, y as u8, z);
                self.resync_inventory(id);
                return;
            }
        }
        let next = if self.world.is_nether() && !collect && fluid_id == 8 {
            old
        } else if collect {
            Block::default()
        } else {
            Block {
                id: fluid_id,
                data: 0,
            }
        };
        if self.world.set_block(x, y as u8, z, next).is_ok() {
            self.wire.remove(&ChunkPos::from_block(x, z));
            self.publish_block(x, y as u8, z, next, None);
            if collect || self.players[&id].survival {
                let player = self.players.get_mut(&id).expect("jogador existe");
                if let Some(slot) = player.hotbar[player.selected] {
                    player.inventory[slot as usize] = ItemStack {
                        properties: Default::default(),
                        repair_cost: 0,
                        name: [0; 32],
                        enchantments: [0; 25],
                        id: 325,
                        count: 1,
                        data: result_data,
                    };
                }
            }
            let player = &self.players[&id];
            self.broadcast_others(
                id,
                game::equipment(
                    id.0,
                    player.held_item(),
                    player.hotbar[player.selected],
                    player.selected as u8,
                ),
            );
            self.checkpoint_inventory(id);
            self.resync_inventory(id);
        }
    }
}

impl Game {
    /// Server-side current displacement uses the same movement events, quotas and
    /// swept collisions as player input. Swimming input itself remains client driven.
    pub(super) fn tick_fluid_currents(&mut self) {
        let ids: Vec<_> = self
            .players
            .iter()
            .filter(|(_, p)| {
                p.phase == Phase::Spawned && p.survival && p.riding.is_none() && p.vitals.health > 0
            })
            .map(|(id, _)| *id)
            .collect();
        for id in ids {
            let p = &self.players[&id];
            let from = p.position;
            let contact = self
                .world
                .medium_contact([from.x, from.y, from.z], 0.6, 1.8);
            if !contact.water {
                self.players.get_mut(&id).unwrap().fluid_motion = [0.0; 3];
                continue;
            }
            let current = self.world.body_current([from.x, from.y, from.z]);
            let velocity =
                std::array::from_fn::<_, 3, _>(|i| (p.fluid_motion[i] + current[i] * 0.014) * 0.8);
            self.players.get_mut(&id).unwrap().fluid_motion = velocity;
            if velocity.iter().all(|v| v.abs() < 0.0001) {
                continue;
            }
            let rotation = self.players[&id].rotation;
            self.move_player(
                id,
                Movement {
                    entity: 0,
                    position: Position {
                        x: from.x + velocity[0],
                        y: from.y + velocity[1] + EYE_HEIGHT,
                        z: from.z + velocity[2],
                    },
                    yaw: rotation[0],
                    body_yaw: rotation[1],
                    pitch: rotation[2],
                    mode: 0,
                    on_ground: false,
                },
            );
            if self.players.get(&id).is_some_and(|p| p.position != from) {
                self.correction(id);
            } else if let Some(p) = self.players.get_mut(&id) {
                p.fluid_motion = [0.0; 3];
            }
        }
    }
}
