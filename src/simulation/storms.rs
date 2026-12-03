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
pub struct Context<'a> {
    pub terrain: &'a mut Terrain,
    pub catalog: &'a mut Catalog,
    pub spatial: &'a mut crate::body_space::BodySpace,
    pub weather: &'a mut crate::weather::State,
    pub rules: Rules,
    pub frame: Frame,
}
pub struct Batch {
    pub operation: Operation,
    pub storm: lightning::State,
    pub saved: ignition::Saved,
    pub players: BTreeMap<PlayerId, crate::authority::Actor>,
    pub creatures: Vec<crate::authority::Creature>,
}
pub struct Output {
    pub storm: lightning::State,
    pub saved: ignition::Saved,
    pub events: Events,
    pub players: BTreeMap<PlayerId, crate::authority::Actor>,
    pub creatures: Vec<crate::authority::Creature>,
}
impl AuthorityWorld {
    pub fn storms(&mut self, context: Context<'_>, batch: Batch) -> Result<Output, String> {
        let mut players = Vec::new();
        let mut creatures = Vec::new();
        for actor in batch.players.into_values() {
            players.push((actor.view.id, actor.body.is_none()));
            spawn_player(&mut self.world, actor, true)?;
        }
        for (order, creature) in batch.creatures.into_iter().enumerate() {
            creatures.push((creature.view.id, creature.body.is_none()));
            let entity = spawn_creature(&mut self.world, creature)?;
            self.world
                .entity_mut(entity)
                .insert(CreatureOrder(order as u64));
        }
        self.world.insert_resource(batch.operation);
        self.world.insert_resource(Storm(batch.storm));
        self.world.insert_resource(batch.saved);
        self.world.insert_resource(context.frame);
        self.world.insert_resource(context.rules);
        std::mem::swap(context.terrain, &mut self.world.resource_mut::<Terrain>());
        std::mem::swap(context.catalog, &mut self.world.resource_mut::<Catalog>());
        std::mem::swap(
            context.spatial,
            &mut self.world.resource_mut::<SpatialIndex>().0,
        );
        std::mem::swap(
            context.weather,
            &mut self.world.resource_mut::<timeflow::WorldTime>().weather,
        );
        self.world.run_schedule(StormStep);
        std::mem::swap(context.terrain, &mut self.world.resource_mut::<Terrain>());
        std::mem::swap(context.catalog, &mut self.world.resource_mut::<Catalog>());
        std::mem::swap(
            context.spatial,
            &mut self.world.resource_mut::<SpatialIndex>().0,
        );
        std::mem::swap(
            context.weather,
            &mut self.world.resource_mut::<timeflow::WorldTime>().weather,
        );
        let initialized = self.world.resource::<Events>().prepared;
        let mut output_players = BTreeMap::new();
        let mut output_creatures = Vec::new();
        for (id, cold) in players {
            let entity = self.world.resource::<Identities>().players[&id];
            self.export_body_fire(entity, BodyId::Player(id))?;
            let (mut actor, _) = take_player(&mut self.world, id)?;
            if cold && !initialized {
                actor.body = None;
            }
            output_players.insert(id, actor);
        }
        for (id, cold) in creatures {
            let entity = self.world.resource::<Identities>().creatures[&id];
            self.export_body_fire(entity, BodyId::Creature(id))?;
            let (mut creature, _) = take_creature(&mut self.world, id)?;
            if cold && !initialized {
                creature.body = None;
            }
            output_creatures.push(creature);
        }
        Ok(Output {
            storm: std::mem::replace(
                &mut self.world.resource_mut::<Storm>().0,
                lightning::State::new(0),
            ),
            saved: std::mem::take(&mut *self.world.resource_mut::<ignition::Saved>()),
            events: std::mem::take(&mut *self.world.resource_mut::<Events>()),
            players: output_players,
            creatures: output_creatures,
        })
    }
}
#[cfg(test)]
#[path = "storms_tests.rs"]
mod tests;
