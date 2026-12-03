//! Body fire is owned by the character entity; old save maps are import/export boundaries.
use super::{entities::*, *};
use crate::{
    noise::Random,
    on_fire::{self, Profiles, State, World as FireWorld},
};

#[derive(Component)]
pub struct BodyFire(pub State);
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
#[derive(Resource)]
pub struct Saved {
    pub states: BTreeMap<u64, State>,
    pub players: BTreeMap<u64, f32>,
    pub creatures: BTreeMap<u64, f32>,
    pub matches: Random,
}
impl Default for Saved {
    fn default() -> Self {
        Self {
            states: BTreeMap::new(),
            players: BTreeMap::new(),
            creatures: BTreeMap::new(),
            matches: Random::new(0),
        }
    }
}
#[derive(Resource, Default)]
pub struct Requests(pub Vec<Operation>);
#[derive(Resource, Default)]
pub struct Events {
    pub effects: Vec<crate::blast::Effect>,
    pub pitch: Option<f32>,
    pub changed: bool,
    pub error: Option<String>,
}
pub struct Context<'a> {
    pub terrain: &'a mut Terrain,
    pub catalog: &'a mut Catalog,
    pub spatial: &'a mut crate::body_space::BodySpace,
    pub frame: Frame,
    pub rules: Rules,
}
pub struct Batch {
    pub saved: Saved,
    pub operation: Operation,
    pub players: BTreeMap<PlayerId, crate::authority::Actor>,
    pub creatures: Vec<crate::authority::Creature>,
}
pub struct Output {
    pub saved: Saved,
    pub events: Events,
    pub players: BTreeMap<PlayerId, crate::authority::Actor>,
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
        .add_systems(
            IgnitionStep,
            (validate, ensure, prepare, process, publish).chain(),
        )
        .add_systems(
            AuthorityStep,
            (queue_tick, validate, ensure, prepare, process, publish)
                .chain()
                .in_set(Phase::Ignition),
        );
}
fn queue_tick(frame: Res<Frame>, mut clock: ResMut<AudioClock>, mut requests: ResMut<Requests>) {
    *clock = AudioClock {
        time: frame.tick as f64 / crate::protocol::HZ,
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
fn ensure(
    profiles: Res<Profiles>,
    rules: Res<Rules>,
    events: Res<Events>,
    mut saved: ResMut<Saved>,
    bodies: Query<(Entity, &Identity, Option<&BodyFire>), With<Simulated>>,
    mut commands: Commands,
) {
    if events.error.is_some() {
        return;
    }
    for (entity, identity, existing) in &bodies {
        let template = match identity.id {
            BodyId::Player(_) => "Player",
            BodyId::Creature(_) => &identity.name,
        };
        if !profiles.supports(template) || existing.is_some() {
            continue;
        }
        let key = encoded(identity.id);
        let old = match identity.id {
            BodyId::Player(id) => saved.players.remove(&id),
            BodyId::Creature(id) => saved.creatures.remove(&id),
        }
        .unwrap_or(0.);
        let state = saved.states.remove(&key).unwrap_or_else(|| {
            State::load_duration(rules.seed ^ 0x4f4e46 ^ key as u32 ^ (key >> 32) as u32, old)
        });
        commands.entity(entity).insert(BodyFire(state));
    }
}
fn prepare(
    requests: Res<Requests>,
    events: Res<Events>,
    catalog: Res<Catalog>,
    mut bodies: Query<
        (Entity, &Identity, &mut PhysicalBody, Option<&CreatureOrder>),
        With<Simulated>,
    >,
    mut spatial: ResMut<SpatialIndex>,
    mut commands: Commands,
) {
    if events.error.is_some() || !requests.0.iter().any(|op| matches!(op, Operation::Update)) {
        return;
    }
    let mut ordered: Vec<_> = bodies
        .iter()
        .map(|(entity, identity, _, order)| (body_order(identity.id, order), entity))
        .collect();
    ordered.sort_by_key(|(key, _)| *key);
    for (_, entity) in ordered {
        let Ok((_, identity, mut body, _)) = bodies.get_mut(entity) else {
            continue;
        };
        let template = match identity.id {
            BodyId::Player(_) => "Player",
            BodyId::Creature(_) => &identity.name,
        };
        body.body.profile = catalog.bodies.get(template).copied().unwrap_or_default();
        spatial
            .0
            .update(identity.id, Vec3::from_array(body.body.position));
        commands.entity(entity).remove::<BodyPending>();
    }
}
struct Environment<'a> {
    terrain: &'a Terrain,
    listeners: &'a [Vec3],
    effects: &'a mut Vec<crate::blast::Effect>,
}
impl FireWorld for Environment<'_> {
    fn value(&self, p: IVec3) -> u32 {
        self.terrain.value(p)
    }
    fn listener(&self, p: Vec3) -> f32 {
        self.listeners
            .iter()
            .map(|eye| crate::explosions::length(*eye - p))
            .fold(f32::MAX.sqrt(), f32::min)
    }
    fn sizzle(&mut self, p: Vec3) {
        self.effects.push(crate::blast::Effect::Sound {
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
);
fn body_order(id: BodyId, order: Option<&CreatureOrder>) -> (u8, u64) {
    match id {
        BodyId::Player(id) => (0, id),
        BodyId::Creature(id) => (1, order.map_or(id, |o| o.0)),
    }
}
#[derive(bevy::ecs::system::SystemParam)]
struct Resources<'w> {
    terrain: Res<'w, Terrain>,
    frame: Res<'w, Frame>,
    clock: Res<'w, AudioClock>,
    requests: ResMut<'w, Requests>,
    saved: ResMut<'w, Saved>,
    events: ResMut<'w, Events>,
}
fn process(
    resources: Resources,
    mut bodies: Query<Data, With<Simulated>>,
    listeners: Query<&PlayerProjection, With<Simulated>>,
) {
    let Resources {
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
                    .map(|(entity, identity, _, _, order)| {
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
                    let Ok((_, _, body, mut fire, _)) = bodies.get_mut(entity) else {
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
                            water: body.immersion_fluid.is_some_and(crate::fluids::is_water),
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
                if let Some((_, _, _, mut fire, _)) = bodies
                    .iter_mut()
                    .find(|(_, identity, ..)| identity.id == target)
                {
                    fire.0.set(attacker, duration);
                    events.changed = true;
                }
            }
            Operation::Match { target, attacker } => {
                if let Some((_, _, _, mut fire, _)) = bodies
                    .iter_mut()
                    .find(|(_, identity, ..)| identity.id == target)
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
fn publish(
    events: Res<Events>,
    bodies: Query<(&Identity, &BodyFire), With<Simulated>>,
    mut burning: ResMut<life::Burning>,
    mut loot: ResMut<life::LootBurning>,
) {
    if events.error.is_some() {
        return;
    }
    burning.0.clear();
    loot.0.clear();
    for (identity, fire) in &bodies {
        if fire.0.duration > 0. || fire.0.touches {
            burning.0.insert(identity.id);
        }
        if fire.0.duration > 0. {
            loot.0.insert(identity.id);
        }
    }
}
impl AuthorityWorld {
    pub fn ignition(&mut self, context: Context<'_>, batch: Batch) -> Result<Output, String> {
        let update = matches!(batch.operation, Operation::Update);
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
        self.world.insert_resource(AudioClock {
            time: context.frame.tick as f64 / crate::protocol::HZ,
            dt: DT,
        });
        self.world.insert_resource(context.frame);
        self.world.insert_resource(context.rules);
        self.world.insert_resource(batch.saved);
        self.world.resource_mut::<Requests>().0 = vec![batch.operation];
        std::mem::swap(context.terrain, &mut self.world.resource_mut::<Terrain>());
        std::mem::swap(context.catalog, &mut self.world.resource_mut::<Catalog>());
        std::mem::swap(
            context.spatial,
            &mut self.world.resource_mut::<SpatialIndex>().0,
        );
        self.world.run_schedule(IgnitionStep);
        let update = update && self.world.resource::<Events>().error.is_none();
        std::mem::swap(context.terrain, &mut self.world.resource_mut::<Terrain>());
        std::mem::swap(context.catalog, &mut self.world.resource_mut::<Catalog>());
        std::mem::swap(
            context.spatial,
            &mut self.world.resource_mut::<SpatialIndex>().0,
        );
        let mut output_players = BTreeMap::new();
        let mut output_creatures = Vec::new();
        for (id, cold) in players {
            let entity = self.world.resource::<Identities>().players[&id];
            self.export_body_fire(entity, BodyId::Player(id))?;
            let (mut actor, _) = take_player(&mut self.world, id)?;
            if cold && !update {
                actor.body = None;
            }
            output_players.insert(id, actor);
        }
        for (id, cold) in creatures {
            let entity = self.world.resource::<Identities>().creatures[&id];
            self.export_body_fire(entity, BodyId::Creature(id))?;
            let (mut creature, _) = take_creature(&mut self.world, id)?;
            if cold && !update {
                creature.body = None;
            }
            output_creatures.push(creature);
        }
        Ok(Output {
            saved: std::mem::take(&mut *self.world.resource_mut::<Saved>()),
            events: std::mem::take(&mut *self.world.resource_mut::<Events>()),
            players: output_players,
            creatures: output_creatures,
        })
    }
    fn export_body_fire(&mut self, entity: Entity, id: BodyId) -> Result<(), String> {
        let fire = self
            .world
            .get_entity_mut(entity)
            .map_err(|_| "Body fire entity is missing")?
            .take::<BodyFire>();
        if let Some(fire) = fire {
            self.world
                .resource_mut::<Saved>()
                .states
                .insert(encoded(id), fire.0);
        }
        Ok(())
    }
    pub fn on_fire_profiles(&self) -> &Profiles {
        self.world.resource::<Profiles>()
    }
}
#[cfg(test)]
#[path = "ignition_tests.rs"]
mod tests;
