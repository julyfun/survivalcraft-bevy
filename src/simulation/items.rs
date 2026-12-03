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
pub struct SpreadState(pub crate::spread::Spread);
#[derive(Resource, Default)]
pub struct Chests(pub BTreeMap<[i32; 3], crate::chest::Chest>);
#[derive(Resource, Default)]
pub struct Campfire(pub Option<crate::campfire::State>);
#[derive(Resource, Default)]
pub struct Revision(pub u64);
#[derive(Resource, Default)]
pub struct Events {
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
    pub chests: &'a mut BTreeMap<[i32; 3], crate::chest::Chest>,
    pub campfire: &'a mut Option<crate::campfire::State>,
    pub pickables: &'a mut Pickables,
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
        .init_resource::<SpreadState>()
        .init_resource::<Chests>()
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
) {
    let start_order = existing.iter().map(|i| i.order).max().map_or(0, |i| i + 1);
    for (order, state) in (start_order..).zip(std::mem::take(&mut pool.0.items)) {
        commands.spawn(DroppedItem { state, order });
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
    chests: ResMut<'w, Chests>,
    campfire: ResMut<'w, Campfire>,
    campfire_profiles: Res<'w, crate::campfire::Profiles>,
    revision: Res<'w, Revision>,
    frame: Res<'w, Frame>,
    rules: Res<'w, Rules>,
    catalog: Res<'w, Catalog>,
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
    mut events: ResMut<Events>,
    mut commands: Commands,
) {
    let Environment {
        mut terrain,
        mut fluids,
        mut pool,
        mut spread,
        mut chests,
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
    let population = ordered.len();
    let mut removed = Vec::new();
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
            removed.push((entity, item.id));
            continue;
        }
        step.population = population - removed.len();
        pool.0.step_item(item, &mut step, |world, hit, item| {
            if world.get(hit.cell) == 142 && !item.removed {
                events.buttons.push(hit.cell);
            }
            if world.get(hit.cell) == 45 && !item.removed {
                let chest = chests.0.entry(hit.cell.to_array()).or_insert_with(|| {
                    crate::chest::Chest::new(
                        revision.0,
                        rules.seed ^ (hit.cell.x as u32).wrapping_mul(397) ^ hit.cell.z as u32,
                    )
                });
                let left = chest.acquire(item.value, item.count);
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
    }
    // Newly removed objects survive this step, including their final pose.
    for (entity, id) in removed {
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
        for (order, state) in std::mem::take(&mut context.pickables.items)
            .into_iter()
            .enumerate()
        {
            self.world.spawn(DroppedItem { state, order });
        }
        std::mem::swap(context.terrain, &mut self.world.resource_mut::<Terrain>());
        std::mem::swap(context.catalog, &mut self.world.resource_mut::<Catalog>());
        std::mem::swap(
            context.fluids,
            &mut self.world.resource_mut::<FluidState>().0,
        );
        std::mem::swap(context.pickables, &mut self.world.resource_mut::<Pool>().0);
        std::mem::swap(
            context.spread,
            &mut self.world.resource_mut::<SpreadState>().0,
        );
        std::mem::swap(context.chests, &mut self.world.resource_mut::<Chests>().0);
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
        std::mem::swap(context.pickables, &mut self.world.resource_mut::<Pool>().0);
        std::mem::swap(
            context.spread,
            &mut self.world.resource_mut::<SpreadState>().0,
        );
        std::mem::swap(context.chests, &mut self.world.resource_mut::<Chests>().0);
        std::mem::swap(
            context.campfire,
            &mut self.world.resource_mut::<Campfire>().0,
        );
        let mut query = self.world.query::<(Entity, &DroppedItem)>();
        let mut remaining: Vec<_> = query
            .iter(&self.world)
            .map(|(entity, dropped)| (dropped.order, entity))
            .collect();
        remaining.sort_by_key(|(order, _)| *order);
        for (_, entity) in remaining {
            let dropped = self
                .world
                .get_entity_mut(entity)
                .map_err(|_| "Dropped entity is missing")?
                .take::<DroppedItem>()
                .ok_or("Dropped item state is missing")?;
            context.pickables.items.push(dropped.state);
            self.world.despawn(entity);
        }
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
