//! Historical cauldron levels 0..6; item, terrain and tile changes share the journal.
use super::*;
use aetheris_plugin_api::{
    InventoryAction,
    block_updates::{BlockChange, BlockUpdateCause},
};
use aetheris_storage::LegacyTile;

const DYES: [u32; 16] = [
    0x1e1b1b, 0xb3312c, 0x3d511a, 0x51301a, 0x253192, 0x7b2fbe, 0x287697, 0x999999, 0x434343,
    0xd88198, 0x41cd34, 0xdecf2a, 0x6689d3, 0xc354cd, 0xeb8844, 0xf0f0f0,
];
fn mix(a: u32, b: u32) -> u32 {
    [0, 8, 16]
        .into_iter()
        .map(|s| ((((a >> s) & 255) + ((b >> s) & 255)) / 2) << s)
        .sum()
}
fn replace_one(slots: &mut [ItemStack; 36], slot: usize, result: ItemStack) -> bool {
    slots[slot].count -= 1;
    if slots[slot].count == 0 {
        slots[slot] = result;
        true
    } else {
        containers::insert(slots, result)
    }
}
fn tile(
    previous: Option<&LegacyTile>,
    pos: [i32; 3],
    potion: Option<u16>,
    splash: bool,
    color: Option<u32>,
) -> LegacyTile {
    let mut nbt = vec![10, 0, 0];
    if previous
        .is_none_or(|old| !aetheris_items::opaque_nbt::fields(&old.nbt).any(|f| f.name == "Items"))
    {
        nbt.extend([9, 5, 0]);
        nbt.extend(b"Items");
        nbt.extend([10, 0, 0, 0, 0]);
    }
    if let Some(old) = previous {
        for f in aetheris_items::opaque_nbt::fields(&old.nbt) {
            if !matches!(f.name, "PotionId" | "SplashPotion" | "CustomColor") {
                nbt.extend(f.bytes);
            }
        }
    }
    for (kind, name, payload) in [
        (
            2,
            "PotionId",
            potion.map_or(-1, |v| v as i16).to_le_bytes().to_vec(),
        ),
        (1, "SplashPotion", vec![u8::from(splash)]),
    ] {
        nbt.push(kind);
        nbt.extend((name.len() as u16).to_le_bytes());
        nbt.extend(name.as_bytes());
        nbt.extend(payload);
    }
    if let Some(color) = color {
        nbt.push(3);
        nbt.extend(11u16.to_le_bytes());
        nbt.extend(b"CustomColor");
        nbt.extend(color.to_le_bytes());
    }
    nbt.push(0);
    LegacyTile {
        position: pos,
        block: 118,
        kind: "Cauldron".into(),
        nbt,
    }
}
impl Game {
    pub(super) fn cauldron_capacity(&self, pos: [i32; 3]) -> bool {
        let mut next = self.dynamics.legacy.clone();
        next.tiles.retain(|t| t.position != pos);
        next.tiles.push(tile(None, pos, None, false, None));
        next.valid()
    }
    pub(super) fn add_cauldron(&mut self, pos: [i32; 3]) {
        self.dynamics.legacy.tiles.retain(|t| t.position != pos);
        self.dynamics
            .legacy
            .tiles
            .push(tile(None, pos, None, false, None));
        self.dynamics.dirty = true;
        self.publish_container_tile(pos);
    }
    pub(super) fn use_cauldron(&mut self, id: ConnectionId, request: game::BlockUse) -> bool {
        let pos = [request.x, request.y, request.z];
        let Some(old) = self.world.resident_block(pos).filter(|b| b.id == 118) else {
            return false;
        };
        if request.face > 5
            || old.data > 6
            || !self.action_allowed(id, pos[0], pos[1] as u8, pos[2])
        {
            return true;
        }
        let p = &self.players[&id];
        if p.transfer.is_some() || p.container.is_some() {
            return true;
        }
        let held = p.held_item();
        let Some(slot) = p.hotbar[p.selected].map(usize::from) else {
            return true;
        };
        let survival = p.survival;
        let mut next = p.inventory;
        let mut level = old.data;
        let mut potion = self
            .legacy_tile_number(pos, "PotionId")
            .filter(|v| *v >= 0.)
            .map(|v| v as u16);
        let mut splash = self.legacy_tile_number(pos, "SplashPotion").unwrap_or(0.) != 0.;
        let mut color = self
            .legacy_tile_number(pos, "CustomColor")
            .map(|v| v as u32);
        let mut result = None;
        match (held.id, held.data) {
            (325, 8) if level != 6 || potion.is_some() || color.is_some() => {
                level = if potion.is_some() { 0 } else { 6 };
                potion = None;
                splash = false;
                color = None;
                result = Some(ItemStack {
                    id: 325,
                    count: 1,
                    ..Default::default()
                });
            }
            (325, 0) if level == 6 && potion.is_none() && color.is_none() => {
                level = 0;
                result = Some(ItemStack {
                    id: 325,
                    data: 8,
                    count: 1,
                    ..Default::default()
                });
            }
            (373 | 438, 0..=36) => {
                let incoming = if held.data == 0 {
                    None
                } else {
                    Some(held.data)
                };
                let incoming_splash = held.id == 438 && incoming.is_some();
                if level > 0
                    && (potion != incoming || (incoming.is_some() && splash != incoming_splash))
                {
                    level = 0;
                    potion = None;
                    splash = false;
                    color = None;
                } else if level < 6 {
                    level = (level + 2).min(6);
                    potion = incoming;
                    splash = incoming_splash;
                    color = None;
                } else {
                    return true;
                }
                result = Some(ItemStack {
                    id: 374,
                    count: 1,
                    ..Default::default()
                });
            }
            (374, 0) if level >= 2 => {
                level -= 2;
                result = Some(ItemStack {
                    id: if splash { 438 } else { 373 },
                    count: 1,
                    data: potion.unwrap_or(0),
                    ..Default::default()
                });
            }
            (351, 0..=15) if level > 0 && potion.is_none() => {
                let dye = DYES[held.data as usize];
                color = Some(color.map_or(dye, |old| mix(old, dye)));
                if survival {
                    next[slot].count -= 1;
                    if next[slot].count == 0 {
                        next[slot] = Default::default();
                    }
                }
            }
            (298..=301, _) if level > 0 && potion.is_none() => {
                if held.properties.color == color {
                    return true;
                }
                next[slot].properties.color = color;
                level -= 1;
            }
            _ => return true,
        }
        if level == 0 {
            potion = None;
            splash = false;
            color = None;
        }
        if survival
            && let Some(result) = result
            && !replace_one(&mut next, slot, result)
        {
            self.resync_inventory(id);
            return true;
        }
        if next.iter().any(|i| !catalog::allowed(*i)) {
            return true;
        }
        let old_tile = self
            .dynamics
            .legacy
            .tiles
            .iter()
            .find(|t| t.position == pos);
        let updated = tile(old_tile, pos, potion, splash, color);
        let mut candidate = self.dynamics.legacy.clone();
        candidate.tiles.retain(|t| t.position != pos);
        candidate.tiles.push(updated.clone());
        if !candidate.valid()
            || !self.authorize_block_changes(
                Some(id),
                BlockUpdateCause::Cauldron,
                &[BlockChange {
                    position: pos,
                    before: [old.id, old.data],
                    after: [118, level],
                }],
            )
            || !self.authorize_inventory(
                id,
                InventoryAction::Bucket,
                &transactions::differences(&self.players[&id].inventory, &next),
            )
        {
            self.restore_block(id, pos[0], pos[1] as u8, pos[2]);
            self.publish_container_tile(pos);
            self.resync_inventory(id);
            return true;
        }
        let block = Block {
            id: 118,
            data: level,
        };
        if self
            .world
            .set_block(pos[0], pos[1] as u8, pos[2], block)
            .is_err()
        {
            return true;
        }
        self.dynamics.legacy.tiles.retain(|t| t.position != pos);
        self.dynamics.legacy.tiles.push(updated);
        self.dynamics.dirty = true;
        self.players.get_mut(&id).unwrap().inventory = next;
        self.publish_block(pos[0], pos[1] as u8, pos[2], block, None);
        self.publish_container_tile(pos);
        self.checkpoint_inventory(id);
        self.resync_inventory(id);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use aetheris_plugin_api::PluginId;
    fn hold(g: &mut Game, actor: ConnectionId, id: u16, data: u16, count: u8) {
        let p = g.players.get_mut(&actor).unwrap();
        p.survival = true;
        p.inventory = [Default::default(); 36];
        p.inventory[0] = ItemStack {
            id,
            data,
            count,
            ..Default::default()
        };
        p.selected = 0;
        p.hotbar[0] = Some(0);
        p.actions = crate::input::TokenBucket::new(20., 8., g.now);
    }
    fn use_it(g: &mut Game, actor: ConnectionId) {
        let item = g.players[&actor].held_item();
        g.place_block(
            actor,
            game::BlockUse {
                hit: [0.5; 3],
                x: 2,
                y: 4,
                z: 0,
                face: 1,
                item,
                slot: 0,
            },
        );
    }
    #[test]
    fn water_bottles_dye_leather_and_potions_commit_and_survive_restart() {
        let (dir, mut g, _) = crate::tests::setup();
        let actor = ConnectionId(203);
        crate::tests::joined(&mut g, actor);
        hold(&mut g, actor, 380, 0, 1);
        g.place_block(
            actor,
            game::BlockUse {
                hit: [0.5; 3],
                x: 2,
                y: 3,
                z: 0,
                face: 1,
                item: g.players[&actor].held_item(),
                slot: 0,
            },
        );
        assert_eq!(g.world.resident_block([2, 4, 0]).unwrap().id, 118);
        assert_eq!(g.players[&actor].inventory[0].id, 0);
        assert_eq!(g.dynamics.legacy.tiles[0].kind, "Cauldron");
        hold(&mut g, actor, 325, 8, 1);
        use_it(&mut g, actor);
        assert_eq!(g.world.resident_block([2, 4, 0]).unwrap().data, 6);
        assert_eq!(g.players[&actor].inventory[0].data, 0);
        hold(&mut g, actor, 374, 0, 2);
        use_it(&mut g, actor);
        assert_eq!(g.world.resident_block([2, 4, 0]).unwrap().data, 4);
        assert_eq!(g.players[&actor].inventory[1].id, 373);
        hold(&mut g, actor, 351, 1, 2);
        use_it(&mut g, actor);
        assert_eq!(
            g.legacy_tile_number([2, 4, 0], "CustomColor"),
            Some(f64::from(DYES[1]))
        );
        hold(&mut g, actor, 299, 0, 1);
        use_it(&mut g, actor);
        assert_eq!(
            g.players[&actor].inventory[0].properties.color,
            Some(DYES[1])
        );
        assert_eq!(g.world.resident_block([2, 4, 0]).unwrap().data, 3);
        hold(&mut g, actor, 325, 8, 1);
        use_it(&mut g, actor);
        hold(&mut g, actor, 438, 5, 1);
        use_it(&mut g, actor);
        assert_eq!(g.world.resident_block([2, 4, 0]).unwrap().data, 0);
        hold(&mut g, actor, 438, 5, 1);
        use_it(&mut g, actor);
        assert_eq!(g.legacy_tile_number([2, 4, 0], "PotionId"), Some(5.));
        hold(&mut g, actor, 374, 0, 1);
        use_it(&mut g, actor);
        assert_eq!(
            (
                g.players[&actor].inventory[0].id,
                g.players[&actor].inventory[0].data
            ),
            (438, 5)
        );
        hold(&mut g, actor, 438, 5, 1);
        use_it(&mut g, actor);
        let state = g.dynamics.legacy.clone();
        g.shutdown().unwrap();
        drop(g);
        let store = ChunkStore::open(&dir.path().join("world"), 0).unwrap();
        assert_eq!(store.load_simulation().unwrap().legacy, state);
    }
    #[test]
    fn cauldron_veto_or_full_inventory_preserves_every_custody() {
        let (_dir, mut g, _) = crate::tests::setup();
        let actor = ConnectionId(204);
        crate::tests::joined(&mut g, actor);
        g.world
            .set_block(2, 4, 0, Block { id: 118, data: 0 })
            .unwrap();
        hold(&mut g, actor, 325, 8, 1);
        let before = g.players[&actor].inventory;
        g.events
            .inventory
            .register(PluginId(901), 0, false, |e| {
                e.cancelled = true;
                Ok(())
            })
            .unwrap();
        use_it(&mut g, actor);
        assert_eq!(g.players[&actor].inventory, before);
        assert_eq!(g.world.resident_block([2, 4, 0]).unwrap().data, 0);
        assert!(g.dynamics.legacy.tiles.is_empty());
        g.events.inventory.remove_owner(PluginId(901));
        hold(&mut g, actor, 325, 8, 1);
        use_it(&mut g, actor);
        hold(&mut g, actor, 374, 0, 64);
        for slot in &mut g.players.get_mut(&actor).unwrap().inventory[1..] {
            *slot = ItemStack {
                id: 1,
                count: 64,
                ..Default::default()
            };
        }
        let before = g.players[&actor].inventory;
        use_it(&mut g, actor);
        assert_eq!(g.players[&actor].inventory, before);
        assert_eq!(g.world.resident_block([2, 4, 0]).unwrap().data, 6);
    }
}
