//! Authority tick admission, multiplayer time policy and ordered climate clocks.
//! A sleep substep never advances the network tick.
use super::{entities::*, *};

#[derive(Resource)]
pub struct WorldTime {
    pub elapsed: f64,
    pub calendar: crate::calendar::State,
    pub weather: crate::weather::State,
    pub policy: crate::sleep::TimePolicy,
}
impl Default for WorldTime {
    fn default() -> Self {
        Self {
            elapsed: 0.,
            calendar: Default::default(),
            weather: crate::weather::State::new(0),
            policy: Default::default(),
        }
    }
}
pub enum Operation {
    Tick,
    Activity,
    Next { completed: u32 },
    PrepareEnvironment,
    FinishEnvironment { season: u8 },
    CyclePeriod,
}
#[derive(Resource, Default)]
pub struct Requests(pub Vec<Operation>);
#[derive(Resource, Default)]
pub struct Events {
    pub active: bool,
    pub simulate: bool,
    pub expired: Vec<PlayerId>,
    pub environment: Option<crate::calendar::View>,
    pub period: Option<crate::calendar::Period>,
    pub error: Option<String>,
}
#[derive(ScheduleLabel, Clone, Debug, PartialEq, Eq, Hash)]
pub struct TimeStep;
pub fn configure(app: &mut App) {
    app.init_resource::<WorldTime>()
        .init_resource::<Requests>()
        .init_resource::<Events>()
        .init_schedule(TimeStep)
        .add_systems(TimeStep, process);
}
pub fn update_budget(policy: &crate::sleep::TimePolicy) -> u32 {
    if policy.updates > 1 {
        (f64::from(policy.updates) * rest::REFERENCE_HZ / crate::protocol::HZ).round() as u32
    } else {
        policy.updates
    }
}
fn valid(state: &WorldTime, frame: &Frame) -> bool {
    state.elapsed.is_finite()
        && state.elapsed >= 0.
        && state.calendar.valid()
        && state.calendar.game_time.is_finite()
        && state.calendar.starts.iter().all(|v| v.is_finite())
        && state.weather.valid()
        && frame.dt.is_finite()
        && frame.dt >= 0.
        && state.policy.time.is_finite()
        && state.policy.delta.is_finite()
        && state.policy.delta >= 0.
        && state.policy.previous.is_finite()
        && state.policy.previous >= 0.
        && state.policy.factor.is_finite()
        && state.policy.factor >= 0.
        && state
            .policy
            .fixed
            .is_none_or(|dt| dt.is_finite() && dt >= 0.)
}
type PlayerData = (
    &'static Identity,
    &'static Controller,
    &'static Life,
    &'static Conditions,
    &'static Actions,
);
fn process(
    mut state: ResMut<WorldTime>,
    mut frame: ResMut<Frame>,
    mut requests: ResMut<Requests>,
    mut events: ResMut<Events>,
    players: Query<PlayerData, With<Simulated>>,
) {
    *events = Events::default();
    if !valid(&state, &frame) {
        events.error =
            Some("World time requires valid climate and finite nonnegative clocks".into());
        return;
    }
    for operation in std::mem::take(&mut requests.0) {
        match operation {
            Operation::Tick => {
                let Some(tick) = frame.tick.checked_add(1) else {
                    events.error = Some("Authority tick counter exhausted".into());
                    return;
                };
                frame.tick = tick;
                events.expired = players
                    .iter()
                    .filter_map(|(identity, controller, _, _, actions)| {
                        let BodyId::Player(id) = identity.id else {
                            return None;
                        };
                        (actions.weapon.binding.is_some()
                            && tick.saturating_sub(controller.last_input) > 15)
                            .then_some(id)
                    })
                    .collect();
                events.expired.sort_unstable();
            }
            Operation::Activity => {
                events.active = players.iter().any(|(_, controller, ..)| {
                    controller.input.active
                        && frame.tick.saturating_sub(controller.last_input) <= 15
                });
            }
            Operation::Next { completed } => {
                events.simulate = false;
                if completed >= update_budget(&state.policy) {
                    continue;
                }
                let mut present: Vec<_> = players
                    .iter()
                    .map(|(identity, _, life, conditions, _)| {
                        (
                            identity.id,
                            (
                                life.health,
                                conditions.sleep.as_ref().map_or(0., |s| s.factor),
                                false,
                            ),
                        )
                    })
                    .collect();
                present.sort_by_key(|(id, _)| *id);
                let present: Vec<_> = present.into_iter().map(|(_, state)| state).collect();
                state.policy.time = state.calendar.game_time;
                state.policy.next(DT, &present);
                frame.dt = state.policy.delta;
                events.simulate = true;
            }
            Operation::PrepareEnvironment => {
                state.elapsed += f64::from(frame.dt);
                state.calendar.advance(frame.dt);
                let elapsed = state.elapsed;
                let view = state.calendar.view(elapsed);
                state
                    .weather
                    .update_precipitation(elapsed, frame.dt, view.season);
                events.environment = Some(view);
            }
            Operation::FinishEnvironment { season } => {
                let elapsed = state.elapsed;
                state.weather.update_fog(elapsed, frame.dt, season);
            }
            Operation::CyclePeriod => {
                let elapsed = state.elapsed;
                events.period = Some(state.calendar.next_period(elapsed));
            }
        }
        frame.age = state.elapsed;
        frame.game_time = state.calendar.game_time;
    }
}
#[cfg(test)]
pub struct Batch {
    pub frame: Frame,
    pub operation: Operation,
    pub players: players::Input,
}
#[cfg(test)]
pub struct Output {
    pub frame: Frame,
    pub events: Events,
    #[cfg(test)]
    pub players: BTreeMap<PlayerId, crate::authority::Actor>,
}
pub(super) fn run_time_step(world: &mut World, operation: Operation) -> Events {
    world.resource_mut::<Requests>().0 = vec![operation];
    world.run_schedule(TimeStep);
    std::mem::take(&mut *world.resource_mut::<Events>())
}

impl AuthorityWorld {
    pub fn time(&self) -> &WorldTime {
        self.world.resource::<WorldTime>()
    }
    pub fn time_mut(&mut self) -> bevy::ecs::change_detection::Mut<'_, WorldTime> {
        self.world.resource_mut::<WorldTime>()
    }
    pub fn tick(&self) -> u64 {
        self.world.resource::<Frame>().tick
    }

    pub(crate) fn set_tick(&mut self, tick: u64) {
        self.world.resource_mut::<Frame>().tick = tick;
    }

    #[cfg(test)]
    pub(crate) fn step_delta(&self) -> f32 {
        self.world.resource::<Frame>().dt
    }

    #[cfg(test)]
    pub(crate) fn set_step_delta(&mut self, dt: f32) {
        self.world.resource_mut::<Frame>().dt = dt;
    }

    pub(crate) fn phase_frame(&self) -> Frame {
        let mut frame = *self.world.resource::<Frame>();
        let time = self.time();
        frame.age = time.elapsed;
        frame.game_time = time.calendar.game_time;
        frame
    }

    pub(crate) fn cycle_period(&mut self, player: PlayerId) -> Result<(), String> {
        self.world.insert_resource(self.phase_frame());
        let events = run_time_step(&mut self.world, Operation::CyclePeriod);
        if let Some(error) = events.error {
            return Err(error);
        }
        let period = events.period.ok_or("Calendar period result is missing")?;
        self.world
            .resource_mut::<effects::Outbox>()
            .0
            .push((player, crate::protocol::ServerMessage::TimeNotice(period)));
        self.request_save(true);
        Ok(())
    }
    #[cfg(test)]
    pub fn timeflow(&mut self, batch: Batch) -> Result<Output, String> {
        let cohort = self.enter_players(batch.players)?;
        self.world.insert_resource(batch.frame);
        let events = run_time_step(&mut self.world, batch.operation);
        let frame = *self.world.resource::<Frame>();
        let players = self.finish_players(cohort, true)?;
        Ok(Output {
            frame,
            events,
            players,
        })
    }
}
#[cfg(test)]
#[path = "timeflow_tests.rs"]
mod tests;
