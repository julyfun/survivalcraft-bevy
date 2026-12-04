//! Body ignition from external sources.
use crate::{authority::Core, locomotion::BodyId, simulation::ignition::Operation};

impl Core {
    fn on_fire_action(&mut self, operation: Operation) -> Result<Option<f32>, String> {
        if let Some(error) = &self.simulation_error {
            return Err(error.clone());
        }
        self.simulation.run_body_fire_action(operation)
    }

    pub(crate) fn body_fire_supported(&self, id: BodyId) -> bool {
        self.simulation.body_fire_supported(id)
    }

    pub(crate) fn ignite_body(&mut self, target: BodyId, attacker: Option<u64>, duration: f32) {
        if let Err(error) = self.on_fire_action(Operation::Set {
            target,
            attacker,
            duration,
        }) {
            self.simulation_error = Some(error);
        }
    }

    #[cfg(test)]
    pub(crate) fn match_body(&mut self, target: BodyId, attacker: u64) -> Option<f32> {
        if !self.body_fire_supported(target) {
            return None;
        }
        match self.on_fire_action(Operation::Match { target, attacker }) {
            Ok(pitch) => pitch,
            Err(error) => {
                self.simulation_error = Some(error);
                None
            }
        }
    }

    #[cfg(test)]
    pub(crate) fn update_on_fire(&mut self) -> Result<(), String> {
        self.on_fire_action(Operation::Update).map(|_| ())
    }
}
