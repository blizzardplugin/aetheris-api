//! Numeric protocol-era recipe facts; provenance and corrections accompany the data file.
use super::*;
use serde::Deserialize;
#[derive(Deserialize)]
struct Book {
    recipes: Vec<Record>,
}
#[derive(Deserialize)]
struct Record {
    source_index: u32,
    width: u8,
    height: u8,
    input: Vec<[u16; 2]>,
    output: [u16; 3],
    extra_outputs: Vec<[u16; 3]>,
}
fn uuid(number: u32) -> [u8; 16] {
    let mut id = [
        0x41, 0x45, 0x54, 0x48, 0x45, 0x52, 0x40, 0x01, 0x80, 0, 0, 0, 0, 0, 0, 0,
    ];
    id[12..].copy_from_slice(&number.to_be_bytes());
    id
}
fn output([id, count, data]: [u16; 3]) -> ItemStack {
    stack(id, u8::try_from(count).expect("bounded recipe count"), data)
}
pub(super) fn append_historical_recipes(recipes: &mut Vec<CraftingRecipe>) {
    let book: Book =
        serde_json::from_str(include_str!("../recipes_015.json")).expect("validated recipe facts");
    assert_eq!(book.recipes.len(), 313);
    for r in book.recipes {
        let recipe = CraftingRecipe {
            uuid: uuid(0x10000 + r.source_index),
            width: r.width,
            height: r.height,
            input: r
                .input
                .into_iter()
                .map(|[id, data]| {
                    if id == 0 {
                        ItemStack::default()
                    } else {
                        stack(id, 1, data)
                    }
                })
                .collect(),
            output: output(r.output),
            extra_outputs: r.extra_outputs.into_iter().map(output).collect(),
        };
        if !recipes.iter().any(|old| {
            old.width == recipe.width
                && old.height == recipe.height
                && old.input == recipe.input
                && old.output == recipe.output
                && old.extra_outputs == recipe.extra_outputs
        }) {
            recipes.push(recipe);
        }
    }
    // Protocol-era additions absent from the reference JSON but used by native systems.
    let mut add = |n: u32, w: u8, h: u8, input: Vec<ItemStack>, out: ItemStack| {
        recipes.push(CraftingRecipe {
            uuid: uuid(0x20000 + n),
            width: w,
            height: h,
            input,
            output: out,
            extra_outputs: vec![],
        })
    };
    let a = ItemStack::default();
    let s = stack(287, 1, 0);
    let slime = stack(341, 1, 0);
    add(1, 3, 3, vec![slime; 9], stack(165, 1, 0));
    add(2, 0, 0, vec![stack(165, 1, 0)], stack(341, 9, 0));
    add(
        3,
        3,
        3,
        vec![s, s, a, s, slime, a, a, a, s],
        stack(420, 2, 0),
    );
    add(
        4,
        0,
        0,
        vec![stack(346, 1, 0), stack(391, 1, 0)],
        stack(398, 1, 0),
    );
    for (n, ingredient, result) in [(5, 54, 342), (6, 46, 407), (7, 410, 408)] {
        add(
            n,
            0,
            0,
            vec![stack(328, 1, 0), stack(ingredient, 1, 0)],
            stack(result, 1, 0),
        );
    }
    let leather = stack(334, 1, 0);
    add(
        8,
        3,
        3,
        vec![
            leather, a, leather, leather, leather, leather, leather, a, leather,
        ],
        stack(416, 1, 0),
    );
    for id in 1..=511 {
        if catalog::durability(id).is_some() {
            recipes.push(CraftingRecipe {
                uuid: uuid(0x30000 + u32::from(id)),
                width: 0,
                height: 0,
                input: vec![stack(id, 1, u16::MAX); 2],
                output: stack(id, 1, 0),
                extra_outputs: vec![],
            });
        }
    }
    assert!(recipes.len() < game::MAX_CRAFTING_RECIPES);
}
pub(super) fn is_repair(recipe: &CraftingRecipe) -> bool {
    u32::from_be_bytes(recipe.uuid[12..].try_into().expect("UUID"))
        == 0x30000 + u32::from(recipe.output.id)
}
pub(super) fn outputs_for(recipe: &CraftingRecipe, input: &[ItemStack]) -> Option<Vec<ItemStack>> {
    let mut out = recipe.output;
    if is_repair(recipe) {
        let items: Vec<_> = input.iter().filter(|i| i.id != 0).collect();
        if items.len() != 2 {
            return None;
        }
        let maximum = u32::from(catalog::durability(out.id)?.checked_sub(1)?);
        let remaining = maximum.saturating_sub(u32::from(items[0].data))
            + maximum.saturating_sub(u32::from(items[1].data))
            + maximum * 5 / 100;
        out.data = maximum.saturating_sub(remaining) as u16;
    }
    let mut outputs = vec![out];
    outputs.extend_from_slice(&recipe.extra_outputs);
    Some(outputs)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn normalized_reference_coverage_and_stable_existing_identifiers() {
        let recipes = recipes();
        assert_eq!(recipes.len(), 469);
        let book: Book = serde_json::from_str(include_str!("../recipes_015.json")).unwrap();
        assert_eq!(book.recipes.len(), 313);
        for fact in book.recipes {
            assert!(
                recipes.iter().any(|r| {
                    r.width == fact.width
                        && r.height == fact.height
                        && r.input.iter().map(|i| [i.id, i.data]).collect::<Vec<_>>() == fact.input
                        && r.output == output(fact.output)
                        && r.extra_outputs
                            == fact
                                .extra_outputs
                                .iter()
                                .copied()
                                .map(output)
                                .collect::<Vec<_>>()
                }),
                "missing source recipe {}",
                fact.source_index
            );
        }
        let ids: std::collections::BTreeSet<_> = recipes.iter().map(|r| r.uuid).collect();
        assert_eq!(ids.len(), recipes.len());
        for (i, r) in recipes.iter().take(161).enumerate() {
            assert_eq!(r.uuid, uuid(i as u32 + 1));
        }
    }
}
