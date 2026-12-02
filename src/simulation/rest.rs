//! Fatigue and sleeping use authority clocks, including the original separate
//! presented-frame fade rate during accelerated sleep.
use super::{entities::*, physiology::Events, *};
use crate::{protocol::ServerMessage, sleep};
use std::sync::{Arc, OnceLock};

#[derive(Resource, Clone)]
pub struct Beds(Arc<[f32; 1024]>);
impl Beds {
    pub fn load() -> Result<Self, String> {
        static DATA: OnceLock<Result<Beds, String>> = OnceLock::new();
        DATA.get_or_init(|| Self::from_json(include_str!("../data/sleep-suitability24.json")))
            .clone()
    }
    pub fn from_json(json: &str) -> Result<Self, String> {
        let values: Vec<f32> = serde_json::from_str(json)
            .map_err(|error| format!("Invalid sleep suitability catalog: {error}"))?;
        if values
            .iter()
            .any(|value| !value.is_finite() || !(0. ..=1.).contains(value))
        {
            return Err("Sleep suitability must be finite and between zero and one".into());
        }
        let values: [f32; 1024] = values.try_into().map_err(|values: Vec<f32>| {
            format!(
                "Expected 1024 sleep suitability entries, got {}",
                values.len()
            )
        })?;
        Ok(Self(Arc::new(values)))
    }
    pub fn suitability(&self, value: u32) -> f32 {
        self.0[(value & 1023) as usize]
    }
}
pub enum Command {
    Sleep,
    Wake,
    Attacked,
}
pub struct Request {
    pub player: PlayerId,
    pub command: Command,
}
#[derive(Resource, Default)]
pub struct Requests(pub Vec<Request>);

type RequestData = (
    &'static PhysicalBody,
    &'static mut Conditions,
    &'static mut Actions,
    &'static mut PlayerProjection,
    Option<&'static BodyPending>,
);
pub(super) fn process_requests(
    mut requests: ResMut<Requests>,
    identities: Res<Identities>,
    terrain: Res<Terrain>,
    beds: Res<Beds>,
    frame: Res<Frame>,
    mut players: Query<RequestData>,
    mut events: ResMut<Events>,
) {
    for request in requests.0.drain(..) {
        let result = (|| -> Result<f32, String> {
            let entity = identities
                .players
                .get(&request.player)
                .ok_or("Unknown player")?;
            let (body, mut conditions, mut actions, mut projection, pending) = players
                .get_mut(*entity)
                .map_err(|_| "Player sleep components are missing")?;
            let conditions = &mut *conditions;
            let feet = body.body.position;
            match request.command {
                Command::Sleep => {
                    if conditions.sleep_blocked() {
                        return Err("Player is already sleeping".into());
                    }
                    let position = Vec3::from_array(feet);
                    let standing = if pending.is_some() {
                        None
                    } else {
                        body.body.standing
                    };
                    let immersion = if pending.is_some() {
                        0.
                    } else {
                        body.body.immersion_depth
                    };
                    let result = sleep::can_sleep(
                        standing.map(|value| beds.suitability(value)),
                        immersion,
                        conditions
                            .fatigue
                            .as_ref()
                            .map_or(1., |fatigue| fatigue.rest),
                        conditions.vitals.wetness,
                        |x, z| {
                            let start = position + Vec3::new(x as f32, 1., z as f32);
                            crate::raycast::segment_matching(
                                &terrain,
                                start,
                                Vec3::new(start.x, 255., start.z),
                                |value| value & 1023 != 0,
                            )
                            .is_some()
                        },
                    );
                    if let Err(reason) = result {
                        events.notices.push((
                            request.player,
                            ServerMessage::SleepNotice {
                                reason,
                                blinking: false,
                                notify: false,
                            },
                        ));
                        return Ok(0.);
                    }
                    conditions
                        .fatigue
                        .get_or_insert_with(|| sleep::Fatigue::new(1.));
                    conditions.sleep.get_or_insert_with(Default::default).sleep(
                        frame.age,
                        true,
                        &mut conditions.sleep_statistics,
                    );
                    actions.open_bench = None;
                    actions.crossbow_drag = None;
                    actions.inspecting_stats = false;
                    projection.0.mining = None;
                    events.save_requested = true;
                }
                Command::Wake => {
                    let state = conditions.sleep.as_mut().ok_or("Player is not sleeping")?;
                    if !state.manual
                        || !state
                            .start
                            .is_some_and(|start| (frame.age - start) as f32 > 10.)
                    {
                        return Err("Early wake is not available".into());
                    }
                    let mut spawn = conditions.personal_spawn.unwrap_or([0.; 3]);
                    state.wake(feet, &mut spawn);
                    state.pending.push(sleep::Pending {
                        at: frame.game_time + 2.,
                        reason: sleep::Notice::EarlyWake,
                    });
                    conditions.personal_spawn = Some(spawn);
                    events.save_requested = true;
                }
                Command::Attacked => {
                    let fatigue = conditions
                        .fatigue
                        .get_or_insert_with(|| sleep::Fatigue::new(1.));
                    fatigue.last_attack = Some(frame.game_time);
                    let state = conditions.sleep.get_or_insert_with(Default::default);
                    let previous = state.sleeping();
                    let mut spawn = conditions.personal_spawn.unwrap_or([0.; 3]);
                    state.attacked(fatigue.rest, feet, &mut spawn);
                    if previous && !state.sleeping() {
                        conditions.personal_spawn = Some(spawn);
                        events.save_requested = true;
                    }
                }
            }
            projection.0.sleep = conditions.sleep_view(frame.age);
            Ok(0.)
        })();
        events.results.push(result);
    }
}

pub const REFERENCE_HZ: f64 = 60.;
#[derive(Resource)]
pub struct Clock {
    pub fade_dt: f32,
    pub day: f32,
    pub day_start: f32,
    pub dusk_start: f32,
}
impl Default for Clock {
    fn default() -> Self {
        let day = crate::calendar::View::default();
        Self {
            fade_dt: crate::protocol::DT,
            day: day.time_of_day,
            day_start: day.starts[1],
            dusk_start: day.starts[2],
        }
    }
}

type FatigueData = (
    Entity,
    &'static Identity,
    &'static PhysicalBody,
    &'static Life,
    &'static CharacterValues,
    &'static Equipment,
    &'static mut Conditions,
    &'static mut Metabolism,
    &'static mut Actions,
    Option<&'static BodyPending>,
);
pub(super) fn fatigue(
    frame: Res<Frame>,
    rules: Res<Rules>,
    mut players: Query<FatigueData, With<Simulated>>,
    mut events: ResMut<Events>,
) {
    let mut ordered: Vec<_> = players
        .iter()
        .map(|(entity, identity, ..)| (identity.id, entity))
        .collect();
    ordered.sort_by_key(|(id, _)| *id);
    for (_, entity) in ordered {
        let Ok((
            _,
            identity,
            body,
            life,
            values,
            equipment,
            mut conditions,
            mut metabolism,
            mut actions,
            pending,
        )) = players.get_mut(entity)
        else {
            continue;
        };
        let BodyId::Player(id) = identity.id else {
            continue;
        };
        let conditions = &mut *conditions;
        conditions.sleep_overlay = Default::default();
        if life.health <= 0. {
            continue;
        }
        let state = conditions.sleep.get_or_insert_with(Default::default);
        let fatigue = conditions
            .fatigue
            .get_or_insert_with(|| sleep::Fatigue::new(1.));
        let mut effects = state.delayed(frame.game_time);
        let Some(clothing) = &equipment.clothing else {
            events.error = Some("Player clothing is missing".into());
            return;
        };
        let metabolism = metabolism.0.get_or_insert_with(|| {
            crate::metabolism::State::new(
                values.food,
                rules.seed ^ id as u32 ^ 0x56495441,
                clothing.density,
            )
        });
        let previous = state.sleeping();
        let (overlay, fatigue_effects) = fatigue.update(
            state,
            &mut metabolism.random,
            &mut conditions.sleep_statistics,
            &sleep::FatigueContext {
                time: frame.game_time,
                dt: frame.dt,
                age: frame.age,
                creative: !rules.survival,
                mechanics: rules.mechanics,
                immersion: if pending.is_some() {
                    0.
                } else {
                    body.body.immersion_factor
                },
            },
        );
        conditions.sleep_overlay = overlay;
        effects.extend(fatigue_effects);
        if !previous && state.sleeping() {
            actions.open_bench = None;
            actions.crossbow_drag = None;
            actions.inspecting_stats = false;
            events.save_requested = true;
        }
        for effect in effects {
            match effect {
                sleep::Effect::Notice { reason, notify } => events.notices.push((
                    id,
                    ServerMessage::SleepNotice {
                        reason,
                        notify,
                        blinking: true,
                    },
                )),
                sleep::Effect::Moan => {
                    let (last, random) = conditions
                        .vital_sounds
                        .get_or_insert_with(|| (-1000., crate::noise::Random::new(id as u32)));
                    if frame.game_time > *last + 1. {
                        *last = frame.game_time;
                        events.disease.push(super::disease::Effect::Sound {
                            directory: "Audio/Creatures/MaleMoan",
                            pitch: -0.1 + 0.2 * random.unit(),
                            position: body.body.position,
                            minimum: 4.,
                        });
                    }
                }
            }
        }
    }
}

pub(super) fn sleeping(
    frame: Res<Frame>,
    rules: Res<Rules>,
    clock: Res<Clock>,
    mut players: Query<
        (&PhysicalBody, &Life, &mut Conditions, &mut PlayerProjection),
        With<Simulated>,
    >,
    mut events: ResMut<Events>,
) {
    for (body, life, mut conditions, mut projection) in &mut players {
        let conditions = &mut *conditions;
        let Some(state) = &mut conditions.sleep else {
            continue;
        };
        let previous = state.sleeping();
        let mut spawn = conditions.personal_spawn.unwrap_or([0.; 3]);
        let (overlay, _) = state.update(
            &sleep::Context {
                time: frame.game_time,
                age: frame.age,
                age_delta: frame.dt,
                frame: clock.fade_dt,
                health: life.health,
                health_change: life.state.as_ref().map_or(0., |state| state.change),
                rest: conditions
                    .fatigue
                    .as_ref()
                    .map_or(1., |fatigue| fatigue.rest),
                wetness: conditions.vitals.wetness,
                creative: !rules.survival,
                day: clock.day,
                day_start: clock.day_start,
                dusk_start: clock.dusk_start,
                input: false,
                dialog: false,
                position: body.body.position,
            },
            &mut conditions.sleep_statistics,
            &mut spawn,
        );
        conditions.sleep_overlay.merge(overlay);
        if previous && !state.sleeping() {
            conditions.personal_spawn = Some(spawn);
            events.save_requested = true;
        }
        projection.0.sleep = conditions.sleep_view(frame.age);
    }
}
