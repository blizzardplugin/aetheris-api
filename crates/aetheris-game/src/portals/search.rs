//! Disk reads, terrain search and generation belong to the existing world worker.
use super::*;
use crate::source::Source;
use aetheris_storage::ChunkStore;
#[derive(Clone, Copy, Debug)]
pub(crate) struct Landing {
    pub frame: Frame,
    pub create: bool,
    pub platform: bool,
}
impl Landing {
    pub fn position(self) -> Position {
        let f = self.frame;
        Position {
            x: f.base[0] as f32
                + 0.5
                + if f.axis == 0 {
                    f32::from(f.size[0] - 1) * 0.5
                } else {
                    0.0
                },
            y: f.base[1] as f32,
            z: f.base[2] as f32
                + 0.5
                + if f.axis == 1 {
                    f32::from(f.size[0] - 1) * 0.5
                } else {
                    0.0
                },
        }
    }
    pub fn blocks(self) -> Vec<([i32; 3], Block)> {
        if !self.create {
            return Vec::new();
        }
        let mut out = BTreeMap::new();
        let f = self.frame;
        let n = f.normal();
        for x in -1..=i32::from(f.size[0]) {
            for z in -i32::from(f.size[0].div_ceil(2))..=i32::from(f.size[0].div_ceil(2)) {
                let base = f.cell(x, 0);
                let p = [base[0] + n[0] * z, base[1], base[2] + n[2] * z];
                if self.platform {
                    out.insert([p[0], p[1] - 1, p[2]], Block { id: 49, data: 0 });
                }
                for y in 0..=i32::from(f.size[1]) {
                    out.insert([p[0], p[1] + y, p[2]], Block::default());
                }
            }
        }
        for p in f.border() {
            out.insert(p, Block { id: 49, data: 0 });
        }
        for p in f.interior() {
            out.insert(p, Block { id: 90, data: 0 });
        }
        out.into_iter().collect()
    }
}
fn load_square(
    w: &mut World,
    store: &ChunkStore,
    source: &Source,
    center: ChunkPos,
    r: i32,
    generate: bool,
) -> Result<(), String> {
    for x in center.x - r..=center.x + r {
        for z in center.z - r..=center.z + r {
            let p = ChunkPos { x, z };
            if w.contains(p) {
                continue;
            }
            let chunk = match store.load(p).map_err(|e| e.to_string())? {
                Some(c) => c,
                None if generate && !matches!(source, Source::Imported) => {
                    let c = source.load(p)?;
                    store.save(&c).map_err(|e| e.to_string())?;
                    c
                }
                None => continue,
            };
            w.insert(chunk, &[]).map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}
fn distance(p: [i32; 3], at: [f32; 3]) -> f64 {
    p.iter()
        .zip(at)
        .map(|(p, a)| (*p as f64 - f64::from(a)).powi(2))
        .sum()
}
/// Search the complete 128-block horizontal radius on disk; no resident-cache shortcut.
pub(crate) fn locate(
    store: &ChunkStore,
    source: &Source,
    at: [f32; 3],
    size: [u8; 2],
) -> Result<Landing, String> {
    if at.iter().any(|v| !v.is_finite()) || at[0].abs() > 29_999_800.0 || at[2].abs() > 29_999_800.0
    {
        return Err("destino fora dos limites de portais".into());
    }
    let center = ChunkPos::from_block(at[0].floor() as i32, at[2].floor() as i32);
    let mut candidates = Vec::new();
    for x in center.x - 8..=center.x + 8 {
        for z in center.z - 8..=center.z + 8 {
            let p = ChunkPos { x, z };
            let Some(c) = store.load(p).map_err(|e| e.to_string())? else {
                continue;
            };
            for lx in 0..16u8 {
                for lz in 0..16u8 {
                    for y in 1..126u8 {
                        let b = c.block(lx, y, lz).map_err(|e| e.to_string())?;
                        if b.id == 90 && c.block(lx, y - 1, lz).is_ok_and(|b| b.id != 90) {
                            let p = [x * 16 + i32::from(lx), i32::from(y), z * 16 + i32::from(lz)];
                            if (p[0] as f32 - at[0]).abs() <= 128.0
                                && (p[2] as f32 - at[2]).abs() <= 128.0
                            {
                                candidates.push((p, b.data));
                            }
                        }
                    }
                }
            }
        }
    }
    candidates.sort_by(|(a, _), (b, _)| {
        distance(*a, at)
            .total_cmp(&distance(*b, at))
            .then_with(|| a.cmp(b))
    });
    for (p, _) in candidates {
        let mut w = World::new(4 * 1024 * 1024).map_err(|e| e.to_string())?;
        load_square(
            &mut w,
            store,
            source,
            ChunkPos::from_block(p[0], p[2]),
            1,
            false,
        )?;
        if let Ok(Some(frame)) = aetheris_world::portals::enclosing(&w, p)
            && frame.size[0] >= size[0]
            && frame.size[1] >= size[1]
            && frame
                .interior()
                .all(|p| w.resident_block(p).is_some_and(|b| b.id == 90))
        {
            return Ok(Landing {
                frame,
                create: false,
                platform: false,
            });
        }
    }
    let mut w = World::new(8 * 1024 * 1024).map_err(|e| e.to_string())?;
    load_square(&mut w, store, source, center, 2, true)?;
    let mut best = None;
    let mut columns: Vec<_> = (at[0].floor() as i32 - 16..=at[0].floor() as i32 + 16)
        .flat_map(|x| (at[2].floor() as i32 - 16..=at[2].floor() as i32 + 16).map(move |z| (x, z)))
        .collect();
    columns.sort_by(|(x, z), (a, b)| {
        distance([*x, 0, *z], [at[0], 0.0, at[2]])
            .total_cmp(&distance([*a, 0, *b], [at[0], 0.0, at[2]]))
    });
    let mut heights: Vec<_> = (1..=127 - i32::from(size[1])).collect();
    heights.sort_by(|a, b| {
        (*a as f32 - at[1])
            .abs()
            .total_cmp(&(*b as f32 - at[1]).abs())
    });
    for (x, z) in columns {
        let horizontal = distance([x, 0, z], [at[0], 0.0, at[2]]);
        if best.is_some_and(|(old, _)| horizontal >= old) {
            break;
        }
        for &y in &heights {
            let d = distance([x, y, z], at);
            if best.is_some_and(|(old, _)| d >= old) {
                continue;
            }
            for axis in 0..2 {
                let f = Frame {
                    base: [x, y, z],
                    axis,
                    size,
                };
                let n = f.normal();
                let clear = (-1..=i32::from(size[0])).all(|a| {
                    (-i32::from(size[0].div_ceil(2))..=i32::from(size[0].div_ceil(2))).all(|b| {
                        let p = f.cell(a, 0);
                        let p = [p[0] + n[0] * b, p[1], p[2] + n[2] * b];
                        w.resident_block([p[0], p[1] - 1, p[2]]).is_some_and(|b| {
                            !matches!(b.id, 8..=11 | 51)
                                && aetheris_world::blocks::collides(
                                    b,
                                    [0.0, 0.99, 0.0],
                                    [1.0, 1.0, 1.0],
                                )
                        }) && (0..=i32::from(size[1])).all(|y| {
                            w.resident_block([p[0], p[1] + y, p[2]])
                                .is_some_and(|b| b.id == 0)
                        })
                    })
                });
                if clear {
                    best = Some((d, f));
                    break;
                }
            }
        }
    }
    if let Some((_, frame)) = best {
        return Ok(Landing {
            frame,
            create: true,
            platform: false,
        });
    }
    let frame = Frame {
        base: [
            at[0].floor() as i32,
            (at[1].floor() as i32).clamp(70, 118),
            at[2].floor() as i32,
        ],
        axis: 0,
        size,
    };
    let landing = Landing {
        frame,
        create: true,
        platform: true,
    };
    if landing.blocks().iter().all(|(p, _)| {
        w.resident_block(*p).is_some_and(|b| {
            !matches!(
                b.id,
                7 | 26
                    | 29
                    | 33
                    | 34
                    | 36
                    | 52
                    | 54
                    | 61
                    | 62
                    | 63
                    | 68
                    | 116
                    | 117
                    | 130
                    | 137
                    | 144
                    | 146
                    | 154
                    | 158
                    | 176
                    | 177
            )
        })
    }) {
        Ok(landing)
    } else {
        Err("não há espaço seguro/residente para portal na dimensão finita".into())
    }
}
