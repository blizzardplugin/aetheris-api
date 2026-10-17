use super::*;
struct WireSample {
    source: u8,
    complete: bool,
    neighbors: Vec<[i32; 3]>,
}
fn attached(b: Block) -> [i32; 3] {
    if matches!(b.id, 75 | 76) && b.data == 0 {
        return [0, -1, 0];
    }
    if matches!(b.id, 77 | 143) {
        return neg(facing(b.data));
    }
    match b.data & 7 {
        1 => [-1, 0, 0],
        2 => [1, 0, 0],
        3 => [0, 0, -1],
        4 => [0, 0, 1],
        0 | 7 => [0, 1, 0],
        _ => [0, -1, 0],
    }
}
impl Game {
    pub(super) fn rs_wire_neighbors(&self, p: [i32; 3]) -> Vec<[i32; 3]> {
        let mut out = vec![];
        let top_free = offset(p, [0, 1, 0])
            .and_then(|p| self.rs_signal_block(p))
            .is_some_and(|b| !conductor(b));
        for d in HORIZONTAL {
            let Some(q) = offset(p, d) else {
                continue;
            };
            let Some(b) = self.rs_signal_block(q) else {
                continue;
            };
            let q = if b.id == 55 {
                Some(q)
            } else if conductor(b) && top_free {
                offset(q, [0, 1, 0])
            } else if !conductor(b) {
                offset(q, [0, -1, 0])
            } else {
                None
            };
            if let Some(q) = q
                && self.rs_signal_block(q).is_some_and(|b| b.id == 55)
            {
                out.push(q);
            }
        }
        out
    }
    pub(super) fn rs_wire_points(&self, p: [i32; 3], d: [i32; 3]) -> bool {
        if d[1] != 0 {
            return d[1] < 0;
        }
        let mut connected = [false; 4];
        let ns = self.rs_wire_neighbors(p);
        for (i, side) in HORIZONTAL.iter().enumerate() {
            connected[i] = ns
                .iter()
                .any(|q| q[0] - p[0] == side[0] && q[2] - p[2] == side[2])
                || offset(p, *side)
                    .and_then(|q| self.rs_signal_block(q))
                    .is_some_and(|b| match b.id {
                        93 | 94 | 149 | 150 => {
                            let f = horizontal(b.data);
                            f == *side || f == neg(*side)
                        }
                        69..=72 | 75..=77 | 131 | 143 | 146 | 147 | 148 | 151 | 152 | 178 => true,
                        _ => false,
                    });
        }
        let axis = if d[0] != 0 {
            connected[2] || connected[3]
        } else {
            connected[0] || connected[1]
        };
        let other = if d[0] != 0 {
            connected[0] || connected[1]
        } else {
            connected[2] || connected[3]
        };
        axis || !other
    }
    pub(super) fn rs_emits(&self, p: [i32; 3], to: [i32; 3], strong: bool, wires: bool) -> u8 {
        let Some(b) = self.rs_signal_block(p) else {
            return 0;
        };
        let d = std::array::from_fn(|i| to[i] - p[i]);
        match b.id {
            152 => 15,
            69 | 77 | 143 if b.data & 8 != 0 => {
                if !strong || d == attached(b) {
                    15
                } else {
                    0
                }
            }
            76 => {
                if d != attached(b) && (!strong || d == [0, 1, 0]) {
                    15
                } else {
                    0
                }
            }
            94 if d == horizontal(b.data) => 15,
            149 | 150 if d == horizontal(b.data) => {
                self.dynamics.circuits.get(&p).map_or(0, |s| s.output)
            }
            55 if wires && ((!strong && self.rs_wire_points(p, d)) || d == [0, -1, 0]) => b.data,
            70 | 72 if !strong || d == [0, -1, 0] => {
                if b.data > 0 {
                    15
                } else {
                    0
                }
            }
            147 | 148 if !strong || d == [0, -1, 0] => b.data.min(15),
            151 | 178 if !strong => b.data,
            131 if b.data & 8 != 0 && (!strong || d == neg(horizontal(b.data))) => 15,
            28 if b.data & 8 != 0 => 15,
            146 if !strong || d == [0, -1, 0] => self
                .players
                .values()
                .filter(|pl| {
                    pl.container
                        .as_ref()
                        .is_some_and(|o| o.positions.contains(&p))
                })
                .count()
                .min(15) as u8,
            _ => 0,
        }
    }
    pub(super) fn rs_from(&self, p: [i32; 3], to: [i32; 3], wires: bool) -> u8 {
        let Some(b) = self.rs_signal_block(p) else {
            return 0;
        };
        let direct = self.rs_emits(p, to, false, wires);
        if !conductor(b) {
            return direct;
        }
        SIDES
            .into_iter()
            .filter_map(|d| offset(p, d))
            .map(|q| self.rs_emits(q, p, true, wires))
            .max()
            .unwrap_or(0)
            .max(direct)
    }
    pub(super) fn rs_input(&self, p: [i32; 3], except: Option<[i32; 3]>, wires: bool) -> u8 {
        SIDES
            .into_iter()
            .filter_map(|d| offset(p, d))
            .filter(|q| Some(*q) != except)
            .map(|q| self.rs_from(q, p, wires))
            .max()
            .unwrap_or(0)
    }
    /// Exact source-derived power in the finite influence cone of one wire.
    /// A source is at most 15, so a path of 15 wire edges contributes zero.
    /// Published dust metadata is deliberately never an input (rings cannot latch).
    fn rs_wire_level(
        &self,
        seed: [i32; 3],
        cache: &mut BTreeMap<[i32; 3], WireSample>,
    ) -> (Option<u8>, usize) {
        let mut queue = VecDeque::from([(seed, 0u8)]);
        let mut seen = BTreeSet::from([seed]);
        let mut best = 0;
        let mut unknown = 0;
        let mut work = 0;
        while let Some((p, distance)) = queue.pop_front() {
            // Even an unknown maximum-strength source cannot improve this result.
            if 15 - distance <= best {
                continue;
            }
            work += 1;
            let sample = cache.entry(p).or_insert_with(|| {
                let source = self.rs_input(p, None, false);
                // Include dependencies of conductor power and stair connections,
                // not only the six immediate cells. Never load missing chunks.
                let complete = self.rs_neighbors_resident(p)
                    && SIDES
                        .into_iter()
                        .filter_map(|d| offset(p, d))
                        .all(|q| !(0..128).contains(&q[1]) || self.rs_neighbors_resident(q));
                WireSample {
                    source,
                    complete,
                    neighbors: self.rs_wire_neighbors(p),
                }
            });
            best = best.max(sample.source.saturating_sub(distance));
            if !sample.complete {
                unknown = unknown.max(15 - distance);
            }
            if distance < 14 && 14 - distance > best {
                for &q in &sample.neighbors {
                    if seen.insert(q) {
                        queue.push_back((q, distance + 1));
                    }
                }
            }
        }
        ((best >= unknown).then_some(best), work)
    }
    pub(super) fn rs_wires(&mut self) {
        let mut cache = BTreeMap::new();
        let mut visited = BTreeSet::new();
        let mut work = 0;
        let mut changes = Vec::new();
        // Fetch only the next target so a spent budget cannot skip unprocessed
        // entries. This cursor is independent of the component/timer cursor.
        while visited.len() < COMPONENT_BUDGET && work < WIRE_WORK_BUDGET {
            let Some(p) = self.world.wire_cells(1).pop() else {
                break;
            };
            if !visited.insert(p) {
                break;
            }
            let (level, cost) = self.rs_wire_level(p, &mut cache);
            work += cost;
            if let Some(data) = level
                && let Some(b) = self.rs_signal_block(p)
                && b.data != data
                && let Some(change) = self.rs_change(p, Block { id: 55, data })
            {
                changes.push(change);
            }
        }
        // All queries see one owner-thread state. Cache and scratch space are
        // dropped here; world changes, source edges and realm swaps cannot leave
        // a stale in-progress network snapshot to apply on a later tick.
        // Dust cells are independent state updates, not one inventory/terrain
        // transaction. A protected cell must not veto an unrelated circuit.
        for change in changes {
            self.rs_commit(None, Cause::Redstone, vec![change]);
        }
    }
    pub(super) fn rs_analog(&self, p: [i32; 3]) -> Option<u8> {
        let b = self.rs_signal_block(p)?;
        if let Some(c) = self.container_at(p) {
            if c.kind == aetheris_storage::ContainerKind::ItemFrame {
                return Some(if c.items[0].id == 0 {
                    0
                } else {
                    c.burn as u8 + 1
                });
            }
            let mut items: Vec<_> = c.items.to_vec();
            if c.kind == aetheris_storage::ContainerKind::Chest
                && let Some(pair) = self.chest_pair(p)
                && let Some(other) = self.container_at(pair)
            {
                items.extend_from_slice(&other.items);
            }
            let fullness: f64 = items
                .iter()
                .filter(|i| i.id != 0)
                .map(|i| f64::from(i.count) / f64::from(catalog::max_stack(i.id)))
                .sum();
            return Some(if fullness == 0.0 {
                0
            } else {
                (1.0 + 14.0 * fullness / items.len() as f64)
                    .floor()
                    .min(15.0) as u8
            });
        }
        match b.id {
            118 => Some(b.data & 7),
            92 => Some(14u8.saturating_sub((b.data & 7) * 2)),
            120 => Some(if b.data & 4 != 0 { 15 } else { 0 }),
            _ => None,
        }
    }
}
