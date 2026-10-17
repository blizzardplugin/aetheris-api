use super::*;
/// Suporte da moldura no lado oposto à face clicada, metadata histórica 0..3.
pub(crate) fn frame_support(data: u8) -> [i32; 3] {
    match data & 3 {
        0 => [0, 0, -1],
        1 => [0, 0, 1],
        2 => [1, 0, 0],
        _ => [-1, 0, 0],
    }
}
impl Game {
    fn frame_proposal(&mut self, actor: Option<ConnectionId>, pos: [i32; 3]) -> bool {
        let Some(b) = self.world.resident_block(pos).filter(|b| b.id == 199) else {
            return false;
        };
        self.authorize_block_changes(
            actor,
            aetheris_plugin_api::block_updates::BlockUpdateCause::ItemFrame,
            &[aetheris_plugin_api::block_updates::BlockChange {
                position: pos,
                before: [b.id, b.data],
                after: [b.id, b.data],
            }],
        )
    }
    pub(crate) fn use_item_frame(&mut self, id: ConnectionId, use_item: game::BlockUse) -> bool {
        let pos = [use_item.x, use_item.y, use_item.z];
        let Some(frame) = self
            .container_at(pos)
            .filter(|c| c.kind == aetheris_storage::ContainerKind::ItemFrame)
            .cloned()
        else {
            return false;
        };
        if use_item.face > 5
            || !self.action_allowed(id, pos[0], pos[1] as u8, pos[2])
            || !self.frame_proposal(Some(id), pos)
        {
            return true;
        }
        if frame.items[0].id != 0 {
            self.container_at_mut(pos).expect("validado").burn = (frame.burn + 1) % 8;
            self.touch_container(pos);
            self.publish_container_tile(pos);
            return true;
        }
        let Ok((p, slot)) = self.document_player(id) else {
            return true;
        };
        let held = p.inventory[slot];
        if held.id == 0 {
            return true;
        }
        let mut next = p.inventory;
        next[slot].count -= 1;
        if next[slot].count == 0 {
            next[slot] = Default::default();
        }
        let one = ItemStack { count: 1, ..held };
        let after = inventory::stored(one);
        if !self.world_inventory_allowed(&[aetheris_plugin_api::WorldInventoryChange {
            position: pos,
            slot: 0,
            before: Default::default(),
            after: transactions::item(one),
        }]) {
            return true;
        }
        if self.document_commit(id, next).is_err() {
            return true;
        }
        self.container_at_mut(pos).expect("validado").items[0] = after;
        self.touch_container(pos);
        self.publish_container_tile(pos);
        true
    }
    pub(crate) fn drop_frame_item(&mut self, id: ConnectionId, pos: [i32; 3], mirror: ItemStack) {
        if !self.action_allowed(id, pos[0], pos[1] as u8, pos[2]) {
            return;
        }
        let Some(frame) = self
            .container_at(pos)
            .filter(|c| c.kind == aetheris_storage::ContainerKind::ItemFrame)
            .cloned()
        else {
            return;
        };
        let item = inventory::item(frame.items[0]);
        if item.id == 0
            || item != mirror
            || self.dynamics.entities.len() >= aetheris_storage::MAX_ENTITIES
            || self.dynamics.next_id.checked_add(1).is_none()
            || !self.frame_proposal(Some(id), pos)
        {
            self.publish_container_tile(pos);
            return;
        }
        if !self.world_inventory_allowed(&[aetheris_plugin_api::WorldInventoryChange {
            position: pos,
            slot: 0,
            before: transactions::item(item),
            after: Default::default(),
        }]) {
            self.publish_container_tile(pos);
            return;
        }
        let d = frame_support(self.world.resident_block(pos).expect("validado").data);
        let at = Position {
            x: pos[0] as f32 + 0.5 - d[0] as f32 * 0.2,
            y: pos[1] as f32 + 0.2,
            z: pos[2] as f32 + 0.5 - d[2] as f32 * 0.2,
        };
        if self.legacy_frame_drop(pos) && self.spawn_item(item, at).is_none() {
            return;
        }
        let frame = self.container_at_mut(pos).expect("validado");
        frame.items[0] = Default::default();
        frame.burn = 0;
        self.touch_container(pos);
        self.publish_container_tile(pos);
    }
    pub(crate) fn update_item_frame(&mut self, pos: [i32; 3], b: Block) {
        let d = frame_support(b.data);
        let support = [pos[0] + d[0], pos[1], pos[2] + d[2]];
        let Some(_block) = self.world.resident_block(support) else {
            self.world.defer_block_update(pos);
            return;
        };
        if self.rs_placement_supported(pos, b) {
            return;
        }
        let mut drops = vec![(pos, plain(389, 1))];
        drops.extend(
            self.container_break_items(pos)
                .into_iter()
                .map(|item| (pos, item)),
        );
        let changes = vec![aetheris_plugin_api::block_updates::BlockChange {
            position: pos,
            before: [b.id, b.data],
            after: [0, 0],
        }];
        // Inclui o item exposto e a moldura na mesma decisão, antes de remover a tile.
        let before = self
            .container_at(pos)
            .map(|c| inventory::item(c.items[0]))
            .unwrap_or_default();
        if before.id != 0
            && !self.world_inventory_allowed(&[aetheris_plugin_api::WorldInventoryChange {
                position: pos,
                slot: 0,
                before: transactions::item(before),
                after: Default::default(),
            }])
        {
            self.world.defer_block_update(pos);
            return;
        }
        if self.farm_commit(
            None,
            aetheris_plugin_api::block_updates::BlockUpdateCause::Support,
            changes,
            None,
            drops,
        ) {
            self.remove_container(pos);
        } else {
            self.world.defer_block_update(pos);
        }
    }
}
