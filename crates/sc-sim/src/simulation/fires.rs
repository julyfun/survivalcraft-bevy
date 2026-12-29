//! Ordered terrain fire scans, support reactions and per-listener burn budgets.
use super::{entities::*, *};
use sc_world::fire::{Profiles, State, World as FireWorld};
use sc_core::noise::Random;

#[derive(ScheduleLabel, Clone, Debug, PartialEq, Eq, Hash)]
pub struct FireStep;
pub enum Operation {
    Update,
    Sync,
    Modified,
    Changed(IVec3),
    Ignite { cell: IVec3, expand: f32 },
}
#[derive(Resource, Default)]
pub struct Store {
    pub state: Option<State>,
    pub chunks: BTreeSet<[i32; 2]>,
    pub audio_random: BTreeMap<PlayerId, Random>,
    pub audio_counts: BTreeMap<PlayerId, (u64, usize)>,
}
#[derive(Resource, Default)]
struct Publishing(bool);
#[derive(Resource, Default)]
pub struct Requests(pub Vec<Operation>);
#[derive(Resource, Default)]
pub struct Events {
    pub results: Vec<bool>,
    pub effects: Vec<(Option<PlayerId>, sc_world::blast::Effect)>,
    pub flush: bool,
    pub error: Option<String>,
}
pub fn configure(app: &mut App) {
    app.init_resource::<Store>()
        .init_resource::<Publishing>()
        .init_resource::<Requests>()
        .init_resource::<Events>()
        .init_schedule(FireStep)
        .add_systems(FireStep, process);
    #[cfg(test)]
    app.add_systems(
        AuthorityStep,
        (queue_tick, process).chain().in_set(FixturePhase::Fire),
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
    profiles: Res<'w, Profiles>,
    store: ResMut<'w, Store>,
    requests: ResMut<'w, Requests>,
    events: ResMut<'w, Events>,
    terrain: ResMut<'w, Terrain>,
    spread: ResMut<'w, items::SpreadState>,
}
struct Environment<'a> {
    terrain: &'a mut Terrain,
    spread: &'a mut sc_world::spread::Spread,
    listeners: &'a [(PlayerId, Vec3)],
    frame: &'a Frame,
    seed: u32,
    random: &'a mut BTreeMap<PlayerId, Random>,
    counts: &'a mut BTreeMap<PlayerId, (u64, usize)>,
    events: &'a mut Events,
}
impl FireWorld for Environment<'_> {
    fn value(&self, p: IVec3) -> u32 {
        self.terrain.value(p)
    }
    fn change(&mut self, p: IVec3, value: u32) -> bool {
        if !sc_core::is_valid_y(p.y)
            || !self.terrain.chunks.contains_key(&sc_world::terrain::key(p))
            || self.terrain.value(p) == value
        {
            return false;
        }
        self.spread.change(self.terrain, p, value);
        self.events.flush = true;
        true
    }
    fn listener_distance_squared(&self, p: IVec3) -> f32 {
        self.listeners
            .iter()
            .map(|(_, eye)| {
                let d = *eye - p.as_vec3();
                d.x * d.x + d.y * d.y + d.z * d.z
            })
            .fold(f32::MAX, f32::min)
    }
    fn view_distance(&self, p: IVec3) -> f32 {
        self.listener_distance_squared(p).sqrt()
    }
    fn burnt(&mut self, p: IVec3, _debris: bool, pitch: Option<f32>) {
        let batch = (self.frame.age / 5.).floor() as u64;
        // Each view applies its own debris cap. Sounds likewise have one budget per player.
        self.events.effects.push((
            None,
            sc_world::blast::Effect::BurntDebris {
                cell: p.to_array(),
                batch,
            },
        ));
        for &(id, eye) in self.listeners {
            if sc_world::explosions::length(eye - p.as_vec3()) >= 16. {
                continue;
            }
            let entry = self.counts.entry(id).or_insert((batch, 0));
            if entry.0 != batch {
                *entry = (batch, 0);
            }
            if entry.1 >= 4 {
                continue;
            }
            entry.1 += 1;
            let pitch = pitch.unwrap_or_else(|| {
                -0.25
                    + 0.5
                        * self
                            .random
                            .entry(id)
                            .or_insert_with(|| Random::new(self.seed ^ 0x53495a ^ id as u32))
                            .unit()
            });
            self.events.effects.push((
                Some(id),
                sc_world::blast::Effect::Sound {
                    directory: "Audio/Sizzles".into(),
                    pitch,
                    position: p.as_vec3().to_array(),
                    minimum: 3.,
                },
            ));
        }
    }
}
fn sync(
    state: &mut State,
    chunks: &mut BTreeSet<[i32; 2]>,
    profiles: &Profiles,
    environment: &Environment<'_>,
) {
    let (added, removed) =
        terrain_changes::diff_loaded_chunks(environment.terrain, chunks, true, true);
    for key in removed {
        state.discard(key);
    }
    for key in added {
        let origin = IVec3::new(16 * key[0], 0, 16 * key[1]);
        for p in environment.terrain.chunks[&IVec2::from_array(key)].positions_of(104) {
            state.add(profiles, environment, origin + p, 1.);
        }
        chunks.insert(key);
    }
}
fn process(
    resources: Resources,
    listeners: Query<(&Identity, &PlayerProjection), With<Simulated>>,
) {
    let Resources {
        frame,
        rules,
        profiles,
        mut store,
        mut requests,
        mut events,
        mut terrain,
        mut spread,
    } = resources;
    *events = Events::default();
    if !frame.age.is_finite() || !frame.dt.is_finite() || frame.dt < 0. {
        events.error = Some("Fire clock must be finite and delta nonnegative".into());
        return;
    }
    // Position projections affect presentation budgets, never authoritative collision or health.
    let mut listeners: Vec<_> = if requests.0.iter().all(|op| !matches!(op, Operation::Update)) {
        Vec::new()
    } else {
        listeners
            .iter()
            .filter_map(|(identity, projection)| {
                let BodyId::Player(id) = identity.id else {
                    return None;
                };
                Some((id, Vec3::from_array(projection.0.position)))
            })
            .collect()
    };
    listeners.sort_by_key(|(id, _)| *id);
    let Store {
        state,
        chunks,
        audio_random,
        audio_counts,
    } = &mut *store;
    let mut state = state
        .take()
        .unwrap_or_else(|| State::new(rules.seed ^ 0x464952));
    let mut environment = Environment {
        terrain: &mut terrain,
        spread: &mut spread.0,
        listeners: &listeners,
        frame: &frame,
        seed: rules.seed,
        random: audio_random,
        counts: audio_counts,
        events: &mut events,
    };
    let mut results = Vec::new();
    for operation in std::mem::take(&mut requests.0) {
        let result = match operation {
            Operation::Update => {
                sync(&mut state, chunks, &profiles, &environment);
                state.update(&profiles, &mut environment, frame.age, frame.dt);
                false
            }
            Operation::Sync => {
                sync(&mut state, chunks, &profiles, &environment);
                false
            }
            Operation::Modified => {
                state.process_modified(&profiles, &mut environment);
                false
            }
            Operation::Changed(p) => {
                state.changed(&profiles, &environment, p);
                false
            }
            Operation::Ignite { cell, expand } => {
                state.ignite(&profiles, &mut environment, cell, expand)
            }
        };
        results.push(result);
    }
    store.state = Some(state);
    events.results = results;
}
fn run_schedule(world: &mut World, operation: Operation) -> Events {
    world.resource_mut::<Requests>().0 = vec![operation];
    world.run_schedule(FireStep);
    std::mem::take(&mut *world.resource_mut::<Events>())
}

pub(super) fn notify_terrain_changed(world: &mut World, cell: IVec3) -> Result<(), String> {
    if world.resource::<Publishing>().0 || world.resource::<Store>().state.is_none() {
        return Ok(());
    }
    run_schedule(world, Operation::Changed(cell))
        .error
        .map_or(Ok(()), Err)
}

pub(super) fn run_action(
    world: &mut World,
    loose_enabled: bool,
    operation: Operation,
) -> Result<bool, String> {
    if terrain_changes::accelerated_valid_clock(world) {
        let age = world.resource::<Frame>().age;
        let synced = matches!(operation, Operation::Update)
            && terrain_changes::chunks_synced(
                world.resource::<Terrain>(),
                &world.resource::<Store>().chunks,
            );
        if let Some(state) = world.resource_mut::<Store>().state.as_mut() {
            match &operation {
                Operation::Modified if !state.has_modified() => return Ok(false),
                Operation::Update if synced && !state.has_work() => {
                    state.advance_idle(age);
                    return Ok(false);
                }
                _ => {}
            }
        }
    }
    let events = run_schedule(world, operation);
    if let Some(error) = events.error {
        return Err(error);
    }
    if events.flush {
        // The fire step already notified its own state about these writes.
        let previous = std::mem::replace(&mut world.resource_mut::<Publishing>().0, true);
        let mut fault = None;
        terrain_changes::flush(world, loose_enabled, &mut fault);
        world.resource_mut::<Publishing>().0 = previous;
        if let Some(error) = fault {
            return Err(error);
        }
    }
    for (player, effect) in events.effects {
        if let Some(id) = player {
            world
                .resource_mut::<effects::Outbox>()
                .0
                .push((id, sc_world::protocol::ServerMessage::BlastEffect(effect)));
        } else {
            effects::publish_blast(world, effect)?;
        }
    }
    events
        .results
        .first()
        .copied()
        .ok_or_else(|| "Fire operation produced no result".into())
}

impl AuthorityWorld {
    pub fn terrain_fire(&self) -> &Store {
        self.world.resource::<Store>()
    }
    pub fn terrain_fire_mut(&mut self) -> Mut<'_, Store> {
        self.world.resource_mut::<Store>()
    }
    pub fn fire_publishing(&self) -> bool {
        self.world.resource::<Publishing>().0
    }
    pub fn has_terrain_fire(&self) -> bool {
        has_work(&self.world)
    }

    pub fn run_fire_action(
        &mut self,
        rules: Rules,
        loose_enabled: bool,
        operation: Operation,
    ) -> Result<bool, String> {
        self.prepare_terrain_actions(rules);
        run_action(&mut self.world, loose_enabled, operation)
    }
}

pub(super) fn has_work(world: &World) -> bool {
    let store = world.resource::<Store>();
    store.state.as_ref().is_some_and(State::has_work)
}

#[cfg(test)]
#[path = "fires_tests.rs"]
mod tests;
