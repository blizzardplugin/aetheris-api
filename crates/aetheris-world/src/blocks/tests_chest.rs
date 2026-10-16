use super::*;
#[test]
fn chest_top_and_horizontal_insets_follow_historical_reference_for_all_facings() {
    for data in 0..16 {
        let block = Block { id: 54, data };
        assert!(!collides(block, [0.1, 0.9475, 0.1], [0.9, 1.1, 0.9]));
        assert!(collides(block, [0.1, 0.94, 0.1], [0.9, 1.1, 0.9]));
        for axis in [0, 2] {
            let mut hi = [0.9, 0.5, 0.9];
            hi[axis] = 0.0625;
            assert!(!collides(block, [0.0; 3], hi));
            hi[axis] = 0.0626;
            assert!(collides(block, [0.0; 3], hi));
            let mut lo = [0.1; 3];
            lo[axis] = 0.9375;
            assert!(!collides(block, lo, [1.1, 0.5, 1.1]));
            lo[axis] = 0.9374;
            assert!(collides(block, lo, [1.1, 0.5, 1.1]));
        }
    }
    // The solid furnace remains a cube, while leaves/plants/slabs keep their contracts.
    assert!(collides(
        Block { id: 61, data: 2 },
        [0.1, 0.95, 0.1],
        [0.9, 1.1, 0.9]
    ));
}
