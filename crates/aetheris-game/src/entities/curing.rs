//! Golden apple + weakness; progress belongs to the world journal, never wall-clock time.
use super::*;
impl Game {
    pub(super) fn start_zombie_cure(&mut self, actor: ConnectionId, target: u64) -> bool {
        let Some(mut e) = self
            .dynamics
            .entities
            .get(&target)
            .filter(|e| e.kind == 44)
            .cloned()
        else {
            return false;
        };
        if !self.creature_access(actor, &e) {
            return true;
        }
        let p = &self.players[&actor];
        let held = p.held_item();
        if held.id != 322
            || held.data != 0
            || !e.effects.iter().any(|v| v.id == 18)
            || e.mob.as_ref().is_some_and(|m| m.cure_ticks > 0)
        {
            return true;
        }
        let Some(slot) = p.hotbar[p.selected] else {
            return true;
        };
        let mut next = p.inventory;
        if p.survival {
            next[slot as usize].count -= 1;
            if next[slot as usize].count == 0 {
                next[slot as usize] = Default::default();
            }
        }
        if !self.creature_authorize(actor, &e, AnimalInteraction::Cure, &next) {
            return true;
        }
        let ticks = 3600 + (random::next() % 2401) as u16;
        e.mob.get_or_insert_default().cure_ticks = ticks;
        e.effects.retain(|v| !matches!(v.id, 5 | 18));
        let amplifier = self.world_difficulty().saturating_sub(1).min(2);
        e.effects.push(aetheris_storage::StoredEffect {
            id: 5,
            amplifier,
            ticks: u32::from(ticks),
        });
        self.players.get_mut(&actor).unwrap().inventory = next;
        self.dynamics.entities.insert(target, e);
        self.dynamics.dirty = true;
        self.entity_packet(target, game::mob_effect(target, 3, 18, 0, 0));
        self.entity_packet(
            target,
            game::mob_effect(target, 1, 5, amplifier, u32::from(ticks)),
        );
        self.checkpoint_inventory(actor);
        self.resync_inventory(actor);
        true
    }
    pub(super) fn tick_zombie_cure(&mut self, e: &mut StoredEntity) {
        let ticks = e.mob.as_ref().map_or(0, |m| m.cure_ticks);
        if e.kind != 44 || e.health == 0 || ticks == 0 {
            return;
        }
        if !self.world.contains(ChunkPos::from_block(
            e.position[0].floor() as i32,
            e.position[2].floor() as i32,
        )) {
            return;
        }
        let mut speed = 1;
        if random::next().is_multiple_of(100) && self.ecology_work(e.id, 8) {
            let at = e.position.map(|v| v.floor() as i32);
            let mut found = 0;
            'scan: for x in -4..=4 {
                for y in -4..=4 {
                    for z in -4..=4 {
                        if self
                            .world
                            .resident_block([at[0] + x, at[1] + y, at[2] + z])
                            .is_some_and(|b| matches!(b.id, 26 | 101))
                        {
                            found += 1;
                            if random::next() % 10 < 3 {
                                speed += 1;
                            }
                            if found == 14 {
                                break 'scan;
                            }
                        }
                    }
                }
            }
        }
        if ticks > speed {
            e.mob.as_mut().unwrap().cure_ticks -= speed;
            return;
        }
        let mut drops: Vec<_> = e.armor.iter().copied().filter(|i| i.id != 0).collect();
        if e.item.id != 0 {
            drops.push(e.item);
        }
        if drops.iter().any(|item| {
            let item = inventory::item(*item);
            !catalog::allowed(item) || !self.dynamics.documents.contains(item.properties)
        }) || self.dynamics.entities.len() + drops.len() > MAX_ENTITIES
            || self
                .dynamics
                .next_id
                .checked_add(drops.len() as u64)
                .is_none()
        {
            e.set_health(9.125);
            e.mob.as_mut().unwrap().cure_ticks = 1;
            return;
        }
        for item in drops {
            self.spawn_item(inventory::item(item), position(e.position));
        }
        e.armor = Default::default();
        e.item = Default::default();
        let previous = e.mob.take().unwrap_or_default();
        let villager = previous.villager.unwrap_or_default();
        e.kind = 15;
        e.set_health(20.0);
        e.owner = 0;
        e.owner_key = None;
        e.delay = 0;
        e.mob = Some(aetheris_storage::MobState {
            villager: Some(villager),
            fishing_pull_ticks: previous.fishing_pull_ticks,
            ..Default::default()
        });
        e.effects.retain(|v| !matches!(v.id, 5 | 9));
        e.effects.push(aetheris_storage::StoredEffect {
            id: 9,
            amplifier: 0,
            ticks: 200,
        });
        self.entity_packet(e.id, game::remove_entity(e.id));
        for player in self.players.values_mut() {
            player.seen_entities.remove(&e.id);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use aetheris_plugin_api::PluginId;
    #[test]
    fn weakness_apple_veto_progress_recovery_and_equipment_custody() {
        let (dir, mut g, _) = crate::tests::setup();
        let actor = ConnectionId(205);
        crate::tests::joined(&mut g, actor);
        let z = g
            .spawn_mob(
                44,
                Position {
                    x: 2.5,
                    y: 4.,
                    z: 0.5,
                },
            )
            .unwrap();
        let p = g.players.get_mut(&actor).unwrap();
        p.survival = true;
        p.inventory = [Default::default(); 36];
        p.inventory[0] = ItemStack {
            id: 322,
            count: 2,
            ..Default::default()
        };
        p.hotbar[0] = Some(0);
        p.selected = 0;
        p.seen_entities.insert(z);
        g.start_zombie_cure(actor, z);
        assert_eq!(g.players[&actor].inventory[0].count, 2);
        assert!(g.apply_mob_effect(z, 18, 1200, 0));
        g.events
            .inventory
            .register(PluginId(902), 0, false, |e| {
                e.cancelled = true;
                Ok(())
            })
            .unwrap();
        g.start_zombie_cure(actor, z);
        assert_eq!(g.players[&actor].inventory[0].count, 2);
        assert_eq!(
            g.dynamics.entities[&z]
                .mob
                .as_ref()
                .map_or(0, |m| m.cure_ticks),
            0
        );
        g.events.inventory.remove_owner(PluginId(902));
        g.start_zombie_cure(actor, z);
        assert_eq!(g.players[&actor].inventory[0].count, 1);
        assert!(!g.dynamics.entities[&z].effects.iter().any(|e| e.id == 18));
        let time = g.dynamics.entities[&z].mob.as_ref().unwrap().cure_ticks;
        assert!((3600..=6000).contains(&time));
        g.start_zombie_cure(actor, z);
        assert_eq!(g.players[&actor].inventory[0].count, 1);
        g.shutdown().unwrap();
        let config = g.config.clone();
        drop(g);
        let store = ChunkStore::open(&dir.path().join("world"), 0).unwrap();
        let state = store.load_simulation().unwrap();
        assert_eq!(state.entities[0].mob.as_ref().unwrap().cure_ticks, time);
        assert_eq!(
            &std::fs::read(dir.path().join("world/simulation.aesm")).unwrap()[..8],
            b"AESM0013"
        );
        store.upgrade_simulation().unwrap();
        assert_eq!(
            std::fs::read(dir.path().join("world/simulation.aesm")).unwrap()[..8],
            *b"AESM0013"
        );
        drop(store);
        let (_network, side) = aetheris_network::bridge::bridge();
        let mut g = Game::new(config, side, Metrics::new().unwrap()).unwrap();
        let deadline = Instant::now() + Duration::from_secs(10);
        while !g.world.contains(ChunkPos { x: 0, z: 0 }) {
            assert!(Instant::now() < deadline);
            g.tick(0).unwrap();
            std::thread::sleep(Duration::from_millis(10));
        }
        let mut e = g.dynamics.entities[&z].clone();
        e.set_health(9.125);
        e.mob.as_mut().unwrap().cure_ticks = 1;
        e.armor[0] = aetheris_storage::StoredItem {
            id: 298,
            count: 1,
            ..Default::default()
        };
        g.tick_zombie_cure(&mut e);
        assert_eq!(e.kind, 15);
        assert_eq!(e.precise_health(), 20.0);
        assert!(e.armor.iter().all(|i| i.id == 0));
        assert!(e.effects.iter().any(|e| e.id == 9));
        assert!(e.valid());
        assert_eq!(
            g.dynamics
                .entities
                .values()
                .filter(|e| e.kind == 0 && e.item.id == 298)
                .count(),
            1
        );
        g.dynamics.entities.insert(z, e);
        g.shutdown().unwrap();
    }
}
