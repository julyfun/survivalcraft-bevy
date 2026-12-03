//! Native body/save boundary for ECS ignition; transport consumes emitted effects.
use crate::{
    authority::Core,
    locomotion::BodyId,
    simulation::{
        Frame, Rules,
        ignition::{self, Operation},
    },
};
use std::collections::BTreeMap;
impl Core {
    fn on_fire_action(&mut self, operation: Operation) -> Result<ignition::Events, String> {
        if let Some(error) = &self.simulation_error {
            return Err(error.clone());
        }
        let rules = Rules {
            seed: self.config.seed,
            survival: self.config.survival,
            mode: self.mode() as u8,
            mechanics: self.mechanics(),
        };
        let target = match &operation {
            Operation::Update => None,
            Operation::Set { target, .. } | Operation::Match { target, .. } => Some(*target),
        };
        let mut players = BTreeMap::new();
        if let Some(BodyId::Player(id)) = target {
            if let Some(actor) = self.players.remove(&id) {
                players.insert(id, actor);
            }
        } else if target.is_none() {
            for id in &self.connected {
                let actor = self
                    .players
                    .remove(id)
                    .ok_or("Connected burning player is missing")?;
                players.insert(*id, actor);
            }
        }
        let mut index = None;
        let creatures = if let Some(BodyId::Creature(id)) = target {
            if let Some(i) = self.creatures.iter().position(|c| c.view.id == id) {
                index = Some(i);
                vec![self.creatures.remove(i)]
            } else {
                Vec::new()
            }
        } else if target.is_none() {
            std::mem::take(&mut self.creatures)
        } else {
            Vec::new()
        };
        let output = self.simulation.ignition(
            ignition::Context {
                terrain: &mut self.world,
                catalog: &mut self.catalog,
                spatial: &mut self.body_space,
                rules,
                frame: Frame {
                    tick: self.tick,
                    age: self.elapsed,
                    dt: self.sim_dt,
                    game_time: self.calendar.game_time,
                },
            },
            ignition::Batch {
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
        if target.is_none() {
            self.creatures = output.creatures;
        } else if let Some(index) = index {
            for (offset, creature) in output.creatures.into_iter().enumerate() {
                self.creatures.insert(index + offset, creature);
            }
        }
        self.blast.on_fire = output.saved.states;
        self.blast.player_fire = output.saved.players;
        self.blast.creature_fire = output.saved.creatures;
        self.blast.match_random = output.saved.matches;
        let mut events = output.events;
        if let Some(error) = events.error.take() {
            return Err(error);
        }
        for effect in std::mem::take(&mut events.effects) {
            self.emit_blast(effect);
        }
        self.save_requested |= events.pitch.is_some();
        Ok(events)
    }
    pub(crate) fn body_fire_supported(&self, id: BodyId) -> bool {
        let profiles = self.simulation.on_fire_profiles();
        match id {
            BodyId::Player(_) => profiles.supports("Player"),
            BodyId::Creature(id) => self
                .creatures
                .iter()
                .find(|c| c.view.id == id)
                .is_some_and(|c| profiles.supports(&c.view.model)),
        }
    }
    pub(crate) fn lightning_can_burn(&self, id: BodyId) -> bool {
        self.body_fire_supported(id)
    }
    pub(crate) fn lightning_burn(&mut self, id: BodyId, duration: f32) {
        self.ignite_body(id, None, duration);
    }
    pub(crate) fn ignite_body(&mut self, target: BodyId, attacker: Option<u64>, duration: f32) {
        if let Err(error) = self.on_fire_action(Operation::Set {
            target,
            attacker,
            duration,
        }) {
            self.simulation_error = Some(error);
        }
    }
    pub(crate) fn match_body(&mut self, target: BodyId, attacker: u64) -> Option<f32> {
        if !self.body_fire_supported(target) {
            return None;
        }
        match self.on_fire_action(Operation::Match { target, attacker }) {
            Ok(events) => events.pitch,
            Err(error) => {
                self.simulation_error = Some(error);
                None
            }
        }
    }
    pub(crate) fn update_on_fire(&mut self) -> Result<(), String> {
        self.on_fire_action(Operation::Update).map(|_| ())
    }
}
