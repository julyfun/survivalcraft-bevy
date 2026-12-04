//! Authoritative terrain/clock adapter for the device-independent lighting kernel.
use crate::lighting::{World, sky};
impl World for crate::terrain::Terrain {
    fn value(&self, p: [i32; 3]) -> u32 {
        self.value(bevy::math::IVec3::from_array(p))
    }
}
impl crate::authority::Core {
    /// Consumers may only use light from the current sky and terrain epoch.
    pub fn lighting_ready(&self, k: [i32; 2]) -> bool {
        let view = self
            .simulation
            .time()
            .calendar
            .view(self.simulation.time().elapsed);
        self.simulation.lighting().last_sky == Some(sky(view.sky, view.moon))
            && self.simulation.lighting().ready(k)
            && !self
                .simulation
                .terrain()
                .light_dirty
                .iter()
                .any(|p| (p.x - k[0]).abs() <= 1 && (p.y - k[1]).abs() <= 1)
    }
    /// Like TerrainUpdater, derived chunk jobs continue while game time is paused.
    /// No RNG, game clock, terrain values or physical revisions are changed here.
    #[cfg(test)]
    pub(crate) fn update_lighting(&mut self) {
        if let Err(error) = self.simulation.update_logical_lighting() {
            self.simulation_error.get_or_insert(error);
        }
    }
}
