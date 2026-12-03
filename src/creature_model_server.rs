//! Legacy-world/protocol boundary; model gameplay state is updated by ECS.
use crate::{
    authority::Core,
    material_audio,
    protocol::ServerMessage,
    simulation::{Frame, Rules, models::Pass},
};
use bevy::math::Vec3;
impl Core {
    pub(crate) fn update_bird_models(&mut self) {
        self.update_models(Pass::Birds);
    }
    pub(crate) fn update_fish_models(&mut self) {
        self.update_models(Pass::Fish);
    }
    pub(crate) fn update_models(&mut self, pass: Pass) {
        if let Err(error) = self.run_models(pass) {
            self.simulation_error = Some(error);
        }
    }
    fn run_models(&mut self, pass: Pass) -> Result<(), String> {
        if let Some(error) = &self.simulation_error {
            return Err(error.clone());
        }
        let rules = Rules {
            seed: self.config.seed,
            survival: self.config.survival,
            mode: self.mode() as u8,
            mechanics: self.mechanics(),
        };
        let frame = Frame {
            tick: self.tick,
            age: self.simulation.time().elapsed,
            game_time: self.simulation.time().calendar.game_time,
            dt: self.sim_dt,
        };
        let single = match pass {
            Pass::DeathSide { creature, .. } => Some(
                self.creatures
                    .iter()
                    .position(|resident| resident.view.id == creature)
                    .ok_or("Creature model target is missing")?,
            ),
            _ => None,
        };
        let creatures = if let Some(index) = single {
            vec![self.creatures.remove(index)]
        } else {
            std::mem::take(&mut self.creatures)
        };
        let output =
            self.simulation
                .creature_models(&mut self.world, rules, frame, pass, creatures)?;
        if let Some(index) = single {
            self.creatures.insert(
                index,
                output
                    .creatures
                    .into_iter()
                    .next()
                    .ok_or("Creature model result is missing")?,
            );
        } else {
            self.creatures = output.creatures;
        }
        if let Some(error) = output.events.error {
            return Err(error);
        }
        for footstep in output.events.footsteps {
            let seed = self.config.seed;
            let audio = self.blast.material_audio.get_or_insert_with(|| {
                material_audio::State::new(seed ^ 0x534d5049, seed ^ 0x534d434c)
            });
            let sounds = crate::simulation::footfalls::select_model(
                audio,
                self.simulation.model_profiles(),
                &footstep,
                self.simulation.time().calendar.game_time,
            );
            self.save_requested = true;
            for sound in sounds {
                for &id in &self.connected {
                    if let Some(player) = self.players.get(&id) {
                        self.events.push((
                            id,
                            ServerMessage::MaterialSound(sound.for_listeners(std::iter::once(
                                Vec3::from_array(player.view.position),
                            ))),
                        ));
                    }
                }
            }
        }
        Ok(())
    }
}
