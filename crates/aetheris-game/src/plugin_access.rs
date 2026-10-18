//! Ponte única para snapshots e decisões nativas, chamada antes de cada commit.
use super::*;
use aetheris_plugin_api::{access::*, native::NativeEvent as N};
impl Game {
    fn snapshot_needs(&self) -> (bool, bool) {
        let w = self
            .plugins
            .as_ref()
            .map_or((false, false), |p| p.snapshot_needs());
        let l = self
            .lua
            .as_ref()
            .map_or((false, false), |p| p.snapshot_needs());
        (w.0 || l.0, w.1 || l.1)
    }
    pub(super) fn plugin_world_snapshot(
        &self,
        event: &GameplayEvent<'_>,
        player: Option<&EngineSnapshot>,
    ) -> WorldSnapshot {
        if let Some(p) = player {
            return WorldSnapshot {
                world: self.active_world_handle().0.get(),
                blocks: p.blocks.clone(),
                access: p.access.clone(),
            };
        }
        let world = self.active_world_handle().0.get();
        let needs = self.snapshot_needs();
        let entities = self
            .dynamics
            .entities
            .values()
            .filter(|_| needs.0)
            .take(32)
            .map(|e| EntitySnapshot {
                id: e.id,
                world,
                kind: e.kind,
                position: e.position,
                velocity: e.motion,
                health: f32::from(e.health),
            })
            .collect();
        let _ = event;
        WorldSnapshot {
            world,
            blocks: Vec::new(),
            access: AccessSnapshot {
                entities,
                ..Default::default()
            },
        }
    }
    pub(super) fn plugin_access(&self, handle: PlayerHandle) -> AccessSnapshot {
        let Some(p) = self.players.get(&ConnectionId(handle.get())) else {
            return AccessSnapshot::default();
        };
        let world = self.active_world_handle().0.get();
        let needs = self.snapshot_needs();
        let entities = self
            .dynamics
            .entities
            .values()
            .filter(|e| {
                if !needs.0 {
                    return false;
                }
                e.position
                    .iter()
                    .zip([p.position.x, p.position.y, p.position.z])
                    .map(|(a, b)| (*a - b).powi(2))
                    .sum::<f32>()
                    <= 64.0 * 64.0
            })
            .take(32)
            .map(|e| EntitySnapshot {
                id: e.id,
                world,
                kind: e.kind,
                position: e.position,
                velocity: e.motion,
                health: f32::from(e.health),
            })
            .collect();
        let mut inventory = Vec::with_capacity(40);
        if needs.1 {
            for (area, items) in [(0, p.inventory.as_slice()), (1, p.armor.as_slice())] {
                for (slot, value) in items.iter().enumerate() {
                    inventory.push(SlotSnapshot {
                        area,
                        slot: slot as u8,
                        item: transactions::item(*value).snapshot_bytes(),
                    });
                }
            }
            if let Some((_, items)) = self.session_items(ConnectionId(handle.get())) {
                for (slot, value) in items.iter().take(54).enumerate() {
                    inventory.push(SlotSnapshot {
                        area: 2,
                        slot: slot as u8,
                        item: transactions::item(*value).snapshot_bytes(),
                    });
                }
            }
        }
        let permissions = self
            .admin
            .registry
            .commands()
            .filter(|s| self.has_permission(Some(ConnectionId(handle.get())), s))
            .map(|s| s.permission.clone())
            .take(128)
            .collect();
        AccessSnapshot {
            entities,
            inventory,
            sender: Some(SenderSnapshot {
                player: handle.get(),
                name: p
                    .identity
                    .as_ref()
                    .map_or(String::new(), |i| i.name.clone()),
                permissions,
            }),
        }
    }
    pub(super) fn plugin_snapshot(&mut self, handle: PlayerHandle) -> Option<EngineSnapshot> {
        let p = self.players.get(&ConnectionId(handle.get()))?;
        let identity = p.identity.as_ref()?;
        let player = PlayerSnapshot {
            handle,
            name: identity.name.clone(),
            position: [p.position.x, p.position.y, p.position.z],
            world: self.active_world_handle(),
        };
        let feet = [
            p.position.x.floor() as i32,
            p.position.y.floor() as i32,
            p.position.z.floor() as i32,
        ];
        let mut blocks = Vec::new();
        for y in [feet[1], feet[1] - 1] {
            if (0..128).contains(&y)
                && let Ok(b) = self.world.block(feet[0], y as u8, feet[2])
            {
                blocks.push(BlockSnapshot {
                    position: [feet[0], y, feet[2]],
                    id: b.id,
                    data: b.data,
                });
            }
        }
        Some(EngineSnapshot {
            player,
            blocks,
            access: self.plugin_access(handle),
        })
    }
    pub(super) fn plugin_damage(&mut self, e: &EntityDamageEvent, cancelled: bool) -> bool {
        use aetheris_events::DamageCause as C;
        let (cause, source) = match e.cause {
            C::Command => (1, 0),
            C::Fall => (2, 0),
            C::Starvation => (3, 0),
            C::Drowning => (4, 0),
            C::Effect { effect } => (5, u64::from(effect)),
            C::MobAttack { attacker } => (6, attacker),
            C::Projectile { attacker } => (7, attacker),
            C::Explosion => (8, 0),
            C::MobExplosion { attacker } => (9, attacker),
            C::Fire => (10, 0),
            C::PlayerAttack { attacker } => (11, attacker),
            C::Thorns { attacker } => (12, attacker),
        };
        self.wasm_cancelled(
            &GameplayEvent::Native {
                world: self.active_world_handle(),
                event: N::Damage {
                    entity: e.entity,
                    amount: f32::from(e.amount),
                    cause,
                    source,
                },
            },
            cancelled,
        )
    }
    pub(super) fn plugin_interact(&mut self, e: &EntityInteractEvent, cancelled: bool) -> bool {
        self.wasm_cancelled(
            &GameplayEvent::Native {
                world: self.active_world_handle(),
                event: N::Interact {
                    player: PlayerHandle::new(e.player).expect("conexão"),
                    entity: e.entity,
                    action: e.interaction as u8 + 1,
                },
            },
            cancelled,
        )
    }
    pub(super) fn plugin_breed(&mut self, e: &EntityBreedEvent, cancelled: bool) -> bool {
        self.wasm_cancelled(
            &GameplayEvent::Native {
                world: self.active_world_handle(),
                event: N::Breed {
                    parents: {
                        let mut parents = e.parents;
                        parents.sort_unstable();
                        parents
                    },
                    kind: e.kind,
                },
            },
            cancelled,
        )
    }
    pub(super) fn plugin_pickup(&mut self, e: &EntityItemPickupEvent, cancelled: bool) -> bool {
        self.wasm_cancelled(
            &GameplayEvent::Native {
                world: self.active_world_handle(),
                event: N::Pickup {
                    collector: e.collector,
                    item: e.item_entity,
                    count: e.count,
                },
            },
            cancelled,
        )
    }
    pub(super) fn plugin_sign(&mut self, e: &SignChangeEvent, cancelled: bool) -> bool {
        self.wasm_cancelled(
            &GameplayEvent::Native {
                world: self.active_world_handle(),
                event: N::Sign {
                    player: PlayerHandle::new(e.player).expect("conexão"),
                    position: e.position,
                    lines: &e.lines,
                },
            },
            cancelled,
        )
    }
}
