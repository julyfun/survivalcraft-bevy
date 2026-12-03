//! Original neighbor-triggered sand/gravel column policy. Never scans idle terrain.
use crate::authority::Core;
use bevy::math::IVec3;
pub fn loose(value: u32) -> bool {
    matches!(value & 1023, 6 | 7)
}
pub fn support(value: u32) -> bool {
    let id = value & 1023;
    if id == 0 {
        return false;
    }
    // Original upside-down closed trapdoors, the explicit 238 exception and Soil.
    if matches!(id, 83 | 84) {
        let data = value >> 14;
        return data & 8 != 0 && data & 4 == 0;
    }
    id == 238 || id == 168 || !crate::ladders::face_transparent(value, 4).unwrap_or(true)
}
pub fn destructible(value: u32) -> bool {
    let id = value & 1023;
    if matches!(id, 83 | 84) {
        let data = value >> 14;
        if data & 8 != 0 && data & 4 != 0 {
            return false;
        }
    }
    crate::fluids::max_level(id as u16).is_none()
}
impl Core {
    fn loose_enabled(&self) -> bool {
        self.world_settings
            .as_ref()
            .is_none_or(|s| s.environment == 0)
    }
    pub(crate) fn notify_loose(&mut self, p: IVec3) {
        let enabled = self.loose_enabled();
        crate::simulation::moving::notify(&self.world, &mut self.moving.pending, p, enabled);
    }
    pub(crate) fn update_moving_blocks(&mut self) -> Result<(), String> {
        if let Some(error) = &self.simulation_error {
            return Err(error.clone());
        }
        let enabled = self.loose_enabled();
        let (state, events) = self.simulation.moving(
            crate::simulation::moving::Context {
                terrain: &mut self.world,
                catalog: &mut self.catalog,
                spread: &mut self.spread,
                enabled,
                frame: crate::simulation::Frame {
                    tick: self.tick,
                    age: self.simulation.time().elapsed,
                    game_time: self.simulation.time().calendar.game_time,
                    dt: self.sim_dt,
                },
            },
            std::mem::take(&mut self.moving),
        )?;
        self.moving = state;
        if let Some(error) = events.error {
            return Err(error);
        }
        if events.publish {
            for p in self.flush_spread_writes() {
                self.update_shapes(p);
            }
            self.process_block_updates();
        }
        for (value, position) in events.impacts {
            self.falling_impact_sound(value, position);
        }
        self.save_requested |= events.save;
        if let Some(error) = &self.simulation_error {
            return Err(error.clone());
        }
        Ok(())
    }
}
