//! Repouso de morcegos em teto residente, com metadado histórico e despertar por proximidade.
use super::*;
impl Game {
    pub(super) fn rest_bat(&mut self, e: &mut StoredEntity) -> bool {
        if e.kind != 19 {
            return false;
        }
        let roof = [
            e.position[0].floor() as i32,
            (e.position[1] + 0.95).floor() as i32,
            e.position[2].floor() as i32,
        ];
        let ceiling = self
            .world
            .resident_block(roof)
            .is_some_and(|b| aetheris_world::blocks::collides(b, [0.2, 0.0, 0.2], [0.8, 0.1, 0.8]));
        let disturbed = e.hurt_ticks > 0
            || self.players.values().any(|p| {
                p.phase == Phase::Spawned && distance(e.position, coordinates(p.position)) < 4.0
            });
        let resting = e.mob.as_ref().is_some_and(|m| m.resting);
        if resting && (!ceiling || disturbed) {
            e.mob.as_mut().unwrap().resting = false;
            self.creature_metadata(e);
            return false;
        }
        if !resting
            && ceiling
            && !disturbed
            && e.age.is_multiple_of(100)
            && ((roof[1] as f32 - 0.9) - e.position[1]).abs() < 0.15
        {
            e.mob.get_or_insert_default().resting = true;
            self.creature_metadata(e);
        }
        if e.mob.as_ref().is_some_and(|m| m.resting) {
            e.position[1] = roof[1] as f32 - 0.9;
            e.motion = [0.0; 3];
            true
        } else {
            false
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::{joined, setup};
    #[test]
    fn bat_resting_wakes_on_player_and_requires_real_ceiling() {
        let (_dir, mut g, _) = setup();
        g.world
            .set_block(4, 8, 4, Block { id: 1, data: 0 })
            .unwrap();
        let id = g
            .spawn_mob(
                19,
                Position {
                    x: 4.5,
                    y: 7.1,
                    z: 4.5,
                },
            )
            .unwrap();
        let mut e = g.dynamics.entities[&id].clone();
        e.age = 100;
        assert!(g.rest_bat(&mut e));
        assert!(e.mob.as_ref().unwrap().resting);
        assert_eq!(e.motion, [0.0; 3]);
        joined(&mut g, ConnectionId(6301));
        g.players.get_mut(&ConnectionId(6301)).unwrap().position = Position {
            x: 5.5,
            y: 7.0,
            z: 4.5,
        };
        assert!(!g.rest_bat(&mut e));
        assert!(!e.mob.as_ref().unwrap().resting);
        g.players.clear();
        g.world
            .set_block(4, 8, 4, Block { id: 0, data: 0 })
            .unwrap();
        assert!(!g.rest_bat(&mut e));
    }
}
