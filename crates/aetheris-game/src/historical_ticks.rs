//! Integra prazos importados à simulação residente e ao journal existente.
use super::*;
impl Game {
    pub(super) fn tick_historical_blocks(&mut self) {
        if self.dynamics.historical_tick == Some(self.tick) {
            return;
        }
        self.dynamics.historical_tick = Some(self.tick);
        let mut pending = std::mem::take(&mut self.dynamics.scheduled_ticks);
        let mut dispatched = 0;
        pending.retain_mut(|t| {
            let Some(b) = self.world.resident_block(t.position) else {
                return true;
            };
            if b.id != t.block {
                self.dynamics.dirty = true;
                return false;
            }
            if t.ticks > 0 {
                t.ticks -= 1;
                self.dynamics.dirty = true;
            }
            if t.ticks > 0 || dispatched >= 128 {
                return true;
            }
            let kind = match t.block {
                8 | 9 => 0,
                10 | 11 => 1,
                _ => 2,
            };
            self.water.restore(
                &[(kind, (t.position[0], t.position[1] as u8, t.position[2]), 0)],
                self.tick,
            );
            self.dynamics.dirty = true;
            dispatched += 1;
            false
        });
        self.dynamics.scheduled_ticks = pending;
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use aetheris_storage::{ScheduledBlockTick, SimulationSnapshot};
    #[test]
    fn deadlines_survive_dynamic_snapshots_and_cannot_be_downgraded() {
        let t = ScheduledBlockTick {
            position: [2, 4, 2],
            block: 8,
            ticks: 500,
        };
        let state = SimulationSnapshot {
            scheduled_ticks: vec![t],
            ..Default::default()
        };
        assert_eq!(
            entities::Dynamics::load(state)
                .unwrap()
                .snapshot()
                .scheduled_ticks,
            vec![t]
        );
    }
}

#[cfg(test)]
mod runtime_tests {
    use super::*;
    use aetheris_storage::{ScheduledBlockTick, StoredSign};
    #[test]
    fn imported_deadline_pauses_unloaded_runs_once_and_cancels_changed_blocks() {
        let (_d, mut g, _s) = crate::tests::setup();
        g.world
            .set_block(4, 4, 4, Block { id: 8, data: 0 })
            .unwrap();
        g.dynamics.scheduled_ticks = vec![
            ScheduledBlockTick {
                position: [4, 4, 4],
                block: 8,
                ticks: 3,
            },
            ScheduledBlockTick {
                position: [200, 4, 200],
                block: 10,
                ticks: 500,
            },
        ];
        g.tick = 1;
        g.tick_historical_blocks();
        g.tick_historical_blocks();
        assert_eq!(g.dynamics.scheduled_ticks[0].ticks, 2);
        assert_eq!(g.dynamics.scheduled_ticks[1].ticks, 500);
        g.tick = 2;
        g.tick_historical_blocks();
        assert_eq!(g.dynamics.scheduled_ticks[0].ticks, 1);
        g.tick = 3;
        g.tick_historical_blocks();
        assert_eq!(g.dynamics.scheduled_ticks.len(), 1);
        assert!(
            g.water
                .snapshot(g.tick)
                .iter()
                .any(|(k, p, t)| *k == 0 && *p == (4, 4, 4) && *t == 0)
        );
        g.dynamics.scheduled_ticks.push(ScheduledBlockTick {
            position: [5, 4, 5],
            block: 8,
            ticks: 1,
        });
        g.tick = 4;
        g.tick_historical_blocks();
        assert_eq!(g.dynamics.scheduled_ticks.len(), 1);
    }
    #[test]
    fn sign_text_is_sent_on_chunk_stream_survives_restart_and_break_removes_it() {
        let (d, mut g, mut side) = crate::tests::setup();
        let id = ConnectionId(1);
        crate::tests::joined(&mut g, id);
        let sign = StoredSign {
            position: [4, 4, 4],
            block: 63,
            lines: [
                "Engenharia brasileira".into(),
                "Aetheris".into(),
                "".into(),
                "".into(),
            ],
        };
        g.world
            .set_block(4, 4, 4, Block { id: 63, data: 0 })
            .unwrap();
        g.dynamics.signs.push(sign.clone());
        g.dynamics.dirty = true;
        assert!(
            g.tile_packet(sign.position)
                .unwrap()
                .windows("Engenharia brasileira".len())
                .any(|w| w == b"Engenharia brasileira")
        );
        g.stream_containers(id, ChunkPos { x: 0, z: 0 });
        g.flush_output().unwrap();
        assert!(side.commands.try_recv().is_ok());
        g.world
            .set_block(4, 4, 4, Block { id: 0, data: 0 })
            .unwrap();
        g.publish_block(
            4,
            4,
            4,
            Block { id: 0, data: 0 },
            Some(Block { id: 63, data: 0 }),
        );
        assert!(g.dynamics.signs.is_empty());
        g.world
            .set_block(4, 4, 4, Block { id: 63, data: 0 })
            .unwrap();
        g.dynamics.signs.push(sign.clone());
        g.dynamics.dirty = true;
        g.shutdown().unwrap();
        drop(g);
        let store = ChunkStore::open(&d.path().join("world"), 0).unwrap();
        assert_eq!(store.load_simulation().unwrap().signs, vec![sign]);
    }
}
