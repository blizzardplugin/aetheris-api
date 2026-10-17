//! Fundição autoritativa com orçamento de atualização e progresso persistente.
use super::*;
const COOK_TICKS: u16 = 200;
const UPDATE_BUDGET: usize = 64;
const MAX_CATCHUP: u64 = 20;
// Result XP is expressed in thousandths to avoid float drift.
const SMELTING: &[(u16, Option<u16>, u16, u16, u16)] = &[
    (4, Some(0), 1, 0, 100),
    (12, None, 20, 0, 100),
    (14, Some(0), 266, 0, 1000),
    (15, Some(0), 265, 0, 700),
    (16, Some(0), 263, 0, 100),
    (17, None, 263, 1, 150),
    (162, None, 263, 1, 150),
    (21, Some(0), 351, 4, 200),
    (56, Some(0), 264, 0, 1000),
    (73, Some(0), 331, 0, 700),
    (81, Some(0), 351, 2, 200),
    (82, Some(0), 172, 0, 350),
    (87, Some(0), 405, 0, 100),
    (98, Some(0), 98, 2, 100),
    (129, Some(0), 388, 0, 1000),
    (153, Some(0), 406, 0, 200),
    (319, Some(0), 320, 0, 350),
    (363, Some(0), 364, 0, 350),
    (365, Some(0), 366, 0, 350),
    (349, Some(0), 350, 0, 350),
    (349, Some(1), 350, 1, 350),
    (460, Some(1), 463, 1, 350),
    (392, Some(0), 393, 0, 350),
    (411, Some(0), 412, 0, 350),
    (423, Some(0), 424, 0, 350),
    (337, Some(0), 336, 0, 300),
    (40, Some(0), 351, 1, 100),
];
pub(crate) fn recipes() -> Vec<game::FurnaceRecipe> {
    SMELTING
        .iter()
        .map(|&(input, data, id, meta, _)| game::FurnaceRecipe {
            input,
            data,
            output: ItemStack {
                id,
                count: 1,
                data: meta,
                ..Default::default()
            },
        })
        .collect()
}
pub(super) fn smelt(input: ItemStack) -> Option<ItemStack> {
    if !catalog::allowed(input) {
        return None;
    }
    let &(_, _, id, data, _) = SMELTING
        .iter()
        .find(|&&(id, data, _, _, _)| id == input.id && data.is_none_or(|v| v == input.data))?;
    Some(ItemStack {
        id,
        count: 1,
        data,
        ..Default::default()
    })
}
/// Legacy per-extracted-item experience: fraction rounds up with its probability.
/// The roll is only used after the inventory transaction has been authorized.
pub(crate) fn extracted_experience(output: ItemStack, count: u8, roll: u16) -> u32 {
    let Some(&(_, _, _, _, milli)) = SMELTING
        .iter()
        .find(|&&(_, _, id, data, _)| id == output.id && data == output.data)
    else {
        return 0;
    };
    let total = u32::from(milli) * u32::from(count);
    total / 1000 + u32::from(u32::from(roll % 1000) < total % 1000)
}
pub(super) fn fuel(item: ItemStack) -> Option<u16> {
    if !catalog::allowed(item) {
        return None;
    }
    match (item.id, item.data) {
        (263, 0 | 1) => Some(1600),
        (173, 0) => Some(16000),
        (
            5
            | 17
            | 25
            | 47
            | 53
            | 54
            | 58
            | 72
            | 85
            | 96
            | 107
            | 134..=136
            | 146
            | 151
            | 162..=164
            | 178
            | 183..=187,
            _,
        ) => Some(300),
        (280, 0) | (6, 0..=5) => Some(100),
        (158, _) => Some(150),
        (268..=271 | 290, _) => Some(200),
        (325, 10) => Some(20000),
        (369, 0) => Some(2400),
        _ => None,
    }
}
pub(crate) fn extractable(slot: usize, item: aetheris_storage::StoredItem) -> bool {
    slot == 2 || (slot == 1 && item.id == 325 && item.data == 0)
}
pub(crate) fn insertable(source: [i32; 3], target: [i32; 3], slot: usize, item: ItemStack) -> bool {
    if source[1] > target[1] {
        slot == 0 && smelt(item).is_some()
    } else if source[1] == target[1] {
        slot == 1 && fuel(item).is_some()
    } else {
        false
    }
}
fn step(container: &mut BlockContainer) -> bool {
    let before = container.clone();
    let input = inventory::item(container.items[0]);
    let output = inventory::item(container.items[2]);
    let result = smelt(input);
    let can_smelt = result.is_some_and(|r| {
        output.id == 0
            || (output.identity() == r.identity() && output.count < catalog::max_stack(r.id))
    });
    if container.burn == 0
        && can_smelt
        && let Some(duration) = fuel(inventory::item(container.items[1]))
    {
        container.burn = duration;
        container.burn_total = duration;
        let slot = &mut container.items[1];
        if slot.id == 325 {
            *slot = aetheris_storage::StoredItem {
                properties: Default::default(),
                repair_cost: 0,
                name: [0; 32],
                enchantments: [0; 25],
                id: 325,
                count: 1,
                data: 0,
            };
        } else {
            slot.count -= 1;
            if slot.count == 0 {
                *slot = Default::default();
            }
        }
    }
    if container.burn > 0 {
        container.burn -= 1;
        if can_smelt {
            container.cook += 1;
            if container.cook == COOK_TICKS {
                container.cook = 0;
                let slot = &mut container.items[0];
                slot.count -= 1;
                if slot.count == 0 {
                    *slot = Default::default();
                }
                let result = result.expect("receita disponível");
                container.items[2] = inventory::stored(ItemStack {
                    count: output.count + 1,
                    ..result
                });
            }
        } else {
            container.cook = 0;
        }
    } else if can_smelt {
        container.cook = container.cook.saturating_sub(2);
    } else {
        container.cook = 0;
    }
    *container != before
}
impl Game {
    pub(in crate::containers) fn tick_furnaces(&mut self) {
        use std::ops::Bound::{Excluded, Unbounded};
        let positions: Vec<_> = if let Some(cursor) = self.furnace_cursor {
            self.furnace_positions
                .range((Excluded(cursor), Unbounded))
                .chain(self.furnace_positions.range(..=cursor))
                .take(UPDATE_BUDGET)
                .copied()
                .collect()
        } else {
            self.furnace_positions
                .iter()
                .take(UPDATE_BUDGET)
                .copied()
                .collect()
        };
        self.furnace_clock.retain(|position, _| {
            self.world
                .contains(ChunkPos::from_block(position[0], position[2]))
        });
        for position in positions {
            if !self
                .world
                .contains(ChunkPos::from_block(position[0], position[2]))
            {
                self.furnace_clock.remove(&position);
                continue;
            }
            if self.piston_motion_busy(position) {
                self.furnace_clock.insert(position, self.tick);
                continue;
            }
            self.furnace_cursor = Some(position);
            let last = self
                .furnace_clock
                .insert(position, self.tick)
                .unwrap_or(self.tick.saturating_sub(1));
            let ticks = self.tick.saturating_sub(last).min(MAX_CATCHUP);
            let Some(before) = self.container_at(position).cloned() else {
                continue;
            };
            let mut next = before.clone();
            for _ in 0..ticks {
                step(&mut next);
            }
            let changed = next != before;
            let burning = next.burn > 0;
            let smelted = next.items[0] != before.items[0];
            let changes: Vec<_> = before
                .items
                .iter()
                .zip(&next.items)
                .enumerate()
                .filter_map(|(slot, (a, b))| {
                    (a != b).then_some(aetheris_plugin_api::WorldInventoryChange {
                        position,
                        slot: slot as u8,
                        before: transactions::item(inventory::item(*a)),
                        after: transactions::item(inventory::item(*b)),
                    })
                })
                .collect();
            if !changes.is_empty() && !self.world_inventory_allowed(&changes) {
                continue;
            }
            if changed {
                *self.container_at_mut(position).expect("resident furnace") = next;
                self.touch_container(position);
            }
            let [x, y, z] = position;
            if let Ok(block) = self.world.block(x, y as u8, z) {
                let id = if burning { 62 } else { 61 };
                if block.id != id {
                    let next = Block {
                        id,
                        data: block.data,
                    };
                    if self.world.set_block(x, y as u8, z, next).is_ok() {
                        self.wire.remove(&ChunkPos::from_block(x, z));
                        self.publish_block(x, y as u8, z, next, None);
                    }
                }
            }
            if changed && (smelted || self.tick.is_multiple_of(4)) {
                self.notify_container(position);
            }
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn container() -> BlockContainer {
        let mut c = BlockContainer::empty([2, 4, 2], ContainerKind::Furnace);
        c.items[0] = inventory::stored(ItemStack {
            properties: Default::default(),
            repair_cost: 0,
            name: [0; 32],
            enchantments: [0; 25],
            id: 15,
            count: 2,
            data: 0,
        });
        c.items[1] = inventory::stored(ItemStack {
            properties: Default::default(),
            repair_cost: 0,
            name: [0; 32],
            enchantments: [0; 25],
            id: 263,
            count: 1,
            data: 0,
        });
        c
    }
    #[test]
    fn smelting_consumes_one_fuel_and_item_only_at_completion() {
        let mut c = container();
        for _ in 0..199 {
            step(&mut c);
        }
        assert_eq!(c.items[0].count, 2);
        assert_eq!(c.items[1].id, 0);
        assert_eq!(c.items[2].id, 0);
        step(&mut c);
        assert_eq!(c.items[0].count, 1);
        assert_eq!(
            c.items[2],
            inventory::stored(ItemStack {
                properties: Default::default(),
                repair_cost: 0,
                name: [0; 32],
                enchantments: [0; 25],
                id: 265,
                count: 1,
                data: 0
            })
        );
        for _ in 0..200 {
            step(&mut c);
        }
        assert_eq!(c.items[0].id, 0);
        assert_eq!(c.items[2].count, 2);
    }
    #[test]
    fn blocked_output_never_consumes_new_fuel_and_lava_leaves_bucket() {
        let mut c = container();
        c.items[2] = inventory::stored(ItemStack {
            properties: Default::default(),
            repair_cost: 0,
            name: [0; 32],
            enchantments: [0; 25],
            id: 265,
            count: 64,
            data: 0,
        });
        assert!(!step(&mut c));
        assert_eq!(c.items[1].count, 1);
        c.items[2] = Default::default();
        c.items[1] = inventory::stored(ItemStack {
            properties: Default::default(),
            repair_cost: 0,
            name: [0; 32],
            enchantments: [0; 25],
            id: 325,
            count: 1,
            data: 10,
        });
        step(&mut c);
        assert_eq!(
            c.items[1],
            inventory::stored(ItemStack {
                properties: Default::default(),
                repair_cost: 0,
                name: [0; 32],
                enchantments: [0; 25],
                id: 325,
                count: 1,
                data: 0
            })
        );
        assert_eq!(c.burn, 19999);
    }
    #[test]
    fn all_recipes_smelt_announced_variants_and_have_consistent_experience() {
        let recipes = recipes();
        assert_eq!(recipes.len(), 27);
        for (recipe, &(_, _, _, _, xp)) in recipes.iter().zip(SMELTING) {
            assert!(catalog::allowed(recipe.output));
            let mut matched = 0;
            for data in 0..32 {
                let input = ItemStack {
                    id: recipe.input,
                    count: 1,
                    data,
                    ..Default::default()
                };
                if catalog::allowed(input) && recipe.data.is_none_or(|d| d == data) {
                    assert_eq!(smelt(input), Some(recipe.output));
                    let mut c = container();
                    c.items[0] = inventory::stored(input);
                    c.cook = 199;
                    step(&mut c);
                    assert_eq!(inventory::item(c.items[2]), recipe.output);
                    assert_eq!(c.items[0].id, 0);
                    matched += 1;
                }
            }
            assert!(matched > 0, "unreachable input {}", recipe.input);
            for count in [1, 3, 10, 64] {
                let total = u32::from(xp) * u32::from(count);
                assert_eq!(
                    extracted_experience(recipe.output, count, 999),
                    total / 1000
                );
                assert_eq!(
                    extracted_experience(recipe.output, count, 0),
                    total.div_ceil(1000)
                );
            }
        }
        for (id, data) in [(5, 0), (349, 2), (349, 3), (460, 0), (17, 4), (98, 1)] {
            assert!(
                smelt(ItemStack {
                    id,
                    count: 1,
                    data,
                    ..Default::default()
                })
                .is_none()
            );
        }
    }
    #[test]
    fn fuels_are_bounded_valid_and_automation_obeys_furnace_faces() {
        for (id, data, ticks) in [
            (263, 1, 1600),
            (173, 0, 16000),
            (5, 5, 300),
            (162, 1, 300),
            (158, 5, 150),
            (280, 0, 100),
            (6, 5, 100),
            (268, 59, 200),
            (369, 0, 2400),
            (325, 10, 20000),
        ] {
            assert_eq!(
                fuel(ItemStack {
                    id,
                    count: 1,
                    data,
                    ..Default::default()
                }),
                Some(ticks)
            );
        }
        for (id, data) in [(325, 0), (325, 8), (126, 0), (5, 6), (263, 2)] {
            assert!(
                fuel(ItemStack {
                    id,
                    count: 1,
                    data,
                    ..Default::default()
                })
                .is_none()
            );
        }
        let ore = inventory::item(container().items[0]);
        let coal = inventory::item(container().items[1]);
        assert!(insertable([2, 5, 2], [2, 4, 2], 0, ore));
        assert!(!insertable([2, 5, 2], [2, 4, 2], 1, coal));
        assert!(insertable([3, 4, 2], [2, 4, 2], 1, coal));
        assert!(!insertable([3, 4, 2], [2, 4, 2], 0, ore));
        assert!(!insertable([2, 3, 2], [2, 4, 2], 1, coal));
        assert!(!extractable(0, container().items[0]));
        assert!(!extractable(1, container().items[1]));
        assert!(extractable(
            1,
            aetheris_storage::StoredItem {
                id: 325,
                count: 1,
                ..Default::default()
            }
        ));
    }
    #[test]
    fn fuel_exhaustion_decays_progress_and_blocking_resets_without_consuming_input() {
        let mut c = container();
        c.items[1] = Default::default();
        c.burn = 1;
        c.cook = 100;
        step(&mut c);
        assert_eq!((c.burn, c.cook), (0, 101));
        step(&mut c);
        assert_eq!(c.cook, 99);
        c.items[2] = aetheris_storage::StoredItem {
            id: 265,
            count: 64,
            ..Default::default()
        };
        step(&mut c);
        assert_eq!(c.cook, 0);
        assert_eq!(c.items[0].count, 2);
    }
    #[test]
    fn world_listener_veto_pauses_complete_smelt_and_each_tick_is_applied_once() {
        let (_dir, mut game, _side) = crate::tests::setup();
        let pos = [2, 4, 2];
        game.world
            .set_block(2, 4, 2, Block { id: 61, data: 0 })
            .unwrap();
        game.add_container(pos, ContainerKind::Furnace);
        *game.container_at_mut(pos).unwrap() = container();
        game.container_at_mut(pos).unwrap().cook = 199;
        let before = game.container_at(pos).unwrap().clone();
        game.events
            .world_inventory
            .register(aetheris_plugin_api::PluginId(1801), 0, false, |event| {
                event.cancelled = true;
                Ok(())
            })
            .unwrap();
        game.tick_furnaces();
        assert_eq!(game.container_at(pos), Some(&before));
        game.events
            .world_inventory
            .remove_owner(aetheris_plugin_api::PluginId(1801));
        game.tick += 1;
        game.tick_furnaces();
        assert_eq!(game.container_at(pos).unwrap().items[2].count, 1);
        let after = game.container_at(pos).unwrap().clone();
        game.tick_furnaces();
        assert_eq!(game.container_at(pos), Some(&after));
        let mut items = after.items;
        items[0].id = 14;
        game.container_at_mut(pos).unwrap().cook = 150;
        game.set_machine_items(pos, items);
        assert_eq!(game.container_at(pos).unwrap().cook, 0);
        game.shutdown().unwrap();
    }
    #[test]
    fn unloaded_chunks_pause_and_catchup_is_bounded_with_persistent_progress() {
        let (dir, mut game, _side) = crate::tests::setup();
        let pos = [2, 4, 2];
        game.world
            .set_block(2, 4, 2, Block { id: 61, data: 0 })
            .unwrap();
        game.add_container(pos, ContainerKind::Furnace);
        *game.container_at_mut(pos).unwrap() = container();
        game.tick += 1;
        game.tick_furnaces();
        assert_eq!(game.container_at(pos).unwrap().cook, 1);
        let resident = std::mem::replace(
            &mut game.world,
            aetheris_world::World::new(4 * 1024 * 1024).unwrap(),
        );
        game.tick += 500;
        game.tick_furnaces();
        assert_eq!(game.container_at(pos).unwrap().cook, 1);
        game.world = resident;
        game.tick += 1;
        game.tick_furnaces();
        assert_eq!(game.container_at(pos).unwrap().cook, 2);
        game.tick += 100;
        game.tick_furnaces();
        assert_eq!(game.container_at(pos).unwrap().cook, 22);
        let expected = game.container_at(pos).unwrap().clone();
        game.shutdown().unwrap();
        drop(game);
        let store = ChunkStore::open(&dir.path().join("world"), 0).unwrap();
        assert_eq!(
            store.load_containers(ChunkPos { x: 0, z: 0 }).unwrap(),
            vec![expected]
        );
    }
}
