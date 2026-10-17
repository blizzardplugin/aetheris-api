//! Fundição autoritativa com orçamento de atualização e progresso persistente.
use super::*;
const COOK_TICKS: u16 = 200;
const UPDATE_BUDGET: usize = 64;
const MAX_CATCHUP: u64 = 20;
pub(super) fn smelt(input: ItemStack) -> Option<ItemStack> {
    let (id, data) = match (input.id, input.data) {
        (4, 0) => (1, 0),
        (12, 0 | 1) => (20, 0),
        (14, 0) => (266, 0),
        (15, 0) => (265, 0),
        (16, 0) => (263, 0),
        (17, 0..=15) | (162, 0..=7) => (263, 1),
        (56, 0) => (264, 0),
        (73 | 74, 0) => (331, 0),
        (81, 0) => (351, 2),
        (87, 0) => (405, 0),
        (129, 0) => (388, 0),
        (153, 0) => (406, 0),
        (319, 0) => (320, 0),
        (363, 0) => (364, 0),
        (365, 0) => (366, 0),
        (349, 0) => (350, 0),
        (349, 1) => (350, 1),
        (392, 0) => (393, 0),
        (411, 0) => (412, 0),
        (423, 0) => (424, 0),
        (337, 0) => (336, 0),
        _ => return None,
    };
    Some(ItemStack {
        properties: Default::default(),
        repair_cost: 0,
        name: [0; 32],
        enchantments: [0; 25],
        id,
        count: 1,
        data,
    })
}
pub(super) fn fuel(item: ItemStack) -> Option<u16> {
    match (item.id, item.data) {
        (263, 0 | 1) => Some(1600),
        (173, 0) => Some(16000),
        (5 | 17 | 54 | 58 | 85 | 107 | 134..=136 | 162..=164, _) => Some(300),
        (280, 0) | (6, 0..=5) => Some(100),
        (126 | 158, _) => Some(150),
        (268..=271 | 290, _) => Some(200),
        (325, 10) => Some(20000),
        _ => None,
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
            let Some(container) = self.container_at_mut(position) else {
                continue;
            };
            let old_input = container.items[0];
            let mut changed = false;
            for _ in 0..ticks {
                changed |= step(container);
            }
            let burning = container.burn > 0;
            let smelted = container.items[0] != old_input;
            if changed {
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
}
