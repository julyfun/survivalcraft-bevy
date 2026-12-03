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
        self.lighting.last_sky == Some(sky(view.sky, view.moon))
            && self.lighting.ready(k)
            && !self
                .world
                .light_dirty
                .iter()
                .any(|p| (p.x - k[0]).abs() <= 1 && (p.y - k[1]).abs() <= 1)
    }
    /// Like TerrainUpdater, derived chunk jobs continue while game time is paused.
    /// No RNG, game clock, terrain values or physical revisions are changed here.
    pub(crate) fn update_lighting(&mut self) {
        if let Some(error) = self.lighting.error() {
            self.simulation_error.get_or_insert_with(|| error.into());
            return;
        }
        let view = self
            .simulation
            .time()
            .calendar
            .view(self.simulation.time().elapsed);
        let sky = sky(view.sky, view.moon);
        let state = &mut self.lighting;
        if state.last_sky == Some(sky)
            && self.world.light_dirty.is_empty()
            && state.chunks.len() == self.world.chunks.len()
            && state.settled()
        {
            return;
        }
        if !self.world.light_dirty.is_empty() || state.chunks.len() != self.world.chunks.len() {
            let removed: Vec<_> = state
                .chunks
                .keys()
                .copied()
                .filter(|k| {
                    !self
                        .world
                        .chunks
                        .contains_key(&bevy::math::IVec2::from_array(*k))
                })
                .collect();
            for k in removed {
                state.remove(k);
                state.invalidate(k);
            }
            for (&k, terrain) in &self.world.chunks {
                if !state.chunks.contains_key(&k.to_array()) {
                    let c = state.ensure(k.to_array());
                    for (s, &(t, h)) in c.shafts.iter_mut().zip(&terrain.climate) {
                        *s = (u32::from(t) << 8) | (u32::from(h) << 12);
                    }
                }
            }
            for k in self.world.light_dirty.drain() {
                state.invalidate(k.to_array());
            }
        }
        if state.last_sky != Some(sky) {
            state.invalidate_all();
            state.last_sky = Some(sky);
        }
        state.step(&self.world, sky, 2);
        if let Some(error) = state.error() {
            self.simulation_error.get_or_insert_with(|| error.into());
        }
    }
}
