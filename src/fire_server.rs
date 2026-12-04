//! External terrain fire entry points.
use crate::{authority::Core, simulation::fires::Operation};
use bevy::math::IVec3;

impl Core {
    fn fire_action(&mut self, operation: Operation) -> Result<bool, String> {
        if let Some(error) = &self.simulation_error {
            return Err(error.clone());
        }
        self.simulation
            .run_fire_action(self.tick_rules(), self.loose_enabled(), operation)
    }

    #[cfg(test)]
    pub(crate) fn update_fire(&mut self) -> Result<(), String> {
        self.fire_action(Operation::Update).map(|_| ())
    }

    #[cfg(test)]
    pub(crate) fn fire_modified(&mut self) {
        if let Err(error) = self.fire_action(Operation::Modified) {
            self.simulation_error = Some(error);
        }
    }

    pub(crate) fn ignite_terrain(&mut self, cell: IVec3, expand: f32) {
        if let Err(error) = self.fire_action(Operation::Ignite { cell, expand }) {
            self.simulation_error = Some(error);
        }
    }
}
