//! Authoritative terrain/clock adapter for the device-independent lighting kernel.
use sc_world::lighting::sky;
impl crate::authority::Core {
    pub fn lighting_sky_ready(&self) -> bool {
        let view = self
            .simulation
            .time()
            .calendar
            .view(self.simulation.time().elapsed);
        self.simulation.lighting().last_sky == Some(sky(view.sky, view.moon))
    }
    /// Check per-chunk light readiness assuming sky epoch is already validated.
    pub fn lighting_chunk_ready(&self, k: [i32; 2]) -> bool {
        if !self.simulation.lighting().ready(k) {
            return false;
        }
        let dirty = &self.simulation.terrain().light_dirty;
        if dirty.is_empty() {
            return true;
        }
        for dx in -1..=1 {
            for dz in -1..=1 {
                if dirty.contains_key(&bevy::math::IVec2::new(k[0] + dx, k[1] + dz)) {
                    return false;
                }
            }
        }
        true
    }
    /// Consumers may only use light from the current sky and terrain epoch.
    pub fn lighting_ready(&self, k: [i32; 2]) -> bool {
        self.lighting_sky_ready() && self.lighting_chunk_ready(k)
    }
    /// Derived chunk jobs continue while game time is paused.
    /// No RNG, game clock, terrain values or physical revisions are changed here.
    pub fn update_lighting(&mut self) {
        if let Err(error) = self.simulation.update_logical_lighting() {
            self.simulation_error.get_or_insert(error);
        }
    }
}
