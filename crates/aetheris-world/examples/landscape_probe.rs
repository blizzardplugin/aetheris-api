//! Localiza lagos e ruínas para fixtures do cliente sintético, sem presumir o bioma inicial.
use aetheris_world::landscape::{FeatureKind, LandscapeGenerator};
fn main() {
    let generator = LandscapeGenerator::new(12345);
    let mut found = [false; 2];
    for cx in -12..12 {
        for cz in -12..12 {
            for feature in generator.features(cx, cz) {
                let index = usize::from(feature.kind == FeatureKind::Ruin);
                if !found[index] {
                    found[index] = true;
                    println!(
                        "{{\"kind\":\"{}\",\"center\":[{},{}],\"level\":{},\"radius\":{}}}",
                        ["lake", "ruin"][index],
                        feature.center[0],
                        feature.center[1],
                        feature.level,
                        feature.radius
                    );
                }
            }
            if found == [true, true] {
                return;
            }
        }
    }
    assert_eq!(found, [true, true]);
}
