//! Legacy hook entity 77. Rewards and rod wear commit together through inventory events.
use super::*;
use crate::enchantments::Rng;
fn wait(level: u8, rng: &mut Rng) -> u16 {
    (100 + rng.below(501))
        .saturating_sub(u32::from(level.min(3)) * 100)
        .max(1) as u16
}
fn loot(luck: u8, rng: &mut Rng) -> ItemStack {
    let luck = u32::from(luck.min(3));
    let fish = 85 - luck;
    let junk = 10 - luck * 2;
    let roll = rng.below(fish + junk + 5 + luck * 2);
    let mut item = if roll < fish {
        ItemStack {
            id: 349,
            count: 1,
            data: match rng.below(100) {
                0..=59 => 0,
                60..=84 => 1,
                85..=97 => 3,
                _ => 2,
            },
            ..Default::default()
        }
    } else if roll < fish + junk {
        let id = [301, 281, 346, 334, 367, 280, 287, 373, 131, 351][rng.below(10) as usize];
        ItemStack {
            id,
            count: if id == 351 { 10 } else { 1 },
            ..Default::default()
        }
    } else {
        let id = [261, 346, 403, 421, 329, 111][rng.below(6) as usize];
        let mut item = ItemStack {
            id,
            count: 1,
            ..Default::default()
        };
        if matches!(id, 261 | 346 | 403) {
            item.enchantments = crate::enchantments::generate(
                ItemStack {
                    id: if id == 403 { 340 } else { id },
                    count: 1,
                    ..Default::default()
                },
                30,
                rng,
            );
        }
        item
    };
    if let Some(max) = catalog::durability(item.id) {
        item.data = (u32::from(max) * (10 + rng.below(81)) / 100) as u16;
    }
    debug_assert!(catalog::allowed(item));
    item
}
impl Game {
    pub(crate) fn use_fishing_rod(&mut self, id: ConnectionId) -> bool {
        let p = self.players.get_mut(&id).expect("resident player");
        if p.held_item().id != 346 {
            return false;
        }
        p.actions.refill(self.now);
        if !p.actions.spend(1.0) {
            return true;
        }
        if p.phase != Phase::Spawned || p.vitals.health == 0 {
            return true;
        }
        let Some(slot) = p.hotbar[p.selected] else {
            return true;
        };
        let key = p.identity.as_ref().map(inventory::key);
        let hook = self
            .dynamics
            .entities
            .values()
            .find(|e| e.kind == 77 && e.owner == id.0 && e.owner_key == key)
            .cloned();
        if let Some(hook) = hook {
            if hook.item != inventory::stored(p.held_item()) {
                self.remove_world_entity(hook.id);
                return true;
            }
            let mut next = p.inventory;
            let caught = hook.flags == 1 && hook.delay > 0;
            let mut rng = Rng(random::next());
            if p.survival {
                crate::survival::combat::wear(
                    &mut next[slot as usize],
                    if caught {
                        1
                    } else if hook.motion == [0.0; 3] {
                        2
                    } else {
                        0
                    },
                );
            }
            if caught && !containers::insert(&mut next, loot(hook.item.enchantments[23], &mut rng))
            {
                self.resync_inventory(id);
                return true;
            }
            let changes = transactions::differences(&p.inventory, &next);
            if !changes.is_empty()
                && !self.authorize_inventory(id, InventoryAction::Pickup, &changes)
            {
                self.resync_inventory(id);
                return true;
            }
            self.players.get_mut(&id).unwrap().inventory = next;
            self.remove_world_entity(hook.id);
            self.checkpoint_inventory(id);
            if caught {
                self.grant_experience(id, 1 + rng.below(6));
            }
            self.resync_inventory(id);
        } else {
            if self
                .dynamics
                .entities
                .values()
                .filter(|e| e.kind == 77)
                .count()
                >= 64
            {
                return true;
            }
            let rod = p.held_item();
            let yaw = p.rotation[0].to_radians();
            let pitch = p.rotation[2].to_radians();
            let motion = [
                -yaw.sin() * pitch.cos() * 1.5,
                -pitch.sin() * 1.5,
                yaw.cos() * pitch.cos() * 1.5,
            ];
            let at = [p.position.x, p.position.y + EYE_HEIGHT, p.position.z];
            self.new_entity(77, at, motion, rod, id.0);
        }
        true
    }
    pub(super) fn step_fishing(&mut self, e: &mut StoredEntity) -> bool {
        let Some(p) = self.players.get(&ConnectionId(e.owner)).filter(|p| {
            p.phase == Phase::Spawned
                && p.vitals.health > 0
                && p.identity.as_ref().map(inventory::key) == e.owner_key
                && inventory::stored(p.held_item()) == e.item
        }) else {
            return false;
        };
        if distance(coordinates(p.position), e.position) > 32.0 || e.age >= 6000 {
            return false;
        }
        let cell = e.position.map(|v| v.floor() as i32);
        let Some(block) = self.world.resident_block(cell) else {
            return true;
        };
        if aetheris_world::water::is_water(block) {
            e.motion = [e.motion[0] * 0.5, 0.0, e.motion[2] * 0.5];
            if e.flags == 0 && e.delay > 0 {
                if !self.world.agriculture_sky(cell) && random::next().is_multiple_of(2) {
                    e.delay = e.delay.saturating_add(1);
                }
                if self.world.rain_reaches(cell) && random::next().is_multiple_of(4) {
                    e.delay = e.delay.saturating_sub(1);
                }
            }
            if e.delay == 0 {
                let mut rng = Rng(random::next());
                if e.flags == 0 && e.age > 1 {
                    e.flags = 1;
                    e.delay = 20 + rng.below(21) as u16;
                    self.entity_packet(e.id, game::entity_event(e.id, 13));
                } else {
                    e.flags = 0;
                    e.delay = wait(e.item.enchantments[24], &mut rng);
                }
            }
        } else {
            e.flags = 0;
            e.delay = wait(e.item.enchantments[24], &mut Rng(e.id ^ u64::from(e.age)));
            e.motion[1] = (e.motion[1] - 0.1).max(-3.9);
            let steps = ((e.motion.iter().map(|v| v * v).sum::<f32>()).sqrt() / 0.2)
                .ceil()
                .clamp(1.0, 32.0) as usize;
            for _ in 0..steps {
                let next = std::array::from_fn(|a| e.position[a] + e.motion[a] / steps as f32);
                let cell = next.map(|v| v.floor() as i32);
                let Some(b) = self.world.resident_block(cell) else {
                    e.motion = [0.0; 3];
                    return true;
                };
                if !aetheris_world::water::is_water(b) && b.id != 0 {
                    e.motion = [0.0; 3];
                    break;
                }
                e.position = next;
                if aetheris_world::water::is_water(b) {
                    break;
                }
            }
            e.motion = e.motion.map(|v| v * 0.95);
        }
        true
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn lure_wait_and_luck_loot_are_real_bounded_and_statistically_distinct() {
        let mut slow = Rng(91);
        let mut fast = Rng(91);
        let mut a = 0;
        let mut b = 0;
        for _ in 0..10000 {
            a += u64::from(wait(0, &mut slow));
            b += u64::from(wait(3, &mut fast));
        }
        assert!(b < a / 2);
        let mut none = Rng(73);
        let mut luck = Rng(73);
        let mut treasure = [0; 2];
        for _ in 0..20000 {
            for (index, rng, level) in [(0, &mut none, 0), (1, &mut luck, 3)] {
                let item = loot(level, rng);
                assert!(catalog::allowed(item));
                if matches!(item.id, 261 | 403 | 421 | 329 | 111)
                    || (item.id == 346 && item.enchantments != [0; 25])
                {
                    treasure[index] += 1;
                }
            }
        }
        assert!(treasure[1] > treasure[0] * 3 / 2);
    }
    #[test]
    fn catching_is_atomic_under_plugin_veto_and_awards_actual_items_xp_and_wear() {
        let (_dir, mut game, _side) = crate::tests::setup();
        let id = ConnectionId(1592);
        crate::tests::joined(&mut game, id);
        let p = game.players.get_mut(&id).unwrap();
        p.survival = true;
        p.inventory = [ItemStack::default(); 36];
        p.inventory[0] = ItemStack {
            id: 346,
            count: 1,
            ..Default::default()
        };
        p.hotbar[0] = Some(0);
        p.selected = 0;
        assert!(game.use_fishing_rod(id));
        let eid = game
            .dynamics
            .entities
            .values()
            .find(|e| e.kind == 77)
            .unwrap()
            .id;
        {
            let e = game.dynamics.entities.get_mut(&eid).unwrap();
            e.flags = 1;
            e.delay = 30;
        }
        let before = game.players[&id].inventory;
        game.events
            .inventory
            .register(aetheris_plugin_api::PluginId(902), 0, false, |event| {
                event.cancelled = true;
                Ok(())
            })
            .unwrap();
        game.use_fishing_rod(id);
        assert_eq!(game.players[&id].inventory, before);
        assert!(game.dynamics.entities.contains_key(&eid));
        assert_eq!(game.players[&id].experience, 0);
        game.events
            .inventory
            .remove_owner(aetheris_plugin_api::PluginId(902));
        game.use_fishing_rod(id);
        assert!(!game.dynamics.entities.contains_key(&eid));
        assert_eq!(game.players[&id].inventory[0].data, 1);
        assert!(game.players[&id].inventory[1..].iter().any(|i| i.id != 0));
        assert!((1..=6).contains(&game.players[&id].experience));
        game.shutdown().unwrap();
    }
}
