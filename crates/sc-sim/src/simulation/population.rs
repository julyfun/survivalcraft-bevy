//! Natural population clocks are resources; births and fades operate on real entities.
use super::{entities::*, *};
use sc_world::{
    natural_groups,
    natural_population as original,
    natural_spawn as rules,
};
use sc_core::noise::Random;

#[derive(Resource, Default)]
pub struct Population(pub Option<original::State>);
#[derive(Resource, Default)]
pub struct Allocation {
    pub next: Option<u64>,
}
#[derive(Resource, Default)]
pub struct LogicalLight(pub sc_world::lighting::State);
#[derive(Resource)]
pub struct Policy {
    pub enabled: bool,
    pub season: u8,
    pub sky: u8,
    pub intensity: f32,
    pub living: bool,
}
impl Default for Policy {
    fn default() -> Self {
        Self {
            enabled: false,
            season: 0,
            sky: 15,
            intensity: 1.,
            living: true,
        }
    }
}
#[derive(Resource, Default)]
pub struct Events {
    pub born: Vec<u64>,
    pub fading: Vec<u64>,
    pub save: bool,
    pub error: Option<String>,
}
#[derive(Component)]
struct DespawnAt(f64);
#[derive(ScheduleLabel, Clone, Debug, PartialEq, Eq, Hash)]
pub struct PopulationStep;
pub fn configure(app: &mut App) {
    app.init_resource::<Population>()
        .init_resource::<Allocation>()
        .init_resource::<LogicalLight>()
        .init_resource::<Policy>()
        .init_resource::<Events>()
        .init_schedule(PopulationStep)
        .add_systems(PopulationStep, (advance, retire).chain());
    #[cfg(test)]
    app.add_systems(
        AuthorityStep,
        (advance, retire).chain().in_set(FixturePhase::Population),
    );
}
struct Resident {
    entity: Entity,
    id: u64,
    template: String,
    position: [f32; 3],
    constant: bool,
    order: u64,
}
struct HabitatWorld<'a, 'w, 's> {
    terrain: &'a Terrain,
    light: &'a sc_world::lighting::State,
    catalog: &'a Catalog,
    frame: &'a Frame,
    rules: &'a Rules,
    policy: &'a Policy,
    allocation: &'a mut Allocation,
    identities: &'a mut Identities,
    registry: &'a mut residents::Registry,
    spatial: &'a mut sc_world::body_space::BodySpace,
    commands: &'a mut Commands<'w, 's>,
    events: &'a mut Events,
    residents: &'a Query<'w, 's, CreatureData, With<Simulated>>,
    born: Vec<Resident>,
    excluded: BTreeSet<u64>,
    cameras: Vec<[f32; 3]>,
    players: Vec<[f32; 3]>,
    order: u64,
}
impl rules::Terrain for HabitatWorld<'_, '_, '_> {
    fn ready(&self, key: [i32; 2]) -> bool {
        self.light.last_sky == Some(self.policy.sky)
            && self.light.ready(key)
            && !self
                .terrain
                .light_dirty
                .keys()
                .any(|p| (p.x - key[0]).abs() <= 1 && (p.y - key[1]).abs() <= 1)
    }
    fn cell(&self, p: [i32; 3]) -> u32 {
        self.terrain.value(IVec3::from_array(p))
    }
    fn light(&self, p: [i32; 3]) -> u8 {
        self.light.level(p)
    }
    fn sky_value(&self) -> u8 {
        self.policy.sky
    }
    fn habitat(&self, p: [i32; 3]) -> rules::Habitat {
        let key = IVec2::new(p[0] >> 4, p[2] >> 4);
        let index = ((p[0] & 15) + 16 * (p[2] & 15)) as usize;
        let (temperature, humidity) = self
            .terrain
            .chunks
            .get(&key)
            .map_or((0, 0), |c| c.climate[index]);
        let top = self
            .light
            .chunks
            .get(&key.to_array())
            .map_or(0, |c| i32::from(c.shafts[index].top));
        rules::Habitat {
            shore: self.terrain.shore_distance(p[0], p[2]),
            sky: self.policy.intensity,
            temperature: i32::from(temperature),
            humidity: i32::from(humidity),
            y: p[1],
            top,
            under: (self.cell([p[0], p[1] - 1, p[2]]) & 1023) as u16,
            light: self.light([p[0], p[1] + 1, p[2]]),
        }
    }
}
impl natural_groups::World for HabitatWorld<'_, '_, '_> {
    fn extra_spawns(&self) -> &[rules::ExtraSpawnEntry] {
        self.catalog.creatures.extra_spawns()
    }
    fn count_template(&self, name: &str) -> usize {
        self.residents
            .iter()
            .filter(|(_, _, kind, _, _, _, pending)| {
                pending.is_none() && kind.model == name
            })
            .count()
            + self.born.iter().filter(|r| r.template == name).count()
    }
    fn create(
        &mut self,
        template: &str,
        position: [f32; 3],
        constant: bool,
        random: &mut Random,
    ) -> bool {
        let Some(&profile) = self.catalog.creatures.bodies.get(template) else {
            return false;
        };
        // Source template validation precedes yaw, but exhaustion is checked after it.
        let yaw = random.unit() * std::f32::consts::TAU;
        let Some(id) = self
            .allocation
            .next
            .filter(|&id| id > 0 && id < u64::MAX / 2)
        else {
            return false;
        };
        if self.identities.creatures.contains_key(&id) {
            return false;
        }
        self.allocation.next = Some(id + 1);
        let mut bundle = CreatureBundle::born(CreatureBirth {
            defs: &self.catalog.creatures,
            id,
            template,
            position: Vec3::from_array(position),
            yaw,
            duration: 2.,
            seed: self.rules.seed,
            age: self.frame.age,
            profile,
        });
        bundle.creature.constant_spawn = constant;
        bundle.order.0 = self.order;
        self.order += 1;
        let entity = self.commands.spawn((bundle, Simulated)).id();
        self.identities.creatures.insert(id, entity);
        self.registry.0.push(id);
        self.spatial
            .update(BodyId::Creature(id), Vec3::from_array(position));
        self.born.push(Resident {
            entity,
            id,
            template: template.into(),
            position,
            constant,
            order: self.order - 1,
        });
        self.events.born.push(id);
        self.events.save = true;
        true
    }
}
fn inside(p: [f32; 3], area: Option<([f32; 2], [f32; 2])>) -> bool {
    area.is_none_or(|(a, b)| p[0] >= a[0] && p[0] <= b[0] && p[2] >= a[1] && p[2] <= b[1])
}
impl original::World for HabitatWorld<'_, '_, '_> {
    fn age(&self) -> f64 {
        self.frame.age
    }
    fn cameras(&self) -> Vec<[f32; 3]> {
        self.cameras.clone()
    }
    fn players(&self) -> Vec<[f32; 3]> {
        self.players.clone()
    }
    fn count(&self, constant: bool, area: Option<([f32; 2], [f32; 2])>) -> usize {
        self.residents
            .iter()
            .filter(|(_, _, kind, body, _, _, pending)| {
                pending.is_none()
                    && kind.constant_spawn == constant
                    && inside(body.body.position, area)
            })
            .count()
            + self
                .born
                .iter()
                .filter(|r| r.constant == constant && inside(r.position, area))
                .count()
            + if constant {
                0
            } else {
                self.players.iter().filter(|&&p| inside(p, area)).count()
            }
    }
    fn spawns(&self) -> Vec<original::Spawn> {
        let mut ordered: Vec<_> = self
            .residents
            .iter()
            .filter_map(|(_, identity, kind, body, life, order, pending)| {
                let BodyId::Creature(id) = identity.id else {
                    return None;
                };
                let template = kind.model.as_str();
                (pending.is_none()
                    && !self.excluded.contains(&id)
                    && life.state.as_ref().is_none_or(|s| s.despawn_time.is_none())
                    && self
                        .catalog
                        .creatures
                        .natural_defaults
                        .get(template)
                        .is_some_and(|d| d.auto_despawn))
                .then(|| {
                    (
                        order.0,
                        original::Spawn {
                            id,
                            descriptor: original::Descriptor {
                                template: template.into(),
                                position: body.body.position,
                                constant: kind.constant_spawn,
                            },
                        },
                    )
                })
            })
            .chain(
                self.born
                    .iter()
                    .filter(|r| {
                        !self.excluded.contains(&r.id)
                            && self
                                .catalog
                                .creatures
                                .natural_defaults
                                .get(&r.template)
                                .is_some_and(|d| d.auto_despawn)
                    })
                    .map(|r| {
                        (
                            r.order,
                            original::Spawn {
                                id: r.id,
                                descriptor: original::Descriptor {
                                    template: r.template.clone(),
                                    position: r.position,
                                    constant: r.constant,
                                },
                            },
                        )
                    }),
            )
            .collect();
        ordered.sort_by_key(|(order, _)| *order);
        ordered.into_iter().map(|(_, spawn)| spawn).collect()
    }
    fn despawn(&mut self, id: u64) {
        let entity = self
            .residents
            .iter()
            .find(|(_, identity, _, _, _, _, _)| identity.id == BodyId::Creature(id))
            .map(|(entity, _, _, _, _, _, _)| entity)
            .or_else(|| self.born.iter().find(|r| r.id == id).map(|r| r.entity));
        if let Some(entity) = entity {
            self.excluded.insert(id);
            self.commands
                .entity(entity)
                .insert(DespawnAt(self.frame.age));
            self.events.fading.push(id);
            self.events.save = true;
        }
    }
}
type CreatureData = (
    Entity,
    &'static Identity,
    &'static CreatureIdentity,
    &'static PhysicalBody,
    &'static Life,
    &'static CreatureOrder,
    Option<&'static BodyPending>,
);
type PlayerData = (
    &'static Identity,
    &'static PlayerProjection,
    &'static PhysicalBody,
    Option<&'static BodyPending>,
);
#[derive(bevy::ecs::system::SystemParam)]
struct Environment<'w, 's> {
    terrain: Res<'w, Terrain>,
    light: Res<'w, LogicalLight>,
    catalog: Res<'w, Catalog>,
    frame: Res<'w, Frame>,
    rules: Res<'w, Rules>,
    preset: Res<'w, sc_world::balance::Preset>,
    policy: Res<'w, Policy>,
    population: ResMut<'w, Population>,
    allocation: ResMut<'w, Allocation>,
    identities: ResMut<'w, Identities>,
    registry: ResMut<'w, residents::Registry>,
    spatial: ResMut<'w, SpatialIndex>,
    events: ResMut<'w, Events>,
    creatures: Query<'w, 's, CreatureData, With<Simulated>>,
    players: Query<'w, 's, PlayerData, (With<Simulated>, Without<Villager>)>,
    riders: Query<'w, 's, &'static riding::Rider>,
    commands: Commands<'w, 's>,
}
fn advance(environment: Environment) {
    let Environment {
        terrain,
        light,
        catalog,
        frame,
        rules,
        preset,
        policy,
        mut population,
        mut allocation,
        mut identities,
        mut registry,
        mut spatial,
        mut events,
        creatures,
        players,
        riders,
        mut commands,
    } = environment;
    *events = Events::default();
    if !policy.enabled || (population.0.is_none() && frame.game_time < 1.) {
        return;
    }
    if !frame.game_time.is_finite()
        || !frame.age.is_finite()
        || !frame.dt.is_finite()
        || frame.dt < 0.
        || policy.sky > 15
        || !policy.intensity.is_finite()
    {
        events.error = Some("Population requires valid sky and finite nonnegative clocks".into());
        return;
    }
    if allocation.next.is_none() {
        allocation.next = Some(
            identities
                .creatures
                .keys()
                .copied()
                .max()
                .unwrap_or(0)
                .saturating_add(1),
        );
    }
    if population.0.is_none() {
        let mut state = original::State::new(rules.seed);
        if let Some(source) = &terrain.source {
            let mut saved = state.save();
            saved.chunks = source.spawn_chunks.clone();
            state = match original::State::load(saved) {
                Ok(state) => state,
                Err(error) => {
                    events.error = Some(error);
                    return;
                }
            };
        }
        population.0 = Some(state);
    }
    let Some(state) = population.0.as_mut() else {
        return;
    };
    state.continue_on_dense = *preset == sc_world::balance::Preset::Sc25;
    let order = creatures
        .iter()
        .map(|(_, _, _, _, _, order, _)| order.0)
        .max()
        .map_or(0, |order| order.saturating_add(1));
    let mut players: Vec<_> = players.iter().collect();
    players.sort_by_key(|(identity, _, _, _)| identity.id);
    let cameras = players
        .iter()
        .map(|(_, view, _, _)| view.0.position)
        .collect();
    let positions = players
        .iter()
        .filter(|(_, _, _, pending)| pending.is_none())
        .map(|(_, _, body, _)| body.body.position)
        .collect();
    let mut world = HabitatWorld {
        terrain: &terrain,
        light: &light.0,
        catalog: &catalog,
        frame: &frame,
        rules: &rules,
        policy: &policy,
        allocation: &mut allocation,
        identities: &mut identities,
        registry: &mut registry,
        spatial: &mut spatial.0,
        commands: &mut commands,
        events: &mut events,
        residents: &creatures,
        born: Vec::new(),
        excluded: riders.iter().map(|r| r.mount).collect(),
        cameras,
        players: positions,
        order,
    };
    state.update(
        &mut world,
        frame.game_time,
        frame.dt,
        policy.season,
        rules.mode,
        policy.living,
    );
}
fn retire(
    mut bodies: Query<(Entity, &mut Life, &DespawnAt), With<Simulated>>,
    mut commands: Commands,
) {
    for (entity, mut life, at) in &mut bodies {
        life.state
            .get_or_insert_with(Default::default)
            .despawn_time
            .get_or_insert(at.0);
        commands.entity(entity).remove::<DespawnAt>();
    }
}
pub struct Context {
    pub frame: Frame,
    pub rules: Rules,
    pub policy: Policy,
}
pub struct Batch {
    pub players: players::Input,
    pub creatures: residents::CreatureInput,
}
pub struct Output {
    pub players: BTreeMap<PlayerId, crate::authority::Actor>,
    pub creatures: Vec<crate::authority::Creature>,
    pub events: Events,
}
impl AuthorityWorld {
    pub fn population_state(&self) -> &Option<original::State> {
        &self.world.resource::<Population>().0
    }
    pub fn population_state_mut(
        &mut self,
    ) -> bevy::ecs::change_detection::Mut<'_, Option<original::State>> {
        self.world
            .resource_mut::<Population>()
            .map_unchanged(|population| &mut population.0)
    }
    pub fn next_creature(&self) -> Option<u64> {
        self.world.resource::<Allocation>().next
    }
    pub fn set_next_creature(&mut self, next: Option<u64>) {
        self.world.resource_mut::<Allocation>().next = next;
    }
    pub fn run_resident_population(
        &mut self,
        rules: Rules,
        enabled: bool,
        living: bool,
    ) -> Result<(), String> {
        self.world.insert_resource(self.phase_frame());
        self.world.insert_resource(rules);
        update_resident_population(&mut self.world, enabled, living)
    }
    pub fn population(&mut self, context: Context, batch: Batch) -> Result<Output, String> {
        let cohort = self.enter_players(batch.players)?;
        let (cohort, residents) =
            self.enter_creatures_with_players(cohort, batch.creatures, true)?;
        self.world.insert_resource(context.frame);
        self.world.insert_resource(context.rules);
        let events = run_population_schedule(&mut self.world, context.policy);
        let players = self.finish_players(cohort, true)?;
        let creatures = self.finish_creatures(residents, true, false)?;
        Ok(Output {
            players,
            creatures,
            events,
        })
    }
}

pub(super) const SHIFT_DURATION: f64 = 3.;

#[derive(Component)]
pub(super) enum Shapeshifter {
    Waiting(f32),
    Transforming { started: f64, night: bool },
}

fn shift_random(seed: u32, id: u64, tick: u64) -> Random {
    Random::new(seed ^ id as u32 ^ (tick as u32).rotate_left(16) ^ 0x53484946)
}

fn waiting(random: &mut Random) -> Shapeshifter {
    Shapeshifter::Waiting(3. + 12. * random.unit())
}

pub(super) fn init_shapeshifter(
    mut world: bevy::ecs::world::DeferredWorld,
    context: bevy::ecs::lifecycle::HookContext,
) {
    let entity = context.entity;
    let Some(kind) = world.get::<CreatureIdentity>(entity) else {
        return;
    };
    let template = kind.model.as_str();
    let Some(profile) = world
        .resource::<Catalog>()
        .creatures
        .shapeshifters
        .get(template)
    else {
        return;
    };
    let Some(BodyId::Creature(id)) = world.get::<Identity>(entity).map(|v| v.id) else {
        return;
    };
    let mut random = shift_random(
        world.resource::<Rules>().seed,
        id,
        world.resource::<Frame>().tick,
    );
    if random.unit() < profile.probability {
        world.commands().entity(entity).insert(waiting(&mut random));
    }
}

pub(super) fn update_shapeshifters(world: &mut World, supernatural: bool) -> Result<(), String> {
    use Shapeshifter::*;
    let clock = world.resource::<timeflow::WorldTime>();
    let view = clock.calendar.view(clock.elapsed);
    let Frame {
        age,
        dt,
        game_time,
        tick,
    } = *world.resource::<Frame>();
    let seed = world.resource::<Rules>().seed;
    let profiles = world.resource::<Catalog>().creatures.shapeshifters.clone();
    let mut query = world.query_filtered::<(
        &Identity,
        &CreatureIdentity,
        &Life,
        &PhysicalBody,
        &mut Shapeshifter,
    ), (With<Simulated>, Without<BodyPending>)>();
    let mut sounds = Vec::new();
    let mut targets = Vec::new();
    for (identity, kind, life, body, mut shift) in query.iter_mut(world) {
        let BodyId::Creature(id) = identity.id else {
            continue;
        };
        if life.health <= 0.
            || life
                .state
                .as_ref()
                .is_some_and(|s| s.despawn_time.is_some())
        {
            continue;
        }
        let Some(profile) = profiles.get(&kind.model) else {
            continue;
        };
        let remaining = match &mut *shift {
            Transforming { night: true, .. } if !supernatural => {
                *shift = waiting(&mut shift_random(seed, id, tick));
                continue;
            }
            Transforming { started, night } => {
                if age - *started >= SHIFT_DURATION {
                    targets.push((id, if *night { &profile.night } else { &profile.day }));
                }
                continue;
            }
            Waiting(remaining) => remaining,
        };
        let night = if !supernatural && !profile.day.is_empty() {
            *remaining = 0.;
            false
        } else if !profile.day.is_empty() && view.sky > 0.25 {
            *remaining -= 2. * dt;
            false
        } else if supernatural
            && !profile.night.is_empty()
            && view.sky < 0.1
            && matches!(view.moon, 0 | 4)
        {
            *remaining -= dt;
            true
        } else {
            continue;
        };
        if *remaining <= 0. {
            *shift = Transforming {
                started: age,
                night,
            };
            sounds.push(Vec3::from_array(body.body.position));
        }
    }
    for position in sounds {
        let sound = effects::material_state(world, seed).fixed(
            "Audio/Shapeshift".into(),
            1.,
            0.,
            position,
            3.,
            game_time,
        );
        effects::publish_material(world, sound, true)?;
    }
    for (id, target) in targets {
        if residents::replace_template(world, id, target, 0.5)? {
            world.resource_mut::<SaveRequest>().record(true);
        }
    }
    Ok(())
}

pub(super) fn update_resident_population(
    world: &mut World,
    enabled: bool,
    living: bool,
) -> Result<(), String> {
    if !enabled {
        return Ok(());
    }
    let (accelerated, view, game_time, dt, age) = {
        let clock = world.resource::<timeflow::WorldTime>();
        let frame = world.resource::<Frame>();
        (
            clock.policy.updates > 1,
            clock.calendar.view(clock.elapsed),
            frame.game_time,
            frame.dt,
            frame.age,
        )
    };
    let valid_clocks = game_time.is_finite() && age.is_finite() && dt.is_finite() && dt >= 0.;
    let population = &world.resource::<Population>().0;
    if population.is_none() && valid_clocks && game_time < 1. {
        return Ok(());
    }
    if accelerated && valid_clocks {
        let work = match population {
            None => original::Work::Lighting,
            Some(state) => state.work(game_time, dt, view.season, living),
        };
        match work {
            original::Work::None => return Ok(()),
            original::Work::Manage => {}
            original::Work::Lighting => {
                // Spawn points require lighting for the current sky. During sleep the
                // world can advance past a spawn interval before the outer tick ends.
                world
                    .run_system_cached(terrain_lighting::update_logical_lighting)
                    .map_err(|error| format!("Lighting system failed: {error}"))??;
            }
        }
    }
    let policy = Policy {
        enabled,
        season: view.season,
        sky: sc_world::lighting::sky(view.sky, view.moon),
        intensity: view.sky,
        living,
    };
    residents::set_creature_order(world, true)?;
    let events = run_population_schedule(world, policy);
    world.resource_mut::<SaveRequest>().record(events.save);
    events.error.map_or(Ok(()), Err)
}

fn run_population_schedule(world: &mut World, policy: Policy) -> Events {
    world.insert_resource(policy);
    world.run_schedule(PopulationStep);
    std::mem::take(&mut *world.resource_mut::<Events>())
}

#[cfg(test)]
#[path = "population_tests.rs"]
mod tests;
