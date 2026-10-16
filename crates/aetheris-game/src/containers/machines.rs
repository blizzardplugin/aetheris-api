//! Automação finita, alquimia e estações; todas as diferenças consultam plugins antes do commit.
use super::*;
use aetheris_plugin_api::{GameplayEvent, WorldInventoryChange};
/// Controle de slot independente da proposta de transferência.
pub(super) fn accepts(
    kind: ContainerKind,
    slot: usize,
    item: ItemStack,
    before: ItemStack,
) -> bool {
    if item.id == 0 {
        return true;
    }
    match kind {
        ContainerKind::Brewing => {
            if slot < 3 {
                matches!(item.id, 373 | 438) && item.count == 1
            } else {
                matches!(
                    item.id,
                    372 | 353
                        | 414
                        | 378
                        | 382
                        | 375
                        | 370
                        | 377
                        | 349
                        | 396
                        | 376
                        | 331
                        | 348
                        | 289
                )
            }
        }
        ContainerKind::Enchanting => {
            if slot == 0 {
                catalog::durability(item.id).is_some() || item.id == 340
            } else {
                item.id == 351 && item.data == 4
            }
        }
        ContainerKind::Anvil if slot == 2 => {
            item.id == before.id && item.data == before.data && item.count <= before.count
        }
        _ => true,
    }
}
/// Receitas antigas, sem slot de blaze fuel introduzido em outra versão.
pub(super) fn brew(bottle: ItemStack, ingredient: ItemStack) -> Option<ItemStack> {
    if bottle.id != 373 {
        return None;
    }
    let meta = bottle.data;
    if ingredient.id == 289 && meta >= 5 {
        return Some(ItemStack {
            name: [0; 32],
            enchantments: [0; 25],
            id: 438,
            count: 1,
            data: meta,
        });
    }
    let result = match (meta, ingredient.id, ingredient.data) {
        (0, 372, 0) => 4,
        (0, 376, 0) => 34,
        (4, 353, 0) => 14,
        (4, 414, 0) => 9,
        (4, 378, 0) => 12,
        (4, 382, 0) => 21,
        (4, 375, 0) => 25,
        (4, 370, 0) => 28,
        (4, 377, 0) => 31,
        (4, 349, 3) => 19,
        (4, 396, 0) => 5,
        (5, 376, 0) => 7,
        (6, 376, 0) => 8,
        (21 | 25, 376, 0) => 23,
        (22 | 27, 376, 0) => 24,
        (9 | 11 | 14 | 16, 376, 0) => 17,
        (10 | 15, 376, 0) => 18,
        (5, 331, 0) => 6,
        (7, 331, 0) => 8,
        (9, 331, 0) => 10,
        (12, 331, 0) => 13,
        (14, 331, 0) => 15,
        (17, 331, 0) => 18,
        (19, 331, 0) => 20,
        (25, 331, 0) => 26,
        (28, 331, 0) => 29,
        (31, 331, 0) => 32,
        (34, 331, 0) => 35,
        (9, 348, 0) => 11,
        (14, 348, 0) => 16,
        (21, 348, 0) => 22,
        (23, 348, 0) => 24,
        (25, 348, 0) => 27,
        (28, 348, 0) => 30,
        (31, 348, 0) => 33,
        _ => return None,
    };
    Some(ItemStack {
        data: result,
        ..bottle
    })
}
impl Game {
    pub(in crate::containers) fn world_inventory_allowed(
        &mut self,
        changes: &[WorldInventoryChange],
    ) -> bool {
        let event = GameplayEvent::WorldTransaction { changes };
        if event.payload().is_err() {
            return false;
        }
        let mut native = WorldInventoryEvent {
            changes: changes.to_vec(),
            cancelled: false,
        };
        let report = self.events.world_inventory.dispatch(&mut native);
        native.cancelled |= !report.failures.is_empty();
        self.report(report);
        !self.wasm_cancelled(&event, native.cancelled)
    }
    pub(in crate::containers) fn commit_machine_items(
        &mut self,
        proposals: &[([i32; 3], Vec<aetheris_storage::StoredItem>)],
    ) -> bool {
        let mut changes = Vec::new();
        for (position, items) in proposals {
            let Some(c) = self.container_at(*position) else {
                return false;
            };
            if c.items.len() != items.len() {
                return false;
            }
            for (slot, (before, after)) in c.items.iter().zip(items).enumerate() {
                if before != after {
                    changes.push(WorldInventoryChange {
                        position: *position,
                        slot: slot as u8,
                        before: transactions::item(inventory::item(*before)),
                        after: transactions::item(inventory::item(*after)),
                    });
                }
            }
        }
        if changes.is_empty() || !self.world_inventory_allowed(&changes) {
            return false;
        }
        for (position, items) in proposals {
            self.container_at_mut(*position)
                .expect("recipiente validado")
                .items = items.clone();
            self.touch_container(*position);
            self.notify_container(*position);
        }
        true
    }
    fn powered(&mut self, position: [i32; 3]) -> bool {
        let [x, y, z] = position;
        [
            (-1, 0, 0),
            (1, 0, 0),
            (0, -1, 0),
            (0, 1, 0),
            (0, 0, -1),
            (0, 0, 1),
        ]
        .into_iter()
        .any(|(dx, dy, dz)| {
            let ny = y + dy;
            (0..128).contains(&ny)
                && self
                    .world
                    .block(x + dx, ny as u8, z + dz)
                    .is_ok_and(|b| b.id == 152 || (b.id == 69 && b.data & 8 != 0))
        })
    }
    fn move_machine_one(&mut self, source: [i32; 3], target: [i32; 3], pull: bool) -> bool {
        let Some(a) = self.container_at(source).cloned() else {
            return false;
        };
        let Some(b) = self.container_at(target).cloned() else {
            return false;
        };
        if source == target
            || matches!(a.kind, ContainerKind::Anvil | ContainerKind::Enchanting)
            || matches!(b.kind, ContainerKind::Anvil | ContainerKind::Enchanting)
        {
            return false;
        }
        for (from, stored) in a.items.iter().copied().enumerate() {
            if stored.id == 0 || (a.kind == ContainerKind::Furnace && from != 2) {
                continue;
            }
            for to in 0..b.items.len() {
                let before = inventory::item(b.items[to]);
                let mut item = inventory::item(stored);
                item.count = 1;
                if b.kind == ContainerKind::Furnace
                    && (to == 2
                        || (to == 0 && furnace::smelt(item).is_none())
                        || (to == 1 && furnace::fuel(item).is_none()))
                {
                    continue;
                }
                if !accepts(b.kind, to, item, before) || (b.kind == ContainerKind::Anvil && to == 2)
                {
                    continue;
                }
                if before.id != 0
                    && (before.identity() != item.identity()
                        || before.count >= catalog::max_stack(item.id))
                {
                    continue;
                }
                let mut ai = a.items.clone();
                let mut bi = b.items.clone();
                ai[from].count -= 1;
                if ai[from].count == 0 {
                    ai[from] = Default::default();
                }
                bi[to] = inventory::stored(ItemStack {
                    count: before.count + 1,
                    ..item
                });
                let _ = pull;
                return self.commit_machine_items(&[(source, ai), (target, bi)]);
            }
        }
        false
    }
    fn hopper(&mut self, position: [i32; 3]) {
        if self.powered(position) {
            return;
        }
        let Some(c) = self.container_at(position).cloned() else {
            return;
        };
        if c.burn > 0 {
            self.container_at_mut(position)
                .expect("recipiente existe")
                .burn -= 1;
            self.touch_container(position);
            return;
        }
        let [x, y, z] = position;
        let facing = self.world.block(x, y as u8, z).map_or(0, |b| b.data & 7);
        let (dx, dy, dz) = match facing {
            2 => (0, 0, -1),
            3 => (0, 0, 1),
            4 => (-1, 0, 0),
            5 => (1, 0, 0),
            _ => (0, -1, 0),
        };
        let mut moved = self.move_machine_one(position, [x + dx, y + dy, z + dz], false);
        moved |= self.move_machine_one([x, y + 1, z], position, true);
        if !moved
            && self
                .world
                .block(x, (y + 1).min(127) as u8, z)
                .is_ok_and(|b| !aetheris_world::blocks::collides(b, [0.0; 3], [1.0; 3]))
        {
            let item = self
                .dynamics
                .entities
                .values()
                .find(|e| {
                    e.kind == 0
                        && e.delay == 0
                        && (e.position[0] - x as f32 - 0.5).abs() < 0.6
                        && (e.position[2] - z as f32 - 0.5).abs() < 0.6
                        && e.position[1] >= y as f32 + 0.5
                        && e.position[1] < y as f32 + 2.0
                })
                .cloned();
            if let Some(entity) = item {
                let mut items: Vec<_> = self
                    .container_at(position)
                    .expect("recipiente existe")
                    .items
                    .iter()
                    .copied()
                    .map(inventory::item)
                    .collect();
                if insert(&mut items, inventory::item(entity.item))
                    && self.commit_machine_items(&[(
                        position,
                        items.into_iter().map(inventory::stored).collect(),
                    )])
                {
                    self.remove_world_entity(entity.id);
                    moved = true;
                }
            }
        }
        if moved {
            self.container_at_mut(position)
                .expect("recipiente existe")
                .burn = 8;
            self.touch_container(position);
        }
    }
    fn brewing(&mut self, position: [i32; 3]) {
        let c = self
            .container_at(position)
            .expect("recipiente existe")
            .clone();
        let ingredient = inventory::item(c.items[3]);
        let outputs: Vec<_> = c.items[..3]
            .iter()
            .copied()
            .map(inventory::item)
            .map(|i| brew(i, ingredient))
            .collect();
        if outputs.iter().all(Option::is_none) {
            if c.cook != 0 {
                self.container_at_mut(position)
                    .expect("recipiente existe")
                    .cook = 0;
                self.touch_container(position);
            }
            return;
        }
        if c.cook < 399 {
            self.container_at_mut(position)
                .expect("recipiente existe")
                .cook += 1;
            self.touch_container(position);
            if self.tick.is_multiple_of(20) {
                self.notify_container(position);
            }
        } else {
            let mut items = c.items;
            for (slot, result) in outputs.into_iter().enumerate() {
                if let Some(result) = result {
                    items[slot] = inventory::stored(result);
                }
            }
            items[3].count -= 1;
            if items[3].count == 0 {
                items[3] = Default::default();
            }
            if self.commit_machine_items(&[(position, items)]) {
                self.container_at_mut(position)
                    .expect("recipiente existe")
                    .cook = 0;
                self.touch_container(position);
            }
        }
    }
    /// Aciona dispenser/dropper como uma borda de sinal, reutilizável por hosts de redstone.
    pub fn activate_dispenser(&mut self, position: [i32; 3]) -> bool {
        let Some(c) = self.container_at(position).cloned() else {
            return false;
        };
        if !matches!(c.kind, ContainerKind::Dispenser | ContainerKind::Dropper) {
            return false;
        }
        let Some(slot) = (0..9)
            .map(|i| (i + usize::from(c.cook)) % 9)
            .find(|i| c.items[*i].id != 0)
        else {
            return false;
        };
        let [x, y, z] = position;
        let facing = self.world.block(x, y as u8, z).map_or(0, |b| b.data & 7);
        let (dx, dy, dz) = match facing {
            0 => (0, -1, 0),
            1 => (0, 1, 0),
            2 => (0, 0, -1),
            3 => (0, 0, 1),
            4 => (-1, 0, 0),
            _ => (1, 0, 0),
        };
        let target = [x + dx, y + dy, z + dz];
        if self.container_at(target).is_some() {
            return self.move_machine_one(position, target, false);
        }
        if self.dynamics.entities.len() >= aetheris_storage::MAX_ENTITIES {
            return false;
        }
        let held = inventory::item(c.items[slot]);
        let item = ItemStack { count: 1, ..held };
        let at = Position {
            x: x as f32 + 0.5 + dx as f32 * 0.7,
            y: y as f32 + 0.5 + dy as f32 * 0.7,
            z: z as f32 + 0.5 + dz as f32 * 0.7,
        };
        if !self.world.contains(ChunkPos::from_block(
            at.x.floor() as i32,
            at.z.floor() as i32,
        )) {
            return false;
        }
        let mut items = c.items.clone();
        items[slot].count -= 1;
        if items[slot].count == 0 {
            items[slot] = Default::default();
        }
        let changes = [WorldInventoryChange {
            position,
            slot: slot as u8,
            before: transactions::item(held),
            after: transactions::item(inventory::item(items[slot])),
        }];
        if !self.world_inventory_allowed(&changes) {
            return false;
        }
        let kind = if c.kind == ContainerKind::Dispenser {
            match item.id {
                262 => 80,
                332 => 81,
                344 => 82,
                438 => 86,
                _ => 0,
            }
        } else {
            0
        };
        let motion = [dx as f32 * 0.5, dy as f32 * 0.5 + 0.1, dz as f32 * 0.5];
        if let Some(entity) = self.new_entity(kind, [at.x, at.y, at.z], motion, item, 0) {
            if kind == 80 {
                self.dynamics
                    .entities
                    .get_mut(&entity)
                    .expect("projétil criado")
                    .health = 3;
            }
            self.container_at_mut(position)
                .expect("recipiente existe")
                .items = items;
            self.container_at_mut(position)
                .expect("recipiente existe")
                .cook = ((slot + 1) % 9) as u16;
            self.touch_container(position);
            self.notify_container(position);
            true
        } else {
            false
        }
    }
    pub(crate) fn toggle_lever(&mut self, id: ConnectionId, position: [i32; 3]) -> bool {
        let [x, y, z] = position;
        if !(1..128).contains(&y) {
            return false;
        }
        let Ok(block) = self.world.block(x, y as u8, z) else {
            return false;
        };
        if block.id != 69 {
            return false;
        }
        if !self.action_allowed(id, x, y as u8, z) {
            return true;
        }
        let mut event = BlockPlaceEvent {
            block: 69,
            player: id.0,
            position,
            cancelled: false,
        };
        let report = self.events.block_place.dispatch(&mut event);
        event.cancelled |= !report.failures.is_empty();
        self.report(report);
        if self.wasm_cancelled(
            &GameplayEvent::BlockPlace {
                player: PlayerHandle::new(id.0).expect("conexão válida"),
                position,
                block: 69,
            },
            event.cancelled,
        ) {
            return true;
        }
        let updated = Block {
            id: 69,
            data: block.data ^ 8,
        };
        if self.world.set_block(x, y as u8, z, updated).is_ok() {
            self.wire.remove(&ChunkPos::from_block(x, z));
            self.publish_block(x, y as u8, z, updated, None);
        }
        true
    }
    pub(in crate::containers) fn tick_machines(&mut self) {
        let mut positions: Vec<_> = self
            .containers
            .values()
            .flatten()
            .filter(|c| {
                matches!(
                    c.kind,
                    ContainerKind::Hopper
                        | ContainerKind::Brewing
                        | ContainerKind::Dispenser
                        | ContainerKind::Dropper
                )
            })
            .map(|c| c.position)
            .collect();
        positions.sort();
        if let Some(cursor) = self.machine_cursor {
            let split = positions.partition_point(|p| *p <= cursor);
            positions.rotate_left(split);
        }
        for position in positions.into_iter().take(64) {
            self.machine_cursor = Some(position);
            if !self
                .world
                .contains(ChunkPos::from_block(position[0], position[2]))
            {
                continue;
            }
            let Some(kind) = self.container_at(position).map(|c| c.kind) else {
                continue;
            };
            match kind {
                ContainerKind::Hopper => self.hopper(position),
                ContainerKind::Brewing => self.brewing(position),
                ContainerKind::Dispenser | ContainerKind::Dropper => {
                    let powered = self.powered(position);
                    let previous = self
                        .container_at(position)
                        .expect("recipiente existe")
                        .burn_total
                        != 0;
                    if powered && !previous {
                        self.activate_dispenser(position);
                    }
                    if powered != previous {
                        self.container_at_mut(position)
                            .expect("recipiente existe")
                            .burn_total = u16::from(powered);
                        self.touch_container(position);
                    }
                }
                _ => {}
            }
        }
    }
}
