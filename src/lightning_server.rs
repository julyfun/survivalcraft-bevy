//! Server-only natural strikes. No client intent can choose a strike or a body.
#[cfg(test)]
use crate::simulation::storms::Operation;
use crate::{authority::Core, lightning};
use bevy::math::{IVec2, IVec3};
#[cfg(test)]
impl Core {
    fn storm_action(&mut self, operation: Operation) -> Result<(), String> {
        if let Some(error) = &self.simulation_error {
            return Err(error.clone());
        }
        self.simulation
            .run_resident_storm(self.tick_rules(), operation)
    }
    pub(crate) fn update_lightning(&mut self) -> Result<(), String> {
        self.storm_action(Operation::Sample)
    }
    pub(crate) fn synchronize_lightning(&mut self) -> Result<(), String> {
        self.storm_action(Operation::Synchronize)
    }
    pub(crate) fn finish_lightning_frame(&mut self) -> Result<(), String> {
        self.storm_action(Operation::Finish)
    }
}

/// Explicit CLI course initial state, called before Runtime takes ownership.
/// All subsequent ticks/actions use the ordinary simulation and transports.
pub fn prepare_course(core: &mut Core, delay: f64, leaves: bool) -> Result<u32, String> {
    if !core.simulation.flat() {
        return Err("Lightning course requires flat terrain".into());
    }
    core.simulation
        .set_spawn_point([0.5, 65. + crate::locomotion::EYE, 0.5]);
    core.simulation.clear_creatures();
    for x in -5..=5 {
        for z in -5..=5 {
            core.simulation.terrain_mut().ensure(IVec2::new(x, z));
        }
    }
    // Retire the generator's initial spawn-search cache before choosing the
    // isolated residency manifest. Ordinary Runtime culling keeps this same area.
    core.simulation
        .terrain_mut()
        .chunks
        .retain(|k, _| k.x.abs() <= 5 && k.y.abs() <= 5);
    let target = IVec3::new(2, 65, 0);
    // Fragile glass makes actual explosion destruction observable; leaves suppress it.
    core.edit(target, 15);
    if leaves {
        core.edit(IVec3::new(3, 65, 0), 12);
    }
    let mut chunks: Vec<_> = core
        .simulation
        .terrain()
        .chunks
        .keys()
        .map(|k| (k.to_array(), true))
        .collect();
    chunks.sort_by_key(|(k, _)| *k);
    let seed = (0..200_000)
        .find(|&seed| {
            lightning::select(
                &mut crate::noise::Random::new(seed),
                1.,
                1.,
                2.,
                crate::protocol::DT,
                &chunks,
                |x, z| {
                    let k = IVec2::new(x >> 4, z >> 4);
                    if core.simulation.terrain().chunks.contains_key(&k) {
                        core.simulation
                            .terrain()
                            .column(k, x & 15, z & 15)
                            .iter()
                            .rposition(|v| *v != 0)
                            .unwrap_or(0) as i32
                    } else {
                        0
                    }
                },
            ) == Some(target.as_vec3().to_array())
        })
        .ok_or("No lightning course seed")?;
    core.simulation.time_mut().weather = crate::weather::State::new(seed);
    core.simulation.time_mut().weather.precipitation = if delay > 0. { 0. } else { 1. };
    core.simulation.time_mut().weather.lightning = 1.;
    core.simulation.time_mut().weather.precipitation_start = if delay > 0. { delay } else { -10. };
    core.simulation.time_mut().weather.precipitation_end = None;
    core.simulation.time_mut().weather.precipitation_ramp = 1.;
    core.simulation.time_mut().weather.fog_start = 1e6;
    core.simulation.time_mut().weather.fog_end = None;
    core.simulation.time_mut().calendar.mode = 2;
    Ok(seed)
}
