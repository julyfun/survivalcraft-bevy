//! Event-driven loose-column policy and ordered kinematics on moving-set entities.
use super::*;
use crate::collapse;
use sc_world::moving_blocks::{self, Block, Kind, Set, intersects};
use std::collections::HashMap;

#[derive(Component)]
pub struct MovingSet(pub Set);
#[derive(Component, Clone, Copy)]
pub struct Order(pub u64);
#[derive(Component, Clone, Copy)]
pub struct Retired {
    pub tick: u64,
    pub order: u64,
}
#[derive(Resource, Default)]
pub struct State {
    pub next: u64,
    pub revision: u64,
    pub pending: BTreeSet<[i32; 3]>,
    next_order: u64,
    retired_order: u64,
    had_sets: bool,
}
#[derive(Resource, Default)]
struct Registry {
    active: BTreeMap<u64, Entity>,
    retired: BTreeMap<u64, Entity>,
}
#[derive(Resource)]
pub struct Policy {
    pub enabled: bool,
}
impl Default for Policy {
    fn default() -> Self {
        Self { enabled: true }
    }
}
#[derive(Resource, Default)]
pub struct Events {
    pub impacts: Vec<(u32, Vec3)>,
    pub publish: bool,
    pub save: bool,
    pub error: Option<String>,
}
#[derive(ScheduleLabel, Clone, Debug, PartialEq, Eq, Hash)]
pub struct MovingStep;
type Bounds = (Vec3, Vec3);
#[derive(Resource, Default)]
struct Index {
    cells: HashMap<IVec2, BTreeSet<Entity>>,
    entries: HashMap<Entity, (Bounds, Vec<IVec2>)>,
}
fn chunks(bounds: Bounds) -> Vec<IVec2> {
    let lo = sc_world::terrain::key(bounds.0.floor().as_ivec3());
    let hi = sc_world::terrain::key((bounds.1 - Vec3::splat(0.0001)).floor().as_ivec3());
    (lo.x..=hi.x)
        .flat_map(|x| (lo.y..=hi.y).map(move |z| IVec2::new(x, z)))
        .collect()
}
impl Index {
    fn insert(&mut self, entity: Entity, bounds: Bounds) {
        if let Some((_, keys)) = self.entries.remove(&entity) {
            for key in keys {
                if let Some(entries) = self.cells.get_mut(&key) {
                    entries.remove(&entity);
                }
            }
        }
        let keys = chunks(bounds);
        for &key in &keys {
            self.cells.entry(key).or_default().insert(entity);
        }
        self.entries.insert(entity, (bounds, keys));
    }
    fn collides(&self, own: Option<Entity>, bounds: Bounds) -> bool {
        chunks(bounds).into_iter().any(|key| {
            self.cells.get(&key).is_some_and(|entries| {
                entries.iter().any(|entity| {
                    Some(*entity) != own
                        && self
                            .entries
                            .get(entity)
                            .is_some_and(|(other, _)| intersects(bounds, *other))
                })
            })
        })
    }
}
pub fn notify(terrain: &Terrain, pending: &mut BTreeSet<[i32; 3]>, p: IVec3, enabled: bool) {
    if !enabled {
        return;
    }
    for d in [
        IVec3::ZERO,
        IVec3::X,
        IVec3::NEG_X,
        IVec3::Y,
        IVec3::NEG_Y,
        IVec3::Z,
        IVec3::NEG_Z,
    ] {
        let q = p + d;
        if (1..256).contains(&q.y) && collapse::loose(terrain.value(q)) {
            pending.insert(q.to_array());
        }
    }
}
pub fn configure(app: &mut App) {
    app.init_resource::<State>()
        .init_resource::<Registry>()
        .init_resource::<Policy>()
        .init_resource::<Events>()
        .init_resource::<Index>()
        .init_schedule(MovingStep)
        .add_systems(MovingStep, (begin, discover, advance, finish).chain());
    app.add_systems(
        AuthorityStep,
        (begin, discover, advance, finish)
            .chain()
            .in_set(FixturePhase::Moving),
    );
}
fn begin(
    frame: Res<Frame>,
    mut state: ResMut<State>,
    mut events: ResMut<Events>,
    mut index: ResMut<Index>,
    sets: Query<(Entity, &MovingSet), Without<Retired>>,
) {
    *events = Events::default();
    index.cells.clear();
    index.entries.clear();
    let mut identities = BTreeSet::new();
    if !frame.dt.is_finite()
        || frame.dt < 0.
        || !frame.age.is_finite()
        || state.next == u64::MAX
        || state.pending.iter().any(|p| !(1..256).contains(&p[1]))
        || sets
            .iter()
            .any(|(_, set)| !set.0.valid() || set.0.id > state.next || !identities.insert(set.0.id))
    {
        events.error =
            Some("Moving blocks require valid sets and finite nonnegative clocks".into());
        return;
    }
    state.had_sets = !sets.is_empty();
    for (entity, set) in &sets {
        index.insert(entity, set.0.bounds(true));
    }
}
#[derive(bevy::ecs::system::SystemParam)]
struct Environment<'w> {
    terrain: ResMut<'w, Terrain>,
    spread: ResMut<'w, items::SpreadState>,
    catalog: Res<'w, Catalog>,
    state: ResMut<'w, State>,
    events: ResMut<'w, Events>,
    policy: Res<'w, Policy>,
    index: ResMut<'w, Index>,
    registry: ResMut<'w, Registry>,
}
impl Environment<'_> {
    fn change(&mut self, p: IVec3, value: u32) {
        let before = self.terrain.value(p);
        self.spread.0.change(&mut self.terrain, p, value);
        self.events.publish = true;
        if self.terrain.value(p) != before {
            notify(
                &self.terrain,
                &mut self.state.pending,
                p,
                self.policy.enabled,
            );
        }
    }
    fn destroy(&mut self, p: IVec3, value: u32) {
        let before = self.terrain.value(p);
        self.spread
            .0
            .destroy(&mut self.terrain, &self.catalog, p, value);
        self.events.publish = true;
        if self.terrain.value(p) != before {
            notify(
                &self.terrain,
                &mut self.state.pending,
                p,
                self.policy.enabled,
            );
        }
    }
}
fn discover(mut environment: Environment, mut commands: Commands) {
    if environment.events.error.is_some() {
        return;
    }
    for _ in 0..256 {
        let Some(point) = environment.state.pending.pop_first() else {
            break;
        };
        let p = IVec3::from_array(point);
        if !environment.policy.enabled
            || !collapse::loose(environment.terrain.value(p))
            || collapse::support(environment.terrain.value(p - IVec3::Y))
        {
            continue;
        }
        let mut blocks = Vec::new();
        for y in p.y..256 {
            let value = environment.terrain.value(IVec3::new(p.x, y, p.z));
            if !collapse::loose(value) {
                break;
            }
            blocks.push(Block {
                offset: [0, y - p.y, 0],
                value,
            });
        }
        let Some(id) = environment
            .state
            .next
            .checked_add(1)
            .filter(|id| *id < u64::MAX)
        else {
            environment.events.error = Some("Moving block identities exhausted".into());
            return;
        };
        let set = Set {
            id,
            kind: Kind::LooseColumn,
            position: p.as_vec3().to_array(),
            start: p.as_vec3().to_array(),
            target: [p.x as f32, -(blocks.len() as f32) - 1., p.z as f32],
            speed: 0.,
            acceleration: 10.,
            drag: 0.7,
            velocity: [0.; 3],
            blocks,
        };
        if environment.index.collides(None, set.bounds(true)) {
            continue;
        }
        let points: Vec<_> = set
            .blocks
            .iter()
            .map(|b| p + IVec3::from_array(b.offset))
            .collect();
        let bounds = set.bounds(true);
        let order = environment.state.next_order;
        environment.state.next_order += 1;
        let entity = commands.spawn((MovingSet(set), Order(order))).id();
        environment.index.insert(entity, bounds);
        environment.registry.active.insert(order, entity);
        environment.state.next = id;
        environment.state.revision += 1;
        environment.state.had_sets = true;
        for p in points {
            environment.change(p, 0);
        }
    }
}
fn advance(
    mut environment: Environment,
    frame: Res<Frame>,
    mut sets: Query<(Entity, &mut MovingSet, &Order), Without<Retired>>,
    mut commands: Commands,
) {
    if environment.events.error.is_some() {
        return;
    }
    let mut ordered: Vec<_> = sets
        .iter()
        .map(|(entity, _, order)| (order.0, entity))
        .collect();
    ordered.sort_by_key(|(order, _)| *order);
    for (_, entity) in ordered {
        let Ok((_, mut moving, source_order)) = sets.get_mut(entity) else {
            continue;
        };
        let set = &mut moving.0;
        let (lo, _) = set.bounds(false);
        if !environment
            .terrain
            .chunks
            .contains_key(&sc_world::terrain::key(lo.floor().as_ivec3()))
        {
            continue;
        }
        let reached = set.advance(frame.dt);
        environment.index.insert(entity, set.bounds(true));
        let mut stop = environment.index.collides(Some(entity), set.bounds(true));
        let (lo, hi) = set.bounds(false);
        let (lo, hi) = (lo.floor().as_ivec3(), hi.ceil().as_ivec3());
        for x in lo.x..hi.x {
            for z in lo.z..hi.z {
                for y in lo.y..hi.y {
                    let p = IVec3::new(x, y, z);
                    let value = environment.terrain.value(p);
                    if value & 1023 == 0 {
                        continue;
                    }
                    if collapse::support(value) {
                        stop = true;
                    } else if collapse::destructible(value) {
                        environment.destroy(p, 0);
                    }
                }
            }
        }
        if stop {
            set.snap_stop();
            environment.index.insert(entity, set.bounds(true));
        }
        if stop || reached {
            let p = Vec3::from_array(set.position).round().as_ivec3();
            for block in &set.blocks {
                environment.destroy(p + IVec3::from_array(block.offset), block.value);
            }
            if let Some(block) = set.blocks.first() {
                environment
                    .events
                    .impacts
                    .push((block.value, Vec3::from_array(set.position)));
            }
            let order = environment.state.retired_order;
            environment.state.retired_order += 1;
            environment.registry.active.remove(&source_order.0);
            environment.registry.retired.insert(order, entity);
            commands.entity(entity).insert(Retired {
                tick: frame.tick,
                order,
            });
            environment.events.save = true;
        }
    }
}
#[derive(bevy::ecs::system::SystemParam)]
struct Completion<'w> {
    terrain: ResMut<'w, Terrain>,
    frame: Res<'w, Frame>,
    state: ResMut<'w, State>,
    events: Res<'w, Events>,
    registry: ResMut<'w, Registry>,
}
fn finish(
    completion: Completion,
    active: Query<(&MovingSet, &Order), Without<Retired>>,
    retired: Query<(Entity, &Retired)>,
    mut commands: Commands,
) {
    let Completion {
        mut terrain,
        frame,
        mut state,
        events,
        mut registry,
    } = completion;
    if events.error.is_some() {
        return;
    }
    if state.had_sets {
        state.revision += 1;
    }
    for (entity, retired) in &retired {
        if frame.tick.saturating_sub(retired.tick) >= 120 {
            registry.retired.remove(&retired.order);
            commands.entity(entity).despawn();
        }
    }
    let mut sets: Vec<_> = active
        .iter()
        .map(|(set, order)| (order.0, &set.0))
        .collect();
    sets.sort_by_key(|(order, _)| *order);
    terrain.moving = moving_blocks::colliders_from(sets.into_iter().map(|(_, set)| set));
}
pub struct Context {
    pub frame: Frame,
    pub enabled: bool,
}
fn run_schedule(world: &mut World, enabled: bool) -> Events {
    world.insert_resource(Policy { enabled });
    world.run_schedule(MovingStep);
    std::mem::take(&mut *world.resource_mut::<Events>())
}

pub(super) fn run_action(world: &mut World, enabled: bool) -> Result<(), String> {
    if terrain_changes::accelerated_valid_clock(world) {
        let state = world.resource::<State>();
        let registry = world.resource::<Registry>();
        if state.pending.is_empty()
            && registry.active.is_empty()
            && registry.retired.is_empty()
            && !state.had_sets
            && state.next < u64::MAX
        {
            return Ok(());
        }
    }
    let events = run_schedule(world, enabled);
    if let Some(error) = events.error {
        return Err(error);
    }
    let mut fault = None;
    if events.publish {
        fault = terrain_changes::publish_shapes(world, enabled).err();
        support::process_block_updates(world, enabled, &mut fault);
    }
    for (value, position) in events.impacts {
        if let Err(error) = effects::publish_impact(world, value, position, 1.) {
            fault.get_or_insert(error);
        }
    }
    world.resource_mut::<SaveRequest>().record(events.save);
    fault.map_or(Ok(()), Err)
}

pub(super) fn notify_loose_terrain(world: &mut World, cell: IVec3, enabled: bool) {
    world.resource_scope(|world, mut state: Mut<State>| {
        notify(
            world.resource::<Terrain>(),
            &mut state.pending,
            cell,
            enabled,
        );
    });
}

impl AuthorityWorld {
    pub fn notify_loose_terrain(&mut self, cell: IVec3, enabled: bool) {
        notify_loose_terrain(&mut self.world, cell, enabled);
    }
    pub fn moving_state(&self) -> &State {
        self.world.resource::<State>()
    }
    pub fn moving_active(&self) -> impl Iterator<Item = &Set> {
        self.world
            .resource::<Registry>()
            .active
            .values()
            .filter_map(|&entity| self.world.get::<MovingSet>(entity).map(|set| &set.0))
    }
    pub fn moving_retired(&self) -> impl Iterator<Item = (u64, &Set)> {
        self.world
            .resource::<Registry>()
            .retired
            .values()
            .filter_map(|&entity| {
                Some((
                    self.world.get::<Retired>(entity)?.tick,
                    &self.world.get::<MovingSet>(entity)?.0,
                ))
            })
    }
    /// Save projection only. Retired sets are short-lived wire receipts.
    pub fn saved_moving(&self) -> moving_blocks::State {
        let state = self.moving_state();
        moving_blocks::State {
            next: state.next,
            revision: state.revision,
            pending: state.pending.clone(),
            sets: self.moving_active().cloned().collect(),
            retired: Vec::new(),
        }
    }
    pub fn restore_moving(&mut self, state: moving_blocks::State) -> Result<(), String> {
        let mut identities: BTreeSet<_> = state.sets.iter().map(|set| set.id).collect();
        if !state.valid()
            || state
                .retired
                .iter()
                .any(|(_, set)| !set.valid() || set.id > state.next || !identities.insert(set.id))
        {
            return Err("Invalid moving block state".into());
        }
        let old = std::mem::take(&mut *self.world.resource_mut::<Registry>());
        for entity in old.active.into_values().chain(old.retired.into_values()) {
            self.world.despawn(entity);
        }
        let meta = State {
            next: state.next,
            revision: state.revision,
            pending: state.pending,
            next_order: state.sets.len() as u64,
            retired_order: state.retired.len() as u64,
            had_sets: false,
        };
        let mut registry = Registry::default();
        for (order, set) in state.sets.into_iter().enumerate() {
            let order = order as u64;
            let entity = self.world.spawn((MovingSet(set), Order(order))).id();
            registry.active.insert(order, entity);
        }
        for (order, (tick, set)) in state.retired.into_iter().enumerate() {
            let order = order as u64;
            let entity = self
                .world
                .spawn((MovingSet(set), Order(0), Retired { tick, order }))
                .id();
            registry.retired.insert(order, entity);
        }
        self.world.insert_resource(meta);
        self.world.insert_resource(registry);
        Ok(())
    }
    pub fn run_moving_blocks(&mut self, rules: Rules, enabled: bool) -> Result<(), String> {
        self.prepare_terrain_actions(rules);
        run_action(&mut self.world, enabled)
    }

    pub fn moving(&mut self, context: Context) -> Result<Events, String> {
        self.world.insert_resource(context.frame);
        Ok(run_schedule(&mut self.world, context.enabled))
    }
}

#[cfg(test)]
#[path = "moving_tests.rs"]
mod tests;
