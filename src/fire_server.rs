//! Publication and legacy save boundary for the ECS terrain-fire schedule.
use crate::{
    authority::Core,
    simulation::{
        Frame, Rules,
        fires::{self, Operation},
    },
};
use bevy::math::IVec3;
use std::collections::BTreeMap;

impl Core {
    fn fire_action(&mut self, operation: Operation) -> Result<bool, String> {
        if let Some(error) = &self.simulation_error {
            return Err(error.clone());
        }
        let rules = Rules {
            seed: self.config.seed,
            survival: self.config.survival,
            mode: self.mode() as u8,
            mechanics: self.mechanics(),
        };
        let mut players = BTreeMap::new();
        let need_listeners = matches!(operation, Operation::Update)
            && (self
                .simulation
                .terrain_fire()
                .state
                .as_ref()
                .is_some_and(crate::fire::State::has_work)
                || !self.simulation.terrain_fire().legacy.is_empty()
                || self.world.chunks.keys().any(|k| {
                    !self
                        .simulation
                        .terrain_fire()
                        .chunks
                        .contains(&k.to_array())
                }));
        if need_listeners {
            for id in &self.connected {
                if let Some(actor) = self.players.remove(id) {
                    players.insert(*id, actor);
                }
            }
        }
        let output = self.simulation.fires(
            fires::Context {
                terrain: &mut self.world,
                frame: Frame {
                    tick: self.tick,
                    age: self.simulation.time().elapsed,
                    dt: self.sim_dt,
                    game_time: self.simulation.time().calendar.game_time,
                },
                rules,
            },
            fires::Batch { players, operation },
        )?;
        self.players.extend(output.players);
        if let Some(error) = output.events.error {
            return Err(error);
        }
        let previous = self.simulation.replace_fire_publication(true);
        let publication = (|| -> Result<(), String> {
            // State already ran its own changed callbacks; do not echo them during publication.
            if output.events.flush {
                self.flush_spread_writes();
            }
            if let Some(error) = &self.simulation_error {
                return Err(error.clone());
            }
            Ok(())
        })();
        self.simulation.replace_fire_publication(previous);
        publication?;
        for (player, effect) in output.events.effects {
            if let Some(id) = player {
                self.events
                    .push((id, crate::protocol::ServerMessage::BlastEffect(effect)));
            } else {
                self.emit_blast(effect);
            }
        }
        output
            .events
            .results
            .first()
            .copied()
            .ok_or_else(|| "Fire operation produced no result".into())
    }
    pub(crate) fn update_fire(&mut self) -> Result<(), String> {
        self.fire_action(Operation::Update).map(|_| ())
    }
    pub(crate) fn sync_fire_chunks(&mut self) {
        if let Err(error) = self.fire_action(Operation::Sync) {
            self.simulation_error = Some(error);
        }
    }
    pub(crate) fn fire_modified(&mut self) {
        if let Err(error) = self.fire_action(Operation::Modified) {
            self.simulation_error = Some(error);
        }
    }
    pub(crate) fn fire_changed(&mut self, cell: IVec3) {
        // The producing system already handled its own writes before publication.
        if !self.simulation.fire_publishing()
            && self.simulation.terrain_fire().state.is_some()
            && let Err(error) = self.fire_action(Operation::Changed(cell))
        {
            self.simulation_error = Some(error);
        }
    }
    pub(crate) fn ignite_terrain(&mut self, cell: IVec3, expand: f32) {
        if let Err(error) = self.fire_action(Operation::Ignite { cell, expand }) {
            self.simulation_error = Some(error);
        }
    }
}
