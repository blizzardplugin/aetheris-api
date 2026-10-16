//! Propriedades físicas básicas históricas; não simula redstone ou block entities.
use crate::Block;

/// Atenuação vertical do céu; folhas deixam passar luz e blocos opacos a encerram.
pub fn sky_opacity(id: u8) -> u8 {
    match id {
        0
        | 6
        | 20
        | 27
        | 28
        | 30..=32
        | 37..=40
        | 50
        | 51
        | 55
        | 59
        | 63
        | 65
        | 66
        | 68
        | 69
        | 75..=78
        | 83
        | 90
        | 101
        | 102
        | 104..=106
        | 111
        | 115
        | 127
        | 244
        | 131
        | 132
        | 140..=143
        | 147..=150
        | 171
        | 175 => 0,
        18 | 161 => 1,
        8..=11 | 79 => 2,
        _ => 15,
    }
}
/// Ar e plantas simples podem ceder lugar a uma colocação.
pub fn replaceable(id: u8) -> bool {
    matches!(id, 0 | 6 | 31 | 32 | 37..=40 | 78)
}
/// AABB local: árvores sólidas, vegetação atravessável e formas básicas de construção.
pub fn collides(block: Block, min: [f32; 3], max: [f32; 3]) -> bool {
    let intersects = |lo: [f32; 3], hi: [f32; 3]| (0..3).all(|i| min[i] < hi[i] && max[i] > lo[i]);
    match block.id {
        0
        | 6
        | 8..=11
        | 27
        | 28
        | 31
        | 32
        | 37..=40
        | 50
        | 51
        | 55
        | 59
        | 63
        | 65
        | 66
        | 68
        | 69
        | 75..=77
        | 83
        | 90
        | 104..=106
        | 111
        | 115
        | 244
        | 131
        | 132
        | 140..=143
        | 147..=150
        | 175 => false,
        127 => {
            let size = 0.25 + f32::from((block.data >> 2).min(2)) * 0.125;
            let (lo, hi) = match block.data & 3 {
                0 => (
                    [0.5 - size / 2.0, 0.25, 1.0 - size],
                    [0.5 + size / 2.0, 0.75, 1.0],
                ),
                1 => (
                    [0.0, 0.25, 0.5 - size / 2.0],
                    [size, 0.75, 0.5 + size / 2.0],
                ),
                2 => (
                    [0.5 - size / 2.0, 0.25, 0.0],
                    [0.5 + size / 2.0, 0.75, size],
                ),
                _ => (
                    [1.0 - size, 0.25, 0.5 - size / 2.0],
                    [1.0, 0.75, 0.5 + size / 2.0],
                ),
            };
            intersects(lo, hi)
        }
        44 | 158 | 182 => {
            let y = if block.data & 8 != 0 { 0.5 } else { 0.0 };
            intersects([0.0, y, 0.0], [1.0, y + 0.5, 1.0])
        }
        53 | 67 | 108 | 109 | 114 | 128 | 134..=136 | 156 | 163 | 164 | 180 => {
            let upper = block.data & 4 != 0;
            let base = if upper { 0.5 } else { 0.0 };
            let step = if upper { 0.0 } else { 0.5 };
            let (lo, hi) = match block.data & 3 {
                0 => ([0.5, step, 0.0], [1.0, step + 0.5, 1.0]),
                1 => ([0.0, step, 0.0], [0.5, step + 0.5, 1.0]),
                2 => ([0.0, step, 0.5], [1.0, step + 0.5, 1.0]),
                _ => ([0.0, step, 0.0], [1.0, step + 0.5, 0.5]),
            };
            intersects([0.0, base, 0.0], [1.0, base + 0.5, 1.0]) || intersects(lo, hi)
        }
        78 => intersects([0.0; 3], [1.0, (block.data & 7) as f32 / 8.0, 1.0]),
        171 => intersects([0.0; 3], [1.0, 1.0 / 16.0, 1.0]),
        60 | 198 => intersects([0.0; 3], [1.0, 15.0 / 16.0, 1.0]),
        88 => intersects([0.0; 3], [1.0, 0.875, 1.0]),
        // Contrato histórico consultado: pés no y local 0, tampa em 0.9475.
        // Baús simples e metades de pares compartilham a forma; não são cubos cheios.
        116 => intersects([0.0; 3], [1.0, 0.75, 1.0]),
        54 => intersects([0.0625, 0.0, 0.0625], [0.9375, 0.9475, 0.9375]),
        81 => intersects([0.0625, 0.0, 0.0625], [0.9375, 1.0, 0.9375]),
        _ => intersects([0.0; 3], [1.0; 3]),
    }
}
/// Blocos com colocação simples segura nesta etapa; outros exigem mecânica específica.
pub fn simple_placement(id: u8) -> bool {
    matches!(id, 1..=7 | 12..=22 | 24 | 31 | 32 | 35 | 37..=49 | 53 | 56 | 57 | 58 | 67
        | 73 | 78..=82 | 87..=89 | 95 | 97..=100 | 103 | 108 | 109 | 112 | 114
        | 121 | 123 | 124 | 128 | 129 | 133..=136 | 152 | 153 | 155..=159
        | 161..=165 | 170..=174 | 179..=182 | 198 | 243)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn plants_slabs_stairs_and_leaves_have_distinct_physics() {
        assert!(!collides(Block { id: 31, data: 1 }, [0.1; 3], [0.9; 3]));
        assert!(!collides(
            Block { id: 44, data: 0 },
            [0.1, 0.5, 0.1],
            [0.9, 0.9, 0.9]
        ));
        assert!(collides(
            Block { id: 44, data: 8 },
            [0.1, 0.5, 0.1],
            [0.9, 0.9, 0.9]
        ));
        assert!(collides(Block { id: 18, data: 0 }, [0.1; 3], [0.9; 3]));
        assert_eq!(sky_opacity(18), 1);
        assert_eq!(sky_opacity(17), 15);
    }
    #[test]
    fn blocks_requiring_connections_do_not_use_a_fake_full_cube_placement() {
        for id in [30, 85, 101, 102, 113, 139, 183] {
            assert!(!simple_placement(id));
        }
        assert!(simple_placement(35));
        assert!(simple_placement(44));
    }
}

#[cfg(test)]
#[path = "blocks/tests_chest.rs"]
mod tests_chest;
