//! Remaining native boundaries for the ECS-owned whole-tick coordinator.
//! The loop only services typed callbacks; ordering/admission lives in TickStep.
use super::*;
use crate::simulation::tick::{Feedback, Operation};

impl Core {
    pub fn step(&mut self) {
        if self.simulation_error.is_some() {
            return;
        }
        let result = (|| -> Result<(), String> {
            self.simulation.begin_tick()?;
            let mut resume = None;
            loop {
                let Some(call) = self.simulation.tick_step(resume.take())? else {
                    return Ok(());
                };
                resume = Some(call.dispatch(|operation| {
                    let feedback = self.tick_callback(operation)?;
                    if let Some(error) = &self.simulation_error {
                        return Err(error.clone());
                    }
                    Ok(feedback)
                }));
            }
        })();
        if let Err(error) = result {
            self.simulation_error = Some(error);
        }
    }
    fn tick_callback(&mut self, operation: Operation) -> Result<Feedback, String> {
        use Operation as Op;
        match operation {
            Op::InitialBlockUpdates | Op::SubstepBlockUpdates => self.process_block_updates(),
            Op::AdvanceNetworkTick => return Ok(Feedback::Expired(self.advance_tick()?)),
            Op::CancelWeapon(id) => self.cancel_weapon(id),
            Op::VitalNotices => self.update_vital_notices(),
            Op::SynchronizeLightning => self.synchronize_lightning()?,
            Op::PendingDeaths => self.finish_pending_player_deaths(),
            Op::Activity => return Ok(Feedback::Active(self.world_active()?)),
            Op::NextSubstep { completed } => {
                return Ok(Feedback::Simulate(self.next_clock_step(completed)?));
            }
            Op::FoodBeforeEnvironment => {
                self.dispatch_animal_food_events();
                self.body_contacts.clear();
            }
            Op::FoodBeforePickups | Op::FoodBeforePopulation | Op::FoodAfterSubstep => {
                self.dispatch_animal_food_events()
            }
            Op::PrepareEnvironment => {
                return Ok(Feedback::Environment(self.prepare_environment()?));
            }
            Op::Lightning => self.update_lightning()?,
            Op::FinishEnvironment { season } => self.finish_environment(season)?,
            Op::PublishEnvironment(environment) => {
                self.world.weather = self.weather.view();
                self.world.set_environment(environment);
                for &id in &self.connected {
                    let center = key(Vec3::from_array(self.players[&id].view.position)
                        .floor()
                        .as_ivec3());
                    for dx in -1..=1 {
                        for dz in -1..=1 {
                            self.world.ensure(center + IVec2::new(dx, dz));
                        }
                    }
                }
            }
            Op::Furnaces => self.update_furnaces()?,
            Op::Explosions => self.update_blasts(),
            Op::Fire => self.update_fire()?,
            Op::Campfires => self.update_campfires()?,
            Op::Ignition => self.update_on_fire()?,
            Op::Sickness => self.update_sickness(),
            Op::Health => self.update_health(),
            Op::Fluids => self.simulation.spread(
                crate::simulation::Frame {
                    tick: self.tick,
                    age: self.elapsed,
                    game_time: self.calendar.game_time,
                    dt: self.sim_dt,
                },
                &mut self.world,
                &mut self.catalog,
                &mut self.spread,
            )?,
            Op::FluidWrites => {
                for p in self.flush_spread_writes() {
                    self.update_shapes(p);
                }
            }
            Op::Meters => self.update_meters(),
            Op::MovingBlocks => self.update_moving_blocks()?,
            Op::Electricity => self.update_electricity(),
            Op::Conditions => {
                self.run_player_update(crate::simulation::physiology::Pass::Conditions)?;
            }
            Op::Pickups => self.tick_pickups()?,
            Op::PreparePlayers => {
                let ids: Vec<_> = self.connected.iter().copied().collect();
                for &id in &ids {
                    let actor = self
                        .players
                        .get_mut(&id)
                        .ok_or_else(|| format!("Connected player {id} is missing"))?;
                    actor.body.get_or_insert_with(|| {
                        Body::from_eye(Vec3::from_array(actor.view.position))
                    });
                }
                return Ok(Feedback::Players(ids));
            }
            Op::Population => self.update_natural_population()?,
            Op::Actors => self.update_actors()?,
            Op::PlayerAction(id) => self.tick_player_action(id),
            Op::PendingExplosions => self.queue_pending_blasts(),
            Op::ExplosionChanges => self.blast_modified(),
            Op::FireChanges => self.fire_modified(),
            Op::CampfireChanges => self.campfires_modified(),
            Op::MeterChanges => self.meters_modified(),
            Op::FinishLightning => self.finish_lightning_frame()?,
            Op::DiscardChunks => self.discard_distant_chunks(),
            Op::Lighting => self.update_lighting(),
        }
        Ok(Feedback::Done)
    }
    fn tick_pickups(&mut self) -> Result<(), String> {
        let pickup = self.update_pickups()?;
        for cell in pickup.buttons {
            self.electric_projectile_hit(cell);
        }
        for position in pickup.chest_sounds {
            self.emit_blast(crate::blast::Effect::Sound {
                directory: "Audio/PickableCollected".into(),
                pitch: 0.,
                position,
                minimum: 3.,
            });
        }
        for request in pickup.campfire_requests {
            self.queue_explosion(request);
        }
        for effect in pickup.campfire_effects {
            self.emit_blast(effect);
        }
        self.save_requested |= pickup.save_requested;
        for p in self.flush_spread_writes() {
            self.update_shapes(p);
        }
        for effect in self.simulation.take_pickable_effects() {
            if let Some(id) = effect.player {
                self.events
                    .push((id, ServerMessage::Effect(effect.kind.into())));
            } else {
                for &id in &self.connected {
                    if Vec3::from_array(self.players[&id].view.position)
                        .distance_squared(Vec3::from_array(effect.position))
                        < 36.
                    {
                        self.events
                            .push((id, ServerMessage::Effect(effect.kind.into())));
                    }
                }
            }
        }
        Ok(())
    }
    fn tick_player_action(&mut self, id: PlayerId) {
        let Some(mut a) = self.players.remove(&id) else {
            self.simulation_error = Some(format!("Connected player {id} is missing"));
            return;
        };
        // Stable server phase order replaces original Default-order ties.
        a.miner
            .update(self.sim_dt, self.tick, !self.config.survival, 0.2);
        let aimable = a
            .view
            .inventory
            .item(a.view.selected as usize)
            .is_some_and(|v| crate::weapon_aim::supported(v, self.simulation.throwable_profiles()));
        let priority_use = aimable
            && a.input.use_item
            && a.input.active
            && !a.input.cancel_aim
            && !a.sleep_blocked()
            && a.view.health > 0.
            && self.calendar.game_time - a.weapon.last_action > 0.33000001311302185;
        let used = if priority_use {
            let dig = a.input.dig;
            a.input.dig = false;
            let (actor, used) = match self.interact_owned(a) {
                Ok(result) => result,
                Err(error) => {
                    self.simulation_error = Some(error);
                    return;
                }
            };
            a = actor;
            a.input.dig = dig;
            used
        } else {
            false
        };
        let operation = if used {
            crate::simulation::weapons::Operation::Cancel
        } else {
            crate::simulation::weapons::Operation::Update
        };
        let (actor, consumed) = match self.weapon_action(a, operation) {
            Ok(result) => result,
            Err(error) => {
                self.simulation_error = Some(error);
                return;
            }
        };
        a = actor;
        let aiming = !used && consumed;
        if !aiming
            && !priority_use
            && a.input.active
            && !a.sleep_blocked()
            && !(aimable && a.input.cancel_aim)
        {
            a = match self.interact_owned(a) {
                Ok((actor, _)) => actor,
                Err(error) => {
                    self.simulation_error = Some(error);
                    return;
                }
            };
        }
        a.view.poking = a.miner.phase;
        a.view.dig_time = a.miner.visible_time(self.calendar.game_time);
        a.view.mining = a.miner.cell.map(|p| (p, a.miner.visible_progress()));
        a.input.aim_started = false;
        a.input.cancel_aim = false;
        a.input.jump = false;
        a.input.use_item = false;
        a.input.toggle_flight = false;
        a.input.toggle_crouch = false;
        if !self.config.survival {
            a.input.dig = false;
        }
        self.players.insert(id, a);
    }
}
