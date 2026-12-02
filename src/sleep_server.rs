//! Protocol and world-boundary adapters for shared ECS sleep systems.
use crate::{
    authority::Core,
    locomotion::{BodyId, EYE},
    simulation::{
        physiology::Pass,
        rest::{Command, REFERENCE_HZ as SLEEP_REFERENCE_HZ, Request},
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
    pub(crate) fn sleep_attacked(&mut self, target: BodyId) {
        let BodyId::Player(id) = target else { return };
        if let Err(error) = self.rest_command(id, Command::Attacked) {
            self.simulation_error = Some(error);
        }
    }
    pub(crate) fn update_fatigue(&mut self) {
        if let Err(error) = self.run_player_update(Pass::Fatigue) {
            self.simulation_error = Some(error);
        }
    }
    /// The source runs 20 fixed 0.05s updates per PRESENTED frame while asleep.
    /// Use a stable 60Hz reference on the authority, independent of network and
    /// client rendering rates. Recheck the source policy after every substep so
    /// a waking player immediately stops the extra work.
    pub(crate) fn sleep_update_budget(&self) -> u32 {
        if self.clock.updates > 1 {
            (f64::from(self.clock.updates) * SLEEP_REFERENCE_HZ / crate::protocol::HZ).round()
                as u32
        } else {
            self.clock.updates
        }
    }
    pub(crate) fn update_sleep(&mut self) {
        if let Err(error) = self.run_player_update(Pass::Sleep) {
            self.simulation_error = Some(error);
        }
    }
    pub(crate) fn respawn_position(&mut self, id: u64) -> [f32; 3] {
        let initial = (Vec3::from_array(self.spawn) - Vec3::Y * EYE).to_array();
        let desired = self.players[&id].personal_spawn.unwrap_or(initial);
        let other: Vec<_> = self
            .players
            .iter()
            .filter(|(other, _)| **other != id)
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
