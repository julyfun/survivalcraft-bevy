//! Protocol and world-boundary adapters for shared ECS sleep systems.
use crate::{
    authority::Core,
    locomotion::EYE,
    simulation::{
        physiology::Pass,
        rest::{Command, Request},
    },
};
use bevy::math::Vec3;
impl Core {
    fn rest_command(&mut self, id: u64, command: Command) -> Result<(), String> {
        self.run_player_update(Pass::Rest(Request {
            player: id,
            command,
        }))?
        .into_iter()
        .next()
        .ok_or("Player sleep result is missing")??;
        Ok(())
    }
    pub(crate) fn request_sleep(&mut self, id: u64) -> Result<(), String> {
        self.rest_command(id, Command::Sleep)
    }
    pub(crate) fn request_wake(&mut self, id: u64) -> Result<(), String> {
        self.rest_command(id, Command::Wake)
    }
    pub(crate) fn respawn_position(&mut self, id: u64) -> [f32; 3] {
        let initial = (Vec3::from_array(self.spawn) - Vec3::Y * EYE).to_array();
        let desired = self
            .player(id)
            .and_then(|a| a.personal_spawn)
            .unwrap_or(initial);
        let other: Vec<_> = self
            .player_entries()
            .filter(|(other, _)| *other != id)
            .map(|(_, a)| a.personal_spawn.unwrap_or(initial))
            .collect();
        let origin = Vec3::from_array(desired).floor().as_ivec3();
        for x in -1..=1 {
            for z in -1..=1 {
                self.world
                    .ensure(crate::terrain::key(origin) + bevy::math::IVec2::new(x, z));
            }
        }
        let feet = crate::player_spawn::find(desired, &other, |p| {
            let properties =
                crate::thermal::properties(self.world.value(bevy::math::IVec3::from_array(p)));
            (properties.transparent, properties.collidable)
        });
        (Vec3::from_array(feet) + Vec3::Y * EYE).to_array()
    }
}
