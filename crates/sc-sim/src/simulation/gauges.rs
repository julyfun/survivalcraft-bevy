//! Thermometer readings are entities; dictionary slots and polling order stay exact.
use super::*;
use sc_world::meters;
use sc_world::thermal;

#[derive(Component)]
pub struct Gauge {
    pub point: [i32; 3],
    pub reading: i32,
}
#[derive(Resource)]
pub struct Store {
    initialized: bool,
    pub slots: Vec<Option<Entity>>,
    free: Vec<usize>,
    pub cells: BTreeMap<[i32; 3], usize>,
    pub copy: Vec<[i32; 3]>,
    pub index: usize,
    modified: Vec<[i32; 3]>,
    pub chunks: BTreeSet<[i32; 2]>,
}
impl Default for Store {
    fn default() -> Self {
        Self {
            initialized: true,
            slots: Vec::new(),
            free: Vec::new(),
            cells: BTreeMap::new(),
            copy: Vec::new(),
            index: 0,
            modified: Vec::new(),
            chunks: BTreeSet::new(),
        }
    }
}
impl Store {
    fn remove(&mut self, point: [i32; 3], commands: &mut Commands) {
        if let Some(slot) = self.cells.remove(&point)
            && let Some(entity) = self.slots[slot].take()
        {
            self.free.push(slot);
            commands.entity(entity).despawn();
        }
    }
    fn discard(&mut self, chunk: [i32; 2], gauges: &Query<&mut Gauge>, commands: &mut Commands) {
        let cells: Vec<_> = self
            .slots
            .iter()
            .flatten()
            .filter_map(|&entity| gauges.get(entity).ok())
            .filter(|g| [g.point[0].div_euclid(16), g.point[2].div_euclid(16)] == chunk)
            .map(|g| g.point)
            .collect();
        for point in cells {
            self.remove(point, commands);
        }
    }
}
pub enum Operation {
    Update,
    Changed(IVec3),
    Modified,
    Discard(BTreeSet<[i32; 2]>),
}
#[derive(Resource)]
struct Request(Operation);
impl Default for Request {
    fn default() -> Self {
        Self(Operation::Update)
    }
}
#[derive(Resource, Default)]
struct Publishing(bool);
#[derive(Resource, Default)]
pub struct Events {
    pub flush: bool,
    pub invalidate: bool,
    pub error: Option<String>,
}
#[derive(ScheduleLabel, Clone, Debug, PartialEq, Eq, Hash)]
pub struct GaugeStep;
#[derive(ScheduleLabel, Clone, Debug, PartialEq, Eq, Hash)]
struct Changes;
#[derive(ScheduleLabel, Clone, Debug, PartialEq, Eq, Hash)]
struct Modified;
pub fn configure(app: &mut App) {
    app.init_resource::<Store>()
        .init_resource::<Request>()
        .init_resource::<Events>()
        .init_resource::<Publishing>()
        .init_schedule(GaugeStep)
        .init_schedule(Changes)
        .init_schedule(Modified)
        .add_systems(GaugeStep, (begin, discover, update, support).chain())
        .add_systems(Changes, (begin, discover).chain())
        .add_systems(Modified, (begin, support).chain());
    #[cfg(test)]
    app.add_systems(
        AuthorityStep,
        (queue_tick, begin, discover, update, support)
            .chain()
            .in_set(FixturePhase::Gauges),
    );
}
#[cfg(test)]
fn queue_tick(mut request: ResMut<Request>) {
    request.0 = Operation::Update;
}
fn begin(
    frame: Res<Frame>,
    request: Res<Request>,
    mut store: ResMut<Store>,
    mut events: ResMut<Events>,
) {
    *events = Events::default();
    if !frame.age.is_finite() || !frame.dt.is_finite() || frame.dt < 0. {
        events.error = Some("Thermometers require finite clocks and nonnegative delta".into());
        return;
    }
    if matches!(request.0, Operation::Update | Operation::Modified) {
        store.initialized = true;
    }
}
#[derive(bevy::ecs::system::SystemParam)]
struct Environment<'w> {
    terrain: ResMut<'w, Terrain>,
    catalog: Res<'w, Catalog>,
    frame: Res<'w, Frame>,
    request: Res<'w, Request>,
    store: ResMut<'w, Store>,
    events: ResMut<'w, Events>,
}
fn reading(terrain: &Terrain, age: f64, point: IVec3) -> i32 {
    thermal::calculate(
        &thermal::TerrainWorld {
            world: terrain,
            time: age,
        },
        point,
        0.,
        0.,
    )
    .environment
    .round_ties_even() as i32
}
fn register(
    environment: &mut Environment,
    point: IVec3,
    gauges: &mut Query<&mut Gauge>,
    commands: &mut Commands,
) {
    let point_array = point.to_array();
    if environment.terrain.value(point) & 1023 != 120 {
        environment.store.remove(point_array, commands);
        return;
    }
    let reading = reading(&environment.terrain, environment.frame.age, point);
    // Source register resets the reading to zero before its immediate simulation.
    environment.events.invalidate |= reading != 0;
    if let Some(&slot) = environment.store.cells.get(&point_array) {
        if let Some(entity) = environment.store.slots[slot]
            && let Ok(mut gauge) = gauges.get_mut(entity)
        {
            gauge.reading = reading;
        }
    } else {
        let entity = commands
            .spawn(Gauge {
                point: point_array,
                reading,
            })
            .id();
        let slot = if let Some(slot) = environment.store.free.pop() {
            environment.store.slots[slot] = Some(entity);
            slot
        } else {
            environment.store.slots.push(Some(entity));
            environment.store.slots.len() - 1
        };
        environment.store.cells.insert(point_array, slot);
    }
}
fn discover(mut environment: Environment, mut gauges: Query<&mut Gauge>, mut commands: Commands) {
    if environment.events.error.is_some() || !environment.store.initialized {
        return;
    }
    match &environment.request.0 {
        Operation::Update => {
            let (added, _) = terrain_changes::diff_loaded_chunks(
                &environment.terrain,
                &mut environment.store.chunks,
                true,
                true,
            );
            let stale: BTreeSet<_> = environment
                .store
                .slots
                .iter()
                .flatten()
                .filter_map(|&entity| gauges.get(entity).ok())
                .map(|g| [g.point[0].div_euclid(16), g.point[2].div_euclid(16)])
                .filter(|chunk| {
                    !environment
                        .terrain
                        .chunks
                        .contains_key(&IVec2::from_array(*chunk))
                })
                .collect();
            for chunk in stale {
                environment.store.discard(chunk, &gauges, &mut commands);
            }
            for chunk in added {
                let key = IVec2::from_array(chunk);
                let origin = IVec3::new(16 * key.x, 0, 16 * key.y);
                let positions = environment.terrain.chunks[&key].positions_of(120);
                for point in positions {
                    let point = origin + point;
                    if !environment.store.cells.contains_key(&point.to_array()) {
                        register(&mut environment, point, &mut gauges, &mut commands);
                    }
                }
                environment.store.chunks.insert(chunk);
            }
        }
        Operation::Discard(retained) => {
            let retained = retained.clone();
            let stale: BTreeSet<_> = environment
                .store
                .slots
                .iter()
                .flatten()
                .filter_map(|&entity| gauges.get(entity).ok())
                .map(|g| [g.point[0].div_euclid(16), g.point[2].div_euclid(16)])
                .filter(|chunk| !retained.contains(chunk))
                .collect();
            for chunk in stale {
                environment.store.discard(chunk, &gauges, &mut commands);
            }
            environment
                .store
                .chunks
                .retain(|chunk| retained.contains(chunk));
        }
        Operation::Changed(point) => {
            let point = *point;
            register(&mut environment, point, &mut gauges, &mut commands);
            if !environment.store.modified.contains(&point.to_array()) {
                environment.store.modified.push(point.to_array());
            }
        }
        Operation::Modified => {}
    }
}
fn update(mut environment: Environment, mut gauges: Query<&mut Gauge>) {
    if environment.events.error.is_some() || !matches!(environment.request.0, Operation::Update) {
        return;
    }
    if environment.store.index < environment.store.copy.len() {
        let period = ((4 / environment.store.copy.len()) as f64).max(0.5);
        if sc_core::periodic(environment.frame.age, environment.frame.dt, period, 0.) {
            let point = environment.store.copy[environment.store.index];
            if let Some(&slot) = environment.store.cells.get(&point)
                && let Some(entity) = environment.store.slots[slot]
                && let Ok(mut gauge) = gauges.get_mut(entity)
            {
                let next = reading(
                    &environment.terrain,
                    environment.frame.age,
                    IVec3::from_array(point),
                );
                if gauge.reading != next {
                    environment.events.invalidate = true;
                    gauge.reading = next;
                }
            }
            environment.store.index += 1;
        }
    } else if !environment.store.cells.is_empty() {
        environment.store.index = 0;
        environment.store.copy = environment
            .store
            .slots
            .iter()
            .flatten()
            .filter_map(|&entity| gauges.get(entity).ok())
            .map(|g| g.point)
            .collect();
    }
}


fn support(
    mut environment: Environment,
    mut spread: ResMut<items::SpreadState>,
    mut commands: Commands,
) {
    if environment.events.error.is_some()
        || !matches!(
            environment.request.0,
            Operation::Update | Operation::Modified
        )
    {
        return;
    }
    while !environment.store.modified.is_empty() {
        for point in std::mem::take(&mut environment.store.modified) {
            for offset in [
                IVec3::NEG_X,
                IVec3::X,
                IVec3::NEG_Y,
                IVec3::Y,
                IVec3::NEG_Z,
                IVec3::Z,
            ] {
                let point = IVec3::from_array(point) + offset;
                let value = environment.terrain.value(point);
                if !matches!(value & 1023, 120 | 121) {
                    continue;
                }
                if let Some(face) = [
                    IVec3::Z,
                    IVec3::X,
                    IVec3::NEG_Z,
                    IVec3::NEG_X,
                    IVec3::Y,
                    IVec3::NEG_Y,
                ]
                .get((value >> 14) as usize)
                    && thermal::properties(environment.terrain.value(point - *face)).transparent
                {
                    let Environment {
                        terrain, catalog, ..
                    } = &mut environment;
                    spread.0.destroy(terrain, catalog, point, 0);
                    environment.events.flush = true;
                    environment.store.remove(point.to_array(), &mut commands);
                    if !environment.store.modified.contains(&point.to_array()) {
                        environment.store.modified.push(point.to_array());
                    }
                }
            }
        }
    }
}

pub struct Context {
    pub frame: Frame,
}

fn run_schedule(world: &mut World, operation: Operation) -> Result<Events, String> {
    world.resource_mut::<Request>().0 = operation;
    match &world.resource::<Request>().0 {
        Operation::Update => world.run_schedule(GaugeStep),
        Operation::Modified => world.run_schedule(Modified),
        Operation::Changed(_) | Operation::Discard(_) => world.run_schedule(Changes),
    }
    let mut events = std::mem::take(&mut *world.resource_mut::<Events>());
    if let Some(error) = events.error.take() {
        return Err(error);
    }
    Ok(events)
}

pub(super) fn notify_terrain_changed(world: &mut World, cell: IVec3) -> Result<(), String> {
    if !world.resource::<Publishing>().0 && world.resource::<Store>().initialized {
        let events = run_schedule(world, Operation::Changed(cell))?;
        world
            .resource_mut::<SaveRequest>()
            .record(events.invalidate);
    }
    Ok(())
}

impl Store {
    fn has_work(&self) -> bool {
        !self.cells.is_empty() || self.index < self.copy.len() || !self.modified.is_empty()
    }
}

pub(super) fn run_action(
    world: &mut World,
    loose_enabled: bool,
    operation: Operation,
) -> Result<(), String> {
    if terrain_changes::accelerated_valid_clock(world) {
        let store = world.resource::<Store>();
        let skip = store.initialized
            && match &operation {
                Operation::Modified => store.modified.is_empty(),
                Operation::Update => {
                    !store.has_work()
                        && terrain_changes::chunks_synced(
                            world.resource::<Terrain>(),
                            &store.chunks,
                        )
                }
                _ => false,
            };
        if skip {
            return Ok(());
        }
    }
    let events = run_schedule(world, operation)?;
    world
        .resource_mut::<SaveRequest>()
        .record(events.invalidate);
    if events.flush {
        let previous = std::mem::replace(&mut world.resource_mut::<Publishing>().0, true);
        let mut fault = None;
        terrain_changes::flush(world, loose_enabled, &mut fault);
        world.resource_mut::<Publishing>().0 = previous;
        if let Some(error) = fault {
            return Err(error);
        }
    }
    Ok(())
}

impl AuthorityWorld {
    pub fn meter_cells(&self) -> impl Iterator<Item = &Gauge> {
        self.world
            .resource::<Store>()
            .slots
            .iter()
            .flatten()
            .filter_map(|&entity| self.world.get::<Gauge>(entity))
    }
    pub fn has_meters(&self) -> bool {
        self.world.resource::<Store>().has_work()
    }
    pub fn meters_initialized(&self) -> bool {
        self.world.resource::<Store>().initialized
    }
    pub fn saved_meters(&self) -> Option<meters::State> {
        let store = self.world.resource::<Store>();
        store.initialized.then(|| meters::State {
            slots: store
                .slots
                .iter()
                .map(|entity| {
                    entity
                        .and_then(|entity| self.world.get::<Gauge>(entity))
                        .map(|g| meters::Meter {
                            point: g.point,
                            reading: g.reading,
                        })
                })
                .collect(),
            free: store.free.clone(),
            copy: store.copy.clone(),
            index: store.index,
            modified: Vec::new(),
        })
    }
    pub fn restore_meters(&mut self, state: Option<meters::State>) -> Result<(), String> {
        if state.as_ref().is_some_and(|s| !s.valid()) {
            return Err("Invalid saved thermometer state".into());
        }
        let old = std::mem::take(&mut *self.world.resource_mut::<Store>());
        for entity in old.slots.into_iter().flatten() {
            self.world.despawn(entity);
        }
        let initialized = state.is_some();
        let state = state.unwrap_or_default();
        let mut store = Store {
            initialized,
            free: state.free,
            copy: state.copy,
            index: state.index,
            modified: state.modified,
            ..Default::default()
        };
        for (slot, meter) in state.slots.into_iter().enumerate() {
            let entity = meter.map(|m| {
                store.cells.insert(m.point, slot);
                self.world
                    .spawn(Gauge {
                        point: m.point,
                        reading: m.reading,
                    })
                    .id()
            });
            store.slots.push(entity);
        }
        self.world.insert_resource(store);
        Ok(())
    }
    pub fn run_meter_action(
        &mut self,
        rules: Rules,
        loose_enabled: bool,
        operation: Operation,
    ) -> Result<(), String> {
        self.prepare_terrain_actions(rules);
        run_action(&mut self.world, loose_enabled, operation)
    }

    pub fn gauges(&mut self, context: Context, operation: Operation) -> Result<Events, String> {
        self.world.insert_resource(context.frame);
        run_schedule(&mut self.world, operation)
    }
}
