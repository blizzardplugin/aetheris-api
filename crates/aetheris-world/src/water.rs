//! Água básica com níveis legados, trabalho finito por tick e rescan em vez de filas ilimitadas.
use super::{Block, ChunkPos, World, blocks};
use std::collections::{BTreeMap, BTreeSet};
/// Coordenada global de uma atualização de água.
pub type Cell = (i32, u8, i32);
/// Limite de células explicitamente agendadas; scans são limitados ao cache residente.
pub const QUEUE_CAPACITY: usize = 8192;
/// Mutações máximas por tick, separadas da cota de ações dos jogadores.
pub const UPDATES_PER_TICK: usize = 16;
const SCAN_PER_TICK: usize = 1024;
const DELAY: u64 = 5;
/// Somente água 8/9; lava não recebe semântica de água por acidente.
pub fn is_water(block: Block) -> bool {
    matches!(block.id, 8 | 9)
}
fn permeable(block: Block) -> bool {
    is_water(block)
        || blocks::replaceable(block.id)
        || matches!(block.id, 59 | 83 | 104 | 105 | 115 | 127 | 141 | 142 | 244)
}
fn neighbors((x, y, z): Cell) -> Vec<Cell> {
    let mut values = vec![(x, y, z)];
    if y > 0 {
        values.push((x, y - 1, z));
    }
    if y < 127 {
        values.push((x, y + 1, z));
    }
    for (dx, dz) in [(-1, 0), (1, 0), (0, -1), (0, 1)] {
        if let (Some(x), Some(z)) = (x.checked_add(dx), z.checked_add(dz)) {
            values.push((x, y, z));
        }
    }
    values
}
fn desired(world: &mut World, (x, y, z): Cell) -> Option<Block> {
    let current = world.block(x, y, z).ok()?;
    if !permeable(current) || (is_water(current) && current.data == 0) {
        return None;
    }
    if y < 127 && is_water(world.block(x, y + 1, z).ok()?) {
        return Some(Block { id: 8, data: 8 });
    }
    let mut level = 8;
    for (dx, dz) in [(-1, 0), (1, 0), (0, -1), (0, 1)] {
        let (nx, nz) = (x.checked_add(dx)?, z.checked_add(dz)?);
        let neighbor = world.block(nx, y, nz).ok()?;
        if !is_water(neighbor) {
            continue;
        }
        // Colunas que podem cair não irrigam o andar lateral antes da queda.
        let supported = y == 0 || !permeable(world.block(nx, y - 1, nz).ok()?);
        if supported {
            let candidate = if neighbor.data >= 8 {
                1
            } else {
                neighbor.data + 1
            };
            level = level.min(candidate);
        }
    }
    if level < 8 {
        Some(Block { id: 8, data: level })
    } else if is_water(current) {
        Some(Block::default())
    } else {
        None
    }
}
/// Simulação autoritativa básica: fontes explícitas, queda, espalhamento e retração.
#[derive(Default)]
pub struct WaterSimulation {
    queue: BTreeMap<Cell, u64>,
    scans: BTreeMap<ChunkPos, usize>,
    water_chunks: BTreeSet<ChunkPos>,
    overflowed: bool,
}
impl WaterSimulation {
    /// Agenda a vizinhança após uma mutação; overflow é recuperado por scan incremental.
    pub fn changed(&mut self, cell: Cell, tick: u64) {
        self.water_chunks
            .insert(ChunkPos::from_block(cell.0, cell.2));
        for cell in neighbors(cell) {
            if let Some(due) = self.queue.get_mut(&cell) {
                *due = (*due).min(tick + DELAY);
            } else if self.queue.len() < QUEUE_CAPACITY {
                self.queue.insert(cell, tick + DELAY);
            } else {
                self.overflowed = true;
                self.scans.insert(ChunkPos::from_block(cell.0, cell.2), 0);
            }
        }
    }
    /// Reativa fluxos persistidos e fronteiras de chunks que acabaram de ficar disponíveis.
    pub fn loaded(&mut self, pos: ChunkPos, has_water: bool) {
        if has_water {
            self.water_chunks.insert(pos);
            self.scans.insert(pos, 0);
        }
        for (dx, dz) in [(-1, 0), (1, 0), (0, -1), (0, 1)] {
            if let (Some(x), Some(z)) = (pos.x.checked_add(dx), pos.z.checked_add(dz)) {
                let neighbor = ChunkPos { x, z };
                if self.water_chunks.contains(&neighbor) {
                    self.scans.insert(neighbor, 0);
                }
            }
        }
    }
    /// Drena e limpa indicação de pressão; o caller publica diagnóstico sem inundar logs.
    pub fn take_overflow(&mut self) -> bool {
        std::mem::take(&mut self.overflowed)
    }
    /// Quantidade de entradas explicitamente agendadas.
    pub fn pending(&self) -> usize {
        self.queue.len()
    }
    /// Trabalho limitado; chunks ausentes nunca são criados pela propagação.
    pub fn proposals(&mut self, world: &mut World, tick: u64) -> Vec<(Cell, Block, Block)> {
        self.water_chunks.retain(|pos| world.contains(*pos));
        self.scans.retain(|pos, _| world.contains(*pos));
        for _ in 0..SCAN_PER_TICK {
            if self.queue.len() + 7 > QUEUE_CAPACITY {
                break;
            }
            let Some((&pos, &cursor)) = self.scans.first_key_value() else {
                break;
            };
            let x = i64::from(pos.x) * 16 + (cursor >> 11) as i64;
            let z = i64::from(pos.z) * 16 + ((cursor >> 7) & 15) as i64;
            let y = (cursor & 127) as u8;
            if cursor + 1 == 32768 {
                self.scans.remove(&pos);
            } else {
                self.scans.insert(pos, cursor + 1);
            }
            if let (Ok(x), Ok(z)) = (i32::try_from(x), i32::try_from(z))
                && world.block(x, y, z).is_ok_and(is_water)
            {
                self.changed((x, y, z), tick);
            }
        }
        let cells: Vec<_> = self
            .queue
            .iter()
            .filter(|(_, due)| **due <= tick)
            .take(UPDATES_PER_TICK)
            .map(|(cell, _)| *cell)
            .collect();
        let mut changed = Vec::with_capacity(cells.len());
        for cell in cells {
            self.queue.remove(&cell);
            if let Some(next) = desired(world, cell)
                && let Ok(old) = world.block(cell.0, cell.1, cell.2)
                && old != next
            {
                changed.push((cell, old, next));
            }
        }
        changed
    }
    /// Aplica propagação sem callbacks. Hosts com drops/eventos usam proposals e confirmam changed.
    pub fn step(&mut self, world: &mut World, tick: u64) -> Vec<(Cell, Block)> {
        let mut result = Vec::new();
        for (cell, _, next) in self.proposals(world, tick) {
            if world.set_block(cell.0, cell.1, cell.2, next).is_ok() {
                self.changed(cell, tick);
                result.push((cell, next));
            }
        }
        result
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
        assert_eq!(world.block(14, 4, 0).unwrap().id, 10);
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
