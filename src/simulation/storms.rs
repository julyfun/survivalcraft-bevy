//! Natural storm sampling and body outcomes between precipitation and fog phases.
use super::{entities::*, *};
use crate::{lightning, on_fire};
#[derive(Resource)]
pub struct Storm(pub lightning::State);
impl Default for Storm {
    fn default() -> Self {
        Self(lightning::State::new(0))
    }
}
#[derive(Resource, Default)]
struct Chosen(Option<[f32; 3]>);
#[derive(Resource, Default)]
pub struct Events {
    pub outcome: Option<lightning::Outcome>,
    pub prepared: bool,
    pub error: Option<String>,
}
#[derive(Resource, Default, Clone, Copy)]
pub enum Operation {
    Synchronize,
    #[default]
    Sample,
    Finish,
}
#[derive(ScheduleLabel, Clone, Debug, PartialEq, Eq, Hash)]
pub struct StormStep;
pub fn can_sample(weather: &crate::weather::State, frame: &Frame) -> bool {
    weather.precipitation == 1. && crate::spread::periodic(frame.game_time, frame.dt, 1.)
}
pub fn configure(app: &mut App) {
    app.init_resource::<Storm>()
        .init_resource::<Chosen>()
        .init_resource::<Events>()
        .init_resource::<Operation>()
        .init_schedule(StormStep)
        .add_systems(StormStep, (select, prepare, strike).chain());
}
fn select(
    terrain: Res<Terrain>,
    mut climate: ResMut<timeflow::WorldTime>,
    frame: Res<Frame>,
    operation: Res<Operation>,
    mut storm: ResMut<Storm>,
    mut chosen: ResMut<Chosen>,
    mut events: ResMut<Events>,
) {
    *events = Events::default();
    chosen.0 = None;
    if !frame.game_time.is_finite()
        || !frame.dt.is_finite()
        || frame.dt < 0.
        || !storm.0.valid()
        || storm.0.next == u64::MAX
        || !storm.0.last.is_finite()
    {
        events.error = Some("Storms require valid state and finite nonnegative clocks".into());
        return;
    }
    match *operation {
        Operation::Synchronize => storm.0.synchronize_view(),
        Operation::Finish => storm.0.finish_frame(frame.game_time, frame.dt),
        Operation::Sample => {
            let weather = &mut climate.weather;
            if !can_sample(weather, &frame) {
                return;
            }
            let mut chunks: Vec<_> = terrain
                .chunks
                .keys()
                .map(|k| (k.to_array(), true))
                .collect();
            chunks.sort_by_key(|(key, _)| *key);
            chosen.0 = lightning::select(
                &mut weather.random,
                weather.precipitation,
                weather.lightning,
                frame.game_time,
                frame.dt,
                &chunks,
                |x, z| {
                    let key = IVec2::new(x >> 4, z >> 4);
                    if terrain.chunks.contains_key(&key) {
                        terrain
                            .column(key, x & 15, z & 15)
                            .iter()
                            .rposition(|v| v & 1023 != 0)
                            .unwrap_or(0) as i32
                    } else {
                        0
                    }
                },
            );
        }
    }
}
fn prepare(
    chosen: Res<Chosen>,
    catalog: Res<Catalog>,
    mut spatial: ResMut<SpatialIndex>,
    mut bodies: Query<PreparingBody, With<Simulated>>,
    mut commands: Commands,
    mut events: ResMut<Events>,
) {
    if chosen.0.is_none() || events.error.is_some() {
        return;
    }
    prepare_bodies(&catalog, &mut spatial.0, &mut bodies, &mut commands);
    events.prepared = true;
}
#[derive(bevy::ecs::system::SystemParam)]
struct Environment<'w> {
    terrain: Res<'w, Terrain>,
    spatial: Res<'w, SpatialIndex>,
    chosen: Res<'w, Chosen>,
    frame: Res<'w, Frame>,
    rules: Res<'w, Rules>,
    profiles: Res<'w, on_fire::Profiles>,
    storm: ResMut<'w, Storm>,
    saved: ResMut<'w, ignition::Saved>,
    events: ResMut<'w, Events>,
}
fn strike(
    environment: Environment,
    owners: Query<(Entity, &Identity, &PhysicalBody), With<Simulated>>,
    listeners: Query<&PlayerProjection, With<Simulated>>,
    mut fires: Query<&mut ignition::BodyFire>,
    mut values: Query<&mut CharacterValues>,
    mut commands: Commands,
) {
    let Environment {
        terrain,
        spatial,
        chosen,
        frame,
        rules,
        profiles,
        mut storm,
        mut saved,
        mut events,
    } = environment;
    let Some(target) = chosen.0 else {
        return;
    };
    if events.error.is_some() {
        return;
    }
    let by_id: BTreeMap<_, _> = owners
        .iter()
        .map(|(entity, identity, body)| {
            let template = match identity.id {
                BodyId::Player(_) => "Player",
                BodyId::Creature(_) => &identity.name,
            };
            (
                identity.id,
                (entity, body.body.position, profiles.supports(template)),
            )
        })
        .collect();
    let bodies: Vec<_> = spatial
        .0
        .nearby(Vec3::from_array(target))
        .into_iter()
        .filter_map(|id| {
            let (_, position, fire) = by_id.get(&id)?;
            Some(lightning::Body {
                id: ignition::encoded(id),
                position: *position,
                fire: *fire,
                player: matches!(id, BodyId::Player(_)),
            })
        })
        .collect();
    let cell = Vec3::from_array(target).floor().as_ivec3();
    let mut leaves = false;
    for x in -1..=1 {
        for y in -1..=1 {
            for z in -1..=1 {
                leaves |=
                    crate::block_properties::is_leaf(terrain.value(cell + IVec3::new(x, y, z)));
            }
        }
    }
    let distance = lightning::listener_distance(target, listeners.iter().map(|p| p.0.position));
    let Some(outcome) = storm.0.make(lightning::Context {
        time: frame.game_time,
        target,
        manual: false,
        listener_distance: distance,
        bodies: &bodies,
        leaves,
        value: terrain.value(cell),
    }) else {
        return;
    };
    for &(key, duration) in &outcome.burns {
        let id = if key & 1 == 0 {
            BodyId::Player(key >> 1)
        } else {
            BodyId::Creature(key >> 1)
        };
        let Some((entity, _, _)) = by_id.get(&id) else {
            continue;
        };
        if let Ok(mut fire) = fires.get_mut(*entity) {
            fire.0.set(None, duration);
        } else {
            let mut state = ignition::take_saved_state(&mut saved, rules.seed, id);
            state.set(None, duration);
            commands.entity(*entity).insert(ignition::BodyFire(state));
        }
    }
    for &key in &outcome.stats {
        let Some((entity, _, _)) = by_id.get(&BodyId::Player(key >> 1)) else {
            continue;
        };
        if let Ok(mut values) = values.get_mut(*entity) {
            values.lightning_strikes = values.lightning_strikes.saturating_add(1);
        }
    }
    events.outcome = Some(outcome);
}
#[cfg(test)]
pub struct Context {
    pub rules: Rules,
    pub frame: Frame,
}
#[cfg(test)]
pub struct Batch {
    pub operation: Operation,
    pub players: players::Input,
    pub creatures: residents::CreatureInput,
}
#[cfg(test)]
pub struct Output {
    #[cfg(test)]
    pub saved: ignition::Saved,
    pub events: Events,
    #[cfg(test)]
    pub players: BTreeMap<PlayerId, crate::authority::Actor>,
    #[cfg(test)]
    pub creatures: Vec<crate::authority::Creature>,
}
impl AuthorityWorld {
    pub fn storm(&self) -> &lightning::State {
        &self.world.resource::<Storm>().0
    }
    pub fn storm_mut(&mut self) -> bevy::ecs::change_detection::Mut<'_, lightning::State> {
        self.world
            .resource_mut::<Storm>()
            .map_unchanged(|storm| &mut storm.0)
    }
    #[cfg(test)]
    pub(crate) fn run_resident_storm(
        &mut self,
        rules: Rules,
        operation: Operation,
    ) -> Result<(), String> {
        self.world.insert_resource(self.phase_frame());
        self.world.insert_resource(rules);
        update_storm(&mut self.world, operation)
    }
    #[cfg(test)]
    pub fn storms(&mut self, context: Context, batch: Batch) -> Result<Output, String> {
        let cohort = self.enter_players(batch.players)?;
        let (cohort, residents) =
            self.enter_creatures_with_players(cohort, batch.creatures, true)?;
        self.world.insert_resource(context.frame);
        self.world.insert_resource(context.rules);
        let events = run_storm_step(&mut self.world, batch.operation);
        let saved = self.saved_body_fire();
        let players = self.finish_players(cohort, !events.prepared)?;
        let creatures = self.finish_creatures(residents, !events.prepared, false)?;
        Ok(Output {
            saved,
            events,
            players,
            creatures,
        })
    }
}
fn run_storm_step(world: &mut World, operation: Operation) -> Events {
    world.insert_resource(operation);
    world.run_schedule(StormStep);
    std::mem::take(&mut *world.resource_mut::<Events>())
}

pub(super) fn update_storm(world: &mut World, operation: Operation) -> Result<(), String> {
    residents::set_creature_order(world, true)?;
    let events = run_storm_step(world, operation);
    if let Some(error) = events.error {
        return Err(error);
    }
    let Some(outcome) = events.outcome else {
        return Ok(());
    };
    let cell = Vec3::from_array(outcome.view.position).floor().as_ivec3();
    let rules = world.resource::<Rules>();
    let (seed, survival) = (rules.seed, rules.survival);
    let admission = outcome.pressure.map_or(Ok(()), |pressure| {
        exploding::admit_request(
            world,
            crate::explosions::Request {
                cell: (cell + IVec3::Y).to_array(),
                pressure,
                incendiary: false,
                silent: true,
            },
            Some(survival),
        )
    });
    let debris = if outcome.debris {
        let point = cell.as_vec3() + Vec3::new(0.5, 1.5, 0.5);
        let request = effects::Debris {
            value: world.resource::<Terrain>().value(cell),
            position: point,
            strength: 2.5,
            distance_origin: point,
            radius: 160.,
        };
        world
            .run_system_cached_with(effects::debris, (request, seed))
            .map(|_| ())
            .map_err(|error| format!("Debris publication failed: {error}"))
    } else {
        Ok(())
    };
    effects::broadcast(
        world,
        crate::protocol::ServerMessage::Lightning(outcome.view),
    );
    world.resource_mut::<SaveRequest>().record(true);
    admission.and(debris)
}

#[cfg(test)]
#[path = "storms_tests.rs"]
mod tests;
