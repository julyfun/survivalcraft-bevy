//! Native publication boundary for ECS campfire operations.
use crate::{
    authority::Core,
    simulation::{
        Frame, Rules,
        campfires::{self, Effect, Operation},
    },
};
use bevy::math::IVec3;
use std::collections::BTreeSet;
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
                .simulation
                .campfire_state()
                .as_ref()
                .is_some_and(|s| s.cells().next().is_some())
                || self
                    .world
                    .chunks
                    .keys()
                    .any(|k| !self.simulation.campfire_chunks().contains(&k.to_array())));
        let players = crate::simulation::players::Input::active(
            self.connected
                .iter()
                .copied()
                .filter(|id| need_listeners && self.player(*id).is_some()),
        );
        let output = self.simulation.campfires(
            campfires::Context {
                terrain: &mut self.world,
                catalog: &mut self.catalog,
                rules,
                frame: Frame {
                    tick: self.tick,
                    age: self.simulation.time().elapsed,
                    game_time: self.simulation.time().calendar.game_time,
                    dt: self.sim_dt,
                },
            },
            campfires::Batch { operation, players },
        )?;
        if let Some(error) = output.events.error {
            return Err(error);
        }
        let previous = self.simulation.replace_campfire_publication(true);
        let publication = (|| -> Result<(), String> {
            // The campfire system already applied these synchronous callbacks.
            if output.events.flush {
                self.flush_spread_writes();
            }
            if let Some(error) = &self.simulation_error {
                let error = error.clone();
                return Err(error);
            }
            for effect in output.events.effects {
                match effect {
                    Effect::Sound { cell, increase } => {
                        self.emit_blast(crate::blast::campfire_sound(cell, increase))
                    }
                    Effect::Explosion(request) => {
                        if self.simulation.player_action_active()
                            || self.connected.iter().any(|id| self.player(*id).is_none())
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
            Ok(())
        })();
        self.simulation.replace_campfire_publication(previous);
        publication?;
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
