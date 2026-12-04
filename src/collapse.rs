//! Original neighbor-triggered sand/gravel column policy. Never scans idle terrain.
use crate::authority::Core;
#[cfg(test)]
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
    pub(crate) fn loose_enabled(&self) -> bool {
        self.simulation.living_environment()
    }
    #[cfg(test)]
    pub(crate) fn notify_loose(&mut self, p: IVec3) {
        let enabled = self.loose_enabled();
        self.simulation.notify_loose_terrain(p, enabled);
    }
    #[cfg(test)]
    pub(crate) fn update_moving_blocks(&mut self) -> Result<(), String> {
        if let Some(error) = &self.simulation_error {
            return Err(error.clone());
        }
        self.simulation
            .run_moving_blocks(self.tick_rules(), self.loose_enabled())
    }
}
