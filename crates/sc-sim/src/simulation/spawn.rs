//! Resident world spawn settings and player spawn selection.
use super::*;
use sc_world::{
    locomotion::{EYE, HEIGHT, WIDTH},
    terrain::key,
};

#[derive(Resource, Default)]
pub(super) struct WorldSpawn {
    position: [f32; 3],
    naked_players: bool,
}

impl AuthorityWorld {
    pub fn spawn_point(&self) -> [f32; 3] {
        self.world.resource::<WorldSpawn>().position
    }

    pub fn set_spawn_point(&mut self, position: [f32; 3]) {
        self.world.resource_mut::<WorldSpawn>().position = position;
    }

    pub fn naked_spawn(&self) -> bool {
        self.world.resource::<WorldSpawn>().naked_players
    }

    pub fn set_naked_spawn(&mut self, naked: bool) {
        self.world.resource_mut::<WorldSpawn>().naked_players = naked;
    }

    pub fn free_spawn(&mut self) -> Result<[f32; 3], String> {
        let spawn = self.spawn_point();
        let origin = Vec3::from_array(spawn);
        for (dx, dz) in [
            (0, 0),
            (2, 0),
            (-2, 0),
            (0, 2),
            (0, -2),
            (2, 2),
            (-2, -2),
            (4, 0),
            (0, 4),
            (4, 4),
            (-4, 0),
            (0, -4),
            (-4, -4),
            (6, 0),
            (0, 6),
            (6, 6),
        ] {
            let x = origin.x + dx as f32;
            let z = origin.z + dz as f32;
            if self.connected().iter().any(|&id| {
                self.player(id).is_some_and(|player| {
                    let position = Vec3::from_array(player.view.position);
                    (position.x - x).abs() < 0.9 && (position.z - z).abs() < 0.9
                })
            }) {
                continue;
            }
            let foot = (origin.y - EYE).floor() as i32;
            let terrain = self.terrain_mut();
            let column = Vec3::new(x, 0., z).floor().as_ivec3();
            terrain.ensure(key(column));
            let range = if terrain.landform().is_some() {
                let Some(y) = terrain.safe_spawn_column(column.x, column.z) else { continue };
                if (y - foot).abs() > 4 {
                    continue;
                }
                y..=y
            } else {
                (foot - 4).max(1)..=(foot + 4).min(252)
            };
            for y in range.rev() {
                let id = terrain.get(column.with_y(y));
                if !matches!(id, 0 | 18 | 92) && terrain.collidable[id as usize] {
                    let eye = Vec3::new(x, y as f32 + 1. + EYE + 0.01, z);
                    if !blocked(eye, terrain) {
                        return Ok(eye.to_array());
                    }
                }
            }
        }
        if self.terrain().landform().is_none() {
            return Ok(spawn);
        }
        let replacement = self.terrain_mut().try_spawn()?.to_array();
        self.set_spawn_point(replacement);
        Ok(replacement)
    }

    pub fn respawn_position(&mut self, id: PlayerId) -> [f32; 3] {
        let initial = (Vec3::from_array(self.spawn_point()) - Vec3::Y * EYE).to_array();
        let desired = self
            .player(id)
            .and_then(|player| player.personal_spawn)
            .unwrap_or(initial);
        let other: Vec<_> = self
            .players()
            .filter(|player| player.view.id != id)
            .map(|player| player.personal_spawn.unwrap_or(initial))
            .collect();
        let origin = Vec3::from_array(desired).floor().as_ivec3();
        let terrain = self.terrain_mut();
        for x in -1..=1 {
            for z in -1..=1 {
                terrain.ensure(key(origin) + IVec2::new(x, z));
            }
        }
        let feet = crate::player_spawn::find(desired, &other, |cell| {
            let properties = sc_world::thermal::properties(terrain.value(IVec3::from_array(cell)));
            (properties.transparent, properties.collidable)
        });
        (Vec3::from_array(feet) + Vec3::Y * EYE).to_array()
    }
}

pub(super) fn blocked(eye: Vec3, terrain: &Terrain) -> bool {
    let min = eye - Vec3::new(WIDTH / 2., EYE, WIDTH / 2.);
    let max = eye + Vec3::new(WIDTH / 2., HEIGHT - EYE, WIDTH / 2.);
    let lo = min.floor().as_ivec3();
    let hi = max.floor().as_ivec3();
    for x in lo.x..=hi.x {
        for y in lo.y..=hi.y {
            for z in lo.z..=hi.z {
                let cell = IVec3::new(x, y, z);
                let id = terrain.get(cell);
                if matches!(id, 18 | 92)
                    || (id != 0
                        && terrain.collidable[id as usize]
                        && sc_world::shapes::intersects(terrain.value(cell), cell, min, max))
                {
                    return true;
                }
            }
        }
    }
    false
}
