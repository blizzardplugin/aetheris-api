//! Historical Nether portal geometry. Queries never generate terrain or treat missing chunks as air.
use crate::{BLOCKS, Block, Chunk, World};
/// Rectangular interior, 2..21 wide and 3..21 high; optional corners need not be obsidian.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Frame {
    /// Lower left interior cell.
    pub base: [i32; 3],
    /// Zero spans X, one spans Z (PocketMine metadata convention).
    pub axis: u8,
    /// Interior dimensions, excluding the obsidian frame.
    pub size: [u8; 2],
}
impl Frame {
    /// Cell relative to the interior origin, including the surrounding frame.
    pub fn cell(self, x: i32, y: i32) -> [i32; 3] {
        [
            self.base[0] + if self.axis == 0 { x } else { 0 },
            self.base[1] + y,
            self.base[2] + if self.axis == 1 { x } else { 0 },
        ]
    }
    /// All interior cells, in deterministic order.
    pub fn interior(self) -> impl Iterator<Item = [i32; 3]> {
        (0..i32::from(self.size[0]))
            .flat_map(move |x| (0..i32::from(self.size[1])).map(move |y| self.cell(x, y)))
    }
    /// Every required side; absent corners are accepted by vanilla.
    pub fn border(self) -> Vec<[i32; 3]> {
        let [w, h] = self.size.map(i32::from);
        (0..w)
            .flat_map(|x| [self.cell(x, -1), self.cell(x, h)])
            .chain((0..h).flat_map(|y| [self.cell(-1, y), self.cell(w, y)]))
            .collect()
    }
    /// The two exit directions perpendicular to the plane.
    pub fn normal(self) -> [i32; 3] {
        if self.axis == 0 { [0, 0, 1] } else { [1, 0, 0] }
    }
}
fn vacant(b: Block) -> bool {
    matches!(b.id, 0 | 51 | 90)
}
/// Find a complete frame around an interior cell. A missing border postpones the decision.
/// `Ok(None)` is an invalid frame; `Err(())` means terrain must become resident first.
#[allow(clippy::result_unit_err)]
pub fn find(world: &World, at: [i32; 3], axis: u8) -> Result<Option<Frame>, ()> {
    if axis > 1 || !(1..127).contains(&at[1]) {
        return Ok(None);
    }
    let read = |p| world.resident_block(p).ok_or(());
    if !vacant(read(at)?) {
        return Ok(None);
    }
    let mut f = Frame {
        base: at,
        axis,
        size: [0, 0],
    };
    for _ in 0..21 {
        let b = read(f.cell(0, -1))?;
        if !vacant(b) {
            break;
        }
        f.base[1] -= 1;
        if f.base[1] < 1 {
            return Ok(None);
        }
    }
    if read(f.cell(0, -1))?.id != 49 {
        return Ok(None);
    }
    for _ in 0..21 {
        if !vacant(read(f.cell(-1, 0))?) {
            break;
        }
        f.base = f.cell(-1, 0);
    }
    if read(f.cell(-1, 0))?.id != 49 {
        return Ok(None);
    }
    for x in 0..=21 {
        if read(f.cell(x, 0))?.id == 49 {
            break;
        }
        if !vacant(read(f.cell(x, 0))?) || read(f.cell(x, -1))?.id != 49 {
            return Ok(None);
        }
        f.size[0] += 1;
    }
    if !(2..=21).contains(&f.size[0]) {
        return Ok(None);
    }
    let w = i32::from(f.size[0]);
    for y in 0..=21 {
        if (0..w)
            .map(|x| read(f.cell(x, y)))
            .collect::<Result<Vec<_>, _>>()?
            .iter()
            .all(|b| b.id == 49)
        {
            break;
        }
        if read(f.cell(-1, y))?.id != 49 || read(f.cell(w, y))?.id != 49 {
            return Ok(None);
        }
        for x in 0..w {
            if !vacant(read(f.cell(x, y))?) {
                return Ok(None);
            }
        }
        f.size[1] += 1;
    }
    if !(3..=21).contains(&f.size[1]) {
        return Ok(None);
    }
    for p in f.border() {
        if read(p)?.id != 49 {
            return Ok(None);
        }
    }
    Ok(Some(f))
}
/// Old PocketMine saves encode both portal axes with metadata zero; derive geometry from the frame.
#[allow(clippy::result_unit_err)]
pub fn enclosing(world: &World, at: [i32; 3]) -> Result<Option<Frame>, ()> {
    let mut missing = false;
    for axis in 0..=1 {
        if world.resident_block(at).is_some_and(|b| b.id == 90) {
            let d = if axis == 0 { [1, 0, 0] } else { [0, 0, 1] };
            let neighbors =
                [1, -1].map(|n| world.resident_block([at[0] + d[0] * n, at[1], at[2] + d[2] * n]));
            if !neighbors.iter().any(|b| b.is_some_and(|b| b.id == 90)) {
                missing |= neighbors.iter().any(Option::is_none);
                continue;
            }
        }
        match find(world, at, axis) {
            Ok(Some(f)) => return Ok(Some(f)),
            Err(()) => missing = true,
            _ => {}
        }
    }
    if missing { Err(()) } else { Ok(None) }
}
pub(super) fn mark(bits: &mut [u64; 512], i: usize, id: u8) {
    if matches!(id, 90 | 51) {
        bits[i / 64] |= 1u64 << (i % 64);
    } else {
        bits[i / 64] &= !(1u64 << (i % 64));
    }
}
pub(super) fn index_chunk(c: &Chunk) -> Box<[u64; 512]> {
    let mut bits = Box::new([0; 512]);
    for (i, &id) in c.bytes[..BLOCKS].iter().enumerate() {
        mark(&mut bits, i, id);
    }
    bits
}
impl World {
    /// Bounded indexed enumeration of portal/fire cells. Cursor survives ticks; eviction is harmless.
    pub fn portal_candidates(&mut self, limit: usize) -> Vec<[i32; 3]> {
        let mut out = Vec::new();
        for (&pos, c) in &self.chunks {
            if c.portal_count == 0 {
                continue;
            }
            for (word, &bits) in c.portals.iter().enumerate() {
                let mut bits = bits;
                while bits != 0 {
                    let bit = bits.trailing_zeros() as usize;
                    bits &= bits - 1;
                    let i = word * 64 + bit;
                    if self.portal_cursor.is_some_and(|old| (pos, i) <= old) {
                        continue;
                    }
                    self.portal_cursor = Some((pos, i));
                    out.push([
                        pos.x * 16 + (i >> 11) as i32,
                        (i & 127) as i32,
                        pos.z * 16 + ((i >> 7) & 15) as i32,
                    ]);
                    if out.len() == limit {
                        return out;
                    }
                }
            }
        }
        self.portal_cursor = None;
        out
    }
    /// Indexed portal cells in resident chunks within a vanilla search radius, nearest first.
    pub fn nearby_portals(&self, at: [f32; 3], radius: i32) -> Vec<[i32; 3]> {
        let radius = radius.clamp(0, 128);
        let mut result = Vec::new();
        for (&pos, c) in &self.chunks {
            if c.portal_count == 0 {
                continue;
            }
            if (pos.x * 16 - at[0] as i32).abs() > radius + 16
                || (pos.z * 16 - at[2] as i32).abs() > radius + 16
            {
                continue;
            }
            for (word, &value) in c.portals.iter().enumerate() {
                let mut bits = value;
                while bits != 0 {
                    let bit = bits.trailing_zeros() as usize;
                    bits &= bits - 1;
                    let i = word * 64 + bit;
                    let p = [
                        pos.x * 16 + (i >> 11) as i32,
                        (i & 127) as i32,
                        pos.z * 16 + ((i >> 7) & 15) as i32,
                    ];
                    if (p[0] as f32 - at[0]).abs() <= radius as f32
                        && (p[2] as f32 - at[2]).abs() <= radius as f32
                        && self.resident_block(p).is_some_and(|b| b.id == 90)
                    {
                        result.push(p);
                    }
                }
            }
        }
        result.sort_by(|a, b| {
            let d = |p: &[i32; 3]| {
                p.iter()
                    .zip(at)
                    .map(|(v, t)| (*v as f64 - f64::from(t)).powi(2))
                    .sum::<f64>()
            };
            d(a).total_cmp(&d(b)).then_with(|| a.cmp(b))
        });
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{ChunkPos, water::WaterSimulation};
    fn world(nether: bool) -> World {
        let mut w = World::new(16 * 1024 * 1024).unwrap();
        w.set_nether(nether);
        for x in -1..=2 {
            for z in -1..=2 {
                w.insert(Chunk::flat(ChunkPos { x, z }), &[]).unwrap();
            }
        }
        w
    }
    fn put(w: &mut World, p: [i32; 3], id: u8) {
        w.set_block(p[0], p[1] as u8, p[2], Block { id, data: 0 })
            .unwrap();
    }
    #[test]
    fn frame_axes_negative_seam_optional_corners_and_largest_interior() {
        for axis in 0..2 {
            for size in [[2, 3], [21, 21]] {
                let mut w = world(false);
                let f = Frame {
                    base: [-1, 4, -1],
                    axis,
                    size,
                };
                for p in f.border() {
                    put(&mut w, p, 49);
                }
                assert_eq!(find(&w, f.cell(1, 1), axis), Ok(Some(f)));
                for p in f.interior() {
                    put(&mut w, p, 90);
                }
                assert_eq!(find(&w, f.cell(1, 1), axis), Ok(Some(f)));
                put(&mut w, f.cell(-1, 1), 0);
                assert_eq!(find(&w, f.base, axis), Ok(None));
            }
        }
    }
    #[test]
    fn invalid_sizes_and_missing_chunks_are_not_complete_frames() {
        for size in [[1, 3], [2, 2], [22, 3], [2, 22]] {
            let mut w = world(false);
            let f = Frame {
                base: [5, 4, 5],
                axis: 0,
                size,
            };
            for p in f.border() {
                put(&mut w, p, 49);
            }
            assert_eq!(find(&w, f.base, 0), Ok(None));
        }
        let mut w = World::new(1024 * 1024).unwrap();
        w.insert(Chunk::flat(ChunkPos { x: 0, z: 0 }), &[]).unwrap();
        put(&mut w, [0, 3, 0], 49);
        assert_eq!(find(&w, [0, 4, 0], 0), Err(()));
    }
    #[test]
    fn nether_has_no_solar_nibbles_after_load_or_column_mutation() {
        let mut w = world(true);
        assert_eq!(w.light_at([4, 50, 4]).unwrap()[0], 0);
        assert!(!w.agriculture_sky([4, 50, 4]));
        put(&mut w, [4, 20, 4], 1);
        put(&mut w, [4, 20, 4], 0);
        assert_eq!(w.light_at([4, 50, 4]).unwrap()[0], 0);
        for _ in 0..30 {
            w.step_lighting(4096);
        }
        assert_eq!(w.light_at([4, 50, 4]).unwrap()[0], 0);
        w.set_raining(true);
        assert_eq!(
            w.precipitation_at([4, 50, 4]),
            Some(crate::climate::Precipitation::None)
        );
    }
    #[test]
    fn nether_lava_updates_at_ten_ticks_and_reaches_seven_levels() {
        let mut w = world(true);
        put(&mut w, [8, 4, 8], 10);
        let mut fluids = WaterSimulation::default();
        fluids.set_nether(true);
        fluids.changed((8, 4, 8), 0);
        for tick in 0..10 {
            assert!(fluids.proposals(&mut w, tick).is_empty());
        }
        for tick in 10..600 {
            for ((x, y, z), _, b) in fluids.proposals(&mut w, tick) {
                w.set_block(x, y, z, b).unwrap();
                fluids.changed((x, y, z), tick);
            }
        }
        assert_eq!(
            w.resident_block([15, 4, 8]),
            Some(Block { id: 10, data: 7 })
        );
        assert_eq!(w.resident_block([16, 4, 8]), Some(Block::default()));
    }
}
