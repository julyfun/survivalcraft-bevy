//! Canonical body-area ordering shared by every authority phase.
use super::*;

impl AuthorityWorld {
    pub fn body_space(&self) -> &BodySpace {
        &self.world.resource::<SpatialIndex>().0
    }
    pub fn body_space_mut(&mut self) -> bevy::ecs::change_detection::Mut<'_, BodySpace> {
        self.world
            .resource_mut::<SpatialIndex>()
            .map_unchanged(|spatial| &mut spatial.0)
    }
    /// Cold load only: preserve the saved area and registration order exactly.
    pub fn restore_body_space(&mut self, saved: BodySpace) -> Result<(), String> {
        if !saved.valid() {
            return Err("Invalid saved body areas".into());
        }
        *self.body_space_mut() = saved;
        Ok(())
    }
}

#[cfg(test)]
#[path = "spatial_tests.rs"]
mod tests;
