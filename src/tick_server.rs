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
                self.world.weather = self.simulation.time().weather.view();
                self.world.set_environment(environment);
                for &id in &self.connected {
                    let center = key(Vec3::from_array(
                        self.player(id)
                            .ok_or("Connected player is missing")?
                            .view
                            .position,
                    )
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
                    age: self.simulation.time().elapsed,
                    game_time: self.simulation.time().calendar.game_time,
                    dt: self.sim_dt,
                },
                &mut self.world,
                &mut self.catalog,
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
                    self.simulation
                        .player_body_mut(id)
                        .ok_or_else(|| format!("Connected player {id} is missing"))?;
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
                    if Vec3::from_array(
                        self.player(id)
                            .ok_or("Connected player is missing")?
                            .view
                            .position,
                    )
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
}
