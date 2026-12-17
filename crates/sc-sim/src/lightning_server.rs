//! The server selects targets and resolves both natural and requested strikes.
use crate::simulation::{interactions::eye_forward, storms::Operation};
use crate::authority::Core;
use sc_world::lightning;
use bevy::math::{IVec2, IVec3, Vec3};
impl Core {
    fn storm_action(&mut self, operation: Operation) -> Result<(), String> {
        if let Some(error) = &self.simulation_error {
            return Err(error.clone());
        }
        self.simulation
            .run_resident_storm(self.tick_rules(), operation)
    }
    pub(crate) fn summon_lightning(&mut self, id: sc_world::protocol::PlayerId) -> Result<(), String> {
        let player = self.player(id).ok_or("Missing player")?;
        let eye = Vec3::from_array(player.view.position);
        // The validated input arrives before queued actions, but the view updates on the next step.
        let forward = if player.last_input == self.tick() && player.input.active {
            eye_forward(player.input.yaw, player.input.pitch)
        } else {
            eye_forward(player.view.yaw, player.view.pitch)
        };
        self.storm_action(Operation::Manual { eye, forward })
    }
    pub fn update_lightning(&mut self) -> Result<(), String> {
        self.storm_action(Operation::Sample)
    }
    pub fn synchronize_lightning(&mut self) -> Result<(), String> {
        self.storm_action(Operation::Synchronize)
    }
    pub fn finish_lightning_frame(&mut self) -> Result<(), String> {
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
        .set_spawn_point([0.5, 65. + sc_world::locomotion::EYE, 0.5]);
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
                &mut sc_core::noise::Random::new(seed),
                1.,
                1.,
                2.,
                sc_world::protocol::DT,
                &chunks,
                |x, z| core.simulation.terrain().top_height(x, z),
            ) == Some(target.as_vec3().to_array())
        })
        .ok_or("No lightning course seed")?;
    core.simulation.time_mut().weather = sc_world::weather::State::new(seed);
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
