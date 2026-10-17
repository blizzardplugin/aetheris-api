use super::*;
type PushPlan = (BTreeMap<[i32; 3], Block>, BTreeSet<[i32; 3]>);
fn fragile(b: Block) -> bool {
    matches!(b.id,6|27|28|31|32|37..=40|50|51|55|59|63|65|66|68..=70|72|75..=78|83|93|94|104..=106|111|115|126|127|131|132|140..=143|147..=150|171|175|244|64|71|193..=197|199)
}
fn movable(b: Block) -> bool {
    b.id != 7
        && !matches!(
            b.id,
            34 | 36
                | 250
                | 49
                | 52
                | 90
                | 116
                | 119
                | 120
                | 130
                | 137
                | 138
                | 144
                | 166
                | 209
                | 210
                | 211
                | 217
                | 255
                | 64
                | 71
                | 96
                | 167
                | 193..=197
        )
        && !(matches!(b.id, 29 | 33) && b.data & 8 != 0)
}
impl Game {
    fn rs_push_plan(
        &self,
        base: [i32; 3],
        start: [i32; 3],
        d: [i32; 3],
        pull: bool,
    ) -> Option<PushPlan> {
        let mut moving = BTreeMap::new();
        let mut broken = BTreeSet::new();
        let mut queue = VecDeque::from([start]);
        while let Some(p) = queue.pop_front() {
            if p == base || moving.contains_key(&p) || broken.contains(&p) {
                continue;
            }
            let b = self.rs_block(p)?;
            if b.id == 0
                || matches!(b.id, 8..=11)
                || (pull && b.id == 34 && offset(base, neg(d)) == Some(p))
            {
                continue;
            }
            if fragile(b) {
                if pull {
                    continue;
                }
                broken.insert(p);
                if matches!(b.id, 64 | 71 | 193..=197) {
                    let q = offset(p, [0, if b.data & 8 == 0 { 1 } else { -1 }, 0])?;
                    if self.rs_block(q)?.id == b.id {
                        broken.insert(q);
                    }
                }
                continue;
            }
            if !movable(b) || moving.len() >= 12 {
                return None;
            }
            moving.insert(p, b);
            let dest = offset(p, d)?;
            if !(1..128).contains(&dest[1]) || dest == base {
                return None;
            }
            queue.push_back(dest);
            if b.id == 165 {
                for side in SIDES {
                    if side == d {
                        continue;
                    }
                    let q = offset(p, side)?;
                    let next = self.rs_block(q)?;
                    if !fragile(next) && next.id != 0 && !matches!(next.id, 8..=11) {
                        queue.push_back(q);
                    }
                }
            }
        }
        Some((moving, broken))
    }
    pub(super) fn rs_piston(&mut self, p: [i32; 3], b: Block, powered: bool) -> bool {
        let extended = b.data & 8 != 0;
        if b.data & 7 > 5
            || powered == extended
            || self.piston_motion_busy(p)
            || self.dynamics.pistons.len() >= 64
            || !self.rs_reserve_action(false)
        {
            return false;
        }
        let d = facing(b.data);
        let Some(head) = offset(p, d) else {
            return false;
        };
        let Some(head_block) = self.rs_block(head) else {
            return false;
        };
        let mut moving = BTreeMap::new();
        let mut broken = BTreeSet::new();
        if powered {
            let Some(plan) = self.rs_push_plan(p, head, d, false) else {
                return false;
            };
            (moving, broken) = plan;
        } else if b.id == 29 {
            if head_block.id != 34 || head_block.data & 7 != b.data & 7 {
                return false;
            }
            if let Some(start) = offset(head, d)
                && let Some(block) = self.rs_block(start)
                && block.id != 0
                && !fragile(block)
                && let Some(plan) = self.rs_push_plan(p, start, neg(d), true)
            {
                (moving, broken) = plan;
            }
        }
        let movement = if powered { d } else { neg(d) };
        let mut after = BTreeMap::new();
        let mut drops = vec![];
        for &q in moving.keys() {
            after.insert(q, air());
        }
        for &q in &broken {
            let old = self.rs_block(q).unwrap();
            after.insert(q, air());
            let harvested = self
                .agricultural_drops(q, old, ItemStack::default())
                .unwrap_or_else(|| {
                    crate::survival::drop_for(old, item(278, 1, 0))
                        .into_iter()
                        .collect()
                });
            drops.extend(harvested.into_iter().map(|it| (q, it)));
            if old.id == 199 {
                drops.extend(self.container_break_items(q).into_iter().map(|it| (q, it)));
            }
        }
        for (&q, &block) in &moving {
            let Some(dest) = offset(q, movement) else {
                return false;
            };
            after.insert(dest, block);
        }
        after.insert(
            p,
            Block {
                data: (b.data & 7) | if powered { 8 } else { 0 },
                ..b
            },
        );
        after.insert(
            head,
            if powered {
                Block {
                    id: 34,
                    data: (b.data & 7) | if b.id == 29 { 8 } else { 0 },
                }
            } else {
                after.get(&head).copied().unwrap_or_default()
            },
        );
        if !powered && head_block.id != 34 {
            return false;
        }
        let Some(_) = self.rs_push_occupants(&after, &moving, movement) else {
            return false;
        };
        let mut containers = vec![];
        for &q in moving.keys() {
            if let Some(c) = self.container_at(q) {
                let mut next = c.clone();
                let Some(dest) = offset(q, movement) else {
                    return false;
                };
                next.position = dest;
                containers.push((q, next));
            }
        }
        let mut tile_counts = BTreeMap::<ChunkPos, isize>::new();
        for (old, c) in &containers {
            *tile_counts
                .entry(ChunkPos::from_block(old[0], old[2]))
                .or_default() -= 1;
            *tile_counts
                .entry(ChunkPos::from_block(c.position[0], c.position[2]))
                .or_default() += 1;
        }
        if tile_counts.iter().any(|(pos, n)| {
            self.containers.get(pos).map_or(0, Vec::len) as isize + n
                > aetheris_storage::MAX_CONTAINERS as isize
        }) {
            return false;
        }
        // A double chest may move intact; any resulting topology must remain a valid pair.
        for (_, c) in &containers {
            if c.kind == aetheris_storage::ContainerKind::Chest {
                let chest_id = after
                    .get(&c.position)
                    .copied()
                    .or_else(|| self.rs_block(c.position))
                    .map_or(54, |b| b.id);
                let mut neighbors = vec![];
                for d in HORIZONTAL {
                    let Some(q) = offset(c.position, d) else {
                        return false;
                    };
                    let Some(b) = after.get(&q).copied().or_else(|| self.rs_block(q)) else {
                        return false;
                    };
                    if b.id == chest_id {
                        neighbors.push(q);
                    }
                }
                if neighbors.len() > 1 {
                    return false;
                }
                for q in neighbors {
                    let count = HORIZONTAL
                        .into_iter()
                        .filter_map(|d| offset(q, d))
                        .filter(|q| {
                            after
                                .get(q)
                                .copied()
                                .or_else(|| self.rs_block(*q))
                                .is_some_and(|b| b.id == chest_id)
                        })
                        .count();
                    if count > 1 {
                        return false;
                    }
                }
            }
        }
        let mut inventory_changes = vec![];
        // Aggregate differences at each physical address, including chains of moving tiles.
        let mut addresses = BTreeSet::new();
        for (old, c) in &containers {
            addresses.insert(*old);
            addresses.insert(c.position);
        }
        for at in addresses {
            let old = self.container_at(at);
            let next = containers
                .iter()
                .find(|(_, c)| c.position == at)
                .map(|(_, c)| c);
            let max = old
                .map_or(0, |c| c.items.len())
                .max(next.map_or(0, |c| c.items.len()));
            for slot in 0..max {
                let before = old
                    .and_then(|c| c.items.get(slot))
                    .copied()
                    .unwrap_or_default();
                let after = next
                    .and_then(|c| c.items.get(slot))
                    .copied()
                    .unwrap_or_default();
                if before != after {
                    inventory_changes.push(aetheris_plugin_api::WorldInventoryChange {
                        position: at,
                        slot: slot as u8,
                        before: transactions::item(inventory::item(before)),
                        after: transactions::item(inventory::item(after)),
                    });
                }
            }
        }
        for p in &broken {
            if let Some(c) = self
                .container_at(*p)
                .filter(|c| c.kind == aetheris_storage::ContainerKind::ItemFrame)
                && c.items[0].id != 0
            {
                inventory_changes.push(aetheris_plugin_api::WorldInventoryChange {
                    position: *p,
                    slot: 0,
                    before: transactions::item(inventory::item(c.items[0])),
                    after: Default::default(),
                });
            }
        }
        if !inventory_changes
            .chunks(16)
            .all(|batch| self.world_inventory_allowed(batch))
        {
            return false;
        }
        let changes: Option<Vec<_>> = after
            .iter()
            .filter_map(|(&p, &b)| {
                let c = self.rs_change(p, b)?;
                (c.before != c.after).then_some(Some(c))
            })
            .collect();
        let Some(changes) = changes else {
            return false;
        };
        if !self.farm_commit_projected(None, Cause::Piston, changes, drops) {
            return false;
        }
        for p in &broken {
            if self
                .container_at(*p)
                .is_some_and(|c| c.kind == aetheris_storage::ContainerKind::ItemFrame)
            {
                self.remove_container(*p);
            }
        }
        for (old, _) in &containers {
            self.remove_container(*old);
        }
        for (_, c) in containers {
            let at = c.position;
            if c.kind == aetheris_storage::ContainerKind::Furnace {
                self.furnace_positions.insert(at);
            }
            self.containers
                .entry(ChunkPos::from_block(at[0], at[2]))
                .or_default()
                .push(c);
            self.touch_container(at);
            self.refresh_container_topology(at);
        }
        let mut blocks: Vec<_> = moving
            .iter()
            .map(|(&from, &b)| aetheris_storage::StoredMovingBlock {
                from,
                to: offset(from, movement).unwrap(),
                block: [b.id, b.data],
            })
            .collect();
        blocks.push(aetheris_storage::StoredMovingBlock {
            from: if powered { p } else { head },
            to: if powered { head } else { p },
            block: [34, (b.data & 7) | if b.id == 29 { 8 } else { 0 }],
        });
        self.dynamics
            .pistons
            .push(aetheris_storage::StoredPistonMotion {
                base: p,
                facing: b.data & 7,
                extending: powered,
                progress: 0,
                blocks,
            });
        self.dynamics.dirty = true;
        self.refresh_piston_collisions();
        self.publish_piston_motion(p);
        for (&old, &block) in &moving {
            if matches!(block.id, 29 | 33)
                && let Some(dest) = offset(old, movement)
            {
                self.rs_publish_piston(dest, block);
            }
        }
        self.broadcast(game::block_event(
            p,
            if powered { 0 } else { 1 },
            i32::from(b.data & 7),
        ));
        true
    }
    #[allow(clippy::type_complexity)]
    pub(super) fn rs_push_occupants(
        &self,
        after: &BTreeMap<[i32; 3], Block>,
        moving: &BTreeMap<[i32; 3], Block>,
        d: [i32; 3],
    ) -> Option<(Vec<(ConnectionId, [f32; 3])>, Vec<(u64, [f32; 3])>)> {
        let push = |at: [f32; 3], w: f32, h: f32| -> Option<[f32; 3]> {
            let hit = after.iter().any(|(p, b)| {
                aetheris_world::blocks::collides(
                    *b,
                    [
                        at[0] - w / 2.0 - p[0] as f32,
                        at[1] - p[1] as f32,
                        at[2] - w / 2.0 - p[2] as f32,
                    ],
                    [
                        at[0] + w / 2.0 - p[0] as f32,
                        at[1] + h - p[1] as f32,
                        at[2] + w / 2.0 - p[2] as f32,
                    ],
                )
            });
            let carried = moving.iter().any(|(p, b)| {
                b.id == 165
                    && (at[1] - (p[1] + 1) as f32).abs() < 0.05
                    && (at[0] - p[0] as f32 - 0.5).abs() < 0.5 + w / 2.0
                    && (at[2] - p[2] as f32 - 0.5).abs() < 0.5 + w / 2.0
            });
            if !hit && !carried {
                return Some(at);
            }
            let at = std::array::from_fn(|i| at[i] + d[i] as f32);
            let min = [at[0] - w / 2.0, at[1] + 0.001, at[2] - w / 2.0];
            let max = [at[0] + w / 2.0, at[1] + h - 0.001, at[2] + w / 2.0];
            for x in min[0].floor() as i32..=max[0].floor() as i32 {
                for y in min[1].floor() as i32..=max[1].floor() as i32 {
                    for z in min[2].floor() as i32..=max[2].floor() as i32 {
                        let p = [x, y, z];
                        let b = after.get(&p).copied().or_else(|| self.rs_block(p))?;
                        if aetheris_world::blocks::collides(
                            b,
                            [min[0] - x as f32, min[1] - y as f32, min[2] - z as f32],
                            [max[0] - x as f32, max[1] - y as f32, max[2] - z as f32],
                        ) {
                            return None;
                        }
                    }
                }
            }
            Some(at)
        };
        let mut players = vec![];
        let mut entities = vec![];
        for (&id, p) in &self.players {
            if p.phase != Phase::Spawned {
                continue;
            }
            let before = [p.position.x, p.position.y, p.position.z];
            let next = push(before, 0.6, 1.8)?;
            if next != before {
                players.push((id, next));
            }
        }
        for (&id, e) in &self.dynamics.entities {
            if !self.world.contains(ChunkPos::from_block(
                e.position[0].floor() as i32,
                e.position[2].floor() as i32,
            )) {
                continue;
            }
            let (w, h) = self.redstone_entity_dimensions(e);
            let next = push(e.position, w, h)?;
            if next != e.position {
                entities.push((id, next));
            }
        }
        Some((players, entities))
    }
}
impl Game {
    pub(super) fn rs_publish_piston(&mut self, p: [i32; 3], b: Block) {
        if self
            .dynamics
            .pistons
            .iter()
            .any(|m| m.base != p && m.blocks.iter().any(|b| b.to == p))
        {
            return;
        }
        let pos = ChunkPos::from_block(p[0], p[2]);
        let ids: Vec<_> = self
            .players
            .iter()
            .filter(|(_, p)| p.sent.contains(&pos))
            .map(|(id, _)| *id)
            .collect();
        let packet = game::piston_arm(p, b.id == 29, b.data & 8 != 0);
        for id in ids {
            if !self.send_checked(id, packet.clone()) {
                self.pending_kicks.insert(id);
            }
        }
    }
}
