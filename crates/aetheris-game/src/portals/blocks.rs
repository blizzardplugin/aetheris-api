//! Geometry, ignition and public preflight hooks.
use super::*;
impl Game {
    pub(super) fn portal_frame_live(&self, frame: Frame) -> bool {
        aetheris_world::portals::enclosing(&self.world, frame.base) == Ok(Some(frame))
            && frame
                .interior()
                .all(|p| self.world.resident_block(p).is_some_and(|b| b.id == 90))
    }

    pub(super) fn portal_contact_frame(
        &self,
        position: [f32; 3],
        width: f32,
        height: f32,
    ) -> Option<Frame> {
        let [x, y, z] = position;
        for x in (x - width / 2.0 + 0.001).floor() as i32..=(x + width / 2.0 - 0.001).floor() as i32
        {
            for z in
                (z - width / 2.0 + 0.001).floor() as i32..=(z + width / 2.0 - 0.001).floor() as i32
            {
                for y in (y + 0.001).floor() as i32..=(y + height - 0.001).floor() as i32 {
                    if self
                        .world
                        .resident_block([x, y, z])
                        .is_some_and(|b| b.id == 90)
                        && let Ok(Some(frame)) =
                            aetheris_world::portals::enclosing(&self.world, [x, y, z])
                        && self.portal_frame_live(frame)
                    {
                        return Some(frame);
                    }
                }
            }
        }
        None
    }

    pub(super) fn portal_contact_live(&self, position: [f32; 3], width: f32, height: f32) -> bool {
        self.portal_contact_frame(position, width, height).is_some()
    }

    fn portal_block_occupied(&self, at: [i32; 3], block: Block) -> bool {
        let hits = |p: [f32; 3], width: f32, height: f32| {
            aetheris_world::blocks::collides(
                block,
                [
                    p[0] - width / 2.0 + 0.001 - at[0] as f32,
                    p[1] + 0.001 - at[1] as f32,
                    p[2] - width / 2.0 + 0.001 - at[2] as f32,
                ],
                [
                    p[0] + width / 2.0 - 0.001 - at[0] as f32,
                    p[1] + height - 0.001 - at[1] as f32,
                    p[2] + width / 2.0 - 0.001 - at[2] as f32,
                ],
            )
        };
        self.players.values().any(|p| {
            matches!(p.phase, Phase::Spawned | Phase::Streaming)
                && hits([p.position.x, p.position.y, p.position.z], 0.6, 1.8)
        }) || self.dynamics.entities.values().any(|e| {
            let (w, h) = self.redstone_entity_dimensions(e);
            hits(e.position, w, h)
        })
    }

    pub(super) fn in_portal(&self, p: &Player) -> bool {
        let at = p.position;
        [at.x - 0.29, at.x + 0.29].into_iter().any(|x| {
            [at.z - 0.29, at.z + 0.29].into_iter().any(|z| {
                [at.y + 0.1, at.y + 1.0].into_iter().any(|y| {
                    self.world
                        .resident_block([x.floor() as i32, y.floor() as i32, z.floor() as i32])
                        .is_some_and(|b| b.id == 90)
                })
            })
        })
    }
    /// All vetoes run before any block/item mutation, including large 21×21 portals.
    pub(super) fn portal_commit(
        &mut self,
        actor: Option<ConnectionId>,
        blocks: Vec<([i32; 3], Block)>,
        next: Option<[ItemStack; 36]>,
    ) -> bool {
        let mut changes = Vec::new();
        let mut revisions = BTreeMap::<ChunkPos, u64>::new();
        for (p, after) in blocks {
            let Some(before) = self.world.resident_block(p) else {
                return false;
            };
            if before == after {
                continue;
            }
            if aetheris_storage::ContainerKind::from_block(before.id).is_some()
                || self.container_at(p).is_some()
                || self.dynamics.legacy.tiles.iter().any(|t| t.position == p)
            {
                return false;
            }
            if after.id == 49 && self.portal_block_occupied(p, after) {
                return false;
            }
            if matches!(
                before.id,
                7 | 26
                    | 29
                    | 33
                    | 34
                    | 36
                    | 52
                    | 54
                    | 61
                    | 62
                    | 63
                    | 68
                    | 116
                    | 117
                    | 130
                    | 137
                    | 144
                    | 146
                    | 154
                    | 158
                    | 176
                    | 177
            ) {
                return false;
            }
            let pos = ChunkPos::from_block(p[0], p[2]);
            *revisions.entry(pos).or_default() += 1;
            changes.push(BlockChange {
                position: p,
                before: [before.id, before.data],
                after: [after.id, after.data],
            });
        }
        if changes.is_empty() || changes.len() > 1024 {
            return false;
        }
        for (pos, n) in revisions {
            if self
                .world
                .snapshot(pos)
                .map_or(true, |(rev, _)| rev.checked_add(n).is_none())
            {
                return false;
            }
        }
        if let (Some(id), Some(next)) = (actor, next) {
            let differences = transactions::differences(&self.players[&id].inventory, &next);
            for batch in differences.chunks(aetheris_plugin_api::MAX_INVENTORY_CHANGES) {
                if !self.authorize_inventory(id, aetheris_plugin_api::InventoryAction::Block, batch)
                {
                    return false;
                }
            }
        }
        for batch in changes.chunks(aetheris_plugin_api::block_updates::MAX_BLOCK_CHANGES) {
            if !self.authorize_block_changes(actor, BlockUpdateCause::Portal, batch) {
                return false;
            }
        }
        if changes.iter().any(|c| {
            self.world.resident_block(c.position)
                != Some(Block {
                    id: c.before[0],
                    data: c.before[1],
                })
        }) {
            return false;
        }
        for c in changes {
            let [x, y, z] = c.position;
            let b = Block {
                id: c.after[0],
                data: c.after[1],
            };
            self.world
                .set_block(x, y as u8, z, b)
                .expect("resident portal preflight");
            self.publish_block(x, y as u8, z, b, None);
            self.wire.remove(&ChunkPos::from_block(x, z));
        }
        if let (Some(id), Some(next)) = (actor, next) {
            self.players.get_mut(&id).unwrap().inventory = next;
            self.checkpoint_inventory(id);
            self.resync_inventory(id);
        }
        true
    }
    pub(crate) fn use_portal_item(&mut self, id: ConnectionId, request: game::BlockUse) -> bool {
        if request.face > 5 {
            return false;
        }
        let held = self.players[&id].held_item();
        let at = [request.x, request.y, request.z];
        let Some(clicked) = self.world.resident_block(at) else {
            return false;
        };
        if clicked.id == 26
            && self.world.is_nether()
            && self.players[&id].flags & game::ENTITY_FLAG_SNEAKING == 0
        {
            if self.action_allowed(id, at[0], at[1] as u8, at[2]) {
                self.rs_bed_explode(at);
            }
            return true;
        }
        if !matches!(held.id, 259 | 385) {
            return false;
        }
        let d = match request.face {
            0 => [0, -1, 0],
            1 => [0, 1, 0],
            2 => [0, 0, -1],
            3 => [0, 0, 1],
            4 => [-1, 0, 0],
            _ => [1, 0, 0],
        };
        let Some(p) = aetheris_world::agriculture::offset(at, d) else {
            return true;
        };
        if clicked.id == 46 && !self.action_allowed(id, at[0], at[1] as u8, at[2]) {
            return true;
        }
        if !self.action_allowed(id, p[0], p[1] as u8, p[2]) {
            return true;
        }
        let mut next = self.players[&id].inventory;
        if self.players[&id].survival {
            let Some(slot) = self.players[&id].hotbar[self.players[&id].selected] else {
                return true;
            };
            if held.id == 259 {
                survival::combat::wear(&mut next[slot as usize], 1);
            } else {
                let i = &mut next[slot as usize];
                i.count -= 1;
                if i.count == 0 {
                    *i = ItemStack::default();
                }
            }
        }
        if clicked.id == 46 {
            let changes = transactions::differences(&self.players[&id].inventory, &next);
            if self.authorize_inventory(id, aetheris_plugin_api::InventoryAction::Block, &changes)
                && self.rs_prime_tnt_with_cause(at, BlockUpdateCause::Fire)
            {
                self.players.get_mut(&id).unwrap().inventory = next;
                self.checkpoint_inventory(id);
                self.resync_inventory(id);
            }
            return true;
        }
        if self.world.resident_block(p).is_some_and(|b| b.id == 0) {
            self.portal_commit(Some(id), vec![(p, Block { id: 51, data: 0 })], Some(next));
        }
        true
    }
    pub(crate) fn tick_portals(&mut self) {
        for at in self.world.portal_candidates(4) {
            let Some(b) = self.world.resident_block(at) else {
                continue;
            };
            match aetheris_world::portals::enclosing(&self.world, at) {
                Ok(Some(f)) => {
                    if f.interior()
                        .any(|p| self.world.resident_block(p).is_none_or(|b| b.id != 90))
                    {
                        if b.id == 51 {
                            self.portal_commit(
                                None,
                                f.interior()
                                    .map(|p| (p, Block { id: 90, data: 0 }))
                                    .collect(),
                                None,
                            );
                        } else {
                            let blocks = f
                                .interior()
                                .filter(|p| {
                                    self.world.resident_block(*p).is_some_and(|b| b.id == 90)
                                })
                                .map(|p| (p, Block::default()))
                                .collect();
                            self.portal_commit(None, blocks, None);
                        }
                    }
                }
                Ok(None) if b.id == 90 => {
                    let mut seen = BTreeSet::new();
                    let mut queue = VecDeque::from([at]);
                    let mut protected = BTreeSet::new();
                    let mut checked = 0;
                    while let Some(p) = queue.pop_front() {
                        if checked >= 441 || seen.contains(&p) || protected.contains(&p) {
                            continue;
                        }
                        checked += 1;
                        match aetheris_world::portals::enclosing(&self.world, p) {
                            Ok(Some(f)) => {
                                protected.extend(f.interior());
                                continue;
                            }
                            Err(()) => continue,
                            _ => {}
                        }
                        seen.insert(p);
                        for d in [
                            [1, 0, 0],
                            [-1, 0, 0],
                            [0, 1, 0],
                            [0, -1, 0],
                            [0, 0, 1],
                            [0, 0, -1],
                        ] {
                            if let Some(q) = aetheris_world::agriculture::offset(p, d)
                                && !seen.contains(&q)
                                && self.world.resident_block(q).is_some_and(|b| b.id == 90)
                            {
                                queue.push_back(q);
                            }
                        }
                    }
                    if !seen.is_empty() {
                        self.portal_commit(
                            None,
                            seen.into_iter().map(|p| (p, Block::default())).collect(),
                            None,
                        );
                    }
                }
                _ => {}
            }
        }
        let ids = self.players.keys().copied().collect::<Vec<_>>();
        for id in ids {
            let inside = self.in_portal(&self.players[&id]);
            let p = self.players.get_mut(&id).unwrap();
            if inside && p.portal_cooldown > 0 {
                p.portal_cooldown = 300;
                continue;
            }
            p.portal_cooldown = p.portal_cooldown.saturating_sub(1);
            if !inside
                || p.phase != Phase::Spawned
                || p.vitals.health == 0
                || p.riding.is_some()
                || p.transfer.is_some()
            {
                p.portal_ticks = p.portal_ticks.saturating_sub(4);
                self.portal_attempts.remove(&id);
                continue;
            }
            p.portal_ticks = p.portal_ticks.saturating_add(1);
            if (p.survival && p.portal_ticks < 80) || self.portal_attempts.contains_key(&id) {
                continue;
            }
            let Some(target) = self.config.world.portal_target.clone() else {
                continue;
            };
            let factor = if self.world.is_nether() { 8.0 } else { 0.125 };
            let at = [
                (p.position.x * factor).clamp(-29_999_800.0, 29_999_800.0),
                p.position.y,
                (p.position.z * factor).clamp(-29_999_800.0, 29_999_800.0),
            ];
            self.portal_attempts.insert(
                id,
                Attempt {
                    source: self.active_realm.clone(),
                    target,
                    at,
                    token: random::next(),
                    sent: false,
                    landing: None,
                    error: None,
                    since: self.tick,
                },
            );
        }
        self.tick_entity_portals();
    }
}
