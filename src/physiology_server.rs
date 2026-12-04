//! Protocol entry points for ECS player physiology.
use crate::{
    authority::Core,
    simulation::physiology::{Pass, Request},
};

impl Core {
    pub(crate) fn run_player_update(
        &mut self,
        pass: Pass,
    ) -> Result<Vec<Result<f32, String>>, String> {
        if let Some(error) = &self.simulation_error {
            return Err(error.clone());
        }
        let result = self
            .simulation
            .update_player_physiology(self.tick_rules(), pass);
        if let Err(error) = &result {
            self.simulation_error.get_or_insert_with(|| error.clone());
        }
        result
    }

    pub(crate) fn run_gear(&mut self, request: Request) -> Result<f32, String> {
        self.run_player_update(Pass::Gear(request))?
            .into_iter()
            .next()
            .ok_or_else(|| "Player gear result is missing".to_owned())?
    }
}
