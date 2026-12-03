//! Server-only natural strikes. No client intent can choose a strike or a body.
use crate::{
    authority::Core,
    lightning,
    protocol::ServerMessage,
    simulation::{
        Frame, Rules, ignition,
        storms::{self, Operation},
    },
};
use bevy::math::{IVec2, IVec3, Vec3};
use std::collections::BTreeMap;
impl Core {
    fn storm_action(&mut self, operation: Operation) -> Result<(), String> {
        if let Some(error) = &self.simulation_error {
            return Err(error.clone());
        }
        let frame = Frame {
            tick: self.tick,
            age: self.simulation.time().elapsed,
            game_time: self.simulation.time().calendar.game_time,
            dt: self.sim_dt,
        };
        let rules = Rules {
            seed: self.config.seed,
            survival: self.config.survival,
            mode: self.mode() as u8,
            mechanics: self.mechanics(),
        };
        let need_bodies = matches!(operation, Operation::Sample)
            && storms::can_sample(&self.simulation.time().weather, &frame);
        let mut players = BTreeMap::new();
        if need_bodies {
            for id in &self.connected {
                players.insert(
                    *id,
                    self.players
                        .remove(id)
                        .ok_or("Connected storm listener is missing")?,
                );
            }
        }
        let creatures = if need_bodies {
            std::mem::take(&mut self.creatures)
        } else {
            Vec::new()
        };
        let output = self.simulation.storms(
            storms::Context {
                terrain: &mut self.world,
                catalog: &mut self.catalog,
                spatial: &mut self.body_space,
                rules,
                frame,
            },
            storms::Batch {
                operation,
                players,
                creatures,
                saved: ignition::Saved {
                    states: std::mem::take(&mut self.blast.on_fire),
                    players: std::mem::take(&mut self.blast.player_fire),
                    creatures: std::mem::take(&mut self.blast.creature_fire),
                    matches: std::mem::replace(
                        &mut self.blast.match_random,
                        crate::noise::Random::new(0),
                    ),
                },
            },
        )?;
        self.players.extend(output.players);
        if need_bodies {
            self.creatures = output.creatures;
        }
        self.blast.on_fire = output.saved.states;
        self.blast.player_fire = output.saved.players;
        self.blast.creature_fire = output.saved.creatures;
        self.blast.match_random = output.saved.matches;
        if let Some(error) = output.events.error {
            return Err(error);
        }
        if let Some(out) = output.events.outcome {
            let cell = Vec3::from_array(out.view.position).floor().as_ivec3();
            if let Some(pressure) = out.pressure {
                self.queue_explosion(crate::explosions::Request {
                    cell: (cell + IVec3::Y).to_array(),
                    pressure,
                    incendiary: false,
                    silent: true,
                });
            }
            if out.debris {
                let point = cell.as_vec3() + Vec3::new(0.5, 1.5, 0.5);
                self.emit_debris(self.world.value(cell), point, 2.5, point, 160.);
            }
            for &id in &self.connected {
                self.events
                    .push((id, ServerMessage::Lightning(out.view.clone())));
            }
            self.save_requested = true;
        }
        Ok(())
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
    if !core.config.flat {
        return Err("Lightning course requires flat terrain".into());
    }
    core.spawn = [0.5, 65. + crate::locomotion::EYE, 0.5];
    core.creatures.clear();
    for x in -5..=5 {
        for z in -5..=5 {
            core.world.ensure(IVec2::new(x, z));
        }
    }
    // Retire the generator's initial spawn-search cache before choosing the
    // isolated residency manifest. Ordinary Runtime culling keeps this same area.
    core.world
        .chunks
        .retain(|k, _| k.x.abs() <= 5 && k.y.abs() <= 5);
    let target = IVec3::new(2, 65, 0);
    // Fragile glass makes actual explosion destruction observable; leaves suppress it.
    core.edit(target, 15);
    if leaves {
        core.edit(IVec3::new(3, 65, 0), 12);
    }
    let mut chunks: Vec<_> = core
        .world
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
                    if core.world.chunks.contains_key(&k) {
                        core.world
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
