//! Bounded fortress grammar; a complete plan is replayed and clipped per chunk.
//! Shapes and placement are Aetheris implementations, not a certified MCPE seed oracle.
use super::noise::Random;
use super::{Chest, Features, Loot, put};
use crate::{Block, Chunk, ChunkPos};
use std::collections::VecDeque;

pub(super) const REACH: i64 = 144;
const MAX_PIECES: usize = 128;
/// Historical families represented by the fortress planner.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PieceKind {
    /// Long open bridge.
    Bridge,
    /// Large bridge junction.
    Crossing,
    /// Small bridge junction.
    SmallCrossing,
    /// Rising bridge.
    Stairs,
    /// Blaze platform.
    Throne,
    /// Transition into roofed corridors, with a lava well.
    Entrance,
    /// Roofed straight passage.
    Corridor,
    /// Roofed junction.
    CastleCrossing,
    /// Left turn, optionally containing a loot chest.
    Left,
    /// Right turn, optionally containing a loot chest.
    Right,
    /// Rising roofed passage.
    CastleStairs,
    /// Open balcony junction.
    Balcony,
    /// Nether wart garden.
    Garden,
    /// Terminal wall and bridge cap.
    End,
}
impl PieceKind {
    fn size(self) -> [i64; 3] {
        match self {
            Self::Bridge => [5, 10, 19],
            Self::Crossing => [19, 10, 19],
            Self::SmallCrossing => [7, 9, 7],
            Self::Stairs => [7, 14, 9],
            Self::Throne => [7, 9, 9],
            Self::Entrance | Self::Garden => [13, 14, 13],
            Self::Balcony => [9, 7, 9],
            Self::CastleStairs => [5, 14, 9],
            Self::End => [5, 10, 5],
            _ => [5, 7, 5],
        }
    }
    fn castle(self) -> bool {
        matches!(
            self,
            Self::Entrance
                | Self::Corridor
                | Self::CastleCrossing
                | Self::Left
                | Self::Right
                | Self::CastleStairs
                | Self::Balcony
                | Self::Garden
        )
    }
    fn rising(self) -> bool {
        matches!(self, Self::Stairs | Self::CastleStairs)
    }
}
/// An oriented, non-overlapping piece. Coordinates are global block coordinates.
#[derive(Clone, Debug)]
pub struct Piece {
    /// Piece family.
    pub kind: PieceKind,
    /// Entrance floor center.
    pub origin: [i64; 3],
    /// Rotation in quarter turns, zero faces positive Z.
    pub rotation: u8,
    /// Connected sides: entrance, exit, left, right.
    pub doors: [bool; 4],
    chest: bool,
    salt: u64,
}
impl Piece {
    fn point(&self, u: i64, y: i64, v: i64) -> [i64; 3] {
        let [x, z] = match self.rotation {
            0 => [u, v],
            1 => [v, -u],
            2 => [-u, -v],
            _ => [-v, u],
        };
        [self.origin[0] + x, self.origin[1] + y, self.origin[2] + z]
    }
    /// Inclusive bounding box; support pillars below the box do not claim passages.
    pub fn bounds(&self) -> [[i64; 3]; 2] {
        let [w, h, l] = self.kind.size();
        let a = self.point(-w / 2, 0, 0);
        let b = self.point(w / 2, h - 1, l - 1);
        [
            std::array::from_fn(|i| a[i].min(b[i])),
            std::array::from_fn(|i| a[i].max(b[i])),
        ]
    }
    pub(super) fn port(&self, side: usize) -> ([i64; 3], u8) {
        let [w, _, l] = self.kind.size();
        match side {
            1 => (
                self.point(0, if self.kind.rising() { 4 } else { 0 }, l),
                self.rotation,
            ),
            2 => (self.point(-w / 2 - 1, 0, l / 2), (self.rotation + 3) % 4),
            3 => (self.point(w / 2 + 1, 0, l / 2), (self.rotation + 1) % 4),
            _ => (self.point(0, 0, -1), (self.rotation + 2) % 4),
        }
    }
    fn exit_sides(&self) -> &'static [usize] {
        match self.kind {
            PieceKind::Crossing | PieceKind::SmallCrossing | PieceKind::CastleCrossing => {
                &[1, 2, 3]
            }
            PieceKind::Left => &[2],
            PieceKind::Right => &[3],
            PieceKind::Balcony => &[2, 3],
            PieceKind::End | PieceKind::Throne => &[],
            _ => &[1],
        }
    }
    fn floor(&self, v: i64) -> i64 {
        if self.kind.rising() {
            (v / 2).min(4)
        } else {
            0
        }
    }
    /// Initial chest position, when this corridor rolled a chest.
    pub fn chest_position(&self) -> Option<[i64; 3]> {
        self.chest
            .then(|| self.point(if self.kind == PieceKind::Left { 1 } else { -1 }, 1, 2))
    }
    /// Blaze spawner position of a throne piece.
    pub fn spawner_position(&self) -> Option<[i64; 3]> {
        (self.kind == PieceKind::Throne).then(|| self.point(0, 3, 6))
    }
    fn render(&self, chunk: &mut Chunk, features: &mut Features) {
        let pos = chunk.position();
        let bx = i64::from(pos.x) * 16;
        let bz = i64::from(pos.z) * 16;
        let [w, h, l] = self.kind.size();
        let [min, max] = self.bounds();
        if max[0] < bx || min[0] > bx + 15 || max[2] < bz || min[2] > bz + 15 {
            return;
        }
        let chest = self.chest_position();
        let spawner = self.spawner_position();
        for u in -w / 2..=w / 2 {
            for v in 0..l {
                let p = self.point(u, 0, v);
                if p[0] < bx || p[0] > bx + 15 || p[2] < bz || p[2] > bz + 15 {
                    continue;
                }
                let x = (p[0] - bx) as u8;
                let z = (p[2] - bz) as u8;
                let floor = self.floor(v);
                let side_edge = u.abs() == w / 2;
                let end_edge = v == 0 || v == l - 1;
                let door = (v == 0 && u.abs() <= 1 && self.doors[0])
                    || (v == l - 1 && u.abs() <= 1 && self.doors[1])
                    || (u == -w / 2 && (v - l / 2).abs() <= 1 && self.doors[2])
                    || (u == w / 2 && (v - l / 2).abs() <= 1 && self.doors[3]);
                // Brick supports descend through air/lava to the first solid foundation.
                let pillar = (u.abs() <= 1 && (v == 0 || v == l - 1)) || (side_edge && v % 6 == 0);
                if pillar {
                    for y in (6..self.origin[1]).rev() {
                        let b = chunk.block(x, y as u8, z).unwrap();
                        if !matches!(b.id, 0 | 10 | 11 | 39 | 40 | 51) {
                            break;
                        }
                        put(chunk, x, y as u8, z, Block { id: 112, data: 0 });
                    }
                }
                for y in -1..h {
                    let mut id = 0;
                    let mut data = 0;
                    if y <= floor {
                        id = 112;
                        if y == floor && self.kind.rising() && u.abs() <= 1 {
                            id = 114;
                            data = [2, 0, 3, 1][self.rotation as usize];
                        }
                    } else if self.kind == PieceKind::End {
                        if y <= floor + 4 {
                            id = 112;
                        }
                    } else if self.kind.castle() && self.kind != PieceKind::Balcony {
                        if y == floor + 5 || ((side_edge || end_edge) && !door && y <= floor + 4) {
                            id = if y == floor + 3 && side_edge && v % 3 == 1 {
                                113
                            } else {
                                112
                            };
                        }
                    } else if (side_edge || end_edge) && !door && y <= floor + 2 {
                        id = 113;
                    }
                    if self.kind == PieceKind::Throne
                        && (4..=7).contains(&v)
                        && u.abs() <= 2
                        && y <= 2
                    {
                        id = 112;
                    }
                    if self.kind == PieceKind::Garden
                        && (4..=10).contains(&v)
                        && (3..=5).contains(&u.abs())
                    {
                        if y == 0 {
                            id = 88;
                        }
                        if y == 1 {
                            id = 115;
                        }
                    }
                    // Enclosed lava well, with an unobstructed ring around it.
                    if self.kind == PieceKind::Entrance && u.abs() <= 1 && (5..=7).contains(&v) {
                        if y == 0 {
                            id = if u == 0 && v == 6 { 11 } else { 112 };
                        }
                        if y == 1 && (u.abs() == 1 || v != 6) {
                            id = 113;
                        }
                    }
                    let at = self.point(u, y, v);
                    if Some(at) == chest {
                        id = 54;
                        data = [2, 4, 3, 5][self.rotation as usize];
                    }
                    if Some(at) == spawner {
                        id = 52;
                    }
                    if (1..127).contains(&at[1]) {
                        put(chunk, x, at[1] as u8, z, Block { id, data });
                    }
                }
            }
        }
        if let Some(p) = chest.and_then(|p| local_position(p, pos)) {
            features.chests.push(Chest {
                position: p,
                loot: loot(self.salt),
            });
        }
        if let Some(p) = spawner.and_then(|p| local_position(p, pos)) {
            features.spawners.push(p);
        }
    }
}
fn local_position(p: [i64; 3], pos: ChunkPos) -> Option<[i32; 3]> {
    let at = [
        i32::try_from(p[0]).ok()?,
        i32::try_from(p[1]).ok()?,
        i32::try_from(p[2]).ok()?,
    ];
    (ChunkPos::from_block(at[0], at[2]) == pos).then_some(at)
}
/// Reproducible fortress plan. Layout parity with the original game is not asserted.
#[derive(Clone, Debug)]
pub struct Fortress {
    /// Candidate chunk selected within a 16×16 chunk region.
    pub start: ChunkPos,
    /// Collision-checked pieces, bounded to 128 per fortress.
    pub pieces: Vec<Piece>,
}
impl Fortress {
    /// One candidate per region with the historical one-in-three selection rule.
    pub fn at_region(seed: i32, rx: i64, rz: i64) -> Option<Self> {
        let mut r = Random::new((seed as i64 as u64) ^ (rx as u64) ^ (rz as u64).wrapping_shl(4));
        r.word();
        if r.int(3) != 0 {
            return None;
        }
        let cx = rx.checked_mul(16)?.checked_add(4 + i64::from(r.int(8)))?;
        let cz = rz.checked_mul(16)?.checked_add(4 + i64::from(r.int(8)))?;
        let start = ChunkPos {
            x: i32::try_from(cx).ok()?,
            z: i32::try_from(cz).ok()?,
        };
        // Separate layout RNG keeps candidate placement independent of piece count.
        let mut r = Random::new(
            (seed as i64 as u64)
                ^ (cx as u64).wrapping_mul(341873128712)
                ^ (cz as u64).wrapping_mul(132897987541),
        );
        let origin = [cx * 16 + 8, 48 + i64::from(r.int(22)), cz * 16 + 2];
        let mut pieces = vec![Piece {
            kind: PieceKind::Crossing,
            origin,
            rotation: r.int(4) as u8,
            doors: [false; 4],
            chest: false,
            salt: 0,
        }];
        let mut pending = VecDeque::new();
        for side in 0..4 {
            pending.push_back((0, side, 1));
        }
        let mut counts = [0u8; 14];
        while let Some((parent, side, depth)) = pending.pop_front() {
            if pieces.len() >= MAX_PIECES {
                break;
            }
            let (origin, rotation) = pieces[parent].port(side);
            let castle = pieces[parent].kind.castle();
            let table: &[(PieceKind, u32, u8)] = if castle {
                &[
                    (PieceKind::Corridor, 25, 0),
                    (PieceKind::CastleCrossing, 15, 5),
                    (PieceKind::Left, 5, 10),
                    (PieceKind::Right, 5, 10),
                    (PieceKind::CastleStairs, 10, 3),
                    (PieceKind::Balcony, 7, 2),
                    (PieceKind::Garden, 5, 2),
                ]
            } else {
                &[
                    (PieceKind::Bridge, 30, 0),
                    (PieceKind::Crossing, 10, 4),
                    (PieceKind::SmallCrossing, 10, 4),
                    (PieceKind::Stairs, 10, 3),
                    (PieceKind::Throne, 5, 2),
                    (PieceKind::Entrance, 5, 1),
                ]
            };
            for attempt in 0..6 {
                let total: u32 = table.iter().map(|(_, w, _)| *w).sum();
                let mut ticket = r.int(total);
                let &(mut kind, _, cap) = table.iter().find(|(_, w, _)| {
                    if ticket < *w {
                        true
                    } else {
                        ticket -= *w;
                        false
                    }
                })?;
                if depth > 20 || attempt == 5 {
                    kind = PieceKind::End;
                }
                if kind != PieceKind::End && cap != 0 && counts[kind as usize] >= cap {
                    continue;
                }
                let salt = (u64::from(r.word()) << 32) | u64::from(r.word());
                let p = Piece {
                    kind,
                    origin,
                    rotation,
                    doors: [true, false, false, false],
                    chest: matches!(kind, PieceKind::Left | PieceKind::Right) && r.int(3) == 0,
                    salt,
                };
                let [a, b] = p.bounds();
                if a[1] < 32
                    || b[1] > 116
                    || [a[0], b[0]]
                        .iter()
                        .any(|x| (x - pieces[0].origin[0]).abs() > 128)
                    || [a[2], b[2]]
                        .iter()
                        .any(|z| (z - pieces[0].origin[2]).abs() > 128)
                    || pieces.iter().any(|q| intersects([a, b], q.bounds()))
                {
                    continue;
                }
                pieces[parent].doors[side] = true;
                let index = pieces.len();
                for &side in p.exit_sides() {
                    pending.push_back((index, side, depth + 1));
                }
                counts[kind as usize] = counts[kind as usize].saturating_add(1);
                pieces.push(p);
                break;
            }
        }
        Some(Self { start, pieces })
    }
    pub(super) fn render(&self, chunk: &mut Chunk, features: &mut Features) {
        for piece in &self.pieces {
            piece.render(chunk, features);
        }
    }
}
fn intersects([a, b]: [[i64; 3]; 2], [c, d]: [[i64; 3]; 2]) -> bool {
    (0..3).all(|i| a[i] <= d[i] && c[i] <= b[i])
}
fn loot(seed: u64) -> Vec<Loot> {
    // Legacy fortress loot families; no post-0.15 items or opaque NBT.
    let table: &[(u16, u8, u8, u32)] = &[
        (264, 1, 3, 5),
        (265, 1, 5, 5),
        (266, 2, 5, 15),
        (283, 1, 1, 5),
        (315, 1, 1, 5),
        (259, 1, 1, 5),
        (372, 3, 7, 5),
        (329, 1, 1, 10),
        (417, 1, 1, 5),
        (418, 1, 1, 8),
        (419, 1, 1, 3),
        (49, 2, 4, 2),
    ];
    let mut r = Random::new(seed);
    let mut slots = std::collections::BTreeMap::new();
    for _ in 0..2 + r.int(3) {
        let mut n = r.int(table.iter().map(|t| t.3).sum());
        let &(id, min, max, _) = table
            .iter()
            .find(|t| {
                if n < t.3 {
                    true
                } else {
                    n -= t.3;
                    false
                }
            })
            .unwrap();
        let count = min + r.int(u32::from(max - min + 1)) as u8;
        let slot = r.int(27) as u8;
        slots.insert(slot, Loot { slot, id, count });
    }
    slots.into_values().collect()
}
