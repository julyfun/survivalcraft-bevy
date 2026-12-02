//! Compatibility entry point; authority state updates run through ECS.
use crate::authority::Core;
impl Core {
    pub(crate) fn update_metabolism(&mut self) {
        if self.simulation_error.is_some() {
            return;
        }
        if let Err(error) = self.run_player_update(crate::simulation::physiology::Pass::Metabolism)
        {
            self.simulation_error = Some(error);
        }
    }
}
