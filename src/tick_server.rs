//! Shared authority tick entry point for local and dedicated servers.
use super::*;
use crate::simulation::Rules;

impl Core {
    pub fn step(&mut self) {
        if self.simulation_error.is_some() {
            return;
        }
        let result = self.simulation.run_authority_tick();
        if let Err(error) = result {
            self.simulation_error = Some(error);
        }
    }

    pub(crate) fn tick_rules(&self) -> Rules {
        self.simulation.active_rules()
    }

    #[cfg(test)]
    pub(crate) fn tick_player_action(&mut self, player: PlayerId) {
        let rules = self.tick_rules();
        if let Err(error) = self.simulation.run_player_action(
            rules,
            player,
            self.loose_enabled(),
            self.simulation.friendly_fire(),
        ) {
            self.simulation_error = Some(error);
        }
    }

    #[cfg(test)]
    pub(crate) fn update_natural_population(&mut self) -> Result<(), String> {
        self.simulation.run_resident_population(
            self.tick_rules(),
            self.simulation.natural_spawning(),
            self.loose_enabled(),
        )
    }

    #[cfg(test)]
    pub(crate) fn update_actors(&mut self) -> Result<(), String> {
        self.simulation
            .run_resident_actors(self.tick_rules(), self.simulation.friendly_fire())
    }
}
