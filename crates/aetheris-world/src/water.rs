//! Shared finite scheduler for historical water, lava and their fire/mixing updates.
use super::{Block, ChunkPos, World, blocks};
use std::collections::{BTreeMap, BTreeSet, VecDeque};
/// Global fluid update coordinate.
pub type Cell = (i32, u8, i32);
/// Maximum explicitly scheduled decisions per world; overflow is recovered by the resident index.
pub const QUEUE_CAPACITY: usize = 8192;
/// Mutation decisions per pass, independent of the player action quota.
pub const UPDATES_PER_TICK: usize = 16;
const SCAN_PER_TICK: usize = 128;
const SIDES: [(i32, i32); 4] = [(-1, 0), (1, 0), (0, -1), (0, 1)];
/// Historical water IDs.
pub fn is_water(b: Block) -> bool {
    matches!(b.id, 8 | 9)
}
/// Historical lava IDs.
pub fn is_lava(b: Block) -> bool {
    matches!(b.id, 10 | 11)
}
/// A liquid, excluding fire.
pub fn is_fluid(b: Block) -> bool {
    matches!(b.id, 8..=11)
}
fn kind(b: Block) -> Option<u8> {
    if is_water(b) {
        Some(0)
    } else if is_lava(b) {
        Some(1)
    } else if b.id == 51 {
        Some(2)
    } else {
        None
    }
}
fn delay(k: u8) -> u64 {
    match k {
        0 => 5,
        1 => 30,
        _ => 30,
    }
}
fn p((x, y, z): Cell) -> [i32; 3] {
    [x, i32::from(y), z]
}
fn c([x, y, z]: [i32; 3]) -> Cell {
    (x, y as u8, z)
}
fn side((x, y, z): Cell, d: (i32, i32)) -> Option<Cell> {
    Some((x.checked_add(d.0)?, y, z.checked_add(d.1)?))
}
fn neighbors(cell: Cell) -> Vec<Cell> {
    let mut out = vec![cell];
    if cell.1 > 0 {
        out.push((cell.0, cell.1 - 1, cell.2));
    }
    if cell.1 < 127 {
        out.push((cell.0, cell.1 + 1, cell.2));
    }
    out.extend(SIDES.into_iter().filter_map(|d| side(cell, d)));
    out
}
fn read(w: &World, cell: Cell) -> Option<Block> {
    w.resident_block(p(cell))
}
fn same(b: Block, k: u8) -> bool {
    kind(b) == Some(k)
}
fn permeable(b: Block, k: u8) -> bool {
    same(b, k)
        || blocks::replaceable(b.id)
        || matches!(b.id,50|51|55|69|70|72|75..=77|93|94|131|132|143|147..=150|59|83|104|105|115|127|141|142|244)
}
fn may_enter(b: Block, k: u8) -> bool {
    permeable(b, k) && !(same(b, k) && b.data == 0)
}
fn below(cell: Cell) -> Option<Cell> {
    Some((cell.0, cell.1.checked_sub(1)?, cell.2))
}
fn can_fall(w: &World, cell: Cell, k: u8) -> Option<bool> {
    let Some(q) = below(cell) else {
        return Some(false);
    };
    let b = read(w, q)?;
    Some(may_enter(b, k) || (k == 1 && is_water(b)))
}
fn flow_directions(w: &World, cell: Cell, k: u8) -> Option<[bool; 4]> {
    let mut costs = [u8::MAX; 4];
    for (i, d) in SIDES.into_iter().enumerate() {
        let q = side(cell, d)?;
        let Some(qblock) = read(w, q) else {
            continue;
        };
        if !may_enter(qblock, k) {
            continue;
        }
        if can_fall(w, q, k) == Some(true) {
            costs[i] = 0;
            continue;
        }
        let mut seen = BTreeSet::from([cell, q]);
        let mut queue = VecDeque::from([(q, 1u8)]);
        while let Some((q, depth)) = queue.pop_front() {
            if depth > 4 {
                continue;
            }
            for d in SIDES {
                let next = side(q, d)?;
                let Some(next_block) = read(w, next) else {
                    continue;
                };
                if !seen.insert(next) || !may_enter(next_block, k) {
                    continue;
                }
                if can_fall(w, next, k) == Some(true) {
                    costs[i] = costs[i].min(depth);
                } else if depth < 4 {
                    queue.push_back((next, depth + 1));
                }
            }
        }
        if costs[i] == u8::MAX {
            costs[i] = 100;
        }
    }
    let min = *costs.iter().min().unwrap();
    Some(costs.map(|v| v == min && v != u8::MAX))
}
fn desired(
    w: &World,
    cell: Cell,
    k: u8,
    cache: &mut BTreeMap<(u8, Cell), Option<[bool; 4]>>,
) -> Option<Block> {
    let current = read(w, cell)?;
    if k == 2 {
        return None;
    }
    // Water above/horizontally cools source/strong flow. Falling lava into
    // water replaces that water with stone, instead of deleting either fluid.
    if k == 1 && is_lava(current) {
        let touching = neighbors(cell)
            .into_iter()
            .filter(|q| q != &cell && Some(*q) != below(cell))
            .any(|q| read(w, q).is_some_and(is_water));
        if touching && current.data <= 4 {
            return Some(Block {
                id: if current.data == 0 { 49 } else { 4 },
                data: 0,
            });
        }
    }
    if k == 1 && is_water(current) {
        if cell.1 < 127 && read(w, (cell.0, cell.1 + 1, cell.2)).is_some_and(is_lava) {
            return Some(Block { id: 1, data: 0 });
        }
        return None;
    }
    if !permeable(current, k) || (same(current, k) && current.data == 0) {
        return None;
    }
    if cell.1 < 127 {
        let top = read(w, (cell.0, cell.1 + 1, cell.2))?;
        if same(top, k) {
            return Some(Block {
                id: if k == 0 { 8 } else { 10 },
                data: top.data | 8,
            });
        }
    }
    let mut level = 8;
    let mut sources = 0;
    for (i, d) in SIDES.into_iter().enumerate() {
        let q = side(cell, d)?;
        let b = read(w, q)?;
        if !same(b, k) {
            continue;
        }
        if b.data == 0 {
            sources += 1;
        }
        if can_fall(w, q, k) == Some(true) {
            continue;
        }
        let directions = *cache
            .entry((k, q))
            .or_insert_with(|| flow_directions(w, q, k));
        if !directions?[i ^ 1] {
            continue;
        }
        let candidate =
            (if b.data >= 8 { 0 } else { b.data }) + if k == 0 || w.nether { 1 } else { 2 };
        level = level.min(candidate);
    }
    if k == 0
        && sources >= 2
        && below(cell)
            .and_then(|q| read(w, q))
            .is_some_and(|b| (!permeable(b, 0) && !is_lava(b)) || (is_water(b) && b.data == 0))
    {
        return Some(Block { id: 8, data: 0 });
    }
    if level < 8 {
        Some(Block {
            id: if k == 0 { 8 } else { 10 },
            data: level,
        })
    } else if same(current, k) {
        Some(Block::default())
    } else {
        None
    }
}
/// Normalized historical liquid current. Missing cells never generate chunks.
/// Falling flow beside a solid wall adds the downward component before normalization.
pub fn flow_vector(w: &World, position: [i32; 3]) -> [f32; 3] {
    let Some(b) = w.resident_block(position).filter(|b| is_fluid(*b)) else {
        return [0.0; 3];
    };
    let k = kind(b).unwrap();
    let decay = if b.data >= 8 { 0 } else { i32::from(b.data) };
    let mut v = [0.0f32; 3];
    let mut wall = false;
    for [dx, dz] in [[-1, 0], [1, 0], [0, -1], [0, 1]] {
        let Some(q) = crate::agriculture::offset(position, [dx, 0, dz]) else {
            continue;
        };
        let Some(n) = w.resident_block(q) else {
            continue;
        };
        let delta = if same(n, k) {
            Some(if n.data >= 8 { 0 } else { i32::from(n.data) } - decay)
        } else if permeable(n, k) {
            crate::agriculture::offset(q, [0, -1, 0])
                .and_then(|p| w.resident_block(p))
                .filter(|b| same(*b, k))
                .map(|b| (if b.data >= 8 { 0 } else { i32::from(b.data) }) - (decay - 8))
        } else {
            None
        };
        if let Some(d) = delta {
            v[0] += dx as f32 * d as f32;
            v[2] += dz as f32 * d as f32;
        }
        wall |= !permeable(n, k)
            || crate::agriculture::offset(q, [0, 1, 0])
                .and_then(|p| w.resident_block(p))
                .is_some_and(|b| !permeable(b, k));
    }
    let normalize = |v: [f32; 3]| {
        let len = (v.iter().map(|n| n * n).sum::<f32>()).sqrt();
        if len > 0.0 { v.map(|n| n / len) } else { v }
    };
    if b.data >= 8 && wall {
        v = normalize(v);
        v[1] -= 6.0;
    }
    normalize(v)
}
/// One scheduler for both liquids; the legacy WaterSimulation name remains source-compatible.
#[derive(Default)]
pub struct FluidSimulation {
    queue: BTreeMap<(u8, Cell), u64>,
    order: BTreeSet<(u64, u8, Cell)>,
    scans: BTreeMap<ChunkPos, usize>,
    fluid_chunks: BTreeSet<ChunkPos>,
    scan_cursor: Option<ChunkPos>,
    overflowed: bool,
    clock: u64,
    last_tick: Option<u64>,
    difficulty: u8,
    random: u64,
    nether: bool,
}
/// Existing hosts can retain their historical type name.
pub type WaterSimulation = FluidSimulation;
impl FluidSimulation {
    /// Fix dimension-specific lava delay (10 ticks) before restoring deadlines.
    pub fn set_nether(&mut self, enabled: bool) {
        self.nether = enabled;
    }
    /// Persist the random stream with relative deadlines, without advancing it while offline.
    pub fn random_state(&self) -> Option<u64> {
        (self.random != 0).then_some(self.random)
    }
    /// Restore a validated random stream before scheduling loaded sources.
    pub fn restore_random_state(&mut self, state: Option<u64>) {
        self.random = state.unwrap_or(0);
    }
    fn next_random(&mut self) -> u64 {
        if self.random == 0 {
            self.random = 0x9e3779b97f4a7c15;
        }
        self.random ^= self.random << 13;
        self.random ^= self.random >> 7;
        self.random ^= self.random << 17;
        self.random
    }
    fn schedule_kind(&mut self, k: u8, cell: Cell) {
        if k == 2 {
            if self.queue.contains_key(&(k, cell)) {
                return;
            }
            let wait = 30 + self.next_random() % 11;
            self.schedule(k, cell, self.clock.saturating_add(wait));
        } else {
            self.schedule(
                k,
                cell,
                self.clock
                    .saturating_add(if k == 1 && self.nether { 10 } else { delay(k) }),
            );
        }
    }

    /// Difficulty affects historical fire spread without changing fluid delays.
    pub fn set_difficulty(&mut self, level: u8) {
        self.difficulty = level.min(3);
    }
    fn schedule(&mut self, k: u8, cell: Cell, due: u64) {
        if let Some(old) = self.queue.get_mut(&(k, cell)) {
            if due < *old {
                self.order.remove(&(*old, k, cell));
                *old = due;
                self.order.insert((due, k, cell));
            }
        } else if self.queue.len() < QUEUE_CAPACITY {
            self.queue.insert((k, cell), due);
            self.order.insert((due, k, cell));
        } else {
            self.overflowed = true;
            if self.scans.len() < QUEUE_CAPACITY {
                self.scans
                    .entry(ChunkPos::from_block(cell.0, cell.2))
                    .or_insert(0);
            }
        }
    }
    /// Schedule affected neighborhoods with distinct five/thirty tick delays.
    pub fn changed(&mut self, cell: Cell, _tick: u64) {
        if self.fluid_chunks.len() < QUEUE_CAPACITY {
            self.fluid_chunks
                .insert(ChunkPos::from_block(cell.0, cell.2));
        }
        for q in neighbors(cell) {
            for k in 0..=2 {
                self.schedule_kind(k, q);
            }
        }
    }
    /// Recover fluids/fire and paused borders from the resident chunk index.
    pub fn loaded(&mut self, pos: ChunkPos, has_fluid: bool) {
        if has_fluid {
            self.fluid_chunks.insert(pos);
            self.scans.entry(pos).or_insert(0);
        }
        for d in SIDES {
            if let (Some(x), Some(z)) = (pos.x.checked_add(d.0), pos.z.checked_add(d.1)) {
                let q = ChunkPos { x, z };
                if self.fluid_chunks.contains(&q) {
                    self.scans.entry(q).or_insert(0);
                }
            }
        }
    }
    /// Overflow is reported once by the host, without an unbounded work queue.
    pub fn take_overflow(&mut self) -> bool {
        std::mem::take(&mut self.overflowed)
    }
    /// Explicit pending decisions.
    pub fn pending(&self) -> usize {
        self.queue.len()
    }
    /// Relative due times for the same world/simulation journal; no offline advancement.
    pub fn snapshot(&self, _tick: u64) -> Vec<(u8, Cell, u8)> {
        self.queue
            .iter()
            .map(|(&(k, p), &due)| (k, p, due.saturating_sub(self.clock).min(40) as u8))
            .collect()
    }
    /// Restore validated relative timers before resident chunks are loaded.
    pub fn restore(&mut self, entries: &[(u8, Cell, u8)], _tick: u64) {
        for &(k, p, left) in entries {
            if k <= 2 {
                self.schedule(k, p, self.clock.saturating_add(u64::from(left)));
            }
        }
    }
    /// Finite source scan and deadline-ordered processing: busy low coordinates cannot starve others.
    pub fn proposals(&mut self, w: &mut World, tick: u64) -> Vec<(Cell, Block, Block)> {
        if self.last_tick == Some(tick) {
            return Vec::new();
        }
        if self.last_tick.is_some() {
            self.clock = self.clock.saturating_add(1);
        }
        self.last_tick = Some(tick);
        self.fluid_chunks.retain(|p| w.contains(*p));
        self.scans.retain(|p, _| w.contains(*p));
        let mut scanned = 0;
        while scanned < SCAN_PER_TICK && self.queue.len() + 21 < QUEUE_CAPACITY {
            let next = self
                .scan_cursor
                .and_then(|p| {
                    self.scans
                        .range((std::ops::Bound::Excluded(p), std::ops::Bound::Unbounded))
                        .next()
                        .map(|(p, _)| *p)
                })
                .or_else(|| self.scans.keys().next().copied());
            let Some(pos) = next else {
                break;
            };
            self.scan_cursor = Some(pos);
            let from = self.scans[&pos];
            let cells = w.fluid_cells(pos, from, (SCAN_PER_TICK - scanned).min(16));
            if cells.is_empty() {
                self.scans.remove(&pos);
                scanned += 1;
                continue;
            }
            for (i, p, b) in cells {
                self.scans.insert(pos, i + 1);
                scanned += 1;
                if let Some(k) = kind(b) {
                    if k == 2 {
                        self.schedule_kind(k, c(p));
                    } else {
                        for q in neighbors(c(p)) {
                            self.schedule_kind(k, q);
                        }
                    }
                }
            }
        }
        let mut result = Vec::new();
        let mut cache = BTreeMap::new();
        for _ in 0..UPDATES_PER_TICK {
            if result.len() >= UPDATES_PER_TICK {
                break;
            }
            let Some(&(due, k, cell)) = self.order.first() else {
                break;
            };
            if due > self.clock {
                break;
            }
            self.order.pop_first();
            self.queue.remove(&(k, cell));
            let Some(old) = read(w, cell) else {
                continue;
            };
            if k == 2 {
                if old.id == 51 {
                    if neighbors(cell).into_iter().any(|q| read(w, q).is_none()) {
                        self.schedule(k, cell, self.clock.saturating_add(1));
                        continue;
                    }
                    self.schedule_kind(k, cell);
                    let seed = self.next_random();
                    result.extend(
                        crate::fire::proposals(
                            w,
                            p(cell),
                            old,
                            seed,
                            self.difficulty,
                            UPDATES_PER_TICK - result.len(),
                        )
                        .into_iter()
                        .map(|(p, old, next)| (c(p), old, next)),
                    );
                }
                continue;
            }
            if let Some(next) = desired(w, cell, k, &mut cache)
                && old != next
            {
                result.push((cell, old, next));
            }
            if k == 1 && is_lava(old) {
                self.schedule(k, cell, self.clock.saturating_add(30));
                // A deterministic random-tick sample, bounded to one ignition per update.
                let salt = self.next_random();
                if result.len() < UPDATES_PER_TICK && salt.is_multiple_of(3) && cell.1 < 126 {
                    let q = (cell.0, cell.1 + 1, cell.2);
                    if read(w,q).is_some_and(|b|b.id==0) && neighbors(q).into_iter().any(|n|read(w,n).is_some_and(|b|matches!(b.id,5|17|18|35|47|53|64|85|96|107|134..=136|158|161..=164|183..=187|193..=197))) {
                        result.push((q,Block::default(),Block{id:51,data:0}));
                    }
                }
            }
        }
        // A cell can be touched by two due decisions; the host commits only
        // the first proposal against its exact before-state.
        result
    }
    /// Standalone simulation; game hosts use proposals and their cancellable commit path.
    pub fn step(&mut self, w: &mut World, tick: u64) -> Vec<(Cell, Block)> {
        let mut out = Vec::new();
        for (cell, old, next) in self.proposals(w, tick) {
            if read(w, cell) == Some(old) && w.set_block(cell.0, cell.1, cell.2, next).is_ok() {
                self.changed(cell, tick);
                out.push((cell, next));
            }
        }
        out
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::{CACHE_ENTRY_BYTES, Chunk};
    fn world() -> World {
        let mut world = World::new(CACHE_ENTRY_BYTES * 9).unwrap();
        for x in -1..=1 {
            for z in -1..=1 {
                world.insert(Chunk::flat(ChunkPos { x, z }), &[]).unwrap();
            }
        }
        world
    }
    #[test]
    fn source_spreads_with_finite_levels_and_retracts_when_removed() {
        let mut world = world();
        let mut water = WaterSimulation::default();
        world.set_block(0, 4, 0, Block { id: 9, data: 0 }).unwrap();
        water.changed((0, 4, 0), 0);
        for tick in 0..1200 {
            assert!(water.step(&mut world, tick).len() <= UPDATES_PER_TICK);
        }
        assert_eq!(world.block(1, 4, 0).unwrap(), Block { id: 8, data: 1 });
        assert_eq!(world.block(7, 4, 0).unwrap(), Block { id: 8, data: 7 });
        assert_eq!(world.block(8, 4, 0).unwrap(), Block::default());
        world.set_block(0, 4, 0, Block::default()).unwrap();
        water.changed((0, 4, 0), 1200);
        for tick in 1200..5000 {
            water.step(&mut world, tick);
        }
        for x in -7..=7 {
            for z in -7..=7 {
                assert_eq!(world.block(x, 4, z).unwrap(), Block::default());
            }
        }
    }
    #[test]
    fn falling_water_respects_floor_lava_and_unloaded_chunks() {
        let mut world = world();
        let mut water = WaterSimulation::default();
        world.set_block(15, 8, 0, Block { id: 9, data: 0 }).unwrap();
        world
            .set_block(14, 4, 0, Block { id: 10, data: 0 })
            .unwrap();
        water.changed((15, 8, 0), 0);
        for tick in 0..1000 {
            water.step(&mut world, tick);
        }
        assert_eq!(world.block(15, 7, 0).unwrap(), Block { id: 8, data: 8 });
        assert_eq!(world.block(14, 4, 0).unwrap().id, 49);
        assert_eq!(world.block(15, 3, 0).unwrap().id, 2);
        assert!(water.pending() <= QUEUE_CAPACITY);
        for i in 0..20000 {
            water.changed((i, 4, i), 1000);
        }
        assert!(water.pending() <= QUEUE_CAPACITY);
        assert!(water.take_overflow());
        water.step(&mut world, 1001); // Scans fora do cache são descartados.
        assert!(water.scans.len() <= world.loaded());
    }
}

#[cfg(test)]
mod lava_tests {
    use super::*;
    use crate::{CACHE_ENTRY_BYTES, Chunk};
    fn world() -> World {
        let mut w = World::new(CACHE_ENTRY_BYTES * 9).unwrap();
        for x in -1..=1 {
            for z in -1..=1 {
                w.insert(Chunk::flat(ChunkPos { x, z }), &[]).unwrap();
            }
        }
        w
    }
    #[test]
    fn lava_waits_thirty_ticks_spreads_two_levels_and_retracts_without_creating_sources() {
        let mut w = world();
        let mut f = FluidSimulation::default();
        w.set_block(0, 4, 0, Block { id: 10, data: 0 }).unwrap();
        f.changed((0, 4, 0), 0);
        for t in 0..30 {
            f.step(&mut w, t);
        }
        assert_eq!(w.block(1, 4, 0).unwrap().id, 0);
        for t in 30..1000 {
            assert!(f.step(&mut w, t).len() <= UPDATES_PER_TICK);
        }
        for (x, data) in [(1, 2), (2, 4), (3, 6)] {
            assert_eq!(w.block(x, 4, 0).unwrap(), Block { id: 10, data });
        }
        assert_eq!(w.block(4, 4, 0).unwrap().id, 0);
        w.set_block(0, 4, 0, Block::default()).unwrap();
        f.changed((0, 4, 0), 1000);
        for t in 1000..4000 {
            f.step(&mut w, t);
        }
        for x in -3..=3 {
            for z in -3..=3 {
                assert!(!is_lava(w.block(x, 4, z).unwrap()));
            }
        }
    }
    #[test]
    fn water_lava_mixing_distinguishes_obsidian_cobblestone_and_downward_stone() {
        let mut w = world();
        let mut f = FluidSimulation::default();
        for (x, data) in [(0, 0), (8, 2)] {
            w.set_block(x, 4, 0, Block { id: 10, data }).unwrap();
            w.set_block(x, 4, 1, Block { id: 9, data: 0 }).unwrap();
            f.changed((x, 4, 0), 0);
        }
        w.set_block(0, 8, 8, Block { id: 10, data: 0 }).unwrap();
        w.set_block(0, 7, 8, Block { id: 9, data: 0 }).unwrap();
        f.changed((0, 8, 8), 0);
        for t in 0..200 {
            f.step(&mut w, t);
        }
        assert_eq!(w.block(0, 4, 0).unwrap().id, 49);
        assert_eq!(w.block(8, 4, 0).unwrap().id, 4);
        assert_eq!(w.block(0, 7, 8).unwrap().id, 1);
    }
    #[test]
    fn timers_resume_relative_to_world_steps_and_loaded_index_recovers_far_sources() {
        let mut w = world();
        w.set_block(15, 4, 15, Block { id: 10, data: 0 }).unwrap();
        let mut f = FluidSimulation::default();
        f.loaded(ChunkPos { x: 0, z: 0 }, true);
        for t in 0..10 {
            f.step(&mut w, t);
        }
        let snapshot = f.snapshot(10);
        assert!(snapshot.iter().any(|(k, _, _)| *k == 1));
        let mut resumed = FluidSimulation::default();
        resumed.restore(&snapshot, 0);
        for t in 50000..50005 {
            resumed.step(&mut w, t);
        }
        assert_eq!(w.block(14, 4, 15).unwrap().id, 0);
        for t in 50005..50100 {
            resumed.step(&mut w, t);
        }
        assert_eq!(w.block(14, 4, 15).unwrap().id, 10);
    }
    #[test]
    fn water_regenerates_between_two_sources_but_lava_does_not() {
        for id in [8, 10] {
            let mut w = world();
            let mut f = FluidSimulation::default();
            for x in [0, 2] {
                w.set_block(x, 4, 0, Block { id, data: 0 }).unwrap();
                f.changed((x, 4, 0), 0);
            }
            for t in 0..600 {
                f.step(&mut w, t);
            }
            assert_eq!(w.block(1, 4, 0).unwrap().data, if id == 8 { 0 } else { 2 });
        }
    }
}

#[cfg(test)]
mod parity_tests {
    use super::*;
    use crate::{CACHE_ENTRY_BYTES, Chunk};
    fn world() -> World {
        let mut w = World::new(CACHE_ENTRY_BYTES).unwrap();
        w.insert(Chunk::flat(ChunkPos { x: 0, z: 0 }), &[]).unwrap();
        w
    }
    #[test]
    fn fire_deadlines_cover_thirty_to_forty_without_neighbor_clock_acceleration() {
        let mut f = FluidSimulation::default();
        let mut delays = BTreeSet::new();
        for x in 0..200 {
            let p = (x, 4, 5);
            f.schedule_kind(2, p);
            let deadline = f.queue[&(2, p)];
            delays.insert(deadline);
            f.schedule_kind(2, p);
            assert_eq!(deadline, f.queue[&(2, p)]);
        }
        assert_eq!(delays, (30..=40).collect());
        let p = (5, 4, 5);
        let left = f.queue[&(2, p)];
        for _ in 0..100 {
            f.changed(p, 9_000_000);
            assert_eq!(left, f.queue[&(2, p)]);
        }
    }
    #[test]
    fn restored_fire_random_stream_and_relative_deadlines_match_uninterrupted_world() {
        let mut a = world();
        let mut b = world();
        for w in [&mut a, &mut b] {
            w.set_block(5, 3, 5, Block { id: 87, data: 0 }).unwrap();
            w.set_block(5, 4, 5, Block { id: 51, data: 0 }).unwrap();
        }
        let mut f = FluidSimulation::default();
        f.loaded(ChunkPos { x: 0, z: 0 }, true);
        for tick in 0..17 {
            f.step(&mut a, tick);
        }
        let mut r = FluidSimulation::default();
        r.restore(&f.snapshot(0), 0);
        r.restore_random_state(f.random_state());
        r.loaded(ChunkPos { x: 0, z: 0 }, true);
        // Restore's first pass establishes its local epoch without spending an offline tick.
        assert!(r.proposals(&mut b, 90000).is_empty());
        for t in 17..260 {
            assert_eq!(f.step(&mut a, t), r.step(&mut b, 90000 + t));
            assert_eq!(f.random_state(), r.random_state());
            assert_eq!(f.snapshot(0), r.snapshot(0));
        }
    }
    #[test]
    fn fire_at_unloaded_border_keeps_its_expired_deadline_without_rerolling() {
        let mut w = World::new(2 * CACHE_ENTRY_BYTES).unwrap();
        w.insert(Chunk::flat(ChunkPos { x: 0, z: 0 }), &[]).unwrap();
        w.set_block(15, 3, 5, Block { id: 87, data: 0 }).unwrap();
        w.set_block(15, 4, 5, Block { id: 51, data: 0 }).unwrap();
        let mut f = FluidSimulation::default();
        f.loaded(ChunkPos { x: 0, z: 0 }, true);
        f.step(&mut w, 0);
        let rng = f.random_state();
        for t in 1..80 {
            assert!(f.step(&mut w, t).is_empty());
        }
        assert_eq!(f.random_state(), rng);
        assert!(
            f.snapshot(0)
                .iter()
                .any(|(k, p, left)| *k == 2 && *p == (15, 4, 5) && *left == 1)
        );
        w.insert(Chunk::flat(ChunkPos { x: 1, z: 0 }), &[]).unwrap();
        f.step(&mut w, 80);
        assert_ne!(f.random_state(), rng);
        assert!(
            f.snapshot(0)
                .iter()
                .any(|(k, p, left)| *k == 2 && *p == (15, 4, 5) && (30..=40).contains(left))
        );
    }
    #[test]
    fn currents_follow_decay_falling_walls_and_never_pull_through_solid_blocks() {
        let mut w = world();
        w.set_block(5, 4, 5, Block { id: 8, data: 1 }).unwrap();
        w.set_block(4, 4, 5, Block { id: 9, data: 0 }).unwrap();
        w.set_block(6, 4, 5, Block { id: 8, data: 2 }).unwrap();
        let v = flow_vector(&w, [5, 4, 5]);
        assert_eq!(v, [1.0, 0.0, 0.0]);
        w.set_block(5, 4, 5, Block { id: 8, data: 8 }).unwrap();
        w.set_block(5, 4, 4, Block { id: 1, data: 0 }).unwrap();
        let v = flow_vector(&w, [5, 4, 5]);
        assert!(v[1] < -0.9);
        assert!((v.iter().map(|x| x * x).sum::<f32>() - 1.0).abs() < 0.0001);
        assert_eq!(flow_vector(&w, [20, 4, 5]), [0.0; 3]);
        assert_eq!(w.loaded(), 1);
    }
}
