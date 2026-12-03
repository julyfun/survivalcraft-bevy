//! Transport/audio boundary for the shared ECS locomotion and body schedule.
use crate::{
    authority::Core,
    material_audio,
    protocol::ServerMessage,
    simulation::{Frame, Rules, motion},
};
impl Core {
    pub(crate) fn update_motion(&mut self) -> Result<(), String> {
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
            age: self.elapsed,
            game_time: self.calendar.game_time,
            dt: self.sim_dt,
        };
        for id in &self.connected {
            if !self.players.contains_key(id) {
                return Err(format!("Connected player {id} is missing"));
            }
        }
        let players = self
            .connected
            .iter()
            .filter_map(|id| self.players.remove(id).map(|actor| (*id, actor)))
            .collect();
        let output = self.simulation.motion(
            motion::Environment {
                terrain: &mut self.world,
                catalog: &mut self.catalog,
                fluids: &mut self.fluids,
                space: &mut self.body_space,
            },
            rules,
            frame,
            motion::Batch {
                players,
                creatures: std::mem::take(&mut self.creatures),
            },
        )?;
        self.players.extend(output.players);
        self.creatures = output.creatures;
        self.body_contacts = output.events.contacts;
        for footstep in output.events.footsteps {
            let seed = self.config.seed;
            let audio = self.blast.material_audio.get_or_insert_with(|| {
                material_audio::State::new(seed ^ 0x534d5049, seed ^ 0x534d434c)
            });
            let (_, sounds) = audio.footstep(material_audio::Footstep {
                material: footstep.material,
                custom: footstep.custom.as_deref(),
                wetness: footstep.wetness,
                position: footstep.position,
                loudness: footstep.loudness,
                clock: self.calendar.game_time,
            });
            self.save_requested = true;
            for sound in sounds {
                for &(id, position) in &output.events.listeners {
                    self.events.push((
                        id,
                        ServerMessage::MaterialSound(
                            sound.for_listeners(std::iter::once(position)),
                        ),
                    ));
                }
            }
        }
        for id in output.events.crushed {
            self.events
                .push((id, ServerMessage::Effect("crushed".into())));
        }
        Ok(())
    }
}
