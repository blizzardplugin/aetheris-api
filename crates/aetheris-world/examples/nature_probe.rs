//! Localiza fixtures reais do gerador para testar transmissão sem assumir bioma no spawn.
use aetheris_world::{ChunkPos, nature::NatureGenerator, underground::UndergroundGenerator};
fn main() {
    let generator = NatureGenerator::new(12345);
    let base = UndergroundGenerator::new(12345);
    let mut found = [false; 3];
    for cx in (-64..64).step_by(2) {
        for cz in (-64..64).step_by(2) {
            let pos = ChunkPos { x: cx, z: cz };
            let chunk = generator.generate(pos);
            let original = base.generate(pos);
            for x in 0..16u8 {
                for z in 0..16u8 {
                    let top = original.highest_block(x, z).unwrap();
                    let height = chunk.highest_block(x, z).unwrap();
                    let kind = if height < top {
                        Some(0)
                    } else if (5..top.saturating_sub(10)).any(|y| {
                        original.block(x, y, z).unwrap().id != 0
                            && chunk.block(x, y, z).unwrap().id == 0
                    }) {
                        Some(1)
                    } else if (top + 1..=120).any(|y| chunk.block(x, y, z).unwrap().id == 17) {
                        Some(2)
                    } else {
                        None
                    };
                    if let Some(kind) = kind.filter(|&k| !found[k]) {
                        found[kind] = true;
                        println!(
                            "{{\"kind\":\"{}\",\"chunk\":[{cx},{cz}],\"column\":[{x},{z}],\"world_xz\":[{},{}],\"surface_before\":{top},\"surface_after\":{height}}}",
                            ["open_ravine", "closed_ravine", "tree"][kind],
                            cx * 16 + i32::from(x),
                            cz * 16 + i32::from(z)
                        );
                    }
                }
            }
            if found.iter().all(|&v| v) {
                return;
            }
        }
    }
    assert!(found.iter().all(|&v| v), "fixtures não encontradas");
}
