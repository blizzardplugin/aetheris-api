//! Native sign editor after placement; imported text never grants editing rights.
use super::*;
use aetheris_plugin_api::block_updates::{BlockChange, BlockUpdateCause};
impl Game {
    pub(crate) fn update_sign_support(&mut self, pos: [i32; 3], block: Block) {
        let d = if block.id == 63 {
            [0, -1, 0]
        } else {
            match block.data {
                2 => [0, 0, 1],
                3 => [0, 0, -1],
                4 => [1, 0, 0],
                _ => [-1, 0, 0],
            }
        };
        if self
            .world
            .resident_block(std::array::from_fn(|i| pos[i] + d[i]))
            .is_none()
        {
            self.world.defer_block_update(pos);
            return;
        }
        if self.rs_placement_supported(pos, block) {
            return;
        }
        let sign = ItemStack {
            id: 323,
            count: 1,
            ..Default::default()
        };
        if !self.farm_commit(
            None,
            BlockUpdateCause::Support,
            vec![BlockChange {
                position: pos,
                before: [block.id, block.data],
                after: [0, 0],
            }],
            None,
            vec![(pos, sign)],
        ) {
            self.world.defer_block_update(pos);
        }
    }
    pub(crate) fn plugin_edit_sign(
        &mut self,
        id: ConnectionId,
        pos: [i32; 3],
        lines: [String; 4],
    ) -> Result<(), String> {
        let mut updated = self
            .dynamics
            .signs
            .iter()
            .find(|s| s.position == pos)
            .cloned()
            .ok_or("placa indisponível")?;
        if !self
            .world
            .resident_block(pos)
            .is_some_and(|b| b.id == updated.block)
        {
            return Err("placa alterada".into());
        }
        let mut event = SignChangeEvent {
            player: id.0,
            position: pos,
            lines,
            cancelled: false,
        };
        let report = self.events.sign_change.dispatch(&mut event);
        event.cancelled = self.plugin_sign(&event, event.cancelled || !report.failures.is_empty());
        self.report(report);
        updated.lines = event.lines;
        if event.cancelled || !updated.valid() {
            return Err("edição de placa vetada/inválida".into());
        }
        let block = self.world.resident_block(pos).ok_or("placa removida")?;
        if !self.authorize_block_changes(
            Some(id),
            BlockUpdateCause::SignEdit,
            &[BlockChange {
                position: pos,
                before: [block.id, block.data],
                after: [block.id, block.data],
            }],
        ) {
            return Err("edição de placa vetada".into());
        }
        *self
            .dynamics
            .signs
            .iter_mut()
            .find(|s| s.position == pos)
            .ok_or("placa removida")? = updated;
        self.dynamics.dirty = true;
        self.publish_container_tile(pos);
        Ok(())
    }
    pub(super) fn edit_sign(&mut self, id: ConnectionId, pos: [i32; 3], lines: [String; 4]) {
        let p = &self.players[&id];
        let Some((pending, until)) = p.sign_editor else {
            return;
        };
        if pending != pos
            || self.tick > until
            || !self.action_allowed(id, pos[0], pos[1] as u8, pos[2])
        {
            return;
        }
        let Some(sign) = self
            .dynamics
            .signs
            .iter()
            .find(|s| s.position == pos)
            .cloned()
        else {
            return;
        };
        if !self
            .world
            .resident_block(pos)
            .is_some_and(|b| b.id == sign.block)
        {
            return;
        }
        let mut event = SignChangeEvent {
            player: id.0,
            position: pos,
            lines,
            cancelled: false,
        };
        let report = self.events.sign_change.dispatch(&mut event);
        event.cancelled = self.plugin_sign(&event, event.cancelled || !report.failures.is_empty());
        event.cancelled |= !report.failures.is_empty();
        self.report(report);
        let mut updated = sign;
        updated.lines = event.lines;
        let block = self.world.resident_block(pos).unwrap();
        if event.cancelled
            || !updated.valid()
            || !self.authorize_block_changes(
                Some(id),
                BlockUpdateCause::SignEdit,
                &[BlockChange {
                    position: pos,
                    before: [block.id, block.data],
                    after: [block.id, block.data],
                }],
            )
        {
            self.publish_container_tile(pos);
            return;
        }
        *self
            .dynamics
            .signs
            .iter_mut()
            .find(|s| s.position == pos)
            .unwrap() = updated;
        self.players.get_mut(&id).unwrap().sign_editor = None;
        self.dynamics.dirty = true;
        self.publish_container_tile(pos);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use aetheris_plugin_api::PluginId;
    #[test]
    fn placement_editor_ownership_veto_validation_and_restart() {
        let (dir, mut g, _) = crate::tests::setup();
        let actor = ConnectionId(201);
        crate::tests::joined(&mut g, actor);
        let other = ConnectionId(202);
        crate::tests::joined(&mut g, other);
        let item = ItemStack {
            id: 323,
            count: 2,
            ..Default::default()
        };
        let p = g.players.get_mut(&actor).unwrap();
        p.survival = true;
        p.inventory = [Default::default(); 36];
        p.inventory[0] = item;
        p.hotbar[0] = Some(0);
        p.selected = 0;
        g.place_block(
            actor,
            game::BlockUse {
                hit: [0.5; 3],
                x: 2,
                y: 3,
                z: 0,
                face: 1,
                item,
                slot: 0,
            },
        );
        assert_eq!(g.world.resident_block([2, 4, 0]).unwrap().id, 63);
        assert_eq!(g.players[&actor].inventory[0].count, 1);
        let text = ["Brasil".into(), "".into(), "".into(), "Olá".into()];
        g.edit_sign(other, [2, 4, 0], text.clone());
        assert_eq!(g.dynamics.signs[0].lines, [""; 4]);
        g.events
            .sign_change
            .register(PluginId(900), 0, false, |e| {
                e.cancelled = true;
                Ok(())
            })
            .unwrap();
        g.edit_sign(actor, [2, 4, 0], text.clone());
        assert_eq!(g.dynamics.signs[0].lines, [""; 4]);
        g.events.sign_change.remove_owner(PluginId(900));
        g.edit_sign(actor, [2, 4, 0], text.clone());
        assert_eq!(g.dynamics.signs[0].lines, text);
        g.edit_sign(
            actor,
            [2, 4, 0],
            ["forged".into(), "".into(), "".into(), "".into()],
        );
        assert_eq!(g.dynamics.signs[0].lines, text);
        g.shutdown().unwrap();
        drop(g);
        let store = ChunkStore::open(&dir.path().join("world"), 0).unwrap();
        assert_eq!(store.load_simulation().unwrap().signs[0].lines, text);
    }
}
