//! Receitas próprias explícitas e commit por cópia: nenhum ingrediente some em rejeições.
use super::*;
use game::{CraftingEvent, CraftingRecipe};

fn stack(id: u16, count: u8, data: u16) -> ItemStack {
    ItemStack {
        properties: Default::default(),
        repair_cost: 0,
        name: [0; 32],
        enchantments: [0; 25],
        id,
        count,
        data,
    }
}
pub(super) fn recipes() -> Vec<CraftingRecipe> {
    let mut result = Vec::new();
    let mut add = |width: u8, height: u8, input: Vec<ItemStack>, output: ItemStack| {
        let mut uuid = [
            0x41, 0x45, 0x54, 0x48, 0x45, 0x52, 0x40, 0x01, 0x80, 0, 0, 0, 0, 0, 0, 0,
        ];
        uuid[12..].copy_from_slice(&(result.len() as u32 + 1).to_be_bytes());
        result.push(CraftingRecipe {
            uuid,
            width,
            height,
            input,
            output,
        });
    };
    let air = ItemStack::default();
    let stick = stack(280, 1, 0);
    for wood in 0..6 {
        let log = stack(if wood < 4 { 17 } else { 162 }, 1, wood % 4);
        let plank = stack(5, 1, wood);
        add(0, 0, vec![log], stack(5, 4, wood));
        add(1, 2, vec![plank; 2], stack(280, 4, 0));
        add(2, 2, vec![plank; 4], stack(58, 1, 0));
        add(
            3,
            3,
            vec![plank, plank, plank, plank, air, plank, plank, plank, plank],
            stack(54, 1, 0),
        );
        add(3, 1, vec![plank; 3], stack(158, 6, wood));
        add(
            3,
            3,
            vec![plank, air, air, plank, plank, air, plank, plank, plank],
            stack([53, 134, 135, 136, 163, 164][wood as usize], 4, 0),
        );
        add(
            3,
            2,
            vec![plank, air, plank, air, plank, air],
            stack(281, 4, 0),
        );
        for (width, height, pattern, id) in tool_patterns(plank, [268, 269, 270, 271, 290]) {
            add(width, height, pattern, stack(id, 1, 0));
        }
    }
    for (material, ids) in [
        (4, [272, 273, 274, 275, 291]),
        (265, [267, 256, 257, 258, 292]),
        (266, [283, 284, 285, 286, 294]),
        (264, [276, 277, 278, 279, 293]),
    ] {
        for (width, height, pattern, id) in tool_patterns(stack(material, 1, 0), ids) {
            add(width, height, pattern, stack(id, 1, 0));
        }
    }
    let cobble = stack(4, 1, 0);
    add(
        3,
        3,
        vec![
            cobble, cobble, cobble, cobble, air, cobble, cobble, cobble, cobble,
        ],
        stack(61, 1, 0),
    );
    for coal in 0..=1 {
        add(1, 2, vec![stack(263, 1, coal), stick], stack(50, 4, 0));
    }
    add(2, 2, vec![stack(12, 1, 0); 4], stack(24, 1, 0));
    add(2, 2, vec![stack(336, 1, 0); 4], stack(45, 1, 0));
    add(3, 1, vec![stack(296, 1, 0); 3], stack(297, 1, 0));
    add(0, 0, vec![stack(338, 1, 0)], stack(353, 1, 0));
    add(2, 2, vec![stack(287, 1, 0); 4], stack(35, 1, 0));
    add(
        3,
        3,
        vec![stick, air, stick, stick, stick, stick, stick, air, stick],
        stack(65, 3, 0),
    );
    let iron = stack(265, 1, 0);
    let redstone = stack(331, 1, 0);
    let string = stack(287, 1, 0);
    let gold_nugget = stack(371, 1, 0);
    add(
        3,
        3,
        vec![iron, air, iron, iron, stack(54, 1, 0), iron, air, iron, air],
        stack(410, 1, 0),
    );
    add(
        3,
        3,
        vec![
            cobble, cobble, cobble, cobble, air, cobble, cobble, redstone, cobble,
        ],
        stack(125, 1, 0),
    );
    add(
        3,
        3,
        vec![
            cobble,
            cobble,
            cobble,
            cobble,
            stack(261, 1, 0),
            cobble,
            cobble,
            redstone,
            cobble,
        ],
        stack(23, 1, 0),
    );
    add(
        3,
        2,
        vec![air, stack(369, 1, 0), air, cobble, cobble, cobble],
        stack(379, 1, 0),
    );
    add(
        3,
        3,
        vec![
            air,
            stack(340, 1, 0),
            air,
            stack(264, 1, 0),
            stack(49, 1, 0),
            stack(264, 1, 0),
            stack(49, 1, 0),
            stack(49, 1, 0),
            stack(49, 1, 0),
        ],
        stack(116, 1, 0),
    );
    add(
        3,
        3,
        vec![
            stack(42, 1, 0),
            stack(42, 1, 0),
            stack(42, 1, 0),
            air,
            iron,
            air,
            iron,
            iron,
            iron,
        ],
        stack(145, 1, 0),
    );
    add(1, 2, vec![stick, cobble], stack(69, 1, 0));
    add(
        3,
        3,
        vec![air, stick, string, stick, air, string, air, stick, string],
        stack(261, 1, 0),
    );
    add(
        1,
        3,
        vec![stack(318, 1, 0), stick, stack(288, 1, 0)],
        stack(262, 4, 0),
    );
    add(3, 1, vec![stack(338, 1, 0); 3], stack(339, 3, 0));
    add(
        0,
        0,
        vec![
            stack(339, 1, 0),
            stack(339, 1, 0),
            stack(339, 1, 0),
            stack(334, 1, 0),
        ],
        stack(340, 1, 0),
    );
    add(
        3,
        2,
        vec![
            stack(20, 1, 0),
            air,
            stack(20, 1, 0),
            air,
            stack(20, 1, 0),
            air,
        ],
        stack(374, 3, 0),
    );
    add(
        3,
        2,
        vec![iron, air, iron, air, iron, air],
        stack(325, 1, 0),
    );
    add(3, 3, vec![iron; 9], stack(42, 1, 0));
    add(0, 0, vec![stack(42, 1, 0)], stack(265, 9, 0));
    add(
        0,
        0,
        vec![stack(375, 1, 0), stack(39, 1, 0), stack(353, 1, 0)],
        stack(376, 1, 0),
    );
    add(
        3,
        3,
        vec![
            gold_nugget,
            gold_nugget,
            gold_nugget,
            gold_nugget,
            stack(360, 1, 0),
            gold_nugget,
            gold_nugget,
            gold_nugget,
            gold_nugget,
        ],
        stack(382, 1, 0),
    );
    add(
        3,
        3,
        vec![
            gold_nugget,
            gold_nugget,
            gold_nugget,
            gold_nugget,
            stack(391, 1, 0),
            gold_nugget,
            gold_nugget,
            gold_nugget,
            gold_nugget,
        ],
        stack(396, 1, 0),
    );
    add(
        0,
        0,
        vec![stack(341, 1, 0), stack(377, 1, 0)],
        stack(378, 1, 0),
    );
    add(0, 0, vec![stack(369, 1, 0)], stack(377, 2, 0));
    add(
        0,
        0,
        vec![stack(281, 1, 0), stack(39, 1, 0), stack(40, 1, 0)],
        stack(282, 1, 0),
    );
    let mut beets = vec![stack(457, 1, 0); 6];
    beets.push(stack(281, 1, 0));
    add(0, 0, beets, stack(459, 1, 0));
    for mushroom in [39, 40] {
        add(
            0,
            0,
            vec![
                stack(281, 1, 0),
                stack(393, 1, 0),
                stack(412, 1, 0),
                stack(391, 1, 0),
                stack(mushroom, 1, 0),
            ],
            stack(413, 1, 0),
        );
    }
    for (material, first) in [(334, 298), (265, 306), (264, 310), (266, 314)] {
        let m = stack(material, 1, 0);
        add(3, 2, vec![m, m, m, m, air, m], stack(first, 1, 0));
        add(
            3,
            3,
            vec![m, air, m, m, m, m, m, m, m],
            stack(first + 1, 1, 0),
        );
        add(
            3,
            3,
            vec![m, m, m, m, air, m, m, air, m],
            stack(first + 2, 1, 0),
        );
        add(3, 2, vec![m, air, m, m, air, m], stack(first + 3, 1, 0));
    }
    // Redstone MCPE 0.15: additions do not renumber existing recipe UUIDs.
    let stone = stack(1, 1, 0);
    let dust = stack(331, 1, 0);
    let torch = stack(76, 1, 0);
    let iron = stack(265, 1, 0);
    let plank = stack(5, 1, 0);
    add(1, 2, vec![dust, stick], torch);
    add(1, 2, vec![stick, cobble], stack(69, 1, 0));
    add(1, 1, vec![stone], stack(77, 1, 0));
    add(1, 1, vec![plank], stack(143, 1, 0));
    for (material, plate) in [
        (stone, 70),
        (plank, 72),
        (iron, 148),
        (stack(266, 1, 0), 147),
    ] {
        add(2, 1, vec![material; 2], stack(plate, 1, 0));
    }
    add(
        3,
        2,
        vec![torch, dust, torch, stone, stone, stone],
        stack(356, 1, 0),
    );
    add(
        3,
        3,
        vec![
            air,
            torch,
            air,
            torch,
            stack(406, 1, 0),
            torch,
            stone,
            stone,
            stone,
        ],
        stack(404, 1, 0),
    );
    add(
        3,
        3,
        vec![
            plank, plank, plank, cobble, iron, cobble, cobble, dust, cobble,
        ],
        stack(33, 1, 0),
    );
    add(
        1,
        2,
        vec![stack(341, 1, 0), stack(33, 1, 0)],
        stack(29, 1, 0),
    );
    add(
        3,
        3,
        vec![air, dust, air, dust, stack(89, 1, 0), dust, air, dust, air],
        stack(123, 1, 0),
    );
    add(
        3,
        3,
        vec![stack(20, 1, 0); 3]
            .into_iter()
            .chain(vec![stack(406, 1, 0); 3])
            .chain(vec![stack(158, 1, 0); 3])
            .collect(),
        stack(151, 1, 0),
    );
    add(
        3,
        3,
        vec![plank, plank, plank, plank, dust, plank, plank, plank, plank],
        stack(25, 1, 0),
    );
    add(1, 3, vec![iron, stick, plank], stack(131, 2, 0));
    add(
        2,
        1,
        vec![stack(54, 1, 0), stack(131, 1, 0)],
        stack(146, 1, 0),
    );
    // Receitas novas são anexadas: UUIDs publicados das 158 anteriores permanecem estáveis.
    add(
        3,
        3,
        vec![
            stack(339, 1, 0),
            stack(339, 1, 0),
            stack(339, 1, 0),
            stack(339, 1, 0),
            stack(345, 1, 0),
            stack(339, 1, 0),
            stack(339, 1, 0),
            stack(339, 1, 0),
            stack(339, 1, 0),
        ],
        stack(395, 1, 0),
    );
    add(3, 3, vec![stack(339, 1, 0); 9], stack(395, 1, 0));
    add(
        3,
        3,
        vec![
            stack(280, 1, 0),
            stack(280, 1, 0),
            stack(280, 1, 0),
            stack(280, 1, 0),
            stack(334, 1, 0),
            stack(280, 1, 0),
            stack(280, 1, 0),
            stack(280, 1, 0),
            stack(280, 1, 0),
        ],
        stack(389, 1, 0),
    );
    result
}
fn tool_patterns(m: ItemStack, ids: [u16; 5]) -> Vec<(u8, u8, Vec<ItemStack>, u16)> {
    let a = ItemStack::default();
    let s = stack(280, 1, 0);
    vec![
        (1, 3, vec![m, m, s], ids[0]),
        (1, 3, vec![m, s, s], ids[1]),
        (3, 3, vec![m, m, m, a, s, a, a, s, a], ids[2]),
        (2, 3, vec![m, m, m, s, a, s], ids[3]),
        (2, 3, vec![m, m, a, s, a, s], ids[4]),
    ]
}
fn input_matches(recipe: &CraftingRecipe, input: &[ItemStack]) -> bool {
    if input.iter().any(|value| value.id != 0 && value.count != 1) {
        return false;
    }
    if recipe.width == 0 {
        let mut actual: Vec<_> = input.iter().copied().filter(|i| i.id != 0).collect();
        let mut needed = recipe.input.clone();
        actual.sort_by_key(|i| (i.id, i.data));
        needed.sort_by_key(|i| (i.id, i.data));
        return actual == needed;
    }
    if input == recipe.input {
        return true;
    }
    if input.len() != 9 {
        return false;
    }
    for top in 0..=3 - usize::from(recipe.height) {
        for left in 0..=3 - usize::from(recipe.width) {
            for mirror in [false, true] {
                let matches = input.iter().enumerate().all(|(i, item)| {
                    let x = i % 3;
                    let y = i / 3;
                    let expected = if x >= left
                        && x < left + usize::from(recipe.width)
                        && y >= top
                        && y < top + usize::from(recipe.height)
                    {
                        let x = if mirror {
                            usize::from(recipe.width) - 1 - (x - left)
                        } else {
                            x - left
                        };
                        recipe.input[(y - top) * usize::from(recipe.width) + x]
                    } else {
                        ItemStack::default()
                    };
                    *item == expected
                });
                if matches {
                    return true;
                }
            }
        }
    }
    false
}
/// Consome a quantidade definida na receita, nunca a quantidade/resultado escolhido pelo cliente.
fn apply(
    inventory: &[ItemStack; 36],
    recipe: &CraftingRecipe,
    request: &CraftingEvent,
) -> Option<[ItemStack; 36]> {
    if request.uuid != recipe.uuid
        || request.kind != u32::from(recipe.width != 0)
        || request.output.as_slice() != [recipe.output]
        || !input_matches(recipe, &request.input)
    {
        return None;
    }
    let mut next = *inventory;
    for ingredient in recipe.input.iter().filter(|i| i.id != 0) {
        let slot = next
            .iter_mut()
            .find(|i| i.identity() == ingredient.identity() && i.count > 0)?;
        slot.count -= 1;
        if slot.count == 0 {
            *slot = ItemStack::default();
        }
    }
    let mut remaining = recipe.output.count;
    for slot in &mut next {
        if slot.identity() == recipe.output.identity() {
            let amount = remaining.min(catalog::max_stack(slot.id) - slot.count);
            slot.count += amount;
            remaining -= amount;
        }
        if remaining == 0 {
            return Some(next);
        }
    }
    for slot in &mut next {
        if slot.id == 0 {
            let amount = remaining.min(catalog::max_stack(recipe.output.id));
            *slot = ItemStack {
                count: amount,
                ..recipe.output
            };
            remaining -= amount;
        }
        if remaining == 0 {
            return Some(next);
        }
    }
    None
}
impl Game {
    pub(super) fn craft(&mut self, id: ConnectionId, request: CraftingEvent) {
        if self.craft_anvil(id, &request) {
            return;
        }
        let player = self.players.get_mut(&id).expect("jogador existe");
        player.actions.refill(self.now);
        let mut next = None;
        if request.window == 0
            && player.actions.spend(1.0)
            && let Some(recipe) = self
                .recipes
                .iter()
                .find(|recipe| recipe.uuid == request.uuid)
        {
            let table = recipe.width > 2 || recipe.height > 2;
            let table_valid = !table
                || player.workbench.is_some_and(|[x, y, z]| {
                    (0..128).contains(&y)
                        && player.position.distance_squared(Position {
                            x: x as f32 + 0.5,
                            y: y as f32 + 0.5,
                            z: z as f32 + 0.5,
                        }) <= 49.0
                        && self.world.block(x, y as u8, z).is_ok_and(|b| b.id == 58)
                });
            if table_valid {
                next = apply(&player.inventory, recipe, &request);
            }
        }
        let changes = next
            .as_ref()
            .map(|next| transactions::differences(&player.inventory, next));
        let next = if changes.as_ref().is_some_and(|changes| {
            self.authorize_inventory(id, aetheris_plugin_api::InventoryAction::Crafting, changes)
        }) {
            next
        } else {
            None
        };
        if let Some(next) = next {
            let player = self.players.get_mut(&id).expect("jogador existe");
            self.metrics.crafts.inc();
            player.inventory = next;
            let held = game::equipment(
                id.0,
                player.held_item(),
                player.hotbar[player.selected],
                player.selected as u8,
            );
            self.broadcast_others(id, held);
            self.checkpoint_inventory(id);
        } else {
            self.metrics.packets_rejected.inc();
            self.metrics.crafts_rejected.inc();
            if !self.send(
                id,
                game::text(self.locale.get("craft_rejected")).expect("mensagem limitada"),
            ) {
                self.kick(id, "overloaded");
                return;
            }
        }
        self.resync_inventory(id);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn request(recipe: &CraftingRecipe) -> CraftingEvent {
        CraftingEvent {
            window: 0,
            kind: u32::from(recipe.width != 0),
            uuid: recipe.uuid,
            input: recipe.input.clone(),
            output: vec![recipe.output],
        }
    }
    #[test]
    fn book_map_recipes_append_without_reassigning_published_recipe_uuids() {
        let recipes = recipes();
        assert_eq!(recipes.len(), 161);
        assert_eq!(recipes[157].output.id, 146);
        assert_eq!(&recipes[157].uuid[12..], &158u32.to_be_bytes());
        assert_eq!(
            recipes[158..]
                .iter()
                .map(|r| r.output.id)
                .collect::<Vec<_>>(),
            vec![395, 395, 389]
        );
        assert!(
            !recipes[..158]
                .iter()
                .any(|r| matches!(r.output.id, 395 | 389))
        );
    }
    #[test]
    fn every_recipe_uses_valid_items_and_consumes_exact_ingredients() {
        let book = recipes();
        assert!(book.len() > 90 && book.len() <= 256);
        assert!(game::crafting_data(&book).is_ok());
        for recipe in &book {
            assert!(catalog::allowed(recipe.output));
            assert!(recipe.input.iter().all(|i| catalog::allowed(*i)));
            let mut inv = [ItemStack::default(); 36];
            for (slot, item) in inv.iter_mut().zip(&recipe.input) {
                *slot = *item;
            }
            let result = apply(&inv, recipe, &request(recipe)).expect("materiais suficientes");
            assert_eq!(result.iter().filter(|i| i.id != 0).count(), 1);
            assert!(result.contains(&recipe.output));
        }
    }
    #[test]
    fn insufficient_materials_full_inventory_forged_output_and_grid_rollback() {
        let recipe = &recipes()[0];
        let mut inv = [stack(264, 64, 0); 36];
        inv[0] = stack(17, 2, 0);
        let before = inv;
        assert!(apply(&inv, recipe, &request(recipe)).is_none());
        assert_eq!(inv, before);
        inv[0].count = 1;
        assert_eq!(
            apply(&inv, recipe, &request(recipe)).unwrap()[0],
            recipe.output
        );
        let mut forged = request(recipe);
        forged.output[0].count = 64;
        assert!(apply(&inv, recipe, &forged).is_none());
        forged = request(recipe);
        forged.input[0].data = 1;
        assert!(apply(&inv, recipe, &forged).is_none());
        assert!(apply(&[ItemStack::default(); 36], recipe, &request(recipe)).is_none());
    }
    #[test]
    fn translated_mirrored_shapes_match_but_extra_materials_do_not() {
        let recipe = &recipes()[1];
        let mut input = vec![ItemStack::default(); 9];
        input[5] = stack(5, 1, 0);
        input[8] = stack(5, 1, 0);
        assert!(input_matches(recipe, &input));
        input[0] = stack(5, 1, 0);
        assert!(!input_matches(recipe, &input));
    }
}
