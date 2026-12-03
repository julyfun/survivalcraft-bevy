//! Native publication boundary for ECS campfire operations.
use crate::{
    authority::Core,
    simulation::{
        Frame, Rules,
        campfires::{self, Effect, Operation},
    },
};
use bevy::math::IVec3;
use std::collections::{BTreeMap, BTreeSet};
impl Core {
    fn campfire_action(&mut self, operation: Operation) -> Result<bool, String> {
        if let Some(error) = &self.simulation_error {
            return Err(error.clone());
        }
        let rules = Rules {
            seed: self.config.seed,
            survival: self.config.survival,
            mode: self.mode() as u8,
            mechanics: self.mechanics(),
        };
        let need_listeners = matches!(operation, Operation::Update)
            && (self
                .blast
                .campfire
                .as_ref()
                .is_some_and(|s| s.cells().next().is_some())
                || self
                    .world
                    .chunks
                    .keys()
                    .any(|k| !self.blast.campfire_chunks.contains(&k.to_array())));
        let mut players = BTreeMap::new();
        if need_listeners {
            for id in &self.connected {
                if let Some(actor) = self.players.remove(id) {
                    players.insert(*id, actor);
                }
            }
        }
        let output = self.simulation.campfires(
            campfires::Context {
                terrain: &mut self.world,
                catalog: &mut self.catalog,
                spread: &mut self.spread,
                rules,
                frame: Frame {
                    tick: self.tick,
                    age: self.simulation.time().elapsed,
                    game_time: self.simulation.time().calendar.game_time,
                    dt: self.sim_dt,
                },
            },
            campfires::Batch {
                state: self.blast.campfire.take(),
                chunks: std::mem::take(&mut self.blast.campfire_chunks),
                operation,
                players,
            },
        )?;
        self.players.extend(output.players);
        self.blast.campfire_chunks = output.chunks;
        if let Some(error) = output.events.error {
            self.blast.campfire = Some(output.state);
            return Err(error);
        }
        // Keep the state detached while publishing its own terrain changes:
        // CampfireBlockBehavior has already applied its synchronous callbacks.
        if output.events.flush {
            self.flush_spread_writes();
        }
        if let Some(error) = &self.simulation_error {
            let error = error.clone();
            self.blast.campfire = Some(output.state);
            return Err(error);
        }
        for effect in output.events.effects {
            match effect {
                Effect::Sound { cell, increase } => {
                    self.emit_blast(crate::blast::campfire_sound(cell, increase))
                }
                Effect::Explosion(request) => {
                    if self
                        .connected
                        .iter()
                        .any(|id| !self.players.contains_key(id))
                    {
                        self.pending_explosions
                            .push(crate::furnace::ExplosionRequest {
                                cell: request.cell,
                                pressure: request.pressure,
                                incendiary: request.incendiary,
                            });
                    } else {
                        self.queue_explosion(request);
                    }
                }
            }
        }
        self.blast.campfire = Some(output.state);
        output
            .events
            .results
            .first()
            .copied()
            .ok_or_else(|| "Campfire operation produced no result".into())
    }
    pub(crate) fn update_campfires(&mut self) -> Result<(), String> {
        self.campfire_action(Operation::Update).map(|_| ())
    }
    pub(crate) fn campfires_modified(&mut self) {
        if let Err(error) = self.campfire_action(Operation::Modified) {
            self.simulation_error = Some(error);
        }
    }
    pub(crate) fn discard_campfires(&mut self, retained: &BTreeSet<[i32; 2]>) {
        if let Err(error) = self.campfire_action(Operation::Discard {
            retained: retained.clone(),
        }) {
            self.simulation_error = Some(error);
        }
    }
    pub(crate) fn campfire_fuel(&mut self, cell: IVec3, value: u32, count: i32) -> bool {
        match self.campfire_action(Operation::Fuel { cell, value, count }) {
            Ok(consumed) => {
                self.save_requested |= consumed;
                consumed
            }
            Err(error) => {
                self.simulation_error = Some(error);
                false
            }
        }
    }
}
