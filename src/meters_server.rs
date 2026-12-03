//! Transport/save publication for authoritative ECS thermometer components.
use crate::{
    authority::Core,
    meters,
    simulation::{
        Frame,
        gauges::{self, Operation},
    },
};
use bevy::math::{IVec3, Vec3};
use std::collections::BTreeSet;
impl Core {
    fn meter_action(&mut self, operation: Operation) -> Result<(), String> {
        if let Some(error) = &self.simulation_error {
            return Err(error.clone());
        }
        let events = self.simulation.gauges(
            gauges::Context {
                terrain: &mut self.world,
                catalog: &mut self.catalog,
                frame: Frame {
                    tick: self.tick,
                    age: self.simulation.time().elapsed,
                    game_time: self.simulation.time().calendar.game_time,
                    dt: self.sim_dt,
                },
            },
            operation,
        )?;
        self.save_requested |= events.invalidate;
        let previous = self.simulation.replace_meter_publication(true);
        if events.flush {
            self.flush_spread_writes();
        }
        self.simulation.replace_meter_publication(previous);
        if let Some(error) = &self.simulation_error {
            return Err(error.clone());
        }
        Ok(())
    }
    pub(crate) fn discard_meters(&mut self, retained: &BTreeSet<[i32; 2]>) {
        if let Err(error) = self.meter_action(Operation::Discard(retained.clone())) {
            self.simulation_error = Some(error);
        }
    }
    pub(crate) fn meters_changed(&mut self, point: IVec3) {
        if !self.simulation.meters_publishing()
            && self.simulation.meters_initialized()
            && let Err(error) = self.meter_action(Operation::Changed(point))
        {
            self.simulation_error = Some(error);
        }
    }
    pub(crate) fn update_meters(&mut self) {
        if let Err(error) = self.meter_action(Operation::Update) {
            self.simulation_error = Some(error);
        }
    }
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
