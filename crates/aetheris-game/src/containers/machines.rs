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
            properties: Default::default(),
            repair_cost: 0,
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
    pub(crate) fn world_inventory_allowed(&mut self, changes: &[WorldInventoryChange]) -> bool {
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
    pub(crate) fn commit_machine_items(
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
            self.set_machine_items(*position, items.clone());
            self.touch_container(*position);
            self.notify_container(*position);
        }
        true
    }
    pub(crate) fn set_machine_items(
        &mut self,
        position: [i32; 3],
        items: Vec<aetheris_storage::StoredItem>,
    ) {
        let c = self
            .container_at_mut(position)
            .expect("validated container");
        if c.kind == ContainerKind::Furnace
            && (c.items[0].id != items[0].id || c.items[0].data != items[0].data)
        {
            c.cook = 0;
        }
        c.items = items;
    }
    fn powered(&mut self, position: [i32; 3]) -> bool {
        self.redstone_power(position).is_some_and(|v| v > 0)
    }
    fn move_machine_one(
        &mut self,
        source: [i32; 3],
        target: [i32; 3],
        pull: bool,
        source_slot: Option<usize>,
    ) -> bool {
        if self.piston_motion_busy(source) || self.piston_motion_busy(target) {
            return false;
        }
        if self.container_at(source).is_none() || self.container_at(target).is_none() {
            return self.move_cart_machine_one(source, target, source_slot);
        }
        let a = self.container_at(source).unwrap().clone();
        let b = self.container_at(target).unwrap().clone();
        if source == target
            || matches!(
                a.kind,
                ContainerKind::Anvil | ContainerKind::Enchanting | ContainerKind::ItemFrame
            )
            || matches!(
                b.kind,
                ContainerKind::Anvil | ContainerKind::Enchanting | ContainerKind::ItemFrame
            )
        {
            return false;
        }
        for (from, stored) in a.items.iter().copied().enumerate() {
            if source_slot.is_some_and(|slot| slot != from)
                || stored.id == 0
                || (a.kind == ContainerKind::Furnace && !furnace::extractable(from, stored))
            {
                continue;
            }
            for to in 0..b.items.len() {
                let before = inventory::item(b.items[to]);
                let mut item = inventory::item(stored);
                item.count = 1;
                if b.kind == ContainerKind::Furnace
                    && !furnace::insertable(source, target, to, item)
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
        let mut moved = self.move_machine_one(position, [x + dx, y + dy, z + dz], false, None);
        moved |= self.move_machine_one([x, y + 1, z], position, true, None);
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
        if self.piston_motion_busy(position) {
            return false;
        }
        let Some(c) = self.container_at(position).cloned() else {
            return false;
        };
        if !matches!(c.kind, ContainerKind::Dispenser | ContainerKind::Dropper) {
            return false;
        }
        let nonempty: Vec<_> = (0..9).filter(|i| c.items[*i].id != 0).collect();
        let Some(&slot) = nonempty.get((random::next() % nonempty.len().max(1) as u64) as usize)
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
        if c.kind == ContainerKind::Dropper
            && (self.container_at(target).is_some() || self.cart_inventory_at(target).is_some())
        {
            return self.move_machine_one(position, target, false, Some(slot));
        }
        if let Some(result) = self.special_dispense(position, slot, target, [dx, dy, dz]) {
            return result;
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
            if self.piston_motion_busy(position) {
                continue;
            }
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
            if matches!(
                kind,
                ContainerKind::Hopper | ContainerKind::Dispenser | ContainerKind::Dropper
            ) && self.redstone_power(position).is_none()
            {
                continue;
            }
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
                    let remaining = self.container_at(position).expect("recipiente existe").burn;
                    if remaining > 0 {
                        self.container_at_mut(position).unwrap().burn = remaining - 1;
                        self.touch_container(position);
                        if remaining == 1 {
                            self.activate_dispenser(position);
                        }
                    }
                    if powered && !previous && remaining == 0 {
                        self.container_at_mut(position).unwrap().burn = 4;
                        self.touch_container(position);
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

impl Game {
    pub(crate) fn cart_inventory_at(&self, p: [i32; 3]) -> Option<u64> {
        self.dynamics
            .entities
            .values()
            .find(|e| {
                e.vehicle.as_ref().is_some_and(|v| !v.items.is_empty())
                    && (e.position[0] - p[0] as f32 - 0.5).abs() < 0.6
                    && (e.position[2] - p[2] as f32 - 0.5).abs() < 0.6
                    && e.position[1] >= p[1] as f32 - 0.1
                    && e.position[1] < p[1] as f32 + 1.0
            })
            .map(|e| e.id)
    }
    fn move_cart_machine_one(
        &mut self,
        source: [i32; 3],
        target: [i32; 3],
        source_slot: Option<usize>,
    ) -> bool {
        if source == target || self.piston_motion_busy(source) || self.piston_motion_busy(target) {
            return false;
        }
        let a = self.container_at(source).cloned();
        let b = self.container_at(target).cloned();
        let ac = if a.is_none() {
            self.cart_inventory_at(source)
        } else {
            None
        };
        let bc = if b.is_none() {
            self.cart_inventory_at(target)
        } else {
            None
        };
        if (a.is_none() && ac.is_none())
            || (b.is_none() && bc.is_none())
            || (ac.is_some() && ac == bc)
        {
            return false;
        }
        if a.as_ref().is_some_and(|c| {
            matches!(
                c.kind,
                ContainerKind::Anvil | ContainerKind::Enchanting | ContainerKind::ItemFrame
            )
        }) || b.as_ref().is_some_and(|c| {
            matches!(
                c.kind,
                ContainerKind::Anvil | ContainerKind::Enchanting | ContainerKind::ItemFrame
            )
        }) {
            return false;
        }
        let ai = a.as_ref().map(|a| a.items.clone()).unwrap_or_else(|| {
            self.dynamics.entities[&ac.unwrap()]
                .vehicle
                .as_ref()
                .unwrap()
                .items
                .clone()
        });
        let bi = b.as_ref().map(|b| b.items.clone()).unwrap_or_else(|| {
            self.dynamics.entities[&bc.unwrap()]
                .vehicle
                .as_ref()
                .unwrap()
                .items
                .clone()
        });
        for (from, it) in ai.iter().copied().enumerate() {
            if it.id == 0
                || source_slot.is_some_and(|s| s != from)
                || a.as_ref().is_some_and(|a| {
                    a.kind == ContainerKind::Furnace && !furnace::extractable(from, it)
                })
            {
                continue;
            }
            let one = ItemStack {
                count: 1,
                ..inventory::item(it)
            };
            for (to, old) in bi.iter().copied().map(inventory::item).enumerate() {
                if b.as_ref().is_some_and(|b| {
                    !accepts(b.kind, to, one, old)
                        || (b.kind == ContainerKind::Furnace
                            && !furnace::insertable(source, target, to, one))
                }) {
                    continue;
                }
                if old.id != 0
                    && (old.identity() != one.identity() || old.count >= catalog::max_stack(one.id))
                {
                    continue;
                }
                let mut next_a = ai.clone();
                let mut next_b = bi.clone();
                next_a[from].count -= 1;
                if next_a[from].count == 0 {
                    next_a[from] = Default::default();
                }
                next_b[to] = inventory::stored(ItemStack {
                    count: old.count + 1,
                    ..one
                });
                if ac.is_some_and(|id| !self.authorize_vehicle_inventory(None, id, &ai, &next_a))
                    || bc
                        .is_some_and(|id| !self.authorize_vehicle_inventory(None, id, &bi, &next_b))
                {
                    return false;
                }
                let mut diffs = Vec::new();
                for (p, c, old, next, slot) in [
                    (source, &a, &ai, &next_a, from),
                    (target, &b, &bi, &next_b, to),
                ] {
                    if c.is_some() {
                        diffs.push(WorldInventoryChange {
                            position: p,
                            slot: slot as u8,
                            before: transactions::item(inventory::item(old[slot])),
                            after: transactions::item(inventory::item(next[slot])),
                        });
                    }
                }
                if !diffs.is_empty() && !self.world_inventory_allowed(&diffs) {
                    return false;
                }
                // No fallible operation follows the joint authorization.
                for (p, c, cart, next) in [(source, &a, ac, next_a), (target, &b, bc, next_b)] {
                    if c.is_some() {
                        self.set_machine_items(p, next);
                        self.touch_container(p);
                        self.notify_container(p);
                    } else {
                        let id = cart.unwrap();
                        self.dynamics
                            .entities
                            .get_mut(&id)
                            .unwrap()
                            .vehicle
                            .as_mut()
                            .unwrap()
                            .items = next;
                        self.dynamics.dirty = true;
                        self.notify_vehicle(id);
                    }
                }
                return true;
            }
        }
        false
    }
}
