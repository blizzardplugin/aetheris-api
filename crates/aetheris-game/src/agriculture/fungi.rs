//! Cogumelos: propagação limitada, luz/suporte e crescimento gigante atômico.
use super::*;
impl Game {
    pub(super) fn fertilize_fungus(&self, p: [i32; 3], b: Block, seed: u64) -> Vec<BlockChange> {
        if self.supports_plant(p, b) != Some(true) {
            return vec![];
        }
        let mut r = Roll(seed);
        let unchanged = || vec![self.farm_change(p, b).expect("célula residente")];
        // Tentativa válida consome fertilizante mesmo quando o sorteio/espaço impede crescer.
        if r.next(5) >= 3 {
            return unchanged();
        }
        let height = 4 + r.next(3) as i32;
        if p[1] + height >= 128 {
            return unchanged();
        }
        let mut states = BTreeMap::new();
        for dy in 0..height {
            states.insert(
                offset(p, [0, dy, 0]).unwrap(),
                Block {
                    id: if b.id == 39 { 99 } else { 100 },
                    data: 10,
                },
            );
        }
        let top = height;
        if b.id == 39 {
            for dx in -3i32..=3 {
                for dz in -3i32..=3 {
                    if dx.abs() == 3 && dz.abs() == 3 {
                        continue;
                    }
                    let Some(at) = offset(p, [dx, top, dz]) else {
                        return unchanged();
                    };
                    let data =
                        5 + (if dx == -3 {
                            -1
                        } else if dx == 3 {
                            1
                        } else {
                            0
                        }) + (if dz == -3 {
                            -3
                        } else if dz == 3 {
                            3
                        } else {
                            0
                        });
                    states.insert(
                        at,
                        Block {
                            id: 99,
                            data: data as u8,
                        },
                    );
                }
            }
        } else {
            for dy in top - 3..=top {
                let radius = if dy == top { 1i32 } else { 2 };
                for dx in -radius..=radius {
                    for dz in -radius..=radius {
                        if dy < top
                            && ((dx.abs() != radius && dz.abs() != radius)
                                || (dx.abs() == radius && dz.abs() == radius))
                        {
                            continue;
                        }
                        let Some(at) = offset(p, [dx, dy, dz]) else {
                            return unchanged();
                        };
                        let data =
                            5 + (if dx == -radius {
                                -1
                            } else if dx == radius {
                                1
                            } else {
                                0
                            }) + (if dz == -radius {
                                -3
                            } else if dz == radius {
                                3
                            } else {
                                0
                            });
                        states.insert(
                            at,
                            Block {
                                id: 100,
                                data: data as u8,
                            },
                        );
                    }
                }
            }
        }
        let mut result = Vec::new();
        for (at, after) in states {
            let Some(old) = self.farm_block(at) else {
                return unchanged();
            };
            if at != p && !matches!(old.id, 0 | 18 | 161) {
                return unchanged();
            }
            result.push(self.farm_change(at, after).unwrap());
        }
        result
    }
    pub(super) fn spread_fungus(&mut self, p: [i32; 3], b: Block, seed: u64) {
        let mut r = Roll(seed);
        if r.next(25) != 0 {
            return;
        }
        let mut count = 0;
        for dx in -4..=4 {
            for dz in -4..=4 {
                for dy in -1..=1 {
                    let Some(at) = offset(p, [dx, dy, dz]) else {
                        return;
                    };
                    let Some(block) = self.farm_block(at) else {
                        return;
                    };
                    if block.id == b.id {
                        count += 1;
                        if count >= 5 {
                            return;
                        }
                    }
                }
            }
        }
        let mut at = p;
        for _ in 0..4 {
            let Some(next) = offset(
                at,
                [
                    r.next(3) as i32 - 1,
                    r.next(3) as i32 - 1,
                    r.next(3) as i32 - 1,
                ],
            ) else {
                continue;
            };
            if self.farm_block(next).is_some_and(|b| b.id == 0)
                && self.supports_plant(next, b) == Some(true)
            {
                at = next;
            }
        }
        if at != p {
            self.farm_commit(
                None,
                Cause::Grow,
                vec![self.farm_change(at, Block { id: b.id, data: 0 }).unwrap()],
                None,
                vec![],
            );
        }
    }
}
