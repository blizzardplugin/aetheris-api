//! Imported persistent mob mounts use normal entities and the historical SetEntityLink.
use super::*;

impl Game {
    pub(crate) fn sync_imported_links(&mut self, viewer: ConnectionId, visible: &BTreeSet<u64>) {
        let links: Vec<_> = self
            .dynamics
            .legacy
            .entities
            .iter()
            .filter_map(|s| s.riding.map(|v| (v, s.id)))
            .filter(|(v, r)| visible.contains(v) && visible.contains(r))
            .collect();
        for (vehicle, rider) in links {
            self.send_checked(viewer, game::entity_link(vehicle, rider, 1));
        }
    }
    pub(crate) fn detach_imported_links(&mut self, id: u64) {
        let mut removed = Vec::new();
        for state in &mut self.dynamics.legacy.entities {
            if let Some(vehicle) = state.riding
                && (vehicle == id || state.id == id)
            {
                removed.push((vehicle, state.id));
                state.riding = None;
            }
        }
        for (vehicle, rider) in removed {
            self.entity_packet(vehicle, game::entity_link(vehicle, rider, 0));
        }
    }
    pub(crate) fn sync_imported_mounts(&mut self) {
        let links: BTreeMap<_, _> = self
            .dynamics
            .legacy
            .entities
            .iter()
            .filter_map(|state| state.riding.map(|v| (state.id, v)))
            .collect();
        for (&rider, &carrier) in &links {
            let mut at = carrier;
            let mut offset = 0.;
            let mut root = None;
            // Snapshot validation rejects cycles/depth >16; runtime remains bounded too.
            for _ in 0..16 {
                let Some(entity) = self.dynamics.entities.get(&at) else {
                    break;
                };
                offset += entities::imported_mount_height(entity);
                if let Some(next) = links.get(&at) {
                    at = *next;
                } else {
                    root = Some((entity.position, entity.motion));
                    break;
                }
            }
            let Some((mut position, motion)) = root else {
                self.detach_imported_links(rider);
                continue;
            };
            position[1] += offset;
            if position[1] > 144. || !self.dynamics.entities.contains_key(&rider) {
                self.detach_imported_links(rider);
                continue;
            }
            let entity = self
                .dynamics
                .entities
                .get_mut(&rider)
                .expect("checked rider");
            if entity.position != position || entity.motion != motion {
                entity.position = position;
                entity.motion = motion;
                self.dynamics.dirty = true;
                self.entity_packet(
                    rider,
                    game::move_entity(
                        rider,
                        game::Position {
                            x: position[0],
                            y: position[1],
                            z: position[2],
                        },
                        0.,
                    ),
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::{joined, setup};
    use aetheris_storage::LegacyEntityState;
    fn state(id: u64, carrier: u64) -> LegacyEntityState {
        LegacyEntityState {
            id,
            riding: Some(carrier),
            variant: None,
            rotation: [0.; 2],
            air: 300,
            on_ground: false,
            fall_distance: 0.,
            name: String::new(),
            name_visible: true,
            invulnerable: false,
        }
    }
    #[test]
    fn imported_jockeys_send_links_after_entities_follow_geometry_and_detach_without_dangling_save()
    {
        let (_dir, mut g, _side) = setup();
        let player = ConnectionId(1910);
        joined(&mut g, player);
        g.config.gameplay.mob_spawning = false;
        let carrier = g
            .spawn_mob(
                23,
                Position {
                    x: 3.5,
                    y: 4.,
                    z: 1.5,
                },
            )
            .unwrap();
        let rider = g
            .spawn_mob(
                34,
                Position {
                    x: 3.5,
                    y: 4.,
                    z: 1.5,
                },
            )
            .unwrap();
        g.dynamics.legacy.entities.push(state(rider, carrier));
        assert!(g.dynamics.snapshot().valid());
        g.output.clear();
        g.players.get_mut(&player).unwrap().seen_entities.clear();
        g.tick_entities();
        let packets: Vec<_> = g
            .output
            .iter()
            .filter_map(|c| {
                if let NetworkCommand::Send { packet, .. } = c {
                    Some(packet)
                } else {
                    None
                }
            })
            .collect();
        let last_add = packets.iter().rposition(|p| p[0] == 0x0b).unwrap();
        let link = packets
            .iter()
            .position(|p| {
                p[0] == 0x24 && p[1..9] == carrier.to_be_bytes() && p[9..17] == rider.to_be_bytes()
            })
            .unwrap();
        assert!(link > last_add);
        g.sync_imported_mounts();
        let before = g.dynamics.entities[&rider].position;
        assert!(before[1] > 4.);
        g.dynamics.entities.get_mut(&carrier).unwrap().position[0] += 1.;
        g.sync_imported_mounts();
        assert_eq!(g.dynamics.entities[&rider].position[0], before[0] + 1.);
        assert!(g.is_entity_ridden(carrier));
        assert!(g.is_entity_ridden(rider));
        g.dynamics.legacy.entities.push(state(carrier, rider));
        assert!(!g.dynamics.snapshot().valid());
        g.dynamics.legacy.entities.pop();
        g.remove_world_entity(carrier);
        assert_eq!(g.dynamics.legacy.entities[0].riding, None);
        assert!(g.dynamics.snapshot().valid());
        g.shutdown().unwrap();
    }
    #[test]
    fn imported_variant_metadata_uses_historical_byte_indices() {
        let (_dir, mut g, _side) = setup();
        let player = ConnectionId(1911);
        joined(&mut g, player);
        for (kind, variant, index) in [(15, 4, 16), (18, 5, 18)] {
            let id = g
                .spawn_mob(
                    kind,
                    Position {
                        x: 2.5,
                        y: 4.,
                        z: 1.5,
                    },
                )
                .unwrap();
            let mut s = state(id, id + 1);
            s.riding = None;
            s.variant = Some(variant);
            g.dynamics.legacy.entities.push(s);
            g.output.clear();
            g.sync_legacy_entity(player, id);
            assert!(g.output.iter().any(|c|matches!(c,NetworkCommand::Send{packet,..}if packet.len()==12 && packet[0]==0x22 && packet[9..]==[index,variant,0x7f])));
        }
        assert!(g.dynamics.snapshot().valid());
        g.shutdown().unwrap();
    }
}
