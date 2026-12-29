//! Body fire is owned by the character entity.
use super::{entities::*, *};
use sc_core::noise::Random;
use sc_world::on_fire::{self, State, World as FireWorld};

#[derive(Component)]
pub struct BodyFire(pub State);
impl BodyFire {
    pub fn burning(&self) -> bool {
        self.0.duration > 0. || self.0.touches
    }
}
#[derive(ScheduleLabel, Clone, Debug, PartialEq, Eq, Hash)]
pub struct IgnitionStep;
#[derive(Resource)]
pub struct AudioClock {
    pub time: f64,
    pub dt: f32,
}
impl Default for AudioClock {
    fn default() -> Self {
        Self { time: 0., dt: DT }
    }
}
pub enum Operation {
    Update,
    Set {
        target: BodyId,
        attacker: Option<u64>,
        duration: f32,
    },
    Match {
        target: BodyId,
        attacker: u64,
    },
}
/// Saved states awaiting their first body-fire update and the match random stream.
/// A consumed record moves into BodyFire once; runtime components are never exported here.
#[derive(Resource)]
pub struct Saved {
    pub states: BTreeMap<u64, State>,
    pub matches: Random,
}
impl Default for Saved {
    fn default() -> Self {
        Self {
            states: BTreeMap::new(),
            matches: Random::new(0),
        }
    }
}
#[derive(Resource, Default)]
pub struct Requests(pub Vec<Operation>);
#[derive(Resource, Default)]
pub struct Events {
    pub effects: Vec<sc_world::blast::Effect>,
    pub pitch: Option<f32>,
    pub changed: bool,
    pub error: Option<String>,
}
pub struct Context {
    pub frame: Frame,
    pub rules: Rules,
}
pub struct Batch {
    pub operation: Operation,
    pub players: players::Input,
    pub creatures: residents::CreatureInput,
}
pub struct Output {
    pub saved: Saved,
    pub events: Events,
    pub creatures: Vec<crate::authority::Creature>,
}
pub fn encoded(id: BodyId) -> u64 {
    match id {
        BodyId::Player(id) => id << 1,
        BodyId::Creature(id) => (id << 1) | 1,
    }
}
pub fn configure(app: &mut App) {
    app.init_resource::<Saved>()
        .init_resource::<Requests>()
        .init_resource::<Events>()
        .init_resource::<AudioClock>()
        .init_schedule(IgnitionStep)
        .add_systems(IgnitionStep, (validate, ensure, prepare, process).chain());
    #[cfg(test)]
    app.add_systems(
        AuthorityStep,
        (queue_tick, validate, ensure, prepare, process)
            .chain()
            .in_set(FixturePhase::Ignition),
    );
}
#[cfg(test)]
fn queue_tick(frame: Res<Frame>, mut clock: ResMut<AudioClock>, mut requests: ResMut<Requests>) {
    *clock = AudioClock {
        time: frame.tick as f64 / sc_world::protocol::HZ,
        dt: DT,
    };
    if !requests.0.iter().any(|op| matches!(op, Operation::Update)) {
        requests.0.push(Operation::Update);
    }
}
fn validate(
    frame: Res<Frame>,
    clock: Res<AudioClock>,
    requests: Res<Requests>,
    mut events: ResMut<Events>,
) {
    *events = Events::default();
    if !frame.age.is_finite() || !frame.dt.is_finite() || frame.dt < 0.
        || !clock.time.is_finite() || !clock.dt.is_finite() || clock.dt<0.
        || requests.0.iter().any(|op| matches!(op, Operation::Set { duration, .. } if !duration.is_finite() || *duration < 0.)) {
        events.error = Some("Body fire requires finite clocks and nonnegative delta/duration".into());
    }
}
type EnsureRow = (
    Entity,
    &'static Identity,
    Option<&'static CreatureIdentity>,
    Option<&'static BodyFire>,
    Has<Simulated>,
);
fn ensure(
    (requests, identities): (Res<Requests>, Res<Identities>),
    catalog: Res<Catalog>,
    rules: Res<Rules>,
    events: Res<Events>,
    mut saved: ResMut<Saved>,
    bodies: Query<EnsureRow>,
    mut commands: Commands,
) {
    if events.error.is_some() {
        return;
    }
    for (entity, identity, creature, existing, simulated) in &bodies {
        if !requests.0.iter().any(|request| match request {
            Operation::Update => simulated,
            Operation::Set { target, .. } | Operation::Match { target, .. } => {
                *target == identity.id
                    && (simulated || matches!(target, BodyId::Player(_)))
                    && fire_target(&identities, *target) == Some(entity)
            }
        }) {
            continue;
        }
        let template = match identity.id {
            BodyId::Player(_) => "Player",
            BodyId::Creature(_) => creature.map_or(identity.name.as_str(), |c| c.model.as_str()),
        };
        if !catalog.creatures.supports_ignition(template) || existing.is_some() {
            continue;
        }
        let state = take_saved_state(&mut saved, rules.seed, identity.id);
        commands.entity(entity).insert(BodyFire(state));
    }
}
fn prepare(
    requests: Res<Requests>,
    events: Res<Events>,
    catalog: Res<Catalog>,
    mut bodies: Query<PreparingBody, With<Simulated>>,
    mut spatial: ResMut<SpatialIndex>,
    mut commands: Commands,
) {
    if events.error.is_some() || !requests.0.iter().any(|op| matches!(op, Operation::Update)) {
        return;
    }
    prepare_bodies(&catalog, &mut spatial.0, &mut bodies, &mut commands);
}
struct Environment<'a> {
    terrain: &'a Terrain,
    listeners: &'a [Vec3],
    effects: &'a mut Vec<sc_world::blast::Effect>,
}
impl FireWorld for Environment<'_> {
    fn value(&self, p: IVec3) -> u32 {
        self.terrain.value(p)
    }
    fn listener(&self, p: Vec3) -> f32 {
        self.listeners
            .iter()
            .map(|eye| sc_world::explosions::length(*eye - p))
            .fold(f32::MAX.sqrt(), f32::min)
    }
    fn sizzle(&mut self, p: Vec3) {
        self.effects.push(sc_world::blast::Effect::Sound {
            directory: "Audio/SizzleLong".into(),
            pitch: 0.,
            position: p.to_array(),
            minimum: 4.,
        });
    }
}
type Data = (
    Entity,
    &'static Identity,
    &'static PhysicalBody,
    &'static mut BodyFire,
    Option<&'static CreatureOrder>,
    Has<Simulated>,
);
#[derive(bevy::ecs::system::SystemParam)]
struct Resources<'w> {
    identities: Res<'w, Identities>,
    terrain: Res<'w, Terrain>,
    frame: Res<'w, Frame>,
    clock: Res<'w, AudioClock>,
    requests: ResMut<'w, Requests>,
    saved: ResMut<'w, Saved>,
    events: ResMut<'w, Events>,
}
fn process(
    resources: Resources,
    mut bodies: Query<Data>,
    listeners: Query<&PlayerProjection, With<Simulated>>,
) {
    let Resources {
        identities,
        terrain,
        frame,
        clock,
        mut requests,
        mut saved,
        mut events,
    } = resources;
    if events.error.is_some() {
        return;
    }
    let listeners: Vec<_> = listeners
        .iter()
        .map(|p| Vec3::from_array(p.0.position))
        .collect();
    for operation in std::mem::take(&mut requests.0) {
        match operation {
            Operation::Update => {
                let mut ordered: Vec<_> = bodies
                    .iter()
                    .filter(|(_, _, _, _, _, simulated)| *simulated)
                    .map(|(entity, identity, _, _, order, _)| {
                        let key = body_order(identity.id, order);
                        (key, entity)
                    })
                    .collect();
                ordered.sort_by_key(|(key, _)| *key);
                let mut world = Environment {
                    terrain: &terrain,
                    listeners: &listeners,
                    effects: &mut events.effects,
                };
                for (_, entity) in ordered {
                    let Ok((_, _, body, mut fire, _, _)) = bodies.get_mut(entity) else {
                        continue;
                    };
                    let body = &body.body;
                    let (min, max) = body.bounds();
                    fire.0.update_clocks(
                        &mut world,
                        on_fire::Body {
                            min,
                            max,
                            feet: Vec3::from_array(body.position),
                            immersion: body.immersion_factor,
                            water: body.immersion_fluid.is_some_and(sc_world::fluids::is_water),
                            magma: body.immersion_fluid == Some(92),
                            added: true,
                        },
                        frame.age,
                        clock.time,
                        frame.dt,
                        clock.dt,
                    );
                }
            }
            Operation::Set {
                target,
                attacker,
                duration,
            } => {
                if let Some(entity) = fire_target(&identities, target)
                    && let Ok((_, _, _, mut fire, _, simulated)) = bodies.get_mut(entity)
                    && (simulated || matches!(target, BodyId::Player(_)))
                {
                    fire.0.set(attacker, duration);
                    events.changed = true;
                }
            }
            Operation::Match { target, attacker } => {
                if let Some(entity) = fire_target(&identities, target)
                    && let Ok((_, _, _, mut fire, _, simulated)) = bodies.get_mut(entity)
                    && (simulated || matches!(target, BodyId::Player(_)))
                {
                    events.pitch = Some(on_fire::use_match(
                        &mut saved.matches,
                        &mut fire.0,
                        Some(attacker << 1),
                        false,
                    ));
                    events.changed = true;
                }
            }
        }
    }
}
fn fire_target(identities: &Identities, target: BodyId) -> Option<Entity> {
    match target {
        BodyId::Player(id) => identities.players.get(&id),
        BodyId::Creature(id) => identities.creatures.get(&id),
    }
    .copied()
}

impl AuthorityWorld {
    pub fn run_body_fire_action(
        &mut self,
        operation: Operation,
    ) -> Result<Option<f32>, String> {
        self.world.insert_resource(self.phase_frame());
        self.world.insert_resource(self.active_rules());
        run_action(&mut self.world, operation)
    }

    fn run_ignition(&mut self, context: Context, operation: Operation) -> Result<Events, String> {
        self.set_creature_order(true)?;
        Ok(self.run_ignition_schedule(context, operation))
    }

    pub fn ignition(&mut self, context: Context, batch: Batch) -> Result<Output, String> {
        let update = matches!(batch.operation, Operation::Update);
        let cohort = self.enter_players(batch.players)?;
        let (cohort, residents) =
            self.enter_creatures_with_players(cohort, batch.creatures, true)?;
        let events = self.run_ignition_schedule(context, batch.operation);
        let update = update && events.error.is_none();
        let saved = self.saved_body_fire();
        self.finish_players(cohort, !update)?;
        let creatures = self.finish_creatures(residents, !update, false)?;
        Ok(Output {
            saved,
            events,
            creatures,
        })
    }

    fn run_ignition_schedule(&mut self, context: Context, operation: Operation) -> Events {
        self.world.insert_resource(context.frame);
        self.world.insert_resource(context.rules);
        run_ignition_step(&mut self.world, operation)
    }
    /// Cold save projection. Live fire remains attached to its body entity.
    pub fn saved_body_fire(&self) -> Saved {
        let pending = self.world.resource::<Saved>();
        let mut saved = Saved {
            states: pending.states.clone(),
            matches: pending.matches.clone(),
        };
        let identities = self.world.resource::<Identities>();
        for (&id, &entity) in &identities.players {
            if let Some(fire) = self.world.get::<BodyFire>(entity) {
                saved
                    .states
                    .insert(encoded(BodyId::Player(id)), fire.0.clone());
            }
        }
        for (&id, &entity) in &identities.creatures {
            if let Some(fire) = self.world.get::<BodyFire>(entity) {
                saved
                    .states
                    .insert(encoded(BodyId::Creature(id)), fire.0.clone());
            }
        }
        saved
    }
    /// Loading/importing is the only boundary that replaces fire state.
    pub fn restore_body_fire(&mut self, saved: Saved) {
        let entities: Vec<_> = {
            let identities = self.world.resource::<Identities>();
            identities
                .players
                .values()
                .chain(identities.creatures.values())
                .copied()
                .collect()
        };
        for entity in entities {
            self.world.entity_mut(entity).remove::<BodyFire>();
        }
        self.world.insert_resource(saved);
    }
    pub fn body_fire(&self, id: BodyId) -> Option<&State> {
        body_fire(&self.world, id)
    }
    pub fn body_fire_duration(&self, id: BodyId) -> f32 {
        body_fire_duration(&self.world, id)
    }
    pub fn clear_body_fire(&mut self, id: BodyId) {
        let identities = self.world.resource::<Identities>();
        let entity = match id {
            BodyId::Player(id) => identities.players.get(&id),
            BodyId::Creature(id) => identities.creatures.get(&id),
        }
        .copied();
        if let Some(entity) = entity {
            self.world.entity_mut(entity).remove::<BodyFire>();
        }
        let mut pending = self.world.resource_mut::<Saved>();
        pending.states.remove(&encoded(id));
    }
    pub fn has_body_fire(&self) -> bool {
        has_work(&self.world)
    }
    pub fn body_fire_supported(&self, target: BodyId) -> bool {
        supports(&self.world, target)
    }
}

fn body_fire(world: &World, id: BodyId) -> Option<&State> {
    fire_target(world.resource::<Identities>(), id)
        .and_then(|entity| world.get::<BodyFire>(entity))
        .map(|fire| &fire.0)
        .or_else(|| world.resource::<Saved>().states.get(&encoded(id)))
}

pub(super) fn body_fire_duration(world: &World, id: BodyId) -> f32 {
    body_fire(world, id).map_or(0., |state| state.duration)
}

pub(super) fn has_work(world: &World) -> bool {
    let pending = world.resource::<Saved>();
    let active = |state: &State| state.duration > 0. || state.touches || state.particles;
    let identities = world.resource::<Identities>();
    pending.states.values().any(active)
        || identities
            .players
            .values()
            .chain(identities.creatures.values())
            .any(|&entity| {
                world
                    .get::<BodyFire>(entity)
                    .is_some_and(|fire| active(&fire.0))
            })
}
pub(super) fn take_saved_state(saved: &mut Saved, seed: u32, id: BodyId) -> State {
    let key = encoded(id);
    saved
        .states
        .remove(&key)
        .unwrap_or_else(|| State::new(seed ^ 0x4f4e46 ^ key as u32 ^ (key >> 32) as u32))
}

fn run_ignition_step(world: &mut World, operation: Operation) -> Events {
    let tick = world.resource::<Frame>().tick;
    world.insert_resource(AudioClock {
        time: tick as f64 / sc_world::protocol::HZ,
        dt: DT,
    });
    world.resource_mut::<Requests>().0 = vec![operation];
    world.run_schedule(IgnitionStep);
    std::mem::take(&mut *world.resource_mut::<Events>())
}

pub(super) fn update_body_fire(world: &mut World) -> Result<(), String> {
    run_action(world, Operation::Update).map(|_| ())
}

pub(super) fn supports(world: &World, target: BodyId) -> bool {
    let defs = &world.resource::<Catalog>().creatures;
    match target {
        BodyId::Player(_) => defs.supports_ignition("Player"),
        BodyId::Creature(id) => world
            .resource::<Identities>()
            .creatures
            .get(&id)
            .and_then(|&entity| world.get::<CreatureIdentity>(entity))
            .is_some_and(|creature| defs.supports_ignition(&creature.model)),
    }
}

pub(super) fn take_match_pitch(world: &mut World) -> f32 {
    -0.1 + 0.2 * world.resource_mut::<Saved>().matches.unit()
}

pub(super) fn run_action(world: &mut World, operation: Operation) -> Result<Option<f32>, String> {
    residents::set_creature_order(world, true)?;
    let events = run_ignition_step(world, operation);
    if let Some(error) = events.error {
        return Err(error);
    }
    for effect in events.effects {
        effects::publish_blast(world, effect)?;
    }
    world
        .resource_mut::<SaveRequest>()
        .record(events.pitch.is_some());
    Ok(events.pitch)
}
#[cfg(test)]
#[path = "ignition_tests.rs"]
mod tests;
