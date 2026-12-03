//! Dropped objects are ECS entities. Pickables retains its save/wire format and
//! shared random stream; its point-body algorithm operates on one component.
use super::{entities::*, *};
use crate::pickables::{Collector, Pickable, Pickables, Step};

#[derive(Component)]
pub struct DroppedItem {
    pub state: Pickable,
    pub order: usize,
}
#[derive(Resource, Default)]
pub struct Pool(pub Pickables);
#[derive(Resource, Default)]
pub(super) struct Registry(pub BTreeMap<usize, Entity>);
#[derive(Resource, Default)]
pub struct SpreadState(pub crate::spread::Spread);
#[derive(Resource, Default)]
pub struct Campfire(pub Option<crate::campfire::State>);
#[derive(Resource, Default)]
pub struct Revision(pub u64);
#[derive(Resource, Default)]
pub struct Events {
    pub error: Option<String>,
    pub campfire_requests: Vec<crate::explosions::Request>,
    pub campfire_effects: Vec<crate::blast::Effect>,
    pub chest_sounds: Vec<[f32; 3]>,
    pub buttons: Vec<IVec3>,
    pub save_requested: bool,
}

#[derive(ScheduleLabel, Clone, Debug, PartialEq, Eq, Hash)]
pub struct PickupStep;

pub struct Context<'a> {
    pub terrain: &'a mut Terrain,
    pub catalog: &'a mut Catalog,
    pub fluids: &'a mut Fluids,
    pub spread: &'a mut crate::spread::Spread,
    pub campfire: &'a mut Option<crate::campfire::State>,
    pub frame: Frame,
    pub rules: Rules,
    pub revision: u64,
}
pub struct Output {
    pub players: BTreeMap<PlayerId, crate::authority::Actor>,
    pub events: Events,
}

pub fn configure(app: &mut App) {
    app.init_resource::<Pool>()
        .init_resource::<Registry>()
        .init_resource::<SpreadState>()
        .init_resource::<Campfire>()
        .init_resource::<Revision>()
        .init_resource::<Events>()
        .init_schedule(PickupStep)
        .add_systems(PickupStep, update_pickables)
        .add_systems(
            AuthorityStep,
            (
                spawn_corpse_loot,
                flush_pending,
                remove_corpses,
                update_pickables,
            )
                .chain()
                .in_set(Phase::Items),
        );
}

fn spawn_corpse_loot(mut effects: ResMut<life::Events>, mut pool: ResMut<Pool>, frame: Res<Frame>) {
    for effect in &effects.players {
        if let life::PlayerEffect::Drop {
            value,
            count,
            position,
            velocity,
        } = effect
        {
            pool.0
                .add(*value, *count, *position, Some(*velocity), None, frame.age);
        }
    }
    for drop in effects.loot.drain(..) {
        pool.0
            .add(drop.value, 1, drop.position, None, None, frame.age);
    }
}

pub(super) fn flush_pending(
    mut pool: ResMut<Pool>,
    mut commands: Commands,
    existing: Query<&DroppedItem>,
    mut registry: ResMut<Registry>,
) {
    let start_order = existing.iter().map(|i| i.order).max().map_or(0, |i| i + 1);
    for (order, state) in (start_order..).zip(std::mem::take(&mut pool.0.items)) {
        registry
            .0
            .insert(order, commands.spawn(DroppedItem { state, order }).id());
    }
}

fn remove_corpses(
    effects: Res<life::Events>,
    mut identities: ResMut<Identities>,
    mut spatial: ResMut<SpatialIndex>,
    mut commands: Commands,
) {
    for &id in &effects.remove {
        if let Some(entity) = identities.creatures.remove(&id) {
            spatial.0.remove(BodyId::Creature(id));
            commands.entity(entity).despawn();
        }
    }
}

#[derive(bevy::ecs::system::SystemParam)]
struct Environment<'w> {
    terrain: ResMut<'w, Terrain>,
    fluids: ResMut<'w, FluidState>,
    pool: ResMut<'w, Pool>,
    spread: ResMut<'w, SpreadState>,
    campfire: ResMut<'w, Campfire>,
    campfire_profiles: Res<'w, crate::campfire::Profiles>,
    revision: Res<'w, Revision>,
    frame: Res<'w, Frame>,
    rules: Res<'w, Rules>,
    catalog: Res<'w, Catalog>,
}
#[derive(bevy::ecs::system::SystemParam)]
struct Containers<'w, 's> {
    identities: ResMut<'w, inventories::Stores>,
    stores: Query<'w, 's, &'static mut inventories::Store>,
}

type Collectors = (
    &'static Identity,
    &'static PhysicalBody,
    &'static Life,
    &'static mut Equipment,
    &'static mut CharacterValues,
);

fn update_pickables(
    environment: Environment,
    mut players: Query<Collectors, With<Simulated>>,
    mut items: Query<(Entity, &mut DroppedItem)>,
    mut registry: ResMut<Registry>,
    mut containers: Containers,
    mut events: ResMut<Events>,
    mut commands: Commands,
) {
    let Environment {
        mut terrain,
        mut fluids,
        mut pool,
        mut spread,
        mut campfire,
        campfire_profiles,
        revision,
        frame,
        rules,
        catalog,
    } = environment;
    *events = Events::default();
    pool.0.effects.clear();
    let mut players: Vec<_> = players.iter_mut().collect();
    players.sort_by_key(|(id, ..)| id.id);
    let mut collectors: Vec<_> = players
        .iter_mut()
        .filter_map(|(id, body, life, equipment, values)| {
            let BodyId::Player(id) = id.id else {
                return None;
            };
            Some(Collector {
                id,
                position: Vec3::from_array(body.body.position),
                velocity: Vec3::from_array(body.body.velocity),
                alive: life.health > 0.,
                inventory: &mut equipment.inventory,
                level: &mut values.level,
            })
        })
        .collect();
    let mut ordered: Vec<_> = items
        .iter()
        .map(|(entity, item)| (item.order, entity))
        .collect();
    ordered.sort_by_key(|(order, _)| *order);
    registry.0 = ordered.iter().copied().collect();
    let population = ordered.len();
    let mut removed = Vec::new();
    let mut born_chests = BTreeMap::new();
    let mut step = Step::new(
        &mut terrain,
        &mut fluids.0,
        &mut collectors,
        frame.age,
        frame.dt,
        population,
    );
    for (_, entity) in ordered {
        let Ok((_, mut dropped)) = items.get_mut(entity) else {
            continue;
        };
        let item = &mut dropped.state;
        if item.removed {
            removed.push((entity, item.id, dropped.order));
            continue;
        }
        step.population = population - removed.len();
        pool.0.step_item(item, &mut step, |world, hit, item| {
            if world.get(hit.cell) == 142 && !item.removed {
                events.buttons.push(hit.cell);
            }
            if world.get(hit.cell) == 45 && !item.removed {
                let cell = hit.cell.to_array();
                let left = if let Some(&entity) = containers.identities.0.get(&cell) {
                    let Ok(mut store) = containers.stores.get_mut(entity) else {
                        events.error = Some("Collecting chest component is missing".into());
                        return;
                    };
                    let inventories::Contents::Chest(chest) = &mut store.contents else {
                        events.error = Some("Collecting chest has another container kind".into());
                        return;
                    };
                    chest.acquire(item.value, item.count)
                } else {
                    born_chests
                        .entry(cell)
                        .or_insert_with(|| {
                            crate::chest::Chest::new(
                                revision.0,
                                rules.seed
                                    ^ (hit.cell.x as u32).wrapping_mul(397)
                                    ^ hit.cell.z as u32,
                            )
                        })
                        .acquire(item.value, item.count)
                };
                if left < item.count {
                    events.chest_sounds.push(item.position);
                    events.save_requested = true;
                }
                if left == 0 {
                    item.removed = true;
                } else {
                    item.count = left;
                }
            }
            if world.get(hit.cell) == 209 && !item.removed {
                let state = campfire
                    .0
                    .get_or_insert_with(|| crate::campfire::State::new(rules.seed ^ 0x43414d));
                let events = &mut *events;
                item.removed = state.fuel(
                    &campfire_profiles,
                    &mut crate::campfire::PickableWorld {
                        terrain: world,
                        spread: &mut spread.0,
                        catalog: &catalog,
                        requests: &mut events.campfire_requests,
                        effects: &mut events.campfire_effects,
                    },
                    hit.cell,
                    item.value,
                    item.count as i32,
                );
            }
        });
        if events.error.is_some() {
            break;
        }
    }
    // Several falling items can discover the same source-world chest during
    // one system call. Its scratch state becomes one resident component here.
    for (cell, chest) in born_chests {
        let entity = commands
            .spawn(inventories::Store {
                cell,
                level: 1.,
                contents: inventories::Contents::Chest(chest),
            })
            .id();
        containers.identities.0.insert(cell, entity);
    }
    // Newly removed objects survive this step, including their final pose.
    for (entity, id, order) in removed {
        registry.0.remove(&order);
        pool.0.events.push(crate::pickables::Event::Removed(id));
        commands.entity(entity).despawn();
    }
}

impl AuthorityWorld {
    pub fn pickup(
        &mut self,
        context: Context<'_>,
        players: BTreeMap<PlayerId, crate::authority::Actor>,
    ) -> Result<Output, String> {
        let ids: Vec<_> = players.keys().copied().collect();
        let cold: BTreeSet<_> = players
            .iter()
            .filter_map(|(id, a)| a.body.is_none().then_some(*id))
            .collect();
        for actor in players.into_values() {
            spawn_player(&mut self.world, actor, true)?;
        }
        std::mem::swap(context.terrain, &mut self.world.resource_mut::<Terrain>());
        std::mem::swap(context.catalog, &mut self.world.resource_mut::<Catalog>());
        std::mem::swap(
            context.fluids,
            &mut self.world.resource_mut::<FluidState>().0,
        );
        std::mem::swap(
            context.spread,
            &mut self.world.resource_mut::<SpreadState>().0,
        );
        std::mem::swap(
            context.campfire,
            &mut self.world.resource_mut::<Campfire>().0,
        );
        self.world.insert_resource(context.frame);
        self.world.insert_resource(context.rules);
        self.world.insert_resource(Revision(context.revision));
        self.world.run_schedule(PickupStep);
        std::mem::swap(context.terrain, &mut self.world.resource_mut::<Terrain>());
        std::mem::swap(context.catalog, &mut self.world.resource_mut::<Catalog>());
        std::mem::swap(
            context.fluids,
            &mut self.world.resource_mut::<FluidState>().0,
        );
        std::mem::swap(
            context.spread,
            &mut self.world.resource_mut::<SpreadState>().0,
        );
        std::mem::swap(
            context.campfire,
            &mut self.world.resource_mut::<Campfire>().0,
        );
        let mut players = BTreeMap::new();
        for id in ids {
            let (mut actor, _) = take_player(&mut self.world, id)?;
            if cold.contains(&id) {
                actor.body = None;
            }
            players.insert(id, actor);
        }
        let events = std::mem::take(&mut *self.world.resource_mut::<Events>());
        Ok(Output { players, events })
    }
}

impl AuthorityWorld {
    /// Read the canonical objects in insertion order without copying their state.
    pub fn pickables(&self) -> impl Iterator<Item = &Pickable> {
        self.world
            .resource::<Registry>()
            .0
            .values()
            .filter_map(|&entity| {
                self.world
                    .get::<DroppedItem>(entity)
                    .map(|item| &item.state)
            })
            .chain(self.world.resource::<Pool>().0.items.iter())
    }
    pub fn pickable_count(&self) -> usize {
        self.world.resource::<Registry>().0.len() + self.world.resource::<Pool>().0.items.len()
    }
    pub fn pickable_snapshot(&self) -> Pickables {
        let mut projection = self.world.resource::<Pool>().0.clone();
        projection.items = self.pickables().cloned().collect();
        projection
    }
    pub fn restore_pickables(&mut self, mut saved: Pickables) -> Result<(), String> {
        // Validate before replacing any live entities, including allocator state.
        if !saved.valid() {
            return Err("Invalid saved pickables".into());
        }
        let items = std::mem::take(&mut saved.items);
        let entities: Vec<_> = self
            .world
            .query_filtered::<Entity, With<DroppedItem>>()
            .iter(&self.world)
            .collect();
        for entity in entities {
            self.world.despawn(entity);
        }
        self.world.resource_mut::<Registry>().0.clear();
        self.world.resource_mut::<Pool>().0 = saved;
        for (order, state) in items.into_iter().enumerate() {
            let entity = self.world.spawn(DroppedItem { state, order }).id();
            self.world
                .resource_mut::<Registry>()
                .0
                .insert(order, entity);
        }
        Ok(())
    }
    pub fn add_pickable(
        &mut self,
        value: u32,
        count: u32,
        position: [f32; 3],
        velocity: Option<[f32; 3]>,
        stuck: Option<[f32; 16]>,
        time: f64,
    ) -> u64 {
        let state = self
            .world
            .resource_mut::<Pool>()
            .0
            .create(value, count, position, velocity, stuck, time);
        let id = state.id;
        let order = self
            .world
            .resource::<Registry>()
            .0
            .last_key_value()
            .map_or(0, |(&order, _)| order + 1);
        let entity = self.world.spawn(DroppedItem { state, order }).id();
        self.world
            .resource_mut::<Registry>()
            .0
            .insert(order, entity);
        id
    }
    pub(crate) fn take_pickable_events(&mut self) -> Vec<crate::pickables::Event> {
        std::mem::take(&mut self.world.resource_mut::<Pool>().0.events)
    }
    pub fn take_pickable_effects(&mut self) -> Vec<crate::pickables::Effect> {
        std::mem::take(&mut self.world.resource_mut::<Pool>().0.effects)
    }
    pub fn apply_pickable_dynamics(&mut self, dynamics: &[crate::explosions::BlastPickable]) {
        self.world.resource_scope(|world, registry: Mut<Registry>| {
            for (&entity, after) in registry.0.values().zip(dynamics) {
                if let Some(mut item) = world.get_mut::<DroppedItem>(entity) {
                    item.state.velocity = after.velocity;
                    item.state.removed = after.to_remove;
                }
            }
        });
    }

    #[cfg(test)]
    pub fn clear_pickable_items(&mut self) {
        let entities: Vec<_> = self
            .world
            .query_filtered::<Entity, With<DroppedItem>>()
            .iter(&self.world)
            .collect();
        for entity in entities {
            self.world.despawn(entity);
        }
        self.world.resource_mut::<Registry>().0.clear();
        self.world.resource_mut::<Pool>().0.items.clear();
    }
}

#[cfg(test)]
impl AuthorityWorld {
    pub fn pickable_entity(&self, id: u64) -> Option<Entity> {
        self.world
            .resource::<Registry>()
            .0
            .values()
            .copied()
            .find(|&entity| {
                self.world
                    .get::<DroppedItem>(entity)
                    .is_some_and(|p| p.state.id == id)
            })
    }
}

#[cfg(test)]
#[path = "items_tests.rs"]
mod tests;
