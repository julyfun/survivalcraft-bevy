//! Native interaction/publication boundaries for the shared ECS action systems.
use super::*;
use crate::simulation::{Frame, Rules, mining, player_actions, weapons};

impl Core {
    pub(super) fn tick_player_action(&mut self, id: PlayerId) {
        let Some(actor) = self.players.remove(&id) else {
            self.simulation_error = Some(format!("Connected player {id} is missing"));
            return;
        };
        let rules = Rules {
            seed: self.config.seed,
            survival: self.config.survival,
            mode: self.mode() as u8,
            mechanics: self.mechanics(),
        };
        let randoms = self.take_action_randoms();
        if let Err(error) = self.simulation.begin_player_action(
            Frame {
                tick: self.tick,
                age: self.simulation.time().elapsed,
                game_time: self.simulation.time().calendar.game_time,
                dt: self.sim_dt,
            },
            rules,
            actor,
            randoms,
        ) {
            self.simulation_error = Some(error);
            return;
        }
        let result = (|| -> Result<(), String> {
            let mut resume = None;
            loop {
                let Some(call) = self.simulation.player_action_step(
                    &mut self.world,
                    &mut self.catalog,
                    resume.take(),
                )?
                else {
                    return Ok(());
                };
                let player_actions::Call {
                    reply,
                    operation,
                    actor,
                    randoms,
                    save_requested,
                } = call;
                self.weapon_randoms = randoms.weapons;
                self.blast.throw_random = randoms.throwing;
                self.save_requested |= save_requested;
                let outcome = self.player_action_callback(operation, actor);
                resume = Some(reply.respond(outcome, self.take_action_randoms()));
            }
        })();
        match self.simulation.finish_player_action() {
            Ok(output) => {
                self.weapon_randoms = output.randoms.weapons;
                self.blast.throw_random = output.randoms.throwing;
                self.save_requested |= output.save_requested;
                if let Some(actor) = output.actor {
                    self.players.insert(id, actor);
                }
                if let Some(error) = output.error.or_else(|| result.err()) {
                    self.simulation_error = Some(error);
                }
            }
            Err(error) => self.simulation_error = Some(error),
        }
    }
    fn take_action_randoms(&mut self) -> weapons::Randoms {
        weapons::Randoms {
            weapons: std::mem::replace(
                &mut self.weapon_randoms,
                std::array::from_fn(|_| crate::noise::Random::new(0)),
            ),
            throwing: self.blast.throw_random.take(),
        }
    }
    fn player_action_callback(
        &mut self,
        operation: player_actions::Operation,
        mut actor: Actor,
    ) -> Result<(Actor, player_actions::Feedback), String> {
        let (actor, feedback) = match operation {
            player_actions::Operation::Interact => self.interact_owned(actor)?,
            player_actions::Operation::Effects(effects) => {
                for effect in effects {
                    self.weapon_effect(&actor, effect);
                }
                (actor, player_actions::Feedback::EffectsPublished)
            }
            player_actions::Operation::MiningEffect(effect) => {
                self.mining_effect(&mut actor, effect);
                (actor, player_actions::Feedback::MiningPublished)
            }
            player_actions::Operation::PlacementEffect(effect) => {
                self.destroy(effect.destination, effect.value);
                self.events
                    .push((actor.view.id, ServerMessage::Effect("place".into())));
                (actor, player_actions::Feedback::PlacementPublished)
            }
        };
        if let Some(error) = &self.simulation_error {
            let error = error.clone();
            self.players.insert(actor.view.id, actor);
            return Err(error);
        }
        Ok((actor, feedback))
    }
    fn mining_effect(&mut self, actor: &mut Actor, effect: mining::Effect) {
        match effect {
            mining::Effect::Tap { value, cell, point } => {
                self.impact_sound(actor, value, cell.as_vec3(), 1.);
                self.emit_debris(value, point, 0.35, point, 16.);
            }
            mining::Effect::Break {
                value,
                cell,
                replacement,
                tool_level,
            } => {
                self.simulation.spread_state_mut().destroy_with_tool(
                    &mut self.world,
                    &self.catalog,
                    cell,
                    replacement,
                    tool_level,
                );
                for cell in self.flush_spread_writes() {
                    self.update_shapes(cell);
                }
                if self.config.survival {
                    crate::item_damage::active(
                        &mut actor.view.inventory,
                        usize::from(actor.view.selected),
                        1,
                    );
                }
                self.impact_sound(actor, value, cell.as_vec3(), 2.);
            }
        }
    }
}
