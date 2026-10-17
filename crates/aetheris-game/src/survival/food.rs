//! Nutrição e resíduos de alimentos; valores usam centésimos de saturação.
use super::*;
pub(super) struct Food {
    pub hunger: u8,
    pub saturation: u16,
    pub residue: Option<ItemStack>,
}
pub(super) fn value(item: ItemStack) -> Option<Food> {
    if !catalog::allowed(item) {
        return None;
    }
    let (hunger, saturation, bowl) = match (item.id, item.data) {
        (260, 0) => (4, 240, false),
        (297, 0) => (5, 600, false),
        (319, 0) => (3, 60, false),
        (363 | 411, 0) => (3, 180, false),
        (320 | 364, 0) => (8, 1280, false),
        (365 | 423, 0) => (2, 120, false),
        (366, 0) => (6, 720, false),
        (349, 0 | 1) => (2, 40, false),
        (349, 2 | 3) => (1, 20, false),
        (367, 0) => (4, 80, false),
        (375, 0) => (2, 320, false),
        (394, 0) => (2, 120, false),
        (322 | 466, 0) => (4, 960, false),
        (373, 0..=35) | (325, 1) => (0, 0, false),
        (350, 0) => (5, 600, false),
        (350, 1) => (6, 960, false),
        (391, 0) => (3, 480, false),
        (392, 0) => (1, 60, false),
        (393, 0) => (5, 720, false),
        (396, 0) => (6, 1440, false),
        (400, 0) => (8, 480, false),
        (412, 0) => (5, 600, false),
        (424, 0) => (6, 960, false),
        (357, 0) => (2, 40, false),
        (360, 0) => (2, 120, false),
        (457, 0) => (1, 120, false),
        (282 | 459, 0) => (6, 720, true),
        (413, 0) => (10, 1200, true),
        // Pufferfish, flesh, spider eye, poisonous potato and golden apples require effects.
        _ => return None,
    };
    Some(Food {
        hunger,
        saturation,
        residue: (bowl || item.id == 373 || item.id == 325).then_some(ItemStack {
            properties: Default::default(),
            repair_cost: 0,
            name: [0; 32],
            enchantments: [0; 25],
            id: if bowl {
                281
            } else if item.id == 373 {
                374
            } else {
                325
            },
            count: 1,
            data: 0,
        }),
    })
}
