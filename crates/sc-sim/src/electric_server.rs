//! Shared authority adapter. Clock, queues and topology stay out of the client.
use crate::authority::Core;
impl Core {
    pub fn update_electricity(&mut self) {
        if let Err(error) = self
            .simulation
            .run_circuit_frame(self.tick_rules(), self.loose_enabled())
        {
            self.simulation_error = Some(error);
        }
    }
    pub fn discard_electricity(&mut self, retained: &std::collections::BTreeSet<[i32; 2]>) {
        self.simulation.discard_circuits(retained);
    }
}
