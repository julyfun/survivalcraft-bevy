//! Natural population clocks are resources; births and fades operate on real entities.
use super::{entities::*, *};
use crate::{
    natural_groups, natural_population as original, natural_spawn as rules, noise::Random,
};

#[derive(Resource, Default)]
pub struct Population(pub Option<original::State>);
#[derive(Resource, Default)]
pub struct Allocation {
    pub next: Option<u64>,
}
#[derive(Resource, Default)]
pub struct LogicalLight(pub crate::lighting::State);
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
        .add_systems(PopulationStep, (advance, retire).chain())
        .add_systems(
            AuthorityStep,
            (advance, retire).chain().in_set(Phase::Population),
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
    light: &'a crate::lighting::State,
    catalog: &'a Catalog,
    frame: &'a Frame,
    rules: &'a Rules,
    policy: &'a Policy,
    allocation: &'a mut Allocation,
    identities: &'a mut Identities,
    spatial: &'a mut crate::body_space::BodySpace,
    commands: &'a mut Commands<'w, 's>,
    events: &'a mut Events,
    residents: &'a Query<'w, 's, CreatureData, With<Simulated>>,
    born: Vec<Resident>,
    fading: BTreeSet<u64>,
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
                .iter()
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
            .map_or(0, |c| (c.shafts[index] & 255) as i32);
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
    fn count_template(&self, name: &str) -> usize {
        self.residents
            .iter()
            .filter(|(_, _, kind, _, _, _, pending)| {
                pending.is_none() && crate::chase_server::template(&kind.model) == name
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
        let Some(&profile) = self.catalog.bodies.get(template) else {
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
                let template = crate::chase_server::template(&kind.model);
                (pending.is_none()
                    && !self.fading.contains(&id)
                    && life.state.as_ref().is_none_or(|s| s.despawn_time.is_none())
                    && rules::data()
                        .defaults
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
                        !self.fading.contains(&r.id)
                            && rules::data()
                                .defaults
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
            self.fading.insert(id);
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
    policy: Res<'w, Policy>,
    population: ResMut<'w, Population>,
    allocation: ResMut<'w, Allocation>,
    identities: ResMut<'w, Identities>,
    spatial: ResMut<'w, SpatialIndex>,
    events: ResMut<'w, Events>,
    creatures: Query<'w, 's, CreatureData, With<Simulated>>,
    players: Query<'w, 's, PlayerData, With<Simulated>>,
    commands: Commands<'w, 's>,
}
fn advance(environment: Environment) {
    let Environment {
        terrain,
        light,
        catalog,
        frame,
        rules,
        policy,
        mut population,
        mut allocation,
        mut identities,
        mut spatial,
        mut events,
        creatures,
        players,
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
        spatial: &mut spatial.0,
        commands: &mut commands,
        events: &mut events,
        residents: &creatures,
        born: Vec::new(),
        fading: BTreeSet::new(),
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
pub struct Context<'a> {
    pub terrain: &'a mut Terrain,
    pub catalog: &'a mut Catalog,
    pub lighting: &'a mut crate::lighting::State,
    pub spatial: &'a mut crate::body_space::BodySpace,
    pub frame: Frame,
    pub rules: Rules,
    pub policy: Policy,
}
pub struct Batch {
    pub players: BTreeMap<PlayerId, crate::authority::Actor>,
    pub creatures: Vec<crate::authority::Creature>,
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
    pub fn population(&mut self, context: Context<'_>, batch: Batch) -> Result<Output, String> {
        let mut players = Vec::new();
        let mut cold = BTreeSet::new();
        for actor in batch.players.into_values() {
            players.push((actor.view.id, actor.body.is_none()));
            spawn_player(&mut self.world, actor, true)?;
        }
        for (order, creature) in batch.creatures.into_iter().enumerate() {
            if creature.body.is_none() {
                cold.insert(creature.view.id);
            }
            let entity = spawn_creature(&mut self.world, creature)?;
            self.world
                .entity_mut(entity)
                .insert(CreatureOrder(order as u64));
        }
        self.world.insert_resource(context.frame);
        self.world.insert_resource(context.rules);
        self.world.insert_resource(context.policy);
        std::mem::swap(context.terrain, &mut self.world.resource_mut::<Terrain>());
        std::mem::swap(context.catalog, &mut self.world.resource_mut::<Catalog>());
        std::mem::swap(
            context.lighting,
            &mut self.world.resource_mut::<LogicalLight>().0,
        );
        std::mem::swap(
            context.spatial,
            &mut self.world.resource_mut::<SpatialIndex>().0,
        );
        self.world.run_schedule(PopulationStep);
        std::mem::swap(context.terrain, &mut self.world.resource_mut::<Terrain>());
        std::mem::swap(context.catalog, &mut self.world.resource_mut::<Catalog>());
        std::mem::swap(
            context.lighting,
            &mut self.world.resource_mut::<LogicalLight>().0,
        );
        std::mem::swap(
            context.spatial,
            &mut self.world.resource_mut::<SpatialIndex>().0,
        );
        let mut output_players = BTreeMap::new();
        for (id, cold) in players {
            let (mut actor, _) = take_player(&mut self.world, id)?;
            if cold {
                actor.body = None;
            }
            output_players.insert(id, actor);
        }
        let mut order: Vec<_> = self
            .world
            .query::<(&Identity, &CreatureOrder)>()
            .iter(&self.world)
            .filter_map(|(identity, order)| match identity.id {
                BodyId::Creature(id) => Some((order.0, id)),
                BodyId::Player(_) => None,
            })
            .collect();
        order.sort_unstable();
        let mut creatures = Vec::new();
        for (_, id) in order {
            let (mut creature, _) = take_creature(&mut self.world, id)?;
            if cold.contains(&id) {
                creature.body = None;
            }
            creatures.push(creature);
        }
        Ok(Output {
            players: output_players,
            creatures,
            events: std::mem::take(&mut *self.world.resource_mut::<Events>()),
        })
    }
}

#[cfg(test)]
#[path = "population_tests.rs"]
mod tests;
