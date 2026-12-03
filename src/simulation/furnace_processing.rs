//! Ordered furnace discovery and processing on placed-container components.
use super::*;

#[derive(Component)]
pub struct FurnaceNode;
#[derive(ScheduleLabel, Clone, Debug, PartialEq, Eq, Hash)]
pub struct FurnaceStep;
#[derive(Resource, Default)]
pub struct Chunks(pub BTreeSet<[i32; 2]>);
#[derive(Resource, Default)]
struct Spawned(Vec<Entity>);
#[derive(Resource, Default)]
pub struct Events {
    pub explosions: Vec<crate::furnace::ExplosionRequest>,
    pub save_requested: bool,
    pub error: Option<String>,
}

#[cfg(test)]
#[path = "furnace_processing_tests.rs"]
mod tests;
pub struct Context<'a> {
    pub terrain: &'a mut Terrain,
    pub catalog: &'a mut Catalog,
    pub spread: &'a mut crate::spread::Spread,
    pub chunks: &'a mut BTreeSet<[i32; 2]>,
    pub furnaces: &'a mut BTreeMap<[i32; 3], crate::furnace::Furnace>,
    pub rules: Rules,
    pub frame: Frame,
    pub revision: u64,
}
pub struct Output {
    pub players: BTreeMap<PlayerId, crate::authority::Actor>,
    pub events: Events,
}
pub(super) fn configure(app: &mut App) {
    app.init_resource::<Chunks>()
        .init_resource::<Spawned>()
        .init_resource::<Events>()
        .init_schedule(FurnaceStep)
        .add_systems(FurnaceStep, (begin, discover, update).chain())
        .add_systems(
            AuthorityStep,
            (begin, discover, update).chain().in_set(Phase::Processing),
        );
}
fn begin(mut events: ResMut<Events>, mut spawned: ResMut<Spawned>) {
    *events = Events::default();
    spawned.0.clear();
}
#[derive(bevy::ecs::system::SystemParam)]
struct Discovery<'w> {
    terrain: Res<'w, Terrain>,
    rules: Res<'w, Rules>,
    revision: Res<'w, items::Revision>,
    chunks: ResMut<'w, Chunks>,
    identities: ResMut<'w, Stores>,
    spawned: ResMut<'w, Spawned>,
    events: ResMut<'w, Events>,
}
fn discover(mut context: Discovery, stores: Query<&Store>, mut commands: Commands) {
    let mut keys: Vec<_> = context
        .terrain
        .chunks
        .keys()
        .copied()
        .filter(|key| !context.chunks.0.contains(&key.to_array()))
        .collect();
    keys.sort_by_key(|key| (key.x, key.y));
    for key in keys {
        for cell in context.terrain.furnace_cells(key) {
            if let Some(&entity) = context.identities.0.get(&cell.to_array()) {
                if !stores
                    .get(entity)
                    .is_ok_and(|store| matches!(store.contents, Contents::Furnace(_)))
                {
                    context.events.error =
                        Some("Discovered furnace has another container identity".into());
                    return;
                }
                continue;
            }
            let seed = context.rules.seed ^ (cell.x as u32).wrapping_mul(397) ^ cell.z as u32;
            let contents =
                Contents::Furnace(crate::furnace::Furnace::new(2, context.revision.0, seed));
            let entity = commands
                .spawn((
                    Store {
                        cell: cell.to_array(),
                        level: 1.,
                        contents,
                    },
                    FurnaceNode,
                ))
                .id();
            context.identities.0.insert(cell.to_array(), entity);
            context.spawned.0.push(entity);
        }
        context.chunks.0.insert(key.to_array());
    }
}
#[derive(bevy::ecs::system::SystemParam)]
struct Environment<'w> {
    terrain: ResMut<'w, Terrain>,
    spread: ResMut<'w, items::SpreadState>,
    catalog: Res<'w, Catalog>,
    frame: Res<'w, Frame>,
    events: ResMut<'w, Events>,
}
type Players<'w, 's> = Query<
    'w,
    's,
    (
        &'static Identity,
        &'static PhysicalBody,
        &'static CharacterValues,
    ),
    With<Simulated>,
>;
fn update(
    mut context: Environment,
    players: Players,
    mut stores: Query<(Entity, &mut Store), With<FurnaceNode>>,
) {
    if context.events.error.is_some() {
        return;
    }
    if !context.frame.dt.is_finite() || context.frame.dt < 0. {
        context.events.error = Some("Furnace delta must be finite and nonnegative".into());
        return;
    }
    let mut players: Vec<_> = players
        .iter()
        .map(|(identity, body, values)| {
            (
                identity.id,
                Vec3::from_array(body.body.position),
                values.level,
            )
        })
        .collect();
    players.sort_by_key(|player| player.0);
    let mut ordered: Vec<_> = stores
        .iter()
        .map(|(entity, store)| (store.cell, entity))
        .collect();
    ordered.sort_by_key(|entry| entry.0);
    for (cell, entity) in ordered {
        let Ok((_, mut store)) = stores.get_mut(entity) else {
            context.events.error = Some("Furnace component is missing".into());
            return;
        };
        let point = IVec3::from_array(cell);
        let level = players
            .iter()
            .min_by(|a, b| {
                a.1.distance_squared(point.as_vec3())
                    .total_cmp(&b.1.distance_squared(point.as_vec3()))
            })
            .map_or(1., |player| player.2);
        let Contents::Furnace(furnace) = &mut store.contents else {
            context.events.error = Some("Furnace node has another container kind".into());
            return;
        };
        let outcome = furnace.tick(&context.catalog, level, context.frame.dt);
        context.events.save_requested |= outcome.changed;
        if let Some(fuel) = outcome.explosion {
            context
                .events
                .explosions
                .push(crate::furnace::ExplosionRequest {
                    cell,
                    pressure: fuel.pressure,
                    incendiary: fuel.incendiary,
                });
        }
        let value =
            (context.terrain.value(point) & !1023) | if furnace.heat > 0. { 65 } else { 64 };
        if context
            .terrain
            .chunks
            .contains_key(&crate::terrain::key(point))
        {
            let Environment {
                terrain, spread, ..
            } = &mut context;
            spread.0.change(terrain, point, value);
        }
    }
}

impl AuthorityWorld {
    pub fn process_furnaces(
        &mut self,
        context: Context<'_>,
        players: BTreeMap<PlayerId, crate::authority::Actor>,
    ) -> Result<Output, String> {
        let mut query = self.world.query_filtered::<Entity, With<FurnaceNode>>();
        if query.iter(&self.world).next().is_some() {
            return Err("Furnace adapter already has resident nodes".into());
        }
        let mut owners = Vec::with_capacity(players.len());
        for actor in players.into_values() {
            owners.push((actor.view.id, actor.body.is_none()));
            spawn_player(&mut self.world, actor, true)?;
        }
        let mut nodes = Vec::with_capacity(context.furnaces.len());
        for (cell, furnace) in std::mem::take(context.furnaces) {
            nodes.push(spawn_store(
                &mut self.world,
                Store {
                    cell,
                    level: 1.,
                    contents: Contents::Furnace(furnace),
                },
            )?);
        }
        self.world.insert_resource(context.rules);
        self.world.insert_resource(context.frame);
        self.world.resource_mut::<items::Revision>().0 = context.revision;
        std::mem::swap(context.terrain, &mut self.world.resource_mut::<Terrain>());
        std::mem::swap(context.catalog, &mut self.world.resource_mut::<Catalog>());
        std::mem::swap(
            context.spread,
            &mut self.world.resource_mut::<items::SpreadState>().0,
        );
        std::mem::swap(context.chunks, &mut self.world.resource_mut::<Chunks>().0);
        self.world.run_schedule(FurnaceStep);
        std::mem::swap(context.terrain, &mut self.world.resource_mut::<Terrain>());
        std::mem::swap(context.catalog, &mut self.world.resource_mut::<Catalog>());
        std::mem::swap(
            context.spread,
            &mut self.world.resource_mut::<items::SpreadState>().0,
        );
        std::mem::swap(context.chunks, &mut self.world.resource_mut::<Chunks>().0);
        nodes.append(&mut self.world.resource_mut::<Spawned>().0);
        for entity in nodes {
            let store = self
                .world
                .get_entity_mut(entity)
                .map_err(|_| "Furnace result entity is missing")?
                .take::<Store>()
                .ok_or("Furnace result component is missing")?;
            let Contents::Furnace(furnace) = store.contents else {
                return Err("Furnace result has another kind".into());
            };
            self.world.resource_mut::<Stores>().0.remove(&store.cell);
            context.furnaces.insert(store.cell, furnace);
            self.world.despawn(entity);
        }
        let mut output_players = BTreeMap::new();
        for (id, cold) in owners {
            let (mut actor, _) = take_player(&mut self.world, id)?;
            if cold {
                actor.body = None;
            }
            output_players.insert(id, actor);
        }
        Ok(Output {
            players: output_players,
            events: std::mem::take(&mut *self.world.resource_mut::<Events>()),
        })
    }
}
