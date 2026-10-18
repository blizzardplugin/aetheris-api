//! Escadas são a união de meias células: cantos externos usam interseção e internos união.
use crate::Block;
pub(super) fn is_stair(id: u8) -> bool {
    matches!(
        id,
        53 | 67 | 108 | 109 | 114 | 128 | 134..=136 | 156 | 163 | 164 | 180
    )
}
fn direction(b: Block) -> [i32; 2] {
    match b.data & 3 {
        0 => [1, 0],
        1 => [-1, 0],
        2 => [0, 1],
        _ => [0, -1],
    }
}
fn index(d: [i32; 2]) -> usize {
    match d {
        [-1, 0] => 0,
        [1, 0] => 1,
        [0, -1] => 2,
        _ => 3,
    }
}
fn same(a: Block, b: Block) -> bool {
    is_stair(b.id) && a.data & 7 == b.data & 7
}
fn neighbor(b: Block, n: Option<Block>) -> Option<Block> {
    n.filter(|n| is_stair(n.id) && (n.data & 4) == (b.data & 4))
}
pub(super) fn shapes(
    b: Block,
    ns: [Option<Block>; 4],
    hit: impl Fn([f32; 3], [f32; 3]) -> bool,
) -> bool {
    let d = direction(b);
    let upper = b.data & 4 != 0;
    let base = if upper { 0.5 } else { 0.0 };
    let step = if upper { 0.0 } else { 0.5 };
    if hit([0.0, base, 0.0], [1.0, base + 0.5, 1.0]) {
        return true;
    }
    let front = neighbor(b, ns[index(d)]).filter(|n| {
        let p = direction(*n);
        p[0] * d[0] + p[1] * d[1] == 0
            && !ns[index([-p[0], -p[1]])].is_some_and(|side| same(b, side))
    });
    let rear = if front.is_none() {
        neighbor(b, ns[index([-d[0], -d[1]])]).filter(|n| {
            let p = direction(*n);
            p[0] * d[0] + p[1] * d[1] == 0 && !ns[index(p)].is_some_and(|side| same(b, side))
        })
    } else {
        None
    };
    for x in 0..2 {
        for z in 0..2 {
            let center = [x as f32 * 0.5 - 0.25, z as f32 * 0.5 - 0.25];
            let half = |q: [i32; 2]| center[0] * q[0] as f32 + center[1] * q[1] as f32 > 0.0;
            let occupied = if let Some(front) = front {
                half(d) && half(direction(front))
            } else if let Some(rear) = rear {
                half(d) || half(direction(rear))
            } else {
                half(d)
            };
            if occupied
                && hit(
                    [x as f32 * 0.5, step, z as f32 * 0.5],
                    [(x + 1) as f32 * 0.5, step + 0.5, (z + 1) as f32 * 0.5],
                )
            {
                return true;
            }
        }
    }
    false
}
#[cfg(test)]
mod tests {
    use super::*;
    fn sample(b: Block, n: [Option<Block>; 4], x: f32, y: f32, z: f32) -> bool {
        shapes(b, n, |lo, hi| {
            [x, y, z]
                .iter()
                .enumerate()
                .all(|(i, v)| *v > lo[i] && *v < hi[i])
        })
    }
    #[test]
    fn inner_outer_and_upside_down_corners_have_real_free_quadrants() {
        for top in [0, 4] {
            let b = Block { id: 53, data: top };
            let perpendicular = Block {
                id: 67,
                data: 3 | top,
            };
            let mut n = [None; 4];
            n[1] = Some(perpendicular);
            let y = if top == 0 { 0.75 } else { 0.25 };
            assert!(sample(b, n, 0.75, y, 0.25));
            assert!(!sample(b, n, 0.75, y, 0.75));
            n = [None; 4];
            n[0] = Some(perpendicular);
            assert!(sample(b, n, 0.25, y, 0.25));
            assert!(!sample(b, n, 0.25, y, 0.75));
            n[2] = Some(b);
            assert!(!sample(b, n, 0.25, y, 0.25));
        }
    }
    #[test]
    fn opposite_half_and_non_stairs_never_bend_geometry() {
        let b = Block { id: 53, data: 0 };
        let mut n = [None; 4];
        n[1] = Some(Block { id: 67, data: 7 });
        assert!(sample(b, n, 0.75, 0.75, 0.75));
        n[1] = Some(Block { id: 1, data: 3 });
        assert!(sample(b, n, 0.75, 0.75, 0.75));
    }
}
