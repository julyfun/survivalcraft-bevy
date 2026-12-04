//! External entry point for spawning a resident creature.
use crate::authority::Core;
use bevy::math::Vec3;
impl Core {
    pub(crate) fn spawn_creature(
        &mut self,
        template: &str,
        position: Vec3,
        yaw: f32,
        duration: f32,
    ) -> Result<u64, String> {
        let id = self.simulation.spawn_creature_from_template(
            self.simulation.seed(),
            template,
            position,
            yaw,
            duration,
        )?;
        self.simulation.request_save(true);
        Ok(id)
    }
}
