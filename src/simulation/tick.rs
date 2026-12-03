//! Whole-tick ordering and sleep substeps, independent of transport and rendering.
//! Native boundaries yield and resume synchronously while domains finish moving
//! into this World. No Core, terrain, actor or inventory is cloned into a job.
use super::*;
use bevy::ecs::schedule::SingleThreadedExecutor;
use std::collections::VecDeque;

#[derive(Clone, Debug, PartialEq)]
pub enum Operation {
    InitialBlockUpdates,
    AdvanceNetworkTick,
    CancelWeapon(PlayerId),
    VitalNotices,
    SynchronizeLightning,
    PendingDeaths,
    Activity,
    NextSubstep { completed: u32 },
    FoodBeforeEnvironment,
    PrepareEnvironment,
    Lightning,
    FinishEnvironment { season: u8 },
    PublishEnvironment(crate::calendar::View),
    Furnaces,
    Explosions,
    Fire,
    Campfires,
    Ignition,
    Sickness,
    Health,
    Fluids,
    FluidWrites,
    Meters,
    MovingBlocks,
    Electricity,
    Conditions,
    FoodBeforePickups,
    Pickups,
    PreparePlayers,
    FoodBeforePopulation,
    Population,
    Actors,
    PlayerAction(PlayerId),
    PendingExplosions,
    ExplosionChanges,
    FireChanges,
    CampfireChanges,
    MeterChanges,
    FoodAfterSubstep,
    SubstepBlockUpdates,
    FinishLightning,
    DiscardChunks,
    Lighting,
}

pub enum Feedback {
    Done,
    Expired(Vec<PlayerId>),
    Active(bool),
    Simulate(bool),
    Environment(crate::calendar::View),
    Players(Vec<PlayerId>),
}
impl Operation {
    fn accepts(&self, feedback: &Feedback) -> bool {
        match (self, feedback) {
            (Self::AdvanceNetworkTick, Feedback::Expired(ids))
            | (Self::PreparePlayers, Feedback::Players(ids)) => {
                ids.first().is_none_or(|&id| id > 0) && ids.windows(2).all(|pair| pair[0] < pair[1])
            }
            (Self::Activity, Feedback::Active(_))
            | (Self::NextSubstep { .. }, Feedback::Simulate(_))
            | (Self::PrepareEnvironment, Feedback::Environment(_)) => true,
            (
                Self::AdvanceNetworkTick
                | Self::PreparePlayers
                | Self::Activity
                | Self::NextSubstep { .. }
                | Self::PrepareEnvironment,
                _,
            ) => false,
            (_, Feedback::Done) => true,
            _ => false,
        }
    }
}

pub struct Call {
    pub operation: Operation,
    ticket: u64,
}
impl Call {
    pub fn dispatch(self, handler: impl FnOnce(Operation) -> Result<Feedback, String>) -> Resume {
        Resume {
            ticket: self.ticket,
            result: handler(self.operation),
        }
    }
}
pub struct Resume {
    ticket: u64,
    result: Result<Feedback, String>,
}

#[derive(Resource, Default)]
struct Runtime {
    active: bool,
    next: Option<Operation>,
    waiting: Option<(u64, Operation)>,
    ticket: u64,
    completed: u32,
    expired: VecDeque<PlayerId>,
    players: VecDeque<PlayerId>,
    environment: Option<crate::calendar::View>,
}
impl Runtime {
    fn follow(
        &mut self,
        operation: Operation,
        feedback: Feedback,
    ) -> Result<Option<Operation>, String> {
        use Operation as Op;
        Ok(Some(match operation {
            Op::InitialBlockUpdates => Op::AdvanceNetworkTick,
            Op::AdvanceNetworkTick => {
                let Feedback::Expired(ids) = feedback else {
                    return Err("Tick expiration result is missing".into());
                };
                self.expired = ids.into();
                self.expired
                    .pop_front()
                    .map_or(Op::VitalNotices, Op::CancelWeapon)
            }
            Op::CancelWeapon(_) => self
                .expired
                .pop_front()
                .map_or(Op::VitalNotices, Op::CancelWeapon),
            Op::VitalNotices => Op::SynchronizeLightning,
            Op::SynchronizeLightning => Op::PendingDeaths,
            Op::PendingDeaths => Op::Activity,
            Op::Activity => {
                let Feedback::Active(active) = feedback else {
                    return Err("Tick activity result is missing".into());
                };
                if active {
                    Op::NextSubstep { completed: 0 }
                } else {
                    Op::Lighting
                }
            }
            Op::NextSubstep { .. } => {
                let Feedback::Simulate(simulate) = feedback else {
                    return Err("Substep admission result is missing".into());
                };
                if simulate {
                    Op::FoodBeforeEnvironment
                } else {
                    Op::FinishLightning
                }
            }
            Op::FoodBeforeEnvironment => Op::PrepareEnvironment,
            Op::PrepareEnvironment => {
                let Feedback::Environment(environment) = feedback else {
                    return Err("Tick environment result is missing".into());
                };
                self.environment = Some(environment);
                Op::Lightning
            }
            Op::Lightning => Op::FinishEnvironment {
                season: self
                    .environment
                    .as_ref()
                    .ok_or("Tick environment is missing")?
                    .season,
            },
            Op::FinishEnvironment { .. } => Op::PublishEnvironment(
                self.environment
                    .take()
                    .ok_or("Tick environment is missing")?,
            ),
            Op::PublishEnvironment(_) => Op::Furnaces,
            Op::Furnaces => Op::Explosions,
            Op::Explosions => Op::Fire,
            Op::Fire => Op::Campfires,
            Op::Campfires => Op::Ignition,
            Op::Ignition => Op::Sickness,
            Op::Sickness => Op::Health,
            Op::Health => Op::Fluids,
            Op::Fluids => Op::FluidWrites,
            Op::FluidWrites => Op::Meters,
            Op::Meters => Op::MovingBlocks,
            Op::MovingBlocks => Op::Electricity,
            Op::Electricity => Op::Conditions,
            Op::Conditions => Op::FoodBeforePickups,
            Op::FoodBeforePickups => Op::Pickups,
            Op::Pickups => Op::PreparePlayers,
            Op::PreparePlayers => {
                let Feedback::Players(ids) = feedback else {
                    return Err("Tick player order is missing".into());
                };
                self.players = ids.into();
                Op::FoodBeforePopulation
            }
            Op::FoodBeforePopulation => Op::Population,
            Op::Population => Op::Actors,
            Op::Actors | Op::PlayerAction(_) => self
                .players
                .pop_front()
                .map_or(Op::PendingExplosions, Op::PlayerAction),
            Op::PendingExplosions => Op::ExplosionChanges,
            Op::ExplosionChanges => Op::FireChanges,
            Op::FireChanges => Op::CampfireChanges,
            Op::CampfireChanges => Op::MeterChanges,
            Op::MeterChanges => Op::FoodAfterSubstep,
            Op::FoodAfterSubstep => Op::SubstepBlockUpdates,
            Op::SubstepBlockUpdates => {
                self.completed = self
                    .completed
                    .checked_add(1)
                    .ok_or("Tick substep counter exhausted")?;
                Op::NextSubstep {
                    completed: self.completed,
                }
            }
            Op::FinishLightning => Op::DiscardChunks,
            Op::DiscardChunks => Op::Lighting,
            Op::Lighting => return Ok(None),
        }))
    }
    fn stop(&mut self) {
        self.active = false;
        self.next = None;
        self.waiting = None;
        self.expired.clear();
        self.players.clear();
        self.environment = None;
    }
}

#[derive(Resource, Default)]
struct Input(Option<Resume>);
#[derive(Resource, Default)]
struct Output(Option<Result<Option<Call>, String>>);
#[derive(ScheduleLabel, Clone, Debug, PartialEq, Eq, Hash)]
pub struct TickStep;

pub fn configure(app: &mut App) {
    app.init_resource::<Runtime>()
        .init_resource::<Input>()
        .init_resource::<Output>()
        .init_schedule(TickStep)
        .add_systems(TickStep, advance)
        .edit_schedule(TickStep, |schedule| {
            schedule.set_executor(SingleThreadedExecutor::new());
        });
}
fn advance(mut runtime: ResMut<Runtime>, mut input: ResMut<Input>, mut output: ResMut<Output>) {
    output.0 = Some((|| {
        if let Some(resume) = input.0.take() {
            let (_, operation) = runtime
                .waiting
                .take()
                .ok_or("Tick callback is not pending")?;
            match resume.result {
                Ok(feedback) => match runtime.follow(operation, feedback) {
                    Ok(next) => runtime.next = next,
                    Err(error) => {
                        runtime.stop();
                        return Err(error);
                    }
                },
                Err(error) => {
                    runtime.stop();
                    return Err(error);
                }
            }
        }
        let Some(operation) = runtime.next.take() else {
            runtime.stop();
            return Ok(None);
        };
        let Some(ticket) = runtime.ticket.checked_add(1) else {
            runtime.stop();
            return Err("Tick callback counter exhausted".into());
        };
        runtime.ticket = ticket;
        runtime.waiting = Some((ticket, operation.clone()));
        Ok(Some(Call { ticket, operation }))
    })());
}

impl AuthorityWorld {
    pub fn begin_tick(&mut self) -> Result<(), String> {
        let mut runtime = self.world.resource_mut::<Runtime>();
        if runtime.active {
            return Err("Authority tick is already running".into());
        }
        runtime.active = true;
        runtime.completed = 0;
        runtime.next = Some(Operation::InitialBlockUpdates);
        Ok(())
    }
    pub fn tick_step(&mut self, resume: Option<Resume>) -> Result<Option<Call>, String> {
        let runtime = self.world.resource::<Runtime>();
        if !runtime.active {
            return Err("No authority tick is running".into());
        }
        match (&runtime.waiting, &resume) {
            (None, None) => {}
            (Some((ticket, operation)), Some(resume)) if *ticket == resume.ticket => {
                if let Ok(feedback) = &resume.result
                    && !operation.accepts(feedback)
                {
                    return Err("Authority tick callback has the wrong result".into());
                }
            }
            _ => return Err("Authority tick callback does not match the pending operation".into()),
        }
        self.world.resource_mut::<Input>().0 = resume;
        self.world.run_schedule(TickStep);
        self.world
            .resource_mut::<Output>()
            .0
            .take()
            .ok_or("Authority tick output is missing")?
    }
}

#[cfg(test)]
#[path = "tick_tests.rs"]
mod tests;
