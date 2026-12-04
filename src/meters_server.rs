//! Transport/save publication for authoritative ECS thermometer components.
use crate::{authority::Core, meters, simulation::gauges::Operation};
use bevy::math::{IVec3, Vec3};
impl Core {
    fn meter_action(&mut self, operation: Operation) -> Result<(), String> {
        if let Some(error) = &self.simulation_error {
            return Err(error.clone());
        }
        self.simulation
            .run_meter_action(self.tick_rules(), self.loose_enabled(), operation)
    }
    pub(crate) fn update_meters(&mut self) {
        if let Err(error) = self.meter_action(Operation::Update) {
            self.simulation_error = Some(error);
        }
    }
    #[cfg(test)]
    pub(crate) fn meters_modified(&mut self) {
        if let Err(error) = self.meter_action(Operation::Modified) {
            self.simulation_error = Some(error);
        }
    }
    pub(crate) fn meter_views(&self, position: [f32; 3]) -> Vec<meters::View> {
        self.simulation
            .meter_cells()
            .filter(|gauge| {
                IVec3::from_array(gauge.point)
                    .as_vec3()
                    .distance_squared(Vec3::from_array(position))
                    <= 128. * 128.
            })
            .map(|gauge| meters::View {
                cell: gauge.point,
                reading: gauge.reading,
            })
            .collect()
    }
}
