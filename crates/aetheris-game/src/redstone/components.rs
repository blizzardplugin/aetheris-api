use super::*;
fn flat(id: u8) -> bool {
    matches!(
        id,
        55 | 70 | 72 | 93 | 94 | 147..=150 | 151 | 178 | 27 | 28 | 66 | 126
    )
}
fn attachment(b: Block) -> [i32; 3] {
    if matches!(b.id, 77 | 143) {
        return neg(facing(b.data));
    }
    if b.id == 69 {
        return match b.data & 7 {
            0 | 7 => [0, 1, 0],
            5 | 6 => [0, -1, 0],
            1 => [-1, 0, 0],
            2 => [1, 0, 0],
            3 => [0, 0, -1],
            _ => [0, 0, 1],
        };
    }
    if b.id == 131 {
        return neg(horizontal(b.data));
    }
    match b.data & 7 {
        1 => [-1, 0, 0],
        2 => [1, 0, 0],
        3 => [0, 0, -1],
        4 => [0, 0, 1],
        _ => [0, -1, 0],
    }
}
fn drop_id(b: Block) -> u16 {
    match b.id {
        55 => 331,
        75 | 76 => 76,
        93 | 94 => 356,
        149 | 150 => 404,
        124 => 123,
        _ => u16::from(b.id),
    }
}
impl Game {
    pub(crate) fn torch_support(&self, p: [i32; 3], b: Block) -> Option<bool> {
        let d = match b.data {
            1 => [-1, 0, 0],
            2 => [1, 0, 0],
            3 => [0, 0, -1],
            4 => [0, 0, 1],
            _ => [0, -1, 0],
        };
        let q = offset(p, d)?;
        if !(0..128).contains(&q[1]) {
            return Some(false);
        }
        let b = self.rs_block(q)?;
        Some(support(b) || (d == [0, -1, 0] && matches!(b.id, 85 | 113 | 139 | 123 | 124)))
    }
    pub(crate) fn rs_placement_supported(&self, p: [i32; 3], b: Block) -> bool {
        if b.id == 50 {
            return self.torch_support(p, b).unwrap_or(false);
        }
        let d = if b.id == 63 {
            [0, -1, 0]
        } else if b.id == 68 {
            match b.data {
                2 => [0, 0, 1],
                3 => [0, 0, -1],
                4 => [1, 0, 0],
                5 => [-1, 0, 0],
                _ => return false,
            }
        } else if b.id == 199 {
            crate::documents::frame_support(b.data)
        } else if flat(b.id) {
            [0, -1, 0]
        } else if matches!(b.id, 69 | 75..=77 | 131 | 143) {
            attachment(b)
        } else {
            return true;
        };
        offset(p, d)
            .and_then(|p| self.rs_block(p))
            .is_some_and(support)
    }
    pub(super) fn rs_occupants(&self, p: [i32; 3], living: bool, _height: f32) -> usize {
        let inside = |a: [f32; 3], width: f32, height: f32| {
            a[0] + width / 2.0 > p[0] as f32
                && a[0] - width / 2.0 < (p[0] + 1) as f32
                && a[2] + width / 2.0 > p[2] as f32
                && a[2] - width / 2.0 < (p[2] + 1) as f32
                && a[1] < p[1] as f32 + height
                && a[1] + height > p[1] as f32
        };
        self.players
            .values()
            .filter(|pl| {
                pl.phase == Phase::Spawned
                    && pl.vitals.health > 0
                    && inside([pl.position.x, pl.position.y, pl.position.z], 0.6, 1.8)
            })
            .count()
            + self
                .dynamics
                .entities
                .values()
                .filter(|e| (!living || matches!(e.kind, 10..=48)) && inside(e.position, 0.5, 0.5))
                .count()
    }
    pub(super) fn rs_apply_output(
        &mut self,
        p: [i32; 3],
        b: Block,
        s: &mut StoredCircuit,
        value: u8,
    ) -> bool {
        let after = match b.id {
            75 | 76 => Block {
                id: if value > 0 { 76 } else { 75 },
                ..b
            },
            93 | 94 => Block {
                id: if value > 0 { 94 } else { 93 },
                ..b
            },
            149 | 150 => Block {
                id: if value > 0 { 150 } else { 149 },
                data: (b.data & 7) | if value > 0 { 8 } else { 0 },
            },
            _ => b,
        };
        let Some(c) = self.rs_change(p, after) else {
            return false;
        };
        if !self.rs_commit(None, Cause::Redstone, vec![c]) {
            return false;
        }
        s.output = value;
        true
    }
    pub(super) fn rs_delayed(
        &mut self,
        p: [i32; 3],
        b: Block,
        s: &mut StoredCircuit,
        desired: u8,
        delay: u16,
        advance: bool,
    ) {
        if advance && !self.dynamics.circuit_started.contains(&p) && s.ticks > 0 {
            s.ticks -= 1;
            if s.ticks == 0 && s.output != s.pending && !self.rs_apply_output(p, b, s, s.pending) {
                s.ticks = 1;
                return;
            }
        }
        if s.ticks == 0 && s.output != desired {
            s.pending = desired;
            s.ticks = delay;
        }
    }
    pub(super) fn rs_comparator(&self, p: [i32; 3], b: Block) -> u8 {
        let front = horizontal(b.data);
        let Some(back) = offset(p, neg(front)) else {
            return 0;
        };
        let mut rear = self.rs_from(back, p, true);
        if let Some(v) = self.rs_analog(back) {
            rear = v;
        } else if rear < 15
            && self.rs_block(back).is_some_and(conductor)
            && let Some(q) = offset(back, neg(front))
            && let Some(v) = self.rs_analog(q)
        {
            rear = v;
        }
        let side = [front[2], 0, -front[0]];
        let lateral = [side, neg(side)]
            .into_iter()
            .filter_map(|d| offset(p, d))
            .map(|q| {
                if self
                    .rs_block(q)
                    .is_some_and(|b| matches!(b.id, 55 | 93 | 94 | 149 | 150 | 152))
                {
                    self.rs_emits(q, p, false, true)
                } else {
                    0
                }
            })
            .max()
            .unwrap_or(0);
        if b.data & 4 != 0 {
            rear.saturating_sub(lateral)
        } else if rear >= lateral {
            rear
        } else {
            0
        }
    }
    pub(super) fn rs_repeater_locked(&self, p: [i32; 3], b: Block) -> bool {
        let f = horizontal(b.data);
        let side = [f[2], 0, -f[0]];
        [side, neg(side)]
            .into_iter()
            .filter_map(|d| offset(p, d))
            .any(|q| {
                self.rs_block(q)
                    .is_some_and(|b| matches!(b.id, 94 | 149 | 150))
                    && self.rs_emits(q, p, false, true) > 0
            })
    }
    pub(super) fn rs_component(&mut self, p: [i32; 3], b: Block) {
        self.rs_begin_frame();
        let advance = self.dynamics.circuit_advanced.insert(p);
        self.rs_component_mode(p, b, advance);
    }
    pub(super) fn rs_component_mode(&mut self, p: [i32; 3], b: Block, advance: bool) {
        if !self.rs_neighbors_resident(p) {
            return;
        }
        if matches!(b.id, 149 | 150)
            && let Some(back) = offset(p, neg(horizontal(b.data)))
            && self.rs_block(back).is_some_and(conductor)
            && offset(back, neg(horizontal(b.data))).is_none_or(|q| self.rs_block(q).is_none())
        {
            return;
        }
        if !self.rs_placement_supported(p, b) {
            // Missing chunks defer support removal, never interpreted as air.
            let d = if flat(b.id) {
                [0, -1, 0]
            } else {
                attachment(b)
            };
            if offset(p, d).and_then(|p| self.rs_block(p)).is_none() {
                return;
            }
            if let Some(c) = self.rs_change(p, air()) {
                self.farm_commit(
                    None,
                    Cause::Support,
                    vec![c],
                    None,
                    vec![(p, item(drop_id(b), 1, 0))],
                );
            }
            return;
        }
        match b.id {
            29 | 33 => {
                let f = facing(b.data);
                let powered = self.rs_input(p, offset(p, f), true) > 0;
                self.rs_piston(p, b, powered);
            }
            34 => {
                let base = offset(p, neg(facing(b.data)));
                if base
                    .and_then(|p| self.rs_block(p))
                    .is_some_and(|b| !matches!(b.id, 29 | 33) || b.data & 8 == 0)
                {
                    self.rs_set(p, air());
                }
            }
            123 | 124 => {
                let on = self.rs_input(p, None, true) > 0;
                let Some(mut s) = self.rs_state(p, b) else {
                    return;
                };
                if on {
                    s.ticks = 0;
                    self.rs_set(p, Block { id: 124, ..b });
                } else if b.id == 124 {
                    if s.ticks == 0 {
                        s.ticks = 4;
                    } else if advance && !self.dynamics.circuit_started.contains(&p) {
                        s.ticks -= 1;
                        if s.ticks == 0 {
                            self.rs_set(p, Block { id: 123, ..b });
                        }
                    }
                }
                self.rs_store(s);
            }
            64 | 71 | 193..=197 => {
                self.rs_door(p, b);
            }
            96 | 107 | 167 | 183..=187 => {
                let on = self.rs_input(p, None, true) > 0;
                let Some(mut s) = self.rs_state(p, b) else {
                    return;
                };
                if on != (s.input > 0)
                    && self.rs_set(
                        p,
                        Block {
                            data: (b.data & !4) | if on { 4 } else { 0 },
                            ..b
                        },
                    )
                {
                    s.input = u8::from(on);
                }
                self.rs_store(s);
            }
            66 => {
                if let Some(next) =
                    self.world
                        .connected_rail_shape(p, b, self.rs_input(p, None, true) > 0)
                {
                    self.rs_set(p, next);
                }
            }
            27 | 126 => {
                let Some(b) = self.world.connected_rail_shape(p, b, false) else {
                    return;
                };
                let on = self.rs_rail_power(p, b, 8, &mut BTreeSet::new());
                self.rs_set(
                    p,
                    Block {
                        data: (b.data & 7) | if on { 8 } else { 0 },
                        ..b
                    },
                );
            }
            28 => {
                let Some(b) = self.world.connected_rail_shape(p, b, false) else {
                    return;
                };
                let on = self.dynamics.entities.values().any(|e| {
                    matches!(e.kind, 84 | 96..=98)
                        && (e.position[0] - p[0] as f32 - 0.5).abs() < 0.7
                        && (e.position[2] - p[2] as f32 - 0.5).abs() < 0.7
                        && (e.position[1] - p[1] as f32).abs() < 0.6
                });
                self.rs_set(
                    p,
                    Block {
                        data: (b.data & 7) | if on { 8 } else { 0 },
                        ..b
                    },
                );
            }
            131 => {
                self.rs_tripwire(p, b, advance);
            }
            46 if self.rs_input(p, None, true) > 0 => {
                self.rs_prime_tnt(p);
            }
            25 => {
                let on = self.rs_input(p, None, true) > 0;
                let Some(mut s) = self.rs_state(p, b) else {
                    return;
                };
                if on && s.output == 0 {
                    let Some(change) = self.rs_change(p, b) else {
                        return;
                    };
                    if !self.rs_commit(None, Cause::Redstone, vec![change]) {
                        return;
                    }
                    self.rs_note(p, s.input);
                }
                s.output = if on { 15 } else { 0 };
                self.rs_store(s);
            }
            151 | 178 => {
                let exposed = offset(p, [0, 1, 0]).is_some_and(|at| self.world.agriculture_sky(at));
                let angle = (self.dynamics.time as f64 - 6000.0) * std::f64::consts::TAU / 24000.0;
                let sunlight = if exposed {
                    (angle.cos().max(0.0) * 15.0).round() as u8
                } else {
                    0
                };
                let dark = match self.dynamics.weather.kind {
                    1 => 3,
                    2 | 3 => 6,
                    _ => 0,
                };
                let level = sunlight.saturating_sub(dark);
                self.rs_set(
                    p,
                    Block {
                        data: if b.id == 178 { 15 - level } else { level },
                        ..b
                    },
                );
            }
            70 | 72 | 147 | 148 => {
                let count = self.rs_occupants(p, b.id == 70, 0.0625);
                let level = match b.id {
                    147 => count.min(15) as u8,
                    148 => count.div_ceil(10).min(15) as u8,
                    _ => {
                        if count > 0 {
                            1
                        } else {
                            0
                        }
                    }
                };
                self.rs_set(p, Block { data: level, ..b });
            }
            77 | 143 => {
                let Some(mut s) = self.rs_state(p, b) else {
                    return;
                };
                if b.data & 8 != 0 {
                    if s.ticks == 0 {
                        s.ticks = if b.id == 77 { 20 } else { 30 };
                    }
                    if advance && !self.dynamics.circuit_started.contains(&p) {
                        s.ticks -= 1;
                    }
                    if s.ticks == 0
                        && !self.rs_set(
                            p,
                            Block {
                                data: b.data & 7,
                                ..b
                            },
                        )
                    {
                        s.ticks = 1;
                    }
                }
                self.rs_store(s);
            }
            75 | 76 => {
                let Some(mut s) = self.rs_state(p, b) else {
                    return;
                };
                if advance {
                    for age in &mut s.switch_ages {
                        *age = age.saturating_add(1);
                    }
                    s.switch_ages.retain(|age| *age <= 60);
                    s.burnout = s.burnout.saturating_sub(1);
                }
                let input = offset(p, attachment(b)).map_or(0, |q| self.rs_input(q, Some(p), true));
                let desired = if input == 0 && s.burnout == 0 { 15 } else { 0 };
                let old = s.output;
                self.rs_delayed(p, b, &mut s, desired, 2, advance);
                if old != s.output {
                    if s.switch_ages.len() < 8 {
                        s.switch_ages.push(0);
                    }
                    if s.switch_ages.len() >= 8 {
                        s.burnout = 160;
                        s.pending = 0;
                        s.ticks = 1;
                    }
                }
                self.rs_store(s);
            }
            93 | 94 | 149 | 150 => {
                let Some(mut s) = self.rs_state(p, b) else {
                    return;
                };
                let desired = if matches!(b.id, 149 | 150) {
                    self.rs_comparator(p, b)
                } else {
                    let Some(back) = offset(p, neg(horizontal(b.data))) else {
                        return;
                    };
                    if self.rs_from(back, p, true) > 0 {
                        15
                    } else {
                        0
                    }
                };
                if matches!(b.id, 149 | 150) || !self.rs_repeater_locked(p, b) {
                    let delay = if matches!(b.id, 93 | 94) {
                        2 * u16::from((b.data >> 2) + 1)
                    } else {
                        2
                    };
                    self.rs_delayed(p, b, &mut s, desired, delay, advance);
                }
                self.rs_store(s);
            }
            _ => {}
        }
    }
    pub(super) fn rs_rail_power(
        &self,
        p: [i32; 3],
        b: Block,
        left: u8,
        seen: &mut BTreeSet<[i32; 3]>,
    ) -> bool {
        if !seen.insert(p) {
            return false;
        }
        if self.rs_input(p, None, true) > 0 {
            return true;
        }
        if left == 0 {
            return false;
        }
        let ns = matches!(b.data & 7, 0 | 4 | 5);
        let dirs = if ns {
            [[0, 0, -1], [0, 0, 1]]
        } else {
            [[-1, 0, 0], [1, 0, 0]]
        };
        let height = |data: u8, d: [i32; 3]| -> i32 {
            i32::from(match data & 7 {
                2 => d == [1, 0, 0],
                3 => d == [-1, 0, 0],
                4 => d == [0, 0, -1],
                5 => d == [0, 0, 1],
                _ => false,
            })
        };
        for d in dirs {
            let h = height(b.data, d);
            for dy in [h, h - 1] {
                if let Some(q) = offset(p, [d[0], dy, d[2]])
                    && let Some(next) = self.rs_block(q)
                    && next.id == b.id
                    && matches!(next.data & 7, 0 | 4 | 5) == ns
                    && dy + height(next.data, neg(d)) == h
                    && self.rs_rail_power(q, next, left - 1, seen)
                {
                    return true;
                }
            }
        }
        false
    }
    pub(super) fn rs_door(&mut self, p: [i32; 3], b: Block) {
        if b.data & 8 != 0 {
            if offset(p, [0, -1, 0])
                .and_then(|p| self.rs_block(p))
                .is_some_and(|low| low.id != b.id || low.data & 8 != 0)
            {
                self.rs_set(p, air());
            }
            return;
        }
        let Some(top) = offset(p, [0, 1, 0]) else {
            return;
        };
        let Some(upper) = self.rs_block(top) else {
            return;
        };
        let below = offset(p, [0, -1, 0]).and_then(|p| self.rs_block(p));
        if below.is_none() {
            return;
        }
        if upper.id != b.id || upper.data & 8 == 0 || !below.is_some_and(support) {
            let mut changes = vec![self.rs_change(p, air()).unwrap()];
            if upper.id == b.id && upper.data & 8 != 0 {
                changes.push(self.rs_change(top, air()).unwrap());
            }
            let drop = match b.id {
                64 => 324,
                71 => 330,
                _ => 427 + u16::from(b.id - 193),
            };
            self.farm_commit(
                None,
                Cause::Support,
                changes,
                None,
                vec![(p, item(drop, 1, 0))],
            );
            return;
        }
        let on = self.rs_input(p, None, true) > 0 || self.rs_input(top, None, true) > 0;
        let Some(mut s) = self.rs_state(p, b) else {
            return;
        };
        if on != (s.input > 0) {
            let changes = vec![
                self.rs_change(
                    p,
                    Block {
                        data: (b.data & !4) | if on { 4 } else { 0 },
                        ..b
                    },
                )
                .unwrap(),
                self.rs_change(
                    top,
                    Block {
                        data: (upper.data & !2) | if on { 2 } else { 0 },
                        ..upper
                    },
                )
                .unwrap(),
            ];
            if self.rs_commit(None, Cause::Redstone, changes) {
                s.input = u8::from(on);
            }
        }
        self.rs_store(s);
    }
    pub(super) fn rs_tripwire(&mut self, p: [i32; 3], b: Block, advance: bool) {
        let d = horizontal(b.data);
        let mut strings = vec![];
        let mut other = None;
        for n in 1..=41 {
            let Some(q) = offset(p, d.map(|v| v * n)) else {
                return;
            };
            let Some(next) = self.rs_block(q) else {
                return;
            };
            if next.id == 131 {
                if horizontal(next.data) == neg(d) {
                    other = Some((q, next));
                }
                break;
            }
            if next.id != 132 {
                break;
            }
            strings.push((q, next));
        }
        let attached = other.is_some() && !strings.is_empty();
        let Some(mut state) = self.rs_state(p, b) else {
            return;
        };
        if advance && !self.dynamics.circuit_started.contains(&p) {
            state.ticks = state.ticks.saturating_sub(1);
        }
        if state.input == 1 && !attached {
            state.ticks = 10;
        }
        state.input = if attached {
            if strings.iter().any(|(_, b)| b.data & 8 != 0) {
                2
            } else {
                1
            }
        } else {
            0
        };
        let on = state.ticks > 0
            || attached
                && strings.iter().any(|(q, b)| {
                    b.data & 8 == 0
                        && self.rs_occupants(*q, false, if b.data & 2 != 0 { 0.5 } else { 0.09375 })
                            > 0
                });
        let mut changes = vec![];
        let data = (b.data & 3) | if attached { 4 } else { 0 } | if on { 8 } else { 0 };
        if b.data != data {
            changes.push(self.rs_change(p, Block { data, ..b }).unwrap());
        }
        if let Some((q, b)) = other {
            let data = (b.data & 3) | if attached { 4 } else { 0 } | if on { 8 } else { 0 };
            if b.data != data {
                changes.push(self.rs_change(q, Block { data, ..b }).unwrap());
            }
        }
        for (q, b) in strings {
            let data = (b.data & 10) | if attached { 4 } else { 0 } | u8::from(on);
            if data != b.data {
                changes.push(self.rs_change(q, Block { data, ..b }).unwrap());
            }
        }
        if self.rs_commit(None, Cause::Redstone, changes) {
            self.rs_store(state);
        }
    }
    pub(super) fn rs_note(&mut self, p: [i32; 3], note: u8) {
        if offset(p, [0, 1, 0])
            .and_then(|p| self.rs_block(p))
            .is_none_or(|b| b.id != 0)
        {
            return;
        }
        let instrument =
            offset(p, [0, -1, 0])
                .and_then(|p| self.rs_block(p))
                .map_or(0, |b| match b.id {
                    1 | 4 | 45 => 1,
                    12 | 13 => 2,
                    20 => 3,
                    5 | 17 => 4,
                    _ => 0,
                });
        let packet = game::block_event(p, instrument, i32::from(note));
        self.broadcast(packet);
    }
}
