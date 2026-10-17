//! Normal notifications are FIFO; scheduled callbacks advance a timer at most once per tick.
use super::*;
impl Game {
    pub(crate) fn rs_begin_frame(&mut self) {
        if self.dynamics.circuit_frame != Some(self.tick) {
            self.dynamics.circuit_frame = Some(self.tick);
            self.dynamics.circuit_advanced.clear();
            self.dynamics.circuit_started.clear();
        }
    }
    pub(crate) fn tick_neighbor_updates(&mut self) {
        self.rs_begin_frame();
        let mut remaining = 2048;
        let mut wires = false;
        let mut deferred = Vec::new();
        let mut held = BTreeSet::new();
        while remaining > 0 {
            let batch = self.world.take_block_updates(remaining.min(64));
            if batch.is_empty() {
                break;
            }
            remaining -= batch.len();
            for p in batch {
                if self.piston_motion_busy(p) {
                    if held.insert(p) {
                        deferred.push(p);
                    }
                    continue;
                }
                let Some(b) = self.rs_block(p) else { continue };
                if matches!(b.id, 63 | 68) {
                    self.update_sign_support(p, b);
                } else if b.id == 199 {
                    self.update_item_frame(p, b);
                } else if b.id == 50 {
                    match self.torch_support(p, b) {
                        None => {
                            if held.insert(p) {
                                deferred.push(p);
                            }
                        }
                        Some(false) => {
                            self.wash_redstone(p, b, air());
                        }
                        Some(true) => {}
                    }
                } else if b.id == 55 {
                    if !wires {
                        self.rs_wires();
                        wires = true;
                    }
                    if !self.rs_placement_supported(p, b) {
                        self.rs_component_mode(p, b, false);
                    }
                } else if aetheris_world::redstone::tracked(b.id) {
                    self.rs_component_mode(p, b, false);
                } else if b.id == 51 {
                    if !self.rs_neighbors_resident(p) {
                        if held.insert(p) {
                            deferred.push(p);
                        }
                        continue;
                    }
                    let supported = offset(p, [0, -1, 0])
                        .and_then(|q| self.rs_block(q))
                        .is_some_and(|b| {
                            support(b) || aetheris_world::fire::flammability(b.id).0 > 0
                        });
                    let adjacent = SIDES
                        .into_iter()
                        .filter_map(|d| offset(p, d))
                        .filter_map(|q| self.rs_block(q))
                        .any(|b| aetheris_world::fire::flammability(b.id).0 > 0);
                    if !supported
                        && !adjacent
                        && let Some(c) = self.rs_change(p, air())
                    {
                        self.rs_commit(None, Cause::Fire, vec![c]);
                    }
                }
            }
        }
        for p in deferred {
            self.world.defer_block_update(p);
        }
        if self.world.take_update_overflow() {
            tracing::warn!("normal block update quota reached; indexed scans retain recovery");
        }
    }
}
