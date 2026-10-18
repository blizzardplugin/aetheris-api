//! Survival inicial: recursos conservados, mineração, necessidades e respawn com inventário mantido.
use super::*;
use aetheris_plugin_api::InventoryAction;

pub(crate) mod combat;
mod food;

const EAT_TIME: Duration = Duration::from_millis(1600);
const MINING_TOLERANCE: Duration = Duration::from_millis(100);
pub(super) struct Mining {
    position: [i32; 3],
    block: Block,
    held: ItemStack,
    since: Instant,
    duration: Duration,
}
fn pick_tier(id: u16) -> u8 {
    match id {
        270 | 285 => 1,
        274 => 2,
        257 => 3,
        278 => 4,
        _ => 0,
    }
}
fn required_pick_tier(id: u8) -> u8 {
    match id {
        49 => 4,
        14 | 56 | 73 | 74 | 129 => 3,
        15 | 21 => 2,
        23
        | 116
        | 117
        | 118
        | 125
        | 145
        | 154
        | 42
        | 1
        | 4
        | 16
        | 24
        | 43..=45
        | 48
        | 61
        | 62
        | 67
        | 87
        | 98
        | 112
        | 121
        | 153
        | 155 => 1,
        _ => 0,
    }
}
fn mining_seconds(block: Block, item: ItemStack) -> Option<f32> {
    let hardness = match block.id {
        0 | 7 | 8..=11 => return None,
        31
        | 32
        | 37..=40
        | 50
        | 55
        | 59
        | 75
        | 76
        | 83
        | 93
        | 94
        | 104
        | 105
        | 115
        | 131
        | 132
        | 141
        | 142
        | 149
        | 150
        | 244 => 0.0,
        29 | 33 | 34 | 69 | 70 | 72 | 77 | 143 | 147 | 148 => 0.5,
        123 | 124 => 0.3,
        23 | 125 => 3.5,
        60 => 0.6,
        81 => 0.4,
        78 => 0.1,
        79 => 0.5,
        80 => 0.2,
        127 => 0.2,
        2 => 0.6,
        3 | 12 => 0.5,
        13 => 0.6,
        82 => 0.6,
        1 | 24 | 43 | 44 | 67 | 98 => 1.5,
        4 | 5 | 17 | 85 | 162 => 2.0,
        14..=16 | 21 | 56 | 73 | 74 | 129 | 153 => 3.0,
        54 | 58 => 2.5,
        61 | 62 => 3.5,
        49 => 50.0,
        87 => 0.4,
        18 | 161 => 0.2,
        _ => 1.0,
    };
    let suitable = if matches!(block.id, 5 | 17 | 54 | 58 | 85 | 162) {
        matches!(item.id, 271 | 275 | 258 | 279 | 286)
    } else if matches!(block.id, 2 | 3 | 12 | 13 | 78 | 80 | 82) {
        matches!(item.id, 269 | 273 | 256 | 277 | 284)
    } else {
        required_pick_tier(block.id) > 0 && pick_tier(item.id) > 0
    };
    let mut speed = if suitable {
        match item.id {
            269..=271 => 2.0,
            273..=275 => 4.0,
            256..=258 => 6.0,
            277..=279 => 8.0,
            284..=286 => 12.0,
            _ => 1.0,
        }
    } else {
        1.0
    };
    if speed > 1.0 && item.enchantments[15] > 0 {
        speed += f32::from(item.enchantments[15].min(5)).powi(2) + 1.0;
    }
    let harvest = pick_tier(item.id) >= required_pick_tier(block.id);
    Some(hardness * if harvest { 1.5 } else { 5.0 } / speed)
}
pub(super) fn drop_for(block: Block, held: ItemStack) -> Option<ItemStack> {
    let held = crate::enchantments::active(held);
    if matches!(block.id, 64 | 71 | 193..=197) && block.data & 8 != 0 {
        return None;
    }
    let shovel = matches!(held.id, 256 | 269 | 273 | 277 | 284);
    if matches!(block.id, 78 | 80) {
        if !shovel {
            return None;
        }
        return Some(ItemStack {
            id: if block.id == 80 && held.enchantments[16] > 0 {
                80
            } else {
                332
            },
            count: if block.id == 80 && held.enchantments[16] == 0 {
                4
            } else {
                1
            },
            ..Default::default()
        });
    }
    if block.id == 79 && held.enchantments[16] == 0 {
        return None;
    }
    if pick_tier(held.id) < required_pick_tier(block.id) {
        return None;
    }
    if held.enchantments[16] > 0
        && matches!(
            block.id,
            1 | 2
                | 13
                | 16
                | 18
                | 20
                | 21
                | 30
                | 47
                | 56
                | 73
                | 74
                | 79
                | 80
                | 82
                | 89
                | 99
                | 100
                | 103
                | 110
                | 129
                | 153
                | 161
        )
    {
        let item = ItemStack {
            properties: Default::default(),
            repair_cost: 0,
            name: [0; 32],
            enchantments: [0; 25],
            id: u16::from(if block.id == 74 { 73 } else { block.id }),
            count: 1,
            data: u16::from(if matches!(block.id, 17 | 18 | 161 | 162) {
                block.data & 3
            } else {
                block.data
            }),
        };
        if catalog::allowed(item) {
            return Some(item);
        }
    }
    let tier = pick_tier(held.id);
    if tier < required_pick_tier(block.id) {
        return None;
    }
    let (id, data) = match block.id {
        63 | 68 => (323, 0),
        118 => (380, 0),
        199 => (389, 0),
        140 => (390, 0),
        144 => return None,
        55 => (331, 0),
        132 => (287, 0),
        50 => (50, 0),
        75 | 76 => (76, 0),
        93 | 94 => (356, 0),
        149 | 150 => (404, 0),
        123 | 124 => (123, 0),
        29 | 33 | 69 | 70 | 72 | 77 | 107 | 143 | 147 | 148 | 151 | 178 | 183..=187 => {
            (u16::from(block.id), 0)
        }
        64 => (324, 0),
        71 => (330, 0),
        193..=197 => (427 + u16::from(block.id - 193), 0),
        34 => return None,
        1 if tier > 0 && block.data != 0 => (1, u16::from(block.data)),
        1 if tier > 0 => (4, 0),
        1 => return None,
        2 | 60 | 110 | 198 => (3, 0),
        47 => (340, 0),
        82 => (337, 0),
        89 => (348, 0),
        103 => (360, 0),
        21 => (351, 4),
        153 => (406, 0),
        16 if tier > 0 => (263, 0),
        16 => return None,
        14 if tier >= 3 => (14, 0),
        15 if tier >= 2 => (15, 0),
        14 | 15 => return None,
        56 if tier >= 3 => (264, 0),
        56 => return None,
        129 if tier >= 3 => (388, 0),
        129 => return None,
        73 | 74 if tier >= 3 => (331, 0),
        73 | 74 => return None,
        61 | 62 if tier > 0 => (61, 0),
        61 | 62 => return None,
        20 | 31 | 32 | 18 | 161 => return None,
        17 | 162 => (u16::from(block.id), u16::from(block.data & 3)),
        117 => (379, 0),
        154 => (410, 0),
        145 => (145, u16::from(block.data & 12)),
        23 | 125 | 116 | 54 | 58 => (u16::from(block.id), 0),
        43 => (44, u16::from(block.data & 7)),
        157 => (158, u16::from(block.data & 7)),
        181 => (182, u16::from(block.data & 7)),
        44 | 158 | 182 => (u16::from(block.id), u16::from(block.data & 7)),
        53 | 67 | 108 | 109 | 114 | 128 | 134..=136 | 156 | 163 | 164 | 170 | 180 => {
            (u16::from(block.id), 0)
        }
        155 if block.data >= 2 => (155, 2),
        _ => (u16::from(block.id), u16::from(block.data)),
    };
    let item = ItemStack {
        properties: Default::default(),
        repair_cost: 0,
        name: [0; 32],
        enchantments: [0; 25],
        id,
        count: match block.id {
            43 | 157 | 181 => 2,
            21 | 73 | 74 | 82 => 4,
            47 | 103 => 3,
            89 => 2,
            _ => 1,
        },
        data,
    };
    let mut item = item;
    let fortune = u64::from(held.enchantments[18].min(3));
    item.count = match block.id {
        16 | 56 | 129 | 153 => (random::next() % (fortune + 2)).saturating_sub(1) as u8 + 1,
        21 => {
            (4 + (random::next() % 5) as u8)
                * ((random::next() % (fortune + 2)).saturating_sub(1) as u8 + 1)
        }
        73 | 74 => 4 + (random::next() % 2) as u8 + (random::next() % (fortune + 1)) as u8,
        89 => (2 + (random::next() % 3) as u8 + (random::next() % (fortune + 1)) as u8).min(4),
        103 => (3 + (random::next() % 5) as u8 + (random::next() % (fortune + 1)) as u8).min(9),
        13 if random::next().is_multiple_of([10, 7, 4, 1][fortune as usize]) => {
            item.id = 318;
            1
        }
        _ => item.count,
    };

    catalog::allowed(item).then_some(item)
}
impl Game {
    pub(super) fn start_mining(&mut self, id: ConnectionId, position: [i32; 3]) {
        if !self.players[&id].survival
            || !(1..128).contains(&position[1])
            || !self.action_in_range(id, position[0], position[1] as u8, position[2])
        {
            return;
        }
        let Ok(block) = self
            .world
            .block(position[0], position[1] as u8, position[2])
        else {
            return;
        };
        let held = self.players[&id].held_item();
        let Some(seconds) = mining_seconds(block, held) else {
            return;
        };
        let speed = (1.0 + 0.2 * f32::from(self.effect_level(id, 3)))
            * 0.3f32.powi(i32::from(self.effect_level(id, 4)));
        let mut seconds = seconds / speed.max(0.001);
        let position_now = self.players[&id].position;
        let underwater = self
            .world
            .resident_block([
                position_now.x.floor() as i32,
                (position_now.y + EYE_HEIGHT).floor() as i32,
                position_now.z.floor() as i32,
            ])
            .is_some_and(aetheris_world::water::is_water);
        if underwater && self.players[&id].armor[0].enchantments[8] == 0 {
            seconds *= 5.0;
        }
        if !self.grounded(position_now) {
            seconds *= 5.0;
        }
        let p = self.players.get_mut(&id).expect("jogador existe");
        if p.mining
            .as_ref()
            .is_some_and(|m| m.position == position && m.block == block && m.held == held)
        {
            return;
        }
        p.mining = Some(Mining {
            position,
            block,
            held,
            since: self.now,
            duration: Duration::from_secs_f32(seconds),
        });
    }
    pub(super) fn break_drops(
        &self,
        id: ConnectionId,
        position: [i32; 3],
        block: Block,
    ) -> Vec<ItemStack> {
        let mut drops = self.container_break_items(position);
        if self.players[&id].survival {
            let held = self.players[&id].held_item();
            if let Some(agricultural) = self.agricultural_drops(position, block, held) {
                drops.extend(agricultural);
            } else if block.id == 144 {
                let data = self.legacy_tile_number(position, "SkullType").unwrap_or(0.) as u16;
                drops.push(ItemStack {
                    id: 397,
                    count: 1,
                    data,
                    ..Default::default()
                });
            } else if let Some(drop) = drop_for(block, held) {
                drops.push(drop);
            }
        }
        if block.id == 140
            && let Some(plant) = self.legacy_plant(position)
        {
            drops.push(plant);
        }
        drops
    }
    pub(super) fn prepare_break(
        &mut self,
        id: ConnectionId,
        position: [i32; 3],
        block: Block,
    ) -> Option<[ItemStack; 36]> {
        let p = &self.players[&id];
        let mut next = p.inventory;
        if p.survival {
            let held = p.held_item();
            let valid = p.mining.as_ref().is_some_and(|m| {
                m.position == position
                    && m.block == block
                    && m.held == held
                    && self.now.saturating_duration_since(m.since) + MINING_TOLERANCE >= m.duration
            });
            if !valid && mining_seconds(block, held) != Some(0.0) {
                return None;
            }
            let drops = self.break_drops(id, position, block);
            if self.dynamics.entities.len() + drops.len() > aetheris_storage::MAX_ENTITIES {
                return None;
            }
            let wear = if mining_seconds(block, held) == Some(0.0) {
                0
            } else if matches!(held.id, 267 | 268 | 272 | 276 | 283) {
                2
            } else if matches!(held.id, 256..=258 | 269..=271 | 273..=275 | 277..=279 | 284..=286 | 290..=294)
            {
                1
            } else {
                0
            };
            if wear > 0
                && let Some(slot) = p.hotbar[p.selected]
            {
                combat::wear(&mut next[slot as usize], wear);
            }
        }
        if self.dynamics.entities.len() + self.break_drops(id, position, block).len()
            > aetheris_storage::MAX_ENTITIES
        {
            return None;
        }
        let changes = transactions::differences(&p.inventory, &next);
        self.authorize_inventory(id, InventoryAction::Block, &changes)
            .then_some(next)
    }
    pub(super) fn prepare_place(&mut self, id: ConnectionId) -> Option<[ItemStack; 36]> {
        let p = &self.players[&id];
        let mut next = p.inventory;
        if p.survival {
            let slot = p.hotbar[p.selected]? as usize;
            let item = &mut next[slot];
            if item.count == 0 {
                return None;
            }
            item.count -= 1;
            if item.count == 0 {
                *item = ItemStack::default();
            }
        }
        let changes = transactions::differences(&p.inventory, &next);
        self.authorize_inventory(id, InventoryAction::Block, &changes)
            .then_some(next)
    }
    fn grounded(&mut self, position: Position) -> bool {
        let y = (position.y - 0.02).floor();
        if !(0.0..128.0).contains(&y) {
            return false;
        }
        for x in [
            (position.x - 0.29).floor() as i32,
            (position.x + 0.29).floor() as i32,
        ] {
            for z in [
                (position.z - 0.29).floor() as i32,
                (position.z + 0.29).floor() as i32,
            ] {
                for by in [(y as i32).saturating_sub(1), y as i32] {
                    if self.world.collides_at(
                        [x, by, z],
                        [position.x - 0.29, position.y - 0.03, position.z - 0.29],
                        [position.x + 0.29, position.y + 0.01, position.z + 0.29],
                    ) == Some(true)
                    {
                        return true;
                    }
                }
            }
        }
        false
    }
    pub(super) fn survival_movement_allowed(&mut self, id: ConnectionId, to: Position) -> bool {
        let p = &self.players[&id];
        if !p.survival {
            return true;
        }
        let from = p.position;
        let grounded = self.grounded(from);
        let contact = self
            .world
            .medium_contact([from.x, from.y, from.z], 0.6, 1.8);
        let water = contact.water || contact.lava;
        let p = self.players.get_mut(&id).expect("jogador existe");
        if grounded || water {
            p.jump_base = from.y;
        }
        let medium = self.world.medium_contact([to.x, to.y, to.z], 0.6, 1.8);
        water
            || medium.climbable
            || medium.web
            || to.y
                <= p.jump_base
                    + 1.35
                    + 0.5
                        * f32::from(
                            p.effects
                                .iter()
                                .find(|e| e.id == 8)
                                .map_or(0, |e| e.amplifier + 1),
                        )
    }
    pub(super) fn survival_moved(&mut self, id: ConnectionId, from: Position, to: Position) {
        if !self.players[&id].survival {
            return;
        }
        let ground = self.grounded(to);
        let contact = self.world.medium_contact([to.x, to.y, to.z], 0.6, 1.8);
        let water = contact.water || contact.lava;
        let p = self.players.get_mut(&id).expect("jogador existe");
        let fall_distance = (p.fall_peak - to.y).max(0.0);
        let jump = p
            .effects
            .iter()
            .find(|e| e.id == 8)
            .map_or(0, |e| e.amplifier + 1);
        let mut fall = (fall_distance - 3.0 - f32::from(jump)).ceil().max(0.0);
        if ground || water || contact.climbable || contact.web {
            p.fall_peak = to.y;
        } else {
            p.fall_peak = p.fall_peak.max(to.y);
        }
        let landed = ground && !p.last_ground;
        p.last_ground = ground;
        let distance = ((to.x - from.x).powi(2) + (to.z - from.z).powi(2)).sqrt();
        let exhaustion = (distance
            * if p.flags & game::ENTITY_FLAG_SPRINTING != 0 {
                10.0
            } else {
                1.0
            })
        .round() as u16;
        self.exhaust_player(id, exhaustion);
        if landed && !water {
            self.trample_farmland(
                id,
                [
                    to.x.floor() as i32,
                    (to.y - 0.01).floor() as i32,
                    to.z.floor() as i32,
                ],
                fall_distance,
            );
        }
        if landed && !water && !contact.climbable && !contact.web && fall > 0.0 {
            let block = self.world.resident_block([
                to.x.floor() as i32,
                (to.y - 0.01).floor() as i32,
                to.z.floor() as i32,
            ]);
            let sneaking = self.players[&id].flags & game::ENTITY_FLAG_SNEAKING != 0;
            if block.is_some_and(|b| b.id == 165) && !sneaking {
                fall = 0.0;
            }
            if block.is_some_and(|b| b.id == 170) {
                fall *= 0.2;
            }
            if let Some(damage) = self.prepare_damage_precise(id, fall, DamageCause::Fall) {
                self.commit_damage(id, damage);
            }
        }
    }
    pub(crate) fn exhaust_player(&mut self, id: ConnectionId, amount: u16) {
        let p = self.players.get_mut(&id).expect("jogador existe");
        let mut exhaustion = u32::from(p.vitals.exhaustion) + u32::from(amount);
        while exhaustion >= 400 {
            exhaustion -= 400;
            if p.vitals.saturation >= 100 {
                p.vitals.saturation -= 100;
            } else {
                p.vitals.saturation = 0;
                p.vitals.food = p.vitals.food.saturating_sub(1);
            }
        }
        p.vitals.exhaustion = exhaustion as u16;
    }
    pub(crate) fn prepare_damage(
        &mut self,
        id: ConnectionId,
        amount: u8,
        cause: DamageCause,
    ) -> Option<f32> {
        self.prepare_damage_precise(id, f32::from(amount), cause)
    }
    pub(crate) fn prepare_damage_precise(
        &mut self,
        id: ConnectionId,
        amount: f32,
        cause: DamageCause,
    ) -> Option<f32> {
        if !amount.is_finite() || amount < 0.0 {
            return None;
        }
        let amount = amount.min(200.0);
        let p = &self.players[&id];
        if !p.survival || p.vitals.health == 0 || self.tick.saturating_sub(p.last_hurt) < 10 {
            return None;
        }
        let npc = matches!(cause, DamageCause::MobAttack { .. })
            || matches!(cause, DamageCause::MobExplosion { attacker } if attacker==0 || attacker >= (1<<63))
            || matches!(cause,DamageCause::Projectile{attacker} if attacker >= (1<<63));
        let amount = if npc {
            match self.world_difficulty() {
                0 => return None,
                1 => (amount / 2.0 + 1.0).min(amount),
                3 => amount * 1.5,
                _ => amount,
            }
        } else {
            amount
        };
        let physical = matches!(
            cause,
            DamageCause::PlayerAttack { .. }
                | DamageCause::Explosion
                | DamageCause::MobExplosion { .. }
                | DamageCause::MobAttack { .. }
                | DamageCause::Projectile { .. }
        );
        let amount = if physical {
            amount * f32::from(25 - crate::survival::combat::armor_points(&p.armor)) / 25.0
        } else {
            amount
        };
        let protection = p
            .armor
            .iter()
            .map(|item| {
                u16::from(item.enchantments[0])
                    + match cause {
                        DamageCause::Fall => u16::from(item.enchantments[2]) * 3,
                        DamageCause::Fire => u16::from(item.enchantments[1]) * 2,
                        DamageCause::Explosion | DamageCause::MobExplosion { .. } => {
                            u16::from(item.enchantments[3]) * 2
                        }
                        DamageCause::Projectile { .. } => u16::from(item.enchantments[4]) * 2,
                        _ => 0,
                    }
            })
            .sum::<u16>()
            .min(20);
        let amount = if matches!(
            cause,
            DamageCause::Starvation
                | DamageCause::Drowning
                | DamageCause::Effect { effect: 19 | 20 }
        ) {
            amount
        } else {
            amount * f32::from(25 - protection) / 25.0
        };
        let mut event = EntityDamageEvent {
            entity: id.0,
            amount: amount.ceil() as u8,
            cause,
            cancelled: false,
        };
        let original_amount = event.amount;
        let report = self.events.damage.dispatch(&mut event);
        event.cancelled =
            self.plugin_damage(&event, event.cancelled || !report.failures.is_empty());
        event.cancelled |= !report.failures.is_empty();
        self.report(report);
        event.cancelled |= self.legacy_invulnerable(event.entity);
        if event.cancelled || event.amount == 0 {
            return None;
        }
        let resistance = self.effect_level(id, 11);
        let amount = if event.amount == original_amount {
            amount
        } else {
            f32::from(event.amount.min(200))
        };
        let amount = amount * f32::from(5 - resistance.min(5)) / 5.0;
        if amount <= 0.0 {
            return None;
        }
        let minimum = match cause {
            DamageCause::Effect { effect: 19 } => 1.0,
            DamageCause::Starvation => match self.world_difficulty() {
                0 => return None,
                1 => 10.0,
                2 => 1.0,
                _ => 0.0,
            },
            _ => 0.0,
        };
        let amount = if minimum > 0.0 {
            amount.min((self.players[&id].vitals.precise_health() - minimum).max(0.0))
        } else {
            amount
        };
        (amount > 0.0).then_some(amount)
    }
    pub(crate) fn hurt(&mut self, id: ConnectionId, amount: u8, cause: DamageCause) {
        let Some(damage) = self.prepare_damage(id, amount, cause) else {
            return;
        };
        let original_armor = self.players[&id].armor;
        if matches!(
            cause,
            DamageCause::MobAttack { .. }
                | DamageCause::Explosion
                | DamageCause::MobExplosion { .. }
        ) && !self.wear_damage_armor(id, amount)
        {
            return;
        }

        if let DamageCause::MobAttack { attacker } = cause {
            self.player_thorns_from(id, attacker, original_armor);
        }
        self.commit_damage(id, damage);
        if let DamageCause::MobAttack { attacker } | DamageCause::MobExplosion { attacker } = cause
        {
            self.remember_mob_threat(id, attacker);
        }
    }
    pub(crate) fn wear_damage_armor(&mut self, id: ConnectionId, amount: u8) -> bool {
        let old = self.players[&id].armor;
        let mut armor = old;
        for item in &mut armor {
            combat::wear(item, u16::from((amount / 4).max(1)));
        }
        let changes: Vec<_> = old
            .iter()
            .zip(armor)
            .enumerate()
            .filter(|(_, (a, b))| **a != *b)
            .map(|(slot, (a, b))| aetheris_plugin_api::InventoryChange {
                area: aetheris_plugin_api::InventoryArea::Armor,
                slot: slot as u8,
                before: transactions::item(*a),
                after: transactions::item(b),
            })
            .collect();
        if !self.authorize_inventory(id, InventoryAction::Combat, &changes) {
            self.send(id, game::armor_equipment(0, &old));
            return false;
        }
        self.players.get_mut(&id).expect("jogador existe").armor = armor;
        self.send(id, game::armor_equipment(0, &armor));
        self.broadcast_others(id, game::armor_equipment(id.0, &armor));
        true
    }
    pub(crate) fn commit_damage(&mut self, id: ConnectionId, damage: f32) {
        if !damage.is_finite() || damage < 0.0 {
            return;
        }
        let Some(damage) = aetheris_items::health::quantize(damage.min(200.0)) else {
            return;
        };
        let p = self.players.get_mut(&id).expect("jogador existe");
        p.last_hurt = self.tick;
        let absorption = aetheris_items::health::units(p.absorption, p.absorption_debt);
        let absorbed = damage.min(absorption);
        (p.absorption, p.absorption_debt) = aetheris_items::health::split(absorption - absorbed);
        let health = aetheris_items::health::units(p.vitals.health, p.vitals.health_debt);
        (p.vitals.health, p.vitals.health_debt) =
            aetheris_items::health::split(health.saturating_sub(damage - absorbed));
        let health = p.vitals.health;
        let died = health == 0;
        if !self.send_many(
            id,
            vec![
                self.health_packet(id),
                self.absorption_packet(id),
                game::entity_event(0, if died { 3 } else { 2 }),
            ],
        ) {
            self.pending_kicks.insert(id);
        }
        self.broadcast_others(id, game::entity_event(id.0, if died { 3 } else { 2 }));
        if died {
            self.leave_vehicle(id, true);
            self.dismount(id);
            self.close_container(id, true);
            if let Some(p) = self.players.get_mut(&id) {
                p.fire_ticks = 0;
                p.mining = None;
                p.eating = None;
                p.using_item = None;
                p.impulse = [0.0; 3];
            }
            self.clear_effects(id);
            let [x, y, z] = self.config.world.spawn;
            self.send_checked(id, game::respawn(Position { x, y, z }));
            let report = self
                .events
                .death
                .dispatch(&mut PlayerDeathEvent { player: id.0 });
            let _ = self.wasm_cancelled(
                &GameplayEvent::Native {
                    world: self.active_world_handle(),
                    event: aetheris_plugin_api::native::NativeEvent::Death {
                        player: PlayerHandle::new(id.0).expect("conexão"),
                    },
                },
                false,
            );
            self.report(report);
            self.drop_death_inventory(id);
        }
        self.checkpoint_inventory(id);
    }
    pub(super) fn respawn_player(&mut self, id: ConnectionId) {
        if self.players[&id].vitals.health == 0
            && self.world.is_nether()
            && self.config.world.portal_target.is_some()
        {
            self.portal_respawns.insert(id);
            return;
        }
        if self.players[&id].vitals.health != 0 {
            return;
        }
        let [sx, sy, sz] = self.config.world.spawn;
        let key = self.players[&id]
            .identity
            .as_ref()
            .map(|i| format!("{}:{}", self.active_realm, i.name.to_ascii_lowercase()))
            .unwrap_or_default();
        let position = self.admin.spawnpoint_for(&key).unwrap_or(Position {
            x: sx,
            y: sy,
            z: sz,
        });
        let y = position.y;
        if !self.collision_free(position) {
            self.kick(id, "world_busy");
            return;
        }
        let p = self.players.get_mut(&id).expect("jogador existe");
        p.vitals = Default::default();
        p.position = position;
        p.fall_peak = y;
        p.jump_base = y;
        p.last_ground = true;
        p.flags = 0;
        p.air = 300;
        p.last_hurt = self.tick;
        p.refresh_view();
        let packets = vec![
            game::health(20),
            game::food(20),
            game::respawn(position),
            game::movement(Movement {
                entity: 0,
                position: Position {
                    y: y + EYE_HEIGHT,
                    ..position
                },
                yaw: 0.0,
                body_yaw: 0.0,
                pitch: 0.0,
                mode: 1,
                on_ground: true,
            }),
        ];
        if !self.send_many(id, packets) {
            self.pending_kicks.insert(id);
        }
        self.resync_inventory(id);
        self.checkpoint_inventory(id);
    }
    pub(super) fn start_eating(&mut self, id: ConnectionId) -> bool {
        let p = self.players.get_mut(&id).expect("jogador existe");
        let held = p.held_item();
        if !p.survival || food::value(held).is_none() {
            return false;
        }
        if (p.vitals.food < 20 || matches!(held.id, 373 | 325 | 322 | 466)) && p.eating.is_none() {
            p.eating = Some((held, self.now));
        }
        true
    }
    pub(super) fn finish_eating(&mut self, id: ConnectionId) {
        let p = self.players.get_mut(&id).expect("jogador existe");
        let Some((held, since)) = p.eating.take() else {
            return;
        };
        if self.now.saturating_duration_since(since) < EAT_TIME
            || p.held_item() != held
            || (p.vitals.food >= 20 && !matches!(held.id, 373 | 325 | 322 | 466))
        {
            self.resync_inventory(id);
            return;
        }
        let Some(food) = food::value(held) else {
            return;
        };
        let Some(slot) = p.hotbar[p.selected] else {
            return;
        };
        let mut next = p.inventory;
        next[slot as usize].count -= 1;
        if next[slot as usize].count == 0 {
            next[slot as usize] = ItemStack::default();
        }
        if let Some(residue) = food.residue
            && !containers::insert(&mut next, residue)
        {
            self.resync_inventory(id);
            return;
        }
        if !self.authorize_inventory(
            id,
            InventoryAction::Consume,
            &transactions::differences(&self.players[&id].inventory, &next),
        ) {
            self.resync_inventory(id);
            return;
        }
        let p = self.players.get_mut(&id).expect("jogador existe");
        p.inventory = next;
        p.vitals.food = (p.vitals.food + food.hunger).min(20);
        p.vitals.saturation =
            (p.vitals.saturation + food.saturation).min(u16::from(p.vitals.food) * 100);
        let food = p.vitals.food;
        if !self.send_many(id, vec![game::food(food), game::entity_event(0, 9)]) {
            self.pending_kicks.insert(id);
        }
        self.broadcast_others(id, game::entity_event(id.0, 9));
        self.consumed_effects(id, held);
        self.resync_inventory(id);
        self.checkpoint_inventory(id);
    }
    pub(super) fn tick_survival(&mut self) {
        let ids: Vec<_> = self
            .players
            .iter()
            .filter(|(_, p)| p.survival && p.phase == Phase::Spawned && p.vitals.health > 0)
            .map(|(id, _)| *id)
            .collect();
        for id in ids {
            let p = &self.players[&id];
            let position = p.position;
            let submerged =
                self.world
                    .eyes_in_water([position.x, position.y + EYE_HEIGHT, position.z]);
            let p = self.players.get_mut(&id).expect("jogador existe");
            let previous_air = p.air;
            if submerged && !p.effects.iter().any(|e| e.id == 13) {
                if random::next().is_multiple_of(u64::from(p.armor[0].enchantments[6].min(3)) + 1) {
                    p.air = p.air.saturating_sub(1);
                }
            } else {
                p.air = 300;
            }
            let drowning = p.air == 0 && self.tick.is_multiple_of(20);
            let starvation =
                p.vitals.food == 0 && p.vitals.health > 0 && self.tick.is_multiple_of(80);
            let regenerate = p.vitals.food >= 18
                && p.vitals.precise_health() < f32::from(effects::max_health(&p.effects))
                && self.tick.is_multiple_of(80);
            let air = p.air;
            if air != previous_air && (air == 300 || self.tick.is_multiple_of(20)) {
                self.send_checked(id, game::entity_air(0, air));
            }
            if drowning {
                self.hurt(id, 2, DamageCause::Drowning);
            } else if starvation {
                self.hurt(id, 1, DamageCause::Starvation);
            } else if regenerate {
                let p = self.players.get_mut(&id).expect("jogador existe");
                p.vitals.set_health(
                    (p.vitals.precise_health() + 1.0)
                        .min(f32::from(effects::max_health(&p.effects))),
                );
                self.exhaust_player(id, 600);
                if !self.send(id, self.health_packet(id)) {
                    self.pending_kicks.insert(id);
                }
            }
            if self.tick.is_multiple_of(20) {
                let food = self.players[&id].vitals.food;
                if !self.send(id, game::food(food)) {
                    self.pending_kicks.insert(id);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::{joined, setup};
    #[test]
    fn fall_damage_death_respawn_and_persisted_vitals_do_not_reset_on_reconnect() {
        let (dir, mut game, _side) = setup();
        let id = ConnectionId(801);
        joined(&mut game, id);
        game.tick = 100;
        let p = game.players.get_mut(&id).unwrap();
        p.survival = true;
        p.fall_peak = 12.0;
        p.last_ground = false;
        let ground = Position {
            x: 0.5,
            y: 4.0,
            z: 0.5,
        };
        game.survival_moved(id, Position { y: 12.0, ..ground }, ground);
        assert_eq!(game.players[&id].vitals.health, 15);
        game.tick = 120;
        game.players.get_mut(&id).unwrap().vitals.health = 2;
        game.hurt(id, 2, DamageCause::Fall);
        assert_eq!(game.players[&id].vitals.health, 0);
        let inventory = game.players[&id].inventory;
        game.input(
            id,
            ClientPacket::Move(Movement {
                entity: 0,
                position: Position { y: 9.0, ..ground },
                yaw: 0.0,
                body_yaw: 0.0,
                pitch: 0.0,
                mode: 0,
                on_ground: false,
            }),
        );
        assert_eq!(game.players[&id].position, ground);
        game.shutdown().unwrap();
        drop(game);
        let store = ChunkStore::open(&dir.path().join("world"), 0).unwrap();
        let mut key = [0; 17];
        key[1..].copy_from_slice(
            uuid::Uuid::parse_str("00112233-4455-4677-8899-aabbccddeeff")
                .unwrap()
                .as_bytes(),
        );
        let state = store.load_inventory(key).unwrap().unwrap();
        assert_eq!(state.vitals.unwrap().health, 0);
        assert_eq!(state.slots.map(inventory::item), inventory);
    }
    #[test]
    fn eating_requires_elapsed_time_consumes_once_and_starvation_keeps_one_health() {
        let (_dir, mut game, _side) = setup();
        let id = ConnectionId(811);
        joined(&mut game, id);
        let p = game.players.get_mut(&id).unwrap();
        p.survival = true;
        p.vitals.food = 10;
        p.inventory[0] = ItemStack {
            properties: Default::default(),
            repair_cost: 0,
            name: [0; 32],
            enchantments: [0; 25],
            id: 297,
            count: 2,
            data: 0,
        };
        assert!(game.start_eating(id));
        game.finish_eating(id);
        assert_eq!(game.players[&id].inventory[0].count, 2);
        game.start_eating(id);
        game.now += EAT_TIME;
        game.finish_eating(id);
        assert_eq!(game.players[&id].inventory[0].count, 1);
        assert_eq!(game.players[&id].vitals.food, 15);
        game.finish_eating(id);
        assert_eq!(game.players[&id].inventory[0].count, 1);
        game.players.get_mut(&id).unwrap().vitals.food = 0;
        game.players.get_mut(&id).unwrap().vitals.health = 2;
        game.tick = 160;
        game.tick_survival();
        assert_eq!(game.players[&id].vitals.health, 1);
        game.tick = 240;
        game.tick_survival();
        assert_eq!(game.players[&id].vitals.health, 1);
        game.players.get_mut(&id).unwrap().vitals.health = 0;
        game.respawn_player(id);
        assert_eq!(game.players[&id].vitals.health, 20);
        assert_eq!(game.players[&id].vitals.food, 20);
        assert_eq!(game.players[&id].inventory[0].count, 1);
        game.shutdown().unwrap();
    }
    #[test]
    fn common_harvest_times_do_not_apply_a_pickaxe_penalty_to_hand_collectible_blocks() {
        let air = ItemStack::default();
        assert!((mining_seconds(Block { id: 2, data: 0 }, air).unwrap() - 0.9).abs() < 0.001);
        assert_eq!(mining_seconds(Block { id: 3, data: 0 }, air), Some(0.75));
        assert_eq!(mining_seconds(Block { id: 17, data: 0 }, air), Some(3.0));
        assert_eq!(mining_seconds(Block { id: 1, data: 0 }, air), Some(7.5));
        assert!(drop_for(Block { id: 4, data: 0 }, air).is_none());
        assert!(
            drop_for(
                Block { id: 49, data: 0 },
                ItemStack {
                    properties: Default::default(),
                    repair_cost: 0,
                    name: [0; 32],
                    enchantments: [0; 25],
                    id: 270,
                    count: 1,
                    data: 0
                }
            )
            .is_none()
        );
        assert_eq!(
            drop_for(
                Block { id: 1, data: 3 },
                ItemStack {
                    properties: Default::default(),
                    repair_cost: 0,
                    name: [0; 32],
                    enchantments: [0; 25],
                    id: 270,
                    count: 1,
                    data: 0
                }
            ),
            Some(ItemStack {
                properties: Default::default(),
                repair_cost: 0,
                name: [0; 32],
                enchantments: [0; 25],
                id: 1,
                count: 1,
                data: 3
            })
        );
    }
    #[test]
    fn server_breath_budget_causes_damage_only_after_air_runs_out() {
        let (_dir, mut game, _side) = setup();
        let id = ConnectionId(841);
        joined(&mut game, id);
        game.tick = 100;
        let p = game.players.get_mut(&id).unwrap();
        p.survival = true;
        p.air = 2;
        game.world
            .set_block(0, 5, 0, Block { id: 8, data: 0 })
            .unwrap();
        game.tick_survival();
        assert_eq!(game.players[&id].vitals.health, 20);
        game.tick_survival();
        assert_eq!(game.players[&id].vitals.health, 18);
        game.world.set_block(0, 5, 0, Block::default()).unwrap();
        game.tick_survival();
        assert_eq!(game.players[&id].air, 300);
        game.shutdown().unwrap();
    }
    #[test]
    fn survival_jump_allows_one_arc_but_rejects_sustained_ascent() {
        let (_dir, mut game, _side) = setup();
        let id = ConnectionId(831);
        joined(&mut game, id);
        game.players.get_mut(&id).unwrap().survival = true;
        let from = game.players[&id].position;
        assert!(game.survival_movement_allowed(id, Position { y: 5.2, ..from }));
        game.players.get_mut(&id).unwrap().position = Position { y: 5.2, ..from };
        assert!(!game.survival_movement_allowed(id, Position { y: 6.0, ..from }));
        game.players.get_mut(&id).unwrap().position = from;
        game.shutdown().unwrap();
    }
    #[test]
    fn cancelled_damage_and_survival_bucket_preserve_their_authoritative_boundaries() {
        let (_dir, mut game, _side) = setup();
        let id = ConnectionId(821);
        joined(&mut game, id);
        game.tick = 100;
        game.players.get_mut(&id).unwrap().survival = true;
        game.events
            .damage
            .register(aetheris_plugin_api::PluginId(90), 0, false, |event| {
                event.cancelled = true;
                Ok(())
            })
            .unwrap();
        game.hurt(id, 20, DamageCause::Fall);
        assert_eq!(game.players[&id].vitals.health, 20);
        let full = ItemStack {
            properties: Default::default(),
            repair_cost: 0,
            name: [0; 32],
            enchantments: [0; 25],
            id: 325,
            count: 1,
            data: 8,
        };
        game.players.get_mut(&id).unwrap().inventory[0] = full;
        game.water_bucket(
            id,
            game::BlockUse {
                hit: [0.5; 3],
                x: 2,
                y: 3,
                z: 2,
                face: 1,
                item: full,
                slot: 0,
            },
            full,
        );
        assert_eq!(
            game.players[&id].inventory[0],
            ItemStack {
                properties: Default::default(),
                repair_cost: 0,
                name: [0; 32],
                enchantments: [0; 25],
                id: 325,
                count: 1,
                data: 0
            }
        );
        assert_eq!(game.world.block(2, 4, 2).unwrap().id, 8);
        game.shutdown().unwrap();
    }
}

#[cfg(test)]
mod combat_tests;
#[cfg(test)]
mod food_tests;

#[cfg(test)]
mod enchanting_power_tests {
    use super::*;
    #[test]
    fn aqua_affinity_respiration_and_silk_touch_are_effective() {
        let (_dir, mut game, _side) = crate::tests::setup();
        let id = ConnectionId(1596);
        crate::tests::joined(&mut game, id);
        let p = game.players.get_mut(&id).unwrap();
        p.survival = true;
        p.position = Position {
            x: 0.5,
            y: 4.0,
            z: 0.5,
        };
        p.inventory[0] = ItemStack {
            id: 278,
            count: 1,
            ..Default::default()
        };
        p.hotbar[0] = Some(0);
        p.selected = 0;
        game.world
            .set_block(0, 5, 0, Block { id: 9, data: 0 })
            .unwrap();
        game.world
            .set_block(1, 4, 0, Block { id: 1, data: 0 })
            .unwrap();
        game.start_mining(id, [1, 4, 0]);
        let wet = game.players[&id].mining.as_ref().unwrap().duration;
        let p = game.players.get_mut(&id).unwrap();
        p.mining = None;
        p.armor[0] = ItemStack {
            id: 310,
            count: 1,
            ..Default::default()
        };
        p.armor[0].enchantments[8] = 1;
        p.armor[0].enchantments[6] = 3;
        game.start_mining(id, [1, 4, 0]);
        let affinity = game.players[&id].mining.as_ref().unwrap().duration;
        assert!(wet >= affinity * 4);
        for tick in 1..101 {
            game.tick = tick;
            game.tick_survival();
        }
        assert!(game.players[&id].air > 240);
        let mut tool = ItemStack {
            id: 278,
            count: 1,
            ..Default::default()
        };
        tool.enchantments[16] = 1;
        tool.enchantments[18] = 3;
        for _ in 0..100 {
            assert_eq!(drop_for(Block { id: 13, data: 0 }, tool).unwrap().id, 13);
        }
        game.shutdown().unwrap();
    }
}
