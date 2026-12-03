//! Transport/audio boundary for continuous ECS character simulation.
use crate::authority::Core;

impl Core {
    pub(crate) fn update_actors(&mut self) -> Result<(), String> {
        if let Some(error) = &self.simulation_error {
            return Err(error.clone());
        }
        let frame = crate::simulation::Frame {
            tick: self.tick,
            age: self.simulation.time().elapsed,
            game_time: self.simulation.time().calendar.game_time,
            dt: self.sim_dt,
        };
        let rules = crate::simulation::Rules {
            seed: self.config.seed,
            survival: self.config.survival,
            mode: self.mode() as u8,
            mechanics: self.mechanics(),
        };
        let sky = self
            .simulation
            .time()
            .calendar
            .view(self.simulation.time().elapsed)
            .sky;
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
                shared: self.combat.take(),
                audio: self.blast.material_audio.take(),
                friendly_fire: self.world_rules.as_ref().is_none_or(|r| r.friendly_fire),
            },
        )?;
        self.players = output.players;
        self.creatures = output.creatures;
        self.combat = output.shared;
        self.blast.material_audio = output.audio;
        self.blast
            .clothing_random
            .extend(output.events.clothing_random);
        self.blast.unsupported.extend(output.events.unsupported);
        self.events.extend(output.events.messages);
        self.save_requested |= output.events.save;
        self.events.extend(output.sounds.messages);
        self.save_requested |= output.sounds.save;
        self.body_contacts = output.motion.contacts;
        if let Some(error) = output.events.error.or(output.model_error) {
            return Err(error);
        }
        Ok(())
    }
}
