//! Player physiology is owned by the same fixed-step authority as clothing and bodies.
impl crate::authority::Core {
    pub fn update_vitals(&mut self) {
        if let Err(error) = self.run_player_update(crate::simulation::physiology::Pass::Vitals) {
            self.simulation_error = Some(error);
        }
    }
}
