//! Legacy hook entity 77. Rewards and rod wear commit together through inventory events.
use super::*;
use crate::enchantments::Rng;
#[derive(Clone, Copy)]
pub(super) enum FishingTarget {
    Entity(u64),
    Player(ConnectionId, aetheris_storage::InventoryKey),
}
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
        let p = &self.players[&id];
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
            let origin = coordinates(p.position);
            let target = self
                .dynamics
                .fishing_targets
                .get(&hook.id)
                .copied()
                .filter(|t| {
                    self.fishing_target_position(*t)
                        .is_some_and(|at| distance(origin, at) <= 32.)
                });
            let caught = target.is_none() && hook.flags == 1 && hook.delay > 0;
            let mut rng = Rng(random::next());
            if p.survival {
                crate::survival::combat::wear(
                    &mut next[slot as usize],
                    if let Some(target) = target {
                        if matches!(target,FishingTarget::Entity(t) if self.dynamics.entities[&t].kind==0)
                        {
                            3
                        } else {
                            5
                        }
                    } else if caught {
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
            if let Some(target) = target {
                let entity = match target {
                    FishingTarget::Entity(e) => e,
                    FishingTarget::Player(p, _) => p.0,
                };
                let mut event = EntityInteractEvent {
                    player: id.0,
                    entity,
                    interaction: AnimalInteraction::FishingPull,
                    cancelled: false,
                };
                let report = self.events.entity_interact.dispatch(&mut event);
                event.cancelled =
                    self.plugin_interact(&event, event.cancelled || !report.failures.is_empty());
                event.cancelled |= !report.failures.is_empty();
                self.report(report);
                if event.cancelled {
                    return true;
                }
            }
            if !changes.is_empty()
                && !self.authorize_inventory(id, InventoryAction::Pickup, &changes)
            {
                self.resync_inventory(id);
                return true;
            }
            self.players.get_mut(&id).unwrap().inventory = next;
            if let Some(target) = target {
                self.pull_fishing_target(target, origin);
            }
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
        if let Some(target) = self.dynamics.fishing_targets.get(&e.id).copied() {
            if let Some(at) = self
                .fishing_target_position(target)
                .filter(|at| distance(coordinates(p.position), *at) <= 32.)
            {
                e.position = at;
                e.motion = [0.; 3];
                e.flags = 0;
                e.delay = 0;
                return true;
            }
            self.dynamics.fishing_targets.remove(&e.id);
        }
        let cell = e.position.map(|v| v.floor() as i32);
        let Some(block) = self.world.resident_block(cell) else {
            return true;
        };
        if let Some(target) = self.fishing_contact(e, e.position) {
            self.dynamics.fishing_targets.insert(e.id, target);
            e.motion = [0.; 3];
            e.flags = 0;
            e.delay = 0;
            return true;
        }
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
                let local: [f32; 3] = std::array::from_fn(|i| next[i] - cell[i] as f32);
                if !aetheris_world::water::is_water(b)
                    && aetheris_world::blocks::collides(
                        b,
                        local.map(|v| v - 0.1),
                        local.map(|v| v + 0.1),
                    )
                {
                    e.motion = [0.0; 3];
                    break;
                }
                e.position = next;
                if let Some(target) = self.fishing_contact(e, next) {
                    self.dynamics.fishing_targets.insert(e.id, target);
                    e.motion = [0.; 3];
                    e.flags = 0;
                    e.delay = 0;
                    return true;
                }
                if aetheris_world::water::is_water(b) {
                    break;
                }
            }
            e.motion = e.motion.map(|v| v * 0.95);
        }
        true
    }
    fn fishing_target_position(&self, target: FishingTarget) -> Option<[f32; 3]> {
        match target {
            FishingTarget::Entity(id) => self
                .dynamics
                .entities
                .get(&id)
                .filter(|e| {
                    (e.kind == 0 || mobs::definition(e.kind).is_some()) && e.health > 0
                        || e.vehicle.is_some()
                })
                .map(|e| [e.position[0], e.position[1] + 0.25, e.position[2]]),
            FishingTarget::Player(id, key) => self
                .players
                .get(&id)
                .filter(|p| {
                    self.config.gameplay.pvp
                        && p.survival
                        && p.phase == Phase::Spawned
                        && p.vitals.health > 0
                        && p.identity.as_ref().map(inventory::key) == Some(key)
                })
                .map(|p| [p.position.x, p.position.y + 1., p.position.z]),
        }
    }
    fn fishing_contact(&self, hook: &StoredEntity, point: [f32; 3]) -> Option<FishingTarget> {
        if self.config.gameplay.pvp {
            for (id, p) in &self.players {
                if id.0 != hook.owner
                    && p.survival
                    && p.phase == Phase::Spawned
                    && p.vitals.health > 0
                    && (point[0] - p.position.x).abs() < 0.4
                    && (point[2] - p.position.z).abs() < 0.4
                    && (p.position.y..=p.position.y + 1.8).contains(&point[1])
                    && let Some(key) = p.identity.as_ref().map(inventory::key)
                {
                    return Some(FishingTarget::Player(*id, key));
                }
            }
        }
        let owner = self.players.get(&ConnectionId(hook.owner))?;
        self.dynamics
            .entities
            .values()
            .find(|e| {
                if e.id == hook.id
                    || !owner.seen_entities.contains(&e.id)
                    || !((e.kind == 0 || mobs::definition(e.kind).is_some()) && e.health > 0
                        || e.vehicle.is_some())
                {
                    return false;
                }
                let (w, h) = animals::dimensions(e).unwrap_or(if e.kind == 0 {
                    (0.25, 0.25)
                } else {
                    (1., 0.7)
                });
                (point[0] - e.position[0]).abs() < w / 2. + 0.1
                    && (point[2] - e.position[2]).abs() < w / 2. + 0.1
                    && (e.position[1]..=e.position[1] + h).contains(&point[1])
            })
            .map(|e| FishingTarget::Entity(e.id))
    }
    fn pull_fishing_target(&mut self, target: FishingTarget, origin: [f32; 3]) {
        let Some(at) = self.fishing_target_position(target) else {
            return;
        };
        let d: [f32; 3] = std::array::from_fn(|i| origin[i] - at[i]);
        let length = d.iter().map(|v| v * v).sum::<f32>().sqrt();
        let motion = [
            (d[0] * 0.1).clamp(-4., 4.),
            (d[1] * 0.1 + length.sqrt() * 0.08).clamp(-4., 4.),
            (d[2] * 0.1).clamp(-4., 4.),
        ];
        match target {
            FishingTarget::Entity(id) => {
                if let Some(e) = self.dynamics.entities.get_mut(&id) {
                    e.motion = motion;
                    if mobs::definition(e.kind).is_some() {
                        e.mob.get_or_insert_default().fishing_pull_ticks = 8;
                    }
                    self.dynamics.dirty = true;
                }
                self.entity_packet(id, game::entity_motion(id, motion));
            }
            FishingTarget::Player(id, _) => {
                self.dismount(id);
                self.leave_vehicle(id, false);
                let p = self.players.get_mut(&id).unwrap();
                p.impulse = motion;
                p.jump_base = p.position.y;
                self.send_checked(id, game::entity_motion(0, motion));
                self.broadcast_others(id, game::entity_motion(id.0, motion));
            }
        }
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

#[cfg(test)]
mod pull_tests {
    use super::*;
    use aetheris_plugin_api::PluginId;
    #[test]
    fn hook_attaches_to_a_real_swept_target_vetoes_and_pulls_with_rod_wear_without_loot() {
        let (_d, mut g, _) = crate::tests::setup();
        let actor = ConnectionId(206);
        crate::tests::joined(&mut g, actor);
        let target = g
            .spawn_mob(
                13,
                Position {
                    x: 0.5,
                    y: 4.,
                    z: 3.,
                },
            )
            .unwrap();
        let p = g.players.get_mut(&actor).unwrap();
        p.survival = true;
        p.inventory = [Default::default(); 36];
        p.inventory[0] = ItemStack {
            id: 346,
            count: 1,
            ..Default::default()
        };
        p.selected = 0;
        p.hotbar[0] = Some(0);
        p.rotation = [0.; 3];
        p.seen_entities.insert(target);
        g.use_fishing_rod(actor);
        let hook = g
            .dynamics
            .entities
            .values()
            .find(|e| e.kind == 77)
            .unwrap()
            .id;
        let mut e = g.dynamics.entities[&hook].clone();
        e.position = [0.5, 4.8, 1.5];
        e.motion = [0., 0., 1.5];
        assert!(g.step_fishing(&mut e));
        assert!(
            matches!(g.dynamics.fishing_targets.get(&hook),Some(FishingTarget::Entity(id)) if *id==target)
        );
        g.dynamics.entities.insert(hook, e);
        g.events
            .entity_interact
            .register(PluginId(903), 0, false, |e| {
                if e.interaction == AnimalInteraction::FishingPull {
                    e.cancelled = true;
                }
                Ok(())
            })
            .unwrap();
        g.use_fishing_rod(actor);
        assert_eq!(g.players[&actor].inventory[0].data, 0);
        assert!(g.dynamics.entities.contains_key(&hook));
        g.events.entity_interact.remove_owner(PluginId(903));
        g.use_fishing_rod(actor);
        assert_eq!(g.players[&actor].inventory[0].data, 5);
        assert!(!g.dynamics.entities.contains_key(&hook));
        assert!(g.dynamics.entities[&target].motion[2] < 0.);
        let mut pulled = g.dynamics.entities[&target].clone();
        let before = pulled.position[2];
        g.step_mob(&mut pulled);
        assert!(pulled.position[2] < before - 0.1);
        assert_eq!(pulled.mob.as_ref().unwrap().fishing_pull_ticks, 7);
        assert!(pulled.valid());
        assert_eq!(g.players[&actor].experience, 0);
        assert!(g.players[&actor].inventory[1..].iter().all(|i| i.id == 0));
        g.shutdown().unwrap();
    }
    #[test]
    fn player_hook_respects_pvp_identity_and_creative_immunity() {
        let (_d, mut g, _) = crate::tests::setup();
        let a = ConnectionId(207);
        let b = ConnectionId(208);
        crate::tests::joined(&mut g, a);
        crate::tests::joined(&mut g, b);
        let key = inventory::key(g.players[&b].identity.as_ref().unwrap());
        let target = FishingTarget::Player(b, key);
        g.players.get_mut(&b).unwrap().survival = true;
        assert!(g.fishing_target_position(target).is_none());
        g.config.gameplay.pvp = true;
        assert!(g.fishing_target_position(target).is_some());
        let mut wrong = key;
        wrong[16] ^= 1;
        assert!(
            g.fishing_target_position(FishingTarget::Player(b, wrong))
                .is_none()
        );
        g.pull_fishing_target(target, [-2., 4., 0.5]);
        assert!(g.players[&b].impulse[0] < 0.);
        g.players.get_mut(&b).unwrap().survival = false;
        assert!(g.fishing_target_position(target).is_none());
        g.shutdown().unwrap();
    }
}
