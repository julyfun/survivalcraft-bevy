//! Ordered terrain fire scans, support reactions and per-listener burn budgets.
use super::{entities::*, *};
use crate::{
    fire::{Profiles, State, World as FireWorld},
    noise::Random,
};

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
    pub legacy: Vec<([i32; 3], f32)>,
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
    pub effects: Vec<(Option<PlayerId>, crate::blast::Effect)>,
    pub flush: bool,
    pub error: Option<String>,
}
pub struct Context<'a> {
    pub terrain: &'a mut Terrain,
    pub frame: Frame,
    pub rules: Rules,
}
pub struct Batch {
    pub operation: Operation,
    pub players: BTreeMap<PlayerId, crate::authority::Actor>,
}
pub struct Output {
    pub events: Events,
    pub players: BTreeMap<PlayerId, crate::authority::Actor>,
}
pub fn configure(app: &mut App) {
    app.init_resource::<Store>()
        .init_resource::<Publishing>()
        .init_resource::<Requests>()
        .init_resource::<Events>()
        .init_schedule(FireStep)
        .add_systems(FireStep, process)
        .add_systems(
            AuthorityStep,
            (queue_tick, process).chain().in_set(Phase::Fire),
        );
}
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
    spread: &'a mut crate::spread::Spread,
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
        if !(0..256).contains(&p.y)
            || !self.terrain.chunks.contains_key(&crate::terrain::key(p))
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
            crate::blast::Effect::BurntDebris {
                cell: p.to_array(),
                batch,
            },
        ));
        for &(id, eye) in self.listeners {
            if crate::explosions::length(eye - p.as_vec3()) >= 16. {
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
                crate::blast::Effect::Sound {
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
    let loaded: BTreeSet<_> = environment
        .terrain
        .chunks
        .keys()
        .map(IVec2::to_array)
        .collect();
    for key in chunks.difference(&loaded) {
        state.discard(*key);
    }
    for key in loaded.difference(chunks) {
        let origin = IVec3::new(16 * key[0], 0, 16 * key[1]);
        for p in environment.terrain.chunks[&IVec2::from_array(*key)].positions_of(104) {
            state.add(profiles, environment, origin + p, 1.);
        }
    }
    *chunks = loaded;
}
fn process(resources: Resources, listeners: Query<&PlayerProjection, With<Simulated>>) {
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
    let mut listeners: Vec<_> = listeners
        .iter()
        .map(|p| (p.0.id, Vec3::from_array(p.0.position)))
        .collect();
    listeners.sort_by_key(|(id, _)| *id);
    let Store {
        state,
        chunks,
        legacy,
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
                // Legacy expansion must precede generated-chunk registration.
                for (p, expand) in std::mem::take(legacy) {
                    let p = IVec3::from_array(p);
                    if environment.value(p) & 1023 == 104 {
                        state.add(&profiles, &environment, p, expand);
                    }
                }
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
    pub fn replace_fire_publication(&mut self, publishing: bool) -> bool {
        std::mem::replace(&mut self.world.resource_mut::<Publishing>().0, publishing)
    }
    pub fn has_terrain_fire(&self) -> bool {
        let store = self.terrain_fire();
        !store.legacy.is_empty() || store.state.as_ref().is_some_and(State::has_work)
    }

    pub fn fires(&mut self, context: Context<'_>, batch: Batch) -> Result<Output, String> {
        let mut owners = Vec::with_capacity(batch.players.len());
        for actor in batch.players.into_values() {
            owners.push((actor.view.id, actor.body.is_none()));
            spawn_player(&mut self.world, actor, true)?;
        }
        self.world.insert_resource(context.frame);
        self.world.insert_resource(context.rules);
        self.world.resource_mut::<Requests>().0 = vec![batch.operation];
        std::mem::swap(context.terrain, &mut self.world.resource_mut::<Terrain>());
        self.world.run_schedule(FireStep);
        std::mem::swap(context.terrain, &mut self.world.resource_mut::<Terrain>());
        let mut players = BTreeMap::new();
        for (id, cold) in owners {
            let (mut actor, _) = take_player(&mut self.world, id)?;
            if cold {
                actor.body = None;
            }
            players.insert(id, actor);
        }
        Ok(Output {
            events: std::mem::take(&mut *self.world.resource_mut::<Events>()),
            players,
        })
    }
}
#[cfg(test)]
#[path = "fires_tests.rs"]
mod tests;
