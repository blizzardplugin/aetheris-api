//! Historical fire encouragement and burnability; no inventory or entity mutation here.
use crate::{Block, World, agriculture::offset, blocks};
const SIDES: [[i32; 3]; 6] = [
    [1, 0, 0],
    [-1, 0, 0],
    [0, -1, 0],
    [0, 1, 0],
    [0, 0, 1],
    [0, 0, -1],
];
/// Encouragement to spread / probability of burning when sampled nearby.
pub fn flammability(id: u8) -> (u16, u16) {
    match id {
        5 | 53 | 64 | 85 | 96 | 107 | 157 | 134..=136 | 158 | 163 | 164 | 183..=187 | 193..=197 => {
            (5, 20)
        }
        17 | 162 | 173 => (5, 5),
        18 | 35 | 161 => (30, 60),
        47 => (30, 20),
        46 => (15, 100),
        31 | 32 | 37..=40 | 106 => (60, 100),
        170 | 171 => (60, 20),
        _ => (0, 0),
    }
}
fn roll(seed: &mut u64, bound: u64) -> u64 {
    *seed ^= *seed << 13;
    *seed ^= *seed >> 7;
    *seed ^= *seed << 17;
    *seed % bound
}
/// Bounded local decisions. A host authorizes each exact before-state and owns TNT priming.
pub(crate) fn proposals(
    w: &World,
    p: [i32; 3],
    old: Block,
    tick: u64,
    difficulty: u8,
    limit: usize,
) -> Vec<([i32; 3], Block, Block)> {
    let mut out = Vec::new();
    if old.id != 51 || limit == 0 {
        return out;
    }
    let below = offset(p, [0, -1, 0]).and_then(|q| w.resident_block(q));
    let eternal = below.is_some_and(|b| b.id == 87);
    let neighbors: Vec<_> = SIDES
        .into_iter()
        .filter_map(|d| offset(p, d))
        .filter_map(|q| w.resident_block(q).map(|b| (q, b)))
        .collect();
    if neighbors.len() != 6 && p[1] > 0 && p[1] < 127 {
        return out;
    }
    let burnable = neighbors.iter().any(|(_, b)| flammability(b.id).0 > 0);
    let supported = below.is_some_and(|b| blocks::collides(b, [0.0, 0.99, 0.0], [1.0, 1.0, 1.0]));
    let rain = std::iter::once(p)
        .chain(
            neighbors
                .iter()
                .filter(|(q, _)| q[1] == p[1])
                .map(|(q, _)| *q),
        )
        .any(|q| w.rain_reaches(q));
    let mut seed =
        (tick ^ (p[0] as u64).rotate_left(17) ^ (p[2] as u64).rotate_left(33) ^ p[1] as u64)
            .wrapping_add(0x9e3779b97f4a7c15);
    if !eternal
        && (rain
            || (!burnable && (!supported || old.data > 3))
            || (old.data == 15
                && below.is_none_or(|b| flammability(b.id).1 == 0)
                && roll(&mut seed, 5) == 0))
    {
        out.push((p, old, Block::default()));
        return out;
    }
    let age = old.data.saturating_add(roll(&mut seed, 4) as u8).min(15);
    if age != old.data {
        out.push((p, old, Block { id: 51, data: age }));
    }
    let rotate = roll(&mut seed, 6) as usize;
    for i in 0..neighbors.len() {
        if out.len() >= limit {
            return out;
        }
        let (q, b) = neighbors[(i + rotate) % neighbors.len()];
        let (_, burn) = flammability(b.id);
        let bound = if q[1] != p[1] { 251 } else { 301 };
        if burn > 0 && roll(&mut seed, bound) < u64::from(burn) {
            let next = if !w.rain_reaches(q) && roll(&mut seed, u64::from(old.data) + 10) < 5 {
                Block {
                    id: 51,
                    data: old
                        .data
                        .saturating_add(roll(&mut seed, 5) as u8 / 4)
                        .min(15),
                }
            } else {
                Block::default()
            };
            out.push((q, b, next));
        }
    }
    // The historical 3x6x3 neighborhood, with distance weighting above the source.
    for dy in -1..=4 {
        for dx in -1..=1 {
            for dz in -1..=1 {
                if out.len() >= limit {
                    return out;
                }
                let Some(q) = offset(p, [dx, dy, dz]) else {
                    continue;
                };
                let Some(b) = w.resident_block(q).filter(|b| b.id == 0) else {
                    continue;
                };
                if w.rain_reaches(q) {
                    continue;
                }
                let encourage = SIDES
                    .into_iter()
                    .filter_map(|d| offset(q, d))
                    .filter_map(|n| w.resident_block(n))
                    .map(|b| flammability(b.id).0)
                    .max()
                    .unwrap_or(0);
                if encourage == 0 {
                    continue;
                }
                let bound = 101 + if dy > 1 { (dy - 1) * 100 } else { 0 };
                if roll(&mut seed, bound as u64)
                    <= u64::from(encourage + 40 + u16::from(difficulty.min(3)) * 7)
                {
                    out.push((
                        q,
                        b,
                        Block {
                            id: 51,
                            data: old
                                .data
                                .saturating_add(roll(&mut seed, 6) as u8 / 4)
                                .min(15),
                        },
                    ));
                }
            }
        }
    }
    out
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::{CACHE_ENTRY_BYTES, Chunk, ChunkPos};
    #[test]
    fn netherrack_is_eternal_rain_extinguishes_and_real_wood_can_burn_without_drops() {
        let mut w = World::new(CACHE_ENTRY_BYTES).unwrap();
        w.insert(Chunk::flat(ChunkPos { x: 0, z: 0 }), &[]).unwrap();
        let p = [5, 4, 5];
        let fire = Block { id: 51, data: 15 };
        w.set_block(5, 3, 5, Block { id: 87, data: 0 }).unwrap();
        w.set_raining(true);
        for tick in 0..100 {
            assert!(
                !proposals(&w, p, fire, tick, 2, 16)
                    .iter()
                    .any(|(q, _, b)| *q == p && b.id == 0)
            );
        }
        w.set_block(5, 3, 5, Block { id: 1, data: 0 }).unwrap();
        assert_eq!(proposals(&w, p, fire, 1, 2, 16)[0].2.id, 0);
        w.set_raining(false);
        w.set_block(6, 4, 5, Block { id: 5, data: 0 }).unwrap();
        assert!((0..1000).any(|tick| {
            proposals(&w, p, Block { id: 51, data: 0 }, tick, 2, 16)
                .iter()
                .any(|(q, b, _)| *q == [6, 4, 5] && b.id == 5)
        }));
    }
}
