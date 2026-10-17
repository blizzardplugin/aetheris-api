//! Busca A* residente limitada; cache curto e colisões revalidadas em cada passo.
use super::*;
const SEARCH_LIMIT: usize = 128;
const TICK_BUDGET: usize = 2048;
const CACHE_TICKS: u64 = 10;
type Cell = [i32; 3];
pub(super) struct Path {
    goal: Cell,
    until: u64,
    pub(super) points: VecDeque<Cell>,
}
fn center(cell: Cell) -> [f32; 3] {
    [cell[0] as f32 + 0.5, cell[1] as f32, cell[2] as f32 + 0.5]
}
fn estimate(a: Cell, b: Cell) -> u32 {
    a.into_iter().zip(b).map(|(x, y)| x.abs_diff(y)).sum()
}
impl Game {
    pub(super) fn navigate_flying(
        &mut self,
        e: &StoredEntity,
        desired: [f32; 2],
        target_y: Option<f32>,
    ) -> ([f32; 2], f32) {
        let (width, height) = animals::dimensions(e).expect("criatura voadora");
        let len = desired[0].hypot(desired[1]).max(0.1);
        let forward = [desired[0] / len, desired[1] / len];
        let vertical = target_y.map_or((e.age as f32 * 0.04).sin() * 0.03, |y| {
            ((y - e.position[1]) * 0.025).clamp(-0.12, 0.12)
        });
        for dy in [vertical, 0.2, -0.2] {
            for angle in [0.0f32, 0.8, -0.8, 1.6, -1.6, std::f32::consts::PI] {
                let direction = [
                    forward[0] * angle.cos() - forward[1] * angle.sin(),
                    forward[0] * angle.sin() + forward[1] * angle.cos(),
                ];
                let mut safe = true;
                for n in 1..=4 {
                    let step = n as f32 * 0.25;
                    let at = [
                        e.position[0] + direction[0] * step,
                        e.position[1] + dy * step,
                        e.position[2] + direction[1] * step,
                    ];
                    if !self.mob_navigation_space(e, at, width, height) {
                        safe = false;
                        break;
                    }
                }
                if safe {
                    return (direction, dy + 0.04);
                }
            }
        }
        ([0.0; 2], 0.04)
    }
    fn navigation_cell(
        &mut self,
        e: &StoredEntity,
        cell: Cell,
        width: f32,
        height: f32,
        aquatic: bool,
    ) -> bool {
        let at = center(cell);
        if !(1..126).contains(&cell[1]) || !self.mob_navigation_space(e, at, width, height) {
            return false;
        }
        let Some(feet) = self.world.resident_block(cell) else {
            return false;
        };
        if matches!(feet.id, 10 | 11 | 51 | 81) {
            return false;
        }
        if aquatic {
            return matches!(feet.id, 8 | 9);
        }
        if matches!(feet.id, 8 | 9) {
            return false;
        }
        let below = [cell[0], cell[1] - 1, cell[2]];
        self.world.resident_block(below).is_some_and(|b| {
            !matches!(b.id, 10 | 11 | 51 | 81)
                && aetheris_world::blocks::collides(b, [0.1, 0.8, 0.1], [0.9, 1.0, 0.9])
        })
    }
    /// O caminho fornece um objetivo local, nunca um teleporte.
    pub(super) fn navigate_mob(
        &mut self,
        e: &mut StoredEntity,
        desired: [f32; 2],
    ) -> ([f32; 2], bool) {
        if desired[0].hypot(desired[1]) < 0.01 {
            if let Some(m) = &mut e.mob {
                m.door_break = None;
            }
            return ([0.0; 2], false);
        }
        let Some((width, height)) = animals::dimensions(e) else {
            return ([0.0; 2], false);
        };
        let start = e.position.map(|v| v.floor() as i32);
        let scale = if desired[0].hypot(desired[1]) <= 1.1 {
            4.0
        } else {
            1.0
        };
        let mut goal = [
            (e.position[0] + desired[0] * scale).floor() as i32,
            start[1],
            (e.position[2] + desired[1] * scale).floor() as i32,
        ];
        goal[0] = goal[0].clamp(start[0] - 16, start[0] + 16);
        goal[2] = goal[2].clamp(start[2] - 16, start[2] + 16);
        if self.dynamics.navigation_tick != self.tick {
            self.dynamics.navigation_tick = self.tick;
            self.dynamics.navigation_budget = TICK_BUDGET;
            self.dynamics
                .paths
                .retain(|id, p| self.dynamics.entities.contains_key(id) && p.until >= self.tick);
        }
        let aquatic = e.kind == 17;
        let cached = self
            .dynamics
            .paths
            .get(&e.id)
            .is_some_and(|p| p.until >= self.tick && estimate(p.goal, goal) <= 2);
        if !cached && self.dynamics.navigation_budget > 0 {
            let mut open = vec![start];
            let mut scores = BTreeMap::from([(start, 0u32)]);
            let mut parents = BTreeMap::new();
            let mut best = start;
            let limit = self.dynamics.navigation_budget.min(SEARCH_LIMIT);
            for _ in 0..limit {
                if open.is_empty() {
                    break;
                }
                let index = open
                    .iter()
                    .enumerate()
                    .min_by_key(|(_, p)| scores[*p] + estimate(**p, goal) * 10)
                    .map(|(i, _)| i)
                    .expect("fronteira não vazia");
                let at = open.swap_remove(index);
                self.dynamics.navigation_budget -= 1;
                if estimate(at, goal) < estimate(best, goal) {
                    best = at;
                }
                if at == goal {
                    best = at;
                    break;
                }
                for [dx, dz] in [[1, 0], [-1, 0], [0, 1], [0, -1]] {
                    for &dy in if aquatic {
                        &[0i32, 1, -1][..]
                    } else {
                        &[0i32, 1, -1, -2][..]
                    } {
                        let next = [at[0] + dx, at[1] + dy, at[2] + dz];
                        if estimate(next, start) > 24
                            || !self.navigation_cell(e, next, width, height, aquatic)
                        {
                            continue;
                        }
                        // Subir exige espaço livre acima do ponto de partida.
                        if dy > 0
                            && !self.entity_free(
                                [at[0] as f32 + 0.5, next[1] as f32, at[2] as f32 + 0.5],
                                width,
                                height,
                            )
                        {
                            continue;
                        }
                        let cost = scores[&at] + 10 + dy.unsigned_abs() * 3;
                        if scores.get(&next).is_none_or(|old| cost < *old) {
                            scores.insert(next, cost);
                            parents.insert(next, at);
                            if !open.contains(&next) {
                                open.push(next);
                            }
                        }
                        break;
                    }
                }
            }
            let mut points = VecDeque::new();
            let mut at = best;
            while at != start && points.len() < SEARCH_LIMIT {
                points.push_front(at);
                let Some(parent) = parents.get(&at) else {
                    break;
                };
                at = *parent;
            }
            self.dynamics.paths.insert(
                e.id,
                Path {
                    goal,
                    until: self.tick + CACHE_TICKS,
                    points,
                },
            );
        }
        let Some(path) = self.dynamics.paths.get_mut(&e.id) else {
            return ([0.0; 2], false);
        };
        while path.points.front().is_some_and(|c| {
            let p = center(*c);
            (p[0] - e.position[0]).hypot(p[2] - e.position[2]) < 0.25
                && (p[1] - e.position[1]).abs() < 0.6
        }) {
            path.points.pop_front();
        }
        let Some(next) = path.points.front().copied() else {
            return ([0.0; 2], false);
        };
        if !self.navigation_cell(e, next, width, height, aquatic) {
            self.dynamics.paths.remove(&e.id);
            return ([0.0; 2], false);
        }
        let mut door = false;
        for cell in [start, next] {
            if self.mob_door_pair(cell).is_some() {
                door = true;
                if !self.navigate_door(e, cell) {
                    return ([0.0; 2], false);
                }
            }
        }
        if !door && let Some(m) = &mut e.mob {
            m.door_break = None;
        }
        let next = center(next);
        (
            [next[0] - e.position[0], next[2] - e.position[2]],
            next[1] > e.position[1] + 0.4,
        )
    }
}
