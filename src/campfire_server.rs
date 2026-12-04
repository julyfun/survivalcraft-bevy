//! Campfire entry points for authority fixtures.
use crate::{authority::Core, simulation::campfires::Operation};
use std::collections::BTreeSet;

impl Core {
    fn campfire_action(&mut self, operation: Operation) -> Result<bool, String> {
        if let Some(error) = &self.simulation_error {
            return Err(error.clone());
        }
        self.simulation
            .run_campfire_action(self.tick_rules(), self.loose_enabled(), operation)
    }

    pub(crate) fn update_campfires(&mut self) -> Result<(), String> {
        self.campfire_action(Operation::Update).map(|_| ())
    }

    pub(crate) fn campfires_modified(&mut self) {
        if let Err(error) = self.campfire_action(Operation::Modified) {
            self.simulation_error = Some(error);
        }
    }

    pub(crate) fn discard_campfires(&mut self, retained: &BTreeSet<[i32; 2]>) {
        if let Err(error) = self.campfire_action(Operation::Discard {
            retained: retained.clone(),
        }) {
            self.simulation_error = Some(error);
        }
    }
}
