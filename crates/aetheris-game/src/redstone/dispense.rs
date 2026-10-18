//! Ações especiais: validação completa de slots/blocos/entidades antes da mesma transação de mundo.
use super::*;
use aetheris_storage::ContainerKind;
impl Game {
    fn rs_dispense_items(
        &mut self,
        p: [i32; 3],
        items: Vec<aetheris_storage::StoredItem>,
        changes: Vec<BlockChange>,
        spawn: Option<(u8, [f32; 3], [f32; 3], ItemStack)>,
    ) -> bool {
        let Some(c) = self.container_at(p) else {
            return false;
        };
        let diffs: Vec<_> = c
            .items
            .iter()
            .zip(&items)
            .enumerate()
            .filter(|(_, (a, b))| a != b)
            .map(|(slot, (a, b))| aetheris_plugin_api::WorldInventoryChange {
                position: p,
                slot: slot as u8,
                before: transactions::item(inventory::item(*a)),
                after: transactions::item(inventory::item(*b)),
            })
            .collect();
        if (diffs.is_empty() && changes.is_empty() && spawn.is_none())
            || items.len() != c.items.len()
            || items.iter().any(|i| !catalog::allowed(inventory::item(*i)))
        {
            return false;
        }
        if let Some((kind, point, _, it)) = spawn {
            if entities::projectile_kind(kind)
                && self
                    .dynamics
                    .entities
                    .values()
                    .filter(|e| entities::projectile_kind(e.kind))
                    .count()
                    >= 64
            {
                return false;
            }
            if self.dynamics.entities.len() >= aetheris_storage::MAX_ENTITIES
                || self.dynamics.next_id == u64::MAX
                || !self.world.contains(ChunkPos::from_block(
                    point[0].floor() as i32,
                    point[2].floor() as i32,
                ))
                || !catalog::allowed(it)
                || !(0.0..128.0).contains(&point[1])
            {
                return false;
            }
            if let Some((w, h)) = self.redstone_mob_dimensions(kind)
                && !self.rs_spawn_space(point, w, h, &changes)
            {
                return false;
            }
        }
        if !diffs.is_empty() && !self.world_inventory_allowed(&diffs) {
            return false;
        }
        if !changes.is_empty() && !self.rs_commit(None, Cause::Dispense, changes) {
            return false;
        }
        if let Some((kind, point, motion, it)) = spawn {
            let Some(eid) = self.new_entity(kind, point, motion, it, 0) else {
                return false;
            };
            if kind == 65 {
                self.dynamics.entities.get_mut(&eid).unwrap().delay = 80;
            }
            if kind == 94 {
                self.dynamics.entities.get_mut(&eid).unwrap().fire_ticks = 100;
            }
        }
        self.container_at_mut(p).unwrap().items = items;
        self.touch_container(p);
        self.notify_container(p);
        true
    }
    /// Some means a special behavior was recognized; denial must never fall back to ejection.
    pub(crate) fn special_dispense(
        &mut self,
        p: [i32; 3],
        slot: usize,
        target: [i32; 3],
        d: [i32; 3],
    ) -> Option<bool> {
        let c = self.container_at(p)?.clone();
        if c.kind != ContainerKind::Dispenser {
            return None;
        }
        let held = inventory::item(c.items[slot]);
        let mut items = c.items.clone();
        items[slot].count -= 1;
        if items[slot].count == 0 {
            items[slot] = Default::default();
        }
        let front = self.rs_block(target)?;
        let point = [
            target[0] as f32 + 0.5,
            target[1] as f32 + 0.1,
            target[2] as f32 + 0.5,
        ];
        let motion = [
            d[0] as f32 * 0.5,
            d[1] as f32 * 0.5 + 0.1,
            d[2] as f32 * 0.5,
        ];
        let one = ItemStack { count: 1, ..held };
        let mut changes = vec![];
        let mut spawn = None;
        match held.id {
            325 if matches!(held.data, 0 | 8 | 10) => {
                let (after, bucket) = if held.data == 0 {
                    if !matches!(front.id, 8..=11) || front.data != 0 {
                        return Some(false);
                    }
                    (
                        air(),
                        item(325, 1, if matches!(front.id, 8 | 9) { 8 } else { 10 }),
                    )
                } else {
                    if !(front.id == 0
                        || aetheris_world::blocks::replaceable(front.id)
                        || matches!(front.id, 8..=11))
                    {
                        return Some(false);
                    }
                    (
                        if self.world.is_nether() && held.data == 8 {
                            front
                        } else {
                            Block {
                                id: held.data as u8,
                                data: 0,
                            }
                        },
                        item(325, 1, 0),
                    )
                };
                items[slot] = inventory::stored(bucket);
                changes.push(self.rs_change(target, after)?);
            }
            259 => {
                if front.id == 46 {
                    if !self.rs_entity_room(1) {
                        return Some(false);
                    }
                    spawn = Some((65, point, [0.0, 0.1, 0.0], ItemStack::default()));
                    changes.push(self.rs_change(target, air())?);
                } else {
                    if front.id != 0
                        || offset(target, [0, -1, 0])
                            .and_then(|p| self.rs_block(p))
                            .is_none_or(|b| !support(b))
                    {
                        return Some(false);
                    }
                    changes.push(self.rs_change(target, Block { id: 51, data: 0 })?);
                }
                let mut tool = held;
                crate::survival::combat::wear(&mut tool, 1);
                items[slot] = inventory::stored(tool);
            }
            351 if held.data == 15 => {
                changes =
                    self.fertilized(target, front, self.tick ^ u64::from(random::next() as u32));
                if changes.is_empty() {
                    return Some(false);
                }
            }
            46 => {
                if !self.entity_free(point, 0.98, 0.98) {
                    return Some(false);
                }
                spawn = Some((65, point, [0.0, 0.1, 0.0], ItemStack::default()));
            }
            383 => {
                let kind = held.data as u8;
                if self.redstone_mob_dimensions(kind).is_none() {
                    return Some(false);
                }
                spawn = Some((kind, point, [0.0; 3], ItemStack::default()));
            }
            333 => {
                let water = matches!(front.id, 8 | 9)
                    || offset(target, [0, -1, 0])
                        .and_then(|p| self.rs_block(p))
                        .is_some_and(|b| matches!(b.id, 8 | 9));
                if !water || !self.entity_free([point[0], point[1] + 0.5, point[2]], 0.98, 0.6) {
                    return Some(false);
                }
                spawn = Some((90, [point[0], point[1] + 0.5, point[2]], motion, one));
            }
            328 | 342 | 407 | 408 => {
                if !matches!(front.id, 27 | 28 | 66 | 126) {
                    return Some(false);
                }
                spawn = Some((
                    match held.id {
                        342 => 98,
                        407 => 97,
                        408 => 96,
                        _ => 84,
                    },
                    [point[0], point[1] + 0.1, point[2]],
                    motion,
                    one,
                ));
            }
            384 => {
                spawn = Some((68, point, motion, one));
            }
            385 => {
                spawn = Some((94, point, d.map(|v| v as f32 * 0.7), one));
            }
            86 => {
                if self.rs_wearer(target, 0) {
                    return Some(self.rs_equip_armor(p, slot, target, held, items));
                }
                if let Some((remove, kind, point)) = self.rs_golem(target) {
                    changes = remove;
                    let point = if kind == 20 {
                        std::array::from_fn(|i| {
                            point[i] + if i == 1 { 0.0 } else { d[i] as f32 * 0.25 }
                        })
                    } else {
                        point
                    };
                    spawn = Some((kind, point, [0.0; 3], ItemStack::default()));
                } else {
                    return Some(self.rs_equip_armor(p, slot, target, held, items));
                }
            }
            397 | 298..=317 => {
                return Some(self.rs_equip_armor(p, slot, target, held, items));
            }
            _ => return None,
        }
        Some(self.rs_dispense_items(p, items, changes, spawn))
    }
    fn rs_equip_armor(
        &mut self,
        p: [i32; 3],
        _slot: usize,
        target: [i32; 3],
        held: ItemStack,
        items: Vec<aetheris_storage::StoredItem>,
    ) -> bool {
        let slot = catalog::armor_slot(held.id).unwrap();
        let one = ItemStack { count: 1, ..held };
        let inside = |v: [f32; 3]| {
            (v[0] - target[0] as f32 - 0.5).abs() < 0.8
                && (v[2] - target[2] as f32 - 0.5).abs() < 0.8
                && v[1] < target[1] as f32 + 1.0
                && v[1] + 1.8 > target[1] as f32
        };
        if let Some(id) = self
            .players
            .iter()
            .find(|(_, pl)| {
                pl.phase == Phase::Spawned
                    && pl.vitals.health > 0
                    && pl.armor[slot].id == 0
                    && inside([pl.position.x, pl.position.y, pl.position.z])
            })
            .map(|(id, _)| *id)
        {
            let change = aetheris_plugin_api::InventoryChange {
                area: aetheris_plugin_api::InventoryArea::Armor,
                slot: slot as u8,
                before: transactions::item(ItemStack::default()),
                after: transactions::item(one),
            };
            if !self.authorize_inventory(
                id,
                aetheris_plugin_api::InventoryAction::Administrative,
                &[change],
            ) || !self.rs_dispense_items(p, items, vec![], None)
            {
                return false;
            }
            let pl = self.players.get_mut(&id).unwrap();
            pl.armor[slot] = one;
            let armor = pl.armor;
            self.checkpoint_inventory(id);
            self.resync_inventory(id);
            self.broadcast(game::armor_equipment(id.0, &armor));
            return true;
        }
        if let Some(id) = self
            .dynamics
            .entities
            .values()
            .find(|e| {
                matches!(e.kind, 32 | 34 | 36 | 44 | 46 | 47 | 48)
                    && e.armor[slot].id == 0
                    && inside(e.position)
            })
            .map(|e| e.id)
        {
            if !self.rs_dispense_items(p, items, vec![], None) {
                return false;
            }
            let e = self.dynamics.entities.get_mut(&id).unwrap();
            e.armor[slot] = inventory::stored(one);
            let armor = e.armor.map(inventory::item);
            self.dynamics.dirty = true;
            self.entity_packet(id, game::armor_equipment(id, &armor));
            return true;
        }
        // No eligible wearer: armor is ejected normally as a real item.
        self.rs_dispense_items(
            p,
            items,
            vec![],
            Some((
                0,
                [
                    target[0] as f32 + 0.5,
                    target[1] as f32 + 0.25,
                    target[2] as f32 + 0.5,
                ],
                [0.0, 0.1, 0.0],
                one,
            )),
        )
    }
    pub(super) fn rs_entity_room(&self, n: usize) -> bool {
        self.dynamics.entities.len() + n <= aetheris_storage::MAX_ENTITIES
            && self.dynamics.next_id.checked_add(n as u64).is_some()
    }
    pub(super) fn rs_prime_tnt(&mut self, p: [i32; 3]) -> bool {
        self.rs_prime_tnt_with_cause(p, Cause::Dispense)
    }
    pub(crate) fn rs_prime_tnt_with_cause(&mut self, p: [i32; 3], cause: Cause) -> bool {
        if !self.rs_entity_room(1) || self.rs_block(p).is_none_or(|b| b.id != 46) {
            return false;
        }
        let c = self.rs_change(p, air()).unwrap();
        if !self.rs_commit(None, cause, vec![c]) {
            return false;
        }
        let angle = (random::next() % 62832) as f32 / 10000.0;
        let id = self
            .new_entity(
                65,
                [p[0] as f32 + 0.5, p[1] as f32, p[2] as f32 + 0.5],
                [-angle.sin() * 0.02, 0.2, -angle.cos() * 0.02],
                ItemStack::default(),
                0,
            )
            .expect("TNT prevalidated");
        self.dynamics.entities.get_mut(&id).unwrap().delay = 80;
        true
    }
    pub(crate) fn rs_step_mechanism_entity(
        &mut self,
        e: &mut aetheris_storage::StoredEntity,
    ) -> bool {
        match e.kind {
            65 => {
                self.integrate_entity(e, 0.98, 0.98);
                if e.delay == 0 {
                    return !self.rs_explode(e.position);
                }
                true
            }
            84 | 90 | 96..=98 => self.step_vehicle(e),
            _ => true,
        }
    }
}
impl Game {
    pub(crate) fn rs_projectile_impact(
        &mut self,
        e: &mut aetheris_storage::StoredEntity,
    ) -> Option<bool> {
        if e.kind == 68 {
            e.kind = 69;
            e.item = Default::default();
            e.health = 3 + (random::next() % 9) as u8;
            e.age = 0;
            e.delay = 10;
            e.motion = [0.0, 0.1, 0.0];
            return Some(true);
        }
        if e.kind == 94 {
            let p = e.position.map(|v| v.floor() as i32);
            if self.rs_block(p).is_some_and(|b| b.id == 0)
                && offset(p, [0, -1, 0])
                    .and_then(|p| self.rs_block(p))
                    .is_some_and(support)
                && let Some(c) = self.rs_change(p, Block { id: 51, data: 0 })
            {
                self.rs_commit(None, Cause::Dispense, vec![c]);
            }
            return Some(false);
        }
        None
    }
}
impl Game {
    fn rs_wearer(&self, p: [i32; 3], slot: usize) -> bool {
        let inside = |a: [f32; 3]| {
            (a[0] - p[0] as f32 - 0.5).abs() < 0.8
                && (a[2] - p[2] as f32 - 0.5).abs() < 0.8
                && a[1] < p[1] as f32 + 1.0
                && a[1] + 1.8 > p[1] as f32
        };
        self.players.values().any(|p| {
            p.phase == Phase::Spawned
                && p.armor[slot].id == 0
                && inside([p.position.x, p.position.y, p.position.z])
        }) || self.dynamics.entities.values().any(|e| {
            matches!(e.kind, 32 | 34 | 36 | 44 | 46 | 47 | 48)
                && e.armor[slot].id == 0
                && inside(e.position)
        })
    }
    pub(crate) fn rs_spawn_space(
        &self,
        at: [f32; 3],
        w: f32,
        h: f32,
        changes: &[BlockChange],
    ) -> bool {
        if at[1] < 0.0 || at[1] + h > 128.0 {
            return false;
        }
        let min = [
            at[0] - w / 2.0 + 0.001,
            at[1] + 0.001,
            at[2] - w / 2.0 + 0.001,
        ];
        let max = [
            at[0] + w / 2.0 - 0.001,
            at[1] + h - 0.001,
            at[2] + w / 2.0 - 0.001,
        ];
        for x in min[0].floor() as i32..=max[0].floor() as i32 {
            for y in min[1].floor() as i32..=max[1].floor() as i32 {
                for z in min[2].floor() as i32..=max[2].floor() as i32 {
                    let p = [x, y, z];
                    let b = changes
                        .iter()
                        .find(|c| c.position == p)
                        .map(|c| Block {
                            id: c.after[0],
                            data: c.after[1],
                        })
                        .or_else(|| self.world.collision_block(p));
                    let Some(b) = b else {
                        return false;
                    };
                    if aetheris_world::blocks::collides(
                        b,
                        [min[0] - x as f32, min[1] - y as f32, min[2] - z as f32],
                        [max[0] - x as f32, max[1] - y as f32, max[2] - z as f32],
                    ) {
                        return false;
                    }
                }
            }
        }
        true
    }
    fn rs_golem(&self, head: [i32; 3]) -> Option<(Vec<BlockChange>, u8, [f32; 3])> {
        if self.rs_block(head)?.id != 0 {
            return None;
        }
        let one = offset(head, [0, -1, 0])?;
        let two = offset(head, [0, -2, 0])?;
        let a = self.rs_block(one)?;
        let b = self.rs_block(two)?;
        let mut positions = vec![head, one, two];
        let kind = if a.id == 80 && b.id == 80 {
            21
        } else if a.id == 42 && b.id == 42 {
            let mut arms = None;
            for d in [[1, 0, 0], [0, 0, 1]] {
                let left = offset(one, d)?;
                let right = offset(one, neg(d))?;
                if self.rs_block(left)?.id == 42 && self.rs_block(right)?.id == 42 {
                    arms = Some([left, right]);
                    break;
                }
            }
            positions.extend(arms?);
            20
        } else {
            return None;
        };
        let changes: Option<Vec<_>> = positions
            .into_iter()
            .map(|p| self.rs_change(p, air()))
            .collect();
        Some((
            changes?,
            kind,
            [two[0] as f32 + 0.5, two[1] as f32, two[2] as f32 + 0.5],
        ))
    }
}
