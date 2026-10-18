//! Superfícies frias: trabalho limitado e o mesmo lote cancelável/journal das mutações agrícolas.
use super::*;
use aetheris_plugin_api::block_updates::{BlockChange, BlockUpdateCause as Cause};
use aetheris_world::agriculture::offset;
use aetheris_world::climate::{Precipitation, supports_snow};
const MAX_MUTATIONS: usize = 16;
fn difference(p: [i32; 3], before: Block, after: Block) -> BlockChange {
    BlockChange {
        position: p,
        before: [before.id, before.data],
        after: [after.id, after.data],
    }
}
impl Game {
    fn snow_commit(
        &mut self,
        actor: Option<ConnectionId>,
        p: [i32; 3],
        old: Block,
        new: Block,
        cause: Cause,
        inventory: Option<[ItemStack; 36]>,
    ) -> bool {
        self.farm_commit(
            actor,
            cause,
            vec![difference(p, old, new)],
            inventory,
            vec![],
        )
    }
    fn snow_occupied(&self, at: [i32; 3], block: Block) -> bool {
        self.players.values().any(|p| {
            p.phase == Phase::Spawned
                && aetheris_world::blocks::collides(
                    block,
                    [
                        p.position.x - 0.3 - at[0] as f32,
                        p.position.y - at[1] as f32,
                        p.position.z - 0.3 - at[2] as f32,
                    ],
                    [
                        p.position.x + 0.3 - at[0] as f32,
                        p.position.y + 1.8 - at[1] as f32,
                        p.position.z + 0.3 - at[2] as f32,
                    ],
                )
        }) || self.dynamics.entities.values().any(|e| {
            aetheris_world::blocks::collides(
                block,
                [
                    e.position[0] - 0.75 - at[0] as f32,
                    e.position[1] - at[1] as f32,
                    e.position[2] - 0.75 - at[2] as f32,
                ],
                [
                    e.position[0] + 0.75 - at[0] as f32,
                    e.position[1] + 2.0 - at[1] as f32,
                    e.position[2] + 0.75 - at[2] as f32,
                ],
            )
        })
    }
    fn snow_random(&self) -> bool {
        random::next() % 16 < u64::from(self.config.gameplay.weather.surface_random_tick_speed)
    }
    /// Índices e cursores têm cotas independentes de área, mesmo após desconectar jogadores.
    pub(super) fn tick_precipitation(&mut self) {
        let mut mutations = 0;
        for p in self.world.winter_cells(32) {
            if mutations >= MAX_MUTATIONS {
                break;
            }
            if self.winter_block(p) {
                mutations += 1;
            }
        }
        if self.config.gameplay.weather.surface_random_tick_speed == 0 {
            return;
        }
        for p in self.world.surface_columns(16) {
            if mutations >= MAX_MUTATIONS {
                break;
            }
            if self.snow_random() && self.precipitation_column(p) {
                mutations += 1;
            }
        }
    }
    fn winter_block(&mut self, p: [i32; 3]) -> bool {
        let Some(old) = self.world.resident_block(p) else {
            return false;
        };
        if old.id == 78 {
            let support = offset(p, [0, -1, 0]).and_then(|p| self.world.resident_block(p));
            if support.is_some_and(|b| !supports_snow(b)) {
                return self.snow_commit(None, p, old, Block::default(), Cause::Support, None);
            }
        }
        if !self.snow_random() {
            return false;
        }
        let warm = self
            .world
            .climate_at(p)
            .is_some_and(|c| c.temperature_at(p[1]) >= 150);
        // Chuva não transforma neve em água. O sol não é confundido com emissão de bloco.
        if warm || self.world.artificial_light(p, 12) {
            let next = if old.id == 79 && !self.world.is_nether() {
                Block { id: 8, data: 0 }
            } else {
                Block::default()
            };
            return self.snow_commit(None, p, old, next, Cause::Melt, None);
        }
        if old.id == 78
            && old.data + 1 < self.config.gameplay.weather.snow_max_layers
            && self.world.precipitation_at(p) == Some(Precipitation::Snow)
        {
            let next = Block {
                id: 78,
                data: old.data + 1,
            };
            if !self.snow_occupied(p, next) {
                return self.snow_commit(None, p, old, next, Cause::Snow, None);
            }
        }
        false
    }
    fn precipitation_column(&mut self, p: [i32; 3]) -> bool {
        let Some(old) = self.world.resident_block(p) else {
            return false;
        };
        if old.id == 78 {
            return false;
        } // nunca cria uma torre natural acima de neve
        let Some(above) = offset(p, [0, 1, 0]) else {
            return false;
        };
        let Some(air) = self.world.resident_block(above) else {
            return false;
        };
        if matches!(old.id, 8 | 9) && old.data == 0 && air.id == 0 {
            let cold = self
                .world
                .climate_at(p)
                .is_some_and(|c| c.precipitation(p[1]) == Precipitation::Snow);
            if cold && !self.world.artificial_light(p, 10) {
                let mut edge = false;
                for d in [[1, 0, 0], [-1, 0, 0], [0, 0, 1], [0, 0, -1]] {
                    let Some(b) = offset(p, d).and_then(|p| self.world.resident_block(p)) else {
                        return false;
                    };
                    edge |= !matches!(b.id, 8 | 9);
                }
                let ice = Block { id: 79, data: 0 };
                if edge && !self.snow_occupied(p, ice) {
                    return self.snow_commit(None, p, old, ice, Cause::Freeze, None);
                }
            }
        }
        if air.id == 0
            && supports_snow(old)
            && self.world.precipitation_at(above) == Some(Precipitation::Snow)
            && !self.world.artificial_light(above, 12)
        {
            let snow = Block { id: 78, data: 0 };
            return self.snow_commit(None, above, air, snow, Cause::Snow, None);
        }
        false
    }
    /// Neve manual usa BlockPlace, inventário e a mesma validação de suporte/colisão.
    pub(crate) fn use_snow(&mut self, id: ConnectionId, request: game::BlockUse) -> bool {
        let held = self.players[&id].held_item();
        if held.id != 78 || request.face > 5 {
            return false;
        }
        let clicked = [request.x, request.y, request.z];
        let at = if request.face == 1
            && self
                .world
                .resident_block(clicked)
                .is_some_and(|b| b.id == 78 && b.data < 7)
        {
            Some(clicked)
        } else {
            offset(
                clicked,
                match request.face {
                    0 => [0, -1, 0],
                    1 => [0, 1, 0],
                    2 => [0, 0, -1],
                    3 => [0, 0, 1],
                    4 => [-1, 0, 0],
                    _ => [1, 0, 0],
                },
            )
        };
        let Some(p) = at else {
            return true;
        };
        let Some(old) = self.world.resident_block(p) else {
            return true;
        };
        let below = offset(p, [0, -1, 0]).and_then(|p| self.world.resident_block(p));
        let new = Block {
            id: 78,
            data: if old.id == 78 {
                old.data.saturating_add(1)
            } else {
                0
            },
        };
        let valid = p[1] > 0
            && matches!(old.id, 0 | 78)
            && new.data <= 7
            && below.is_some_and(supports_snow)
            && !self.snow_occupied(p, new)
            && self.action_allowed(id, request.x, request.y as u8, request.z);
        if valid {
            let mut event = BlockPlaceEvent {
                player: id.0,
                position: p,
                block: 78,
                cancelled: false,
            };
            let report = self.events.block_place.dispatch(&mut event);
            event.cancelled |= !report.failures.is_empty();
            self.report(report);
            if !self.wasm_cancelled(
                &GameplayEvent::BlockPlace {
                    player: PlayerHandle::new(id.0).unwrap(),
                    position: p,
                    block: 78,
                },
                event.cancelled,
            ) {
                let mut inventory = self.players[&id].inventory;
                let slot = self.players[&id].hotbar[self.players[&id].selected];
                if self.players[&id].survival {
                    let Some(slot) = slot else {
                        return true;
                    };
                    let stack = &mut inventory[slot as usize];
                    stack.count -= 1;
                    if stack.count == 0 {
                        *stack = ItemStack::default();
                    }
                }
                if self.snow_commit(Some(id), p, old, new, Cause::Snow, Some(inventory)) {
                    return true;
                }
            }
        }
        self.restore_block(id, p[0], p[1] as u8, p[2]);
        self.resync_inventory(id);
        true
    }
}
#[cfg(test)]
mod tests;
