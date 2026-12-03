//! Native boundary for the shared ECS population phase.
use crate::{
    authority::Core,
    simulation::{Frame, Rules, population},
};
use std::collections::BTreeMap;
impl Core {
    pub(crate) fn update_natural_population(&mut self) -> Result<(), String> {
        if let Some(error) = &self.simulation_error {
            return Err(error.clone());
        }
        if !self.config.natural_spawning
            || (self.natural.is_none() && self.simulation.time().calendar.game_time < 1.)
        {
            return Ok(());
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
        let view = self
            .simulation
            .time()
            .calendar
            .view(self.simulation.time().elapsed);
        let policy = population::Policy {
            enabled: self.config.natural_spawning,
            season: view.season,
            sky: crate::lighting::sky(view.sky, view.moon),
            intensity: view.sky,
            living: self
                .world_settings
                .as_ref()
                .is_none_or(|s| s.environment == 0),
        };
        let mut players = BTreeMap::new();
        for id in &self.connected {
            players.insert(
                *id,
                self.players
                    .remove(id)
                    .ok_or("Connected population observer is missing")?,
            );
        }
        let output = self.simulation.population(
            population::Context {
                terrain: &mut self.world,
                catalog: &mut self.catalog,
                lighting: &mut self.lighting,
                spatial: &mut self.body_space,
                frame,
                rules,
                policy,
            },
            population::Batch {
                state: self.natural.take(),
                next: self.next_creature,
                players,
                creatures: std::mem::take(&mut self.creatures),
            },
        )?;
        self.natural = output.state;
        self.next_creature = output.next;
        self.players.extend(output.players);
        self.creatures = output.creatures;
        self.save_requested |= output.events.save;
        if let Some(error) = output.events.error {
            return Err(error);
        }
        Ok(())
    }
}
