//! Shared authority adapter. Clock, queues and topology stay out of the client.
use crate::authority::Core;
#[cfg(test)]
use std::collections::BTreeSet;
impl Core {
    #[cfg(test)]
    pub(crate) fn update_electricity(&mut self) {
        if let Err(error) = self
            .simulation
            .run_circuit_frame(self.tick_rules(), self.loose_enabled())
        {
            self.simulation_error = Some(error);
        }
    }
    #[cfg(test)]
    pub(crate) fn discard_electricity(&mut self, retained: &BTreeSet<[i32; 2]>) {
        self.simulation.discard_circuits(retained);
    }
}

#[cfg(test)]
#[path = "electric_memory_tests.rs"]
mod memory_tests;
