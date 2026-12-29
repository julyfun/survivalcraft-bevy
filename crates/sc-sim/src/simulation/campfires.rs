//! Campfire clocks, discovery, fuel and support reactions on shared world resources.
use super::{entities::*, *};
use sc_world::campfire::{State, World as CampfireWorld};

#[derive(ScheduleLabel, Clone, Debug, PartialEq, Eq, Hash)]
pub struct CampfireStep;
pub enum Operation {
    Update,
    Modified,
    Fuel { cell: IVec3, value: u32, count: i32 },
    Discard { retained: BTreeSet<[i32; 2]> },
}

#[cfg(test)]
#[path = "campfires_tests.rs"]
mod tests;
#[derive(Resource, Default)]
struct Publishing(bool);
#[derive(Resource, Default)]
pub struct Requests(pub Vec<Operation>);
#[derive(Resource, Default)]
pub struct Chunks(pub BTreeSet<[i32; 2]>);
pub enum Effect {
    Sound { cell: IVec3, increase: bool },
    Explosion(sc_world::explosions::Request),
}
#[derive(Resource, Default)]
pub struct Events {
    pub results: Vec<bool>,
    pub effects: Vec<Effect>,
    pub flush: bool,
    pub error: Option<String>,
}
pub struct Context {
    pub rules: Rules,
    pub frame: Frame,
}
pub struct Batch {
    pub operation: Operation,
    pub players: players::Input,
}
pub struct Output {
    pub players: BTreeMap<PlayerId, crate::authority::Actor>,
    pub events: Events,
}
pub fn configure(app: &mut App) {
    app.init_resource::<Requests>()
        .init_resource::<Publishing>()
        .init_resource::<Chunks>()
        .init_resource::<Events>()
        .init_schedule(CampfireStep)
        .add_systems(CampfireStep, process);
    #[cfg(test)]
    app.add_systems(
        AuthorityStep,
        (queue_tick, process)
            .chain()
            .in_set(FixturePhase::Campfires),
    );
}
#[cfg(test)]
fn queue_tick(mut requests: ResMut<Requests>) {
    if !requests.0.iter().any(|op| matches!(op, Operation::Update)) {
        requests.0.push(Operation::Update);
    }
}
#[derive(bevy::ecs::system::SystemParam)]
struct Resources<'w> {
    frame: Res<'w, Frame>,
    rules: Res<'w, Rules>,
    profiles: Res<'w, sc_world::campfire::Profiles>,
    state: ResMut<'w, items::Campfire>,
    chunks: ResMut<'w, Chunks>,
    terrain: ResMut<'w, Terrain>,
    spread: ResMut<'w, items::SpreadState>,
    catalog: Res<'w, Catalog>,
    requests: ResMut<'w, Requests>,
    events: ResMut<'w, Events>,
}
struct Environment<'a> {
    terrain: &'a mut Terrain,
    spread: &'a mut sc_world::spread::Spread,
    catalog: &'a Catalog,
    listeners: &'a [Vec3],
    effects: &'a mut Vec<Effect>,
    flush: &'a mut bool,
}
impl CampfireWorld for Environment<'_> {
    fn value(&self, p: IVec3) -> u32 {
        self.terrain.value(p)
    }
    fn change(&mut self, p: IVec3, value: u32) {
        if !sc_core::is_valid_y(p.y)
            || !self.terrain.chunks.contains_key(&sc_world::terrain::key(p))
            || self.value(p) == value
        {
            return;
        }
        self.spread.change(self.terrain, p, value);
        *self.flush = true;
    }
    fn destroy(&mut self, p: IVec3) {
        self.spread.destroy(self.terrain, self.catalog, p, 0);
        *self.flush = true;
    }
    fn explode(&mut self, p: IVec3, value: u32) -> bool {
        let props = sc_world::explosions::properties(value);
        let pressure = props.pressure[((value >> 14) & 15) as usize];
        if pressure <= 0. {
            return false;
        }
        self.effects
            .push(Effect::Explosion(sc_world::explosions::Request {
                cell: p.to_array(),
                pressure,
                incendiary: props.incendiary,
                silent: false,
            }));
        true
    }
    fn precipitation(&self, p: IVec3) -> (f32, i32) {
        let shaft = sc_world::weather::column(self.terrain, p.x, p.z);
        (shaft.intensity, shaft.y_limit)
    }
    fn listener_squared(&self, p: IVec3) -> f32 {
        self.listeners
            .iter()
            .map(|eye| {
                let d = *eye - p.as_vec3();
                d.x * d.x + d.y * d.y + d.z * d.z
            })
            .fold(f32::MAX, f32::min)
    }
    fn sound(&mut self, cell: IVec3, increase: bool) {
        self.effects.push(Effect::Sound { cell, increase });
    }
}
fn process(resources: Resources, listeners: Query<&PlayerProjection, With<Simulated>>) {
    let Resources {
        frame,
        rules,
        profiles,
        mut state,
        mut chunks,
        mut terrain,
        mut spread,
        catalog,
        mut requests,
        mut events,
    } = resources;
    *events = Events::default();
    let mut current = state
        .0
        .take()
        .unwrap_or_else(|| State::new(rules.seed ^ 0x43414d));
    if !frame.age.is_finite() || !frame.dt.is_finite() || frame.dt < 0. {
        state.0 = Some(current);
        events.error = Some("Campfire clock must be finite and delta nonnegative".into());
        return;
    }
    // Listener positions are a presentation read model, not a physics input.
    let listeners: Vec<_> = if requests.0.iter().any(|op| matches!(op, Operation::Update)) {
        listeners
            .iter()
            .map(|p| Vec3::from_array(p.0.position))
            .collect()
    } else {
        Vec::new()
    };
    let mut effects = Vec::new();
    let mut flush = false;
    let mut results = Vec::new();
    {
        let mut environment = Environment {
            terrain: &mut terrain,
            spread: &mut spread.0,
            catalog: &catalog,
            listeners: &listeners,
            effects: &mut effects,
            flush: &mut flush,
        };
        for operation in std::mem::take(&mut requests.0) {
            let consumed = match operation {
                Operation::Update => {
                    let (added, _) = terrain_changes::diff_loaded_chunks(
                        environment.terrain,
                        &mut chunks.0,
                        true,
                        true,
                    );
                    for key in added {
                        let origin = IVec3::new(16 * key[0], 0, 16 * key[1]);
                        for p in
                            environment.terrain.chunks[&IVec2::from_array(key)].positions_of(209)
                        {
                            current.generated(origin + p, environment.value(origin + p));
                        }
                        chunks.0.insert(key);
                    }
                    current.update(
                        &mut environment,
                        frame.age,
                        frame.dt,
                        frame.tick as f64 / sc_world::protocol::HZ,
                        DT,
                    );
                    current.process_modified(&profiles, &mut environment);
                    false
                }
                Operation::Modified => {
                    current.process_modified(&profiles, &mut environment);
                    false
                }
                Operation::Fuel { cell, value, count } => {
                    current.fuel(&profiles, &mut environment, cell, value, count)
                }
                Operation::Discard { retained } => {
                    for key in chunks.0.difference(&retained) {
                        current.discard(&mut environment, *key);
                    }
                    chunks.0.retain(|key| retained.contains(key));
                    false
                }
            };
            results.push(consumed);
        }
    }
    state.0 = Some(current);
    *events = Events {
        results,
        effects,
        flush,
        error: None,
    };
}
pub(super) fn notify_terrain_changed(world: &mut World, cell: IVec3, value: u32) {
    if !world.resource::<Publishing>().0
        && let Some(state) = world.resource_mut::<items::Campfire>().0.as_mut()
    {
        state.changed(cell, value);
    }
}

fn run_schedule(world: &mut World, operation: Operation) -> Events {
    world.resource_mut::<Requests>().0 = vec![operation];
    world.run_schedule(CampfireStep);
    std::mem::take(&mut *world.resource_mut::<Events>())
}

pub(super) fn run_action(
    world: &mut World,
    loose_enabled: bool,
    operation: Operation,
) -> Result<bool, String> {
    if terrain_changes::accelerated_valid_clock(world) {
        let (age, dt) = {
            let frame = world.resource::<Frame>();
            (frame.age, frame.dt)
        };
        let synced = matches!(operation, Operation::Update)
            && terrain_changes::chunks_synced(
                world.resource::<Terrain>(),
                &world.resource::<Chunks>().0,
            );
        if let Some(state) = world.resource_mut::<items::Campfire>().0.as_mut() {
            match &operation {
                Operation::Modified if !state.has_modified() => return Ok(false),
                Operation::Update if synced && !state.has_work() => {
                    state.advance_idle(age, dt);
                    return Ok(false);
                }
                _ => {}
            }
        }
    }
    let fuel = matches!(operation, Operation::Fuel { .. });
    let events = run_schedule(world, operation);
    if let Some(error) = events.error {
        return Err(error);
    }
    let previous = std::mem::replace(&mut world.resource_mut::<Publishing>().0, true);
    let mut fault = None;
    if events.flush {
        terrain_changes::flush(world, loose_enabled, &mut fault);
    }
    if fault.is_none() {
        for effect in events.effects {
            match effect {
                Effect::Sound { cell, increase } => {
                    if let Err(error) =
                        effects::publish_blast(world, sc_world::blast::campfire_sound(cell, increase))
                    {
                        fault.get_or_insert(error);
                    }
                }
                Effect::Explosion(request) => {
                    if player_actions::is_active(world)
                        || world
                            .resource::<ConnectedPlayers>()
                            .0
                            .iter()
                            .any(|&id| players::read(world, id).is_none())
                    {
                        world.resource_mut::<exploding::DeferredBlasts>().0.push(
                            sc_world::furnace::ExplosionRequest {
                                cell: request.cell,
                                pressure: request.pressure,
                                incendiary: request.incendiary,
                            },
                        );
                    } else {
                        let survival = fault
                            .is_none()
                            .then_some(world.resource::<Rules>().survival);
                        if let Err(error) = exploding::admit_request(world, request, survival) {
                            fault.get_or_insert(error);
                        }
                        world.resource_mut::<SaveRequest>().record(true);
                    }
                }
            }
        }
    }
    world.resource_mut::<Publishing>().0 = previous;
    if let Some(error) = fault {
        return Err(error);
    }
    let consumed = events
        .results
        .first()
        .copied()
        .ok_or("Campfire operation produced no result")?;
    world.resource_mut::<SaveRequest>().record(fuel && consumed);
    Ok(consumed)
}

impl AuthorityWorld {
    pub fn campfire_state(&self) -> &Option<State> {
        &self.world.resource::<items::Campfire>().0
    }
    pub fn campfire_mut(&mut self) -> Option<Mut<'_, State>> {
        self.world
            .resource_mut::<items::Campfire>()
            .filter_map_unchanged(|state| state.0.as_mut())
    }
    pub fn campfire_publishing(&self) -> bool {
        self.world.resource::<Publishing>().0
    }
    pub fn restore_campfires(&mut self, state: Option<State>) {
        self.world.resource_mut::<items::Campfire>().0 = state;
        self.world.resource_mut::<Chunks>().0.clear();
    }

    pub fn run_campfire_action(
        &mut self,
        rules: Rules,
        loose_enabled: bool,
        operation: Operation,
    ) -> Result<bool, String> {
        self.prepare_terrain_actions(rules);
        run_action(&mut self.world, loose_enabled, operation)
    }
    pub fn campfires(&mut self, context: Context, batch: Batch) -> Result<Output, String> {
        let scope = self.enter_players(batch.players)?;
        self.world.insert_resource(context.frame);
        self.world.insert_resource(context.rules);
        let events = run_schedule(&mut self.world, batch.operation);
        let players = self.finish_players(scope, true)?;
        Ok(Output { players, events })
    }
}
