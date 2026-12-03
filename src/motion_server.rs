//! Transport/audio boundary for continuous ECS character simulation.
use crate::{authority::Core, material_audio, protocol::ServerMessage};

impl Core {
    pub(crate) fn update_actors(&mut self) -> Result<(), String> {
        if let Some(error) = &self.simulation_error {
            return Err(error.clone());
        }
        let frame = crate::simulation::Frame {
            tick: self.tick,
            age: self.elapsed,
            game_time: self.calendar.game_time,
            dt: self.sim_dt,
        };
        let rules = crate::simulation::Rules {
            seed: self.config.seed,
            survival: self.config.survival,
            mode: self.mode() as u8,
            mechanics: self.mechanics(),
        };
        let sky = self.calendar.view(self.elapsed).sky;
        let output = self.simulation.actors(
            crate::simulation::actors::Context {
                terrain: &mut self.world,
                catalog: &mut self.catalog,
                lighting: &mut self.lighting,
                spatial: &mut self.body_space,
                fluids: &mut self.fluids,
                paths: &mut self.paths,
                frame,
                rules,
                sky,
            },
            crate::simulation::actors::Batch {
                players: std::mem::take(&mut self.players),
                connected: self.connected.clone(),
                creatures: std::mem::take(&mut self.creatures),
                pickables: std::mem::take(&mut self.pickables),
                shared: self.combat.take(),
                audio: self.blast.material_audio.take(),
                friendly_fire: self.world_rules.as_ref().is_none_or(|r| r.friendly_fire),
            },
        )?;
        self.players = output.players;
        self.creatures = output.creatures;
        self.pickables = output.pickables;
        self.combat = output.shared;
        self.blast.material_audio = output.audio;
        self.blast
            .clothing_random
            .extend(output.events.clothing_random);
        self.blast.unsupported.extend(output.events.unsupported);
        self.events.extend(output.events.messages);
        self.save_requested |= output.events.save;
        if let Some(error) = output.events.error {
            return Err(error);
        }
        self.body_contacts = output.motion.contacts;
        for footstep in output.motion.footsteps {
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
                for &(id, position) in &output.motion.listeners {
                    self.events.push((
                        id,
                        ServerMessage::MaterialSound(
                            sound.for_listeners(std::iter::once(position)),
                        ),
                    ));
                }
            }
        }
        for id in output.motion.crushed {
            self.events
                .push((id, ServerMessage::Effect("crushed".into())));
        }
        Ok(())
    }
}
