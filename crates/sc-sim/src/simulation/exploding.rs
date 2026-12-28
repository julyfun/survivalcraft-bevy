//! Ordered pressure fronts and postprocessing. Terrain callbacks yield at their
//! source locations; the queue and RNG remain in the shared ECS authority.
use super::{entities::*, *};
use sc_world::{
    explosions::{
        self as kernel, Dynamics, Grid, Kernel, Postprocess, ReadWorld, Request as BlastRequest,
    },
    inventory::Slot,
};
use bevy::ecs::schedule::SingleThreadedExecutor;

pub enum Action {
    Change(IVec3, u32),
    Drops(u32),
    Exposure(IVec3, f32),
    Ignite(IVec3, f32),
    Refresh,
}
pub struct Call {
    ticket: u64,
    action: Action,
    dynamics: Option<Dynamics>,
}
pub enum Feedback {
    Done,
    Drops(Vec<Slot>),
}
pub struct Resume {
    ticket: u64,
    feedback: Feedback,
    dynamics: Option<Dynamics>,
}
pub fn dispatch(mut call: Call, world: &mut impl kernel::World) -> Result<Resume, String> {
    let feedback = match call.action {
        Action::Change(p, value) => {
            world.change(p, value);
            Feedback::Done
        }
        Action::Drops(value) => Feedback::Drops(world.drops(value, 0, 0)),
        Action::Exposure(p, pressure) => {
            world.on_explosion(p, pressure);
            Feedback::Done
        }
        Action::Ignite(p, expand) => {
            world.ignite(p, expand);
            Feedback::Done
        }
        Action::Refresh => {
            world.refresh_dynamics(
                call.dynamics
                    .as_mut()
                    .ok_or("Explosion dynamics are missing")?,
            );
            Feedback::Done
        }
    };
    Ok(Resume {
        ticket: call.ticket,
        feedback,
        dynamics: call.dynamics,
    })
}
pub struct Output {
    pub post: Postprocess,
    pub processed: Vec<BlastRequest>,
    pub dynamics: Dynamics,
    pub kernel: Kernel,
}
#[derive(Resource)]
struct Runtime {
    state: kernel::State,
    active: bool,
    complete: bool,
    job: Option<Entity>,
    output: Option<Output>,
    terrain_changes: Vec<[i32; 3]>,
    ticket: u64,
}
impl Default for Runtime {
    fn default() -> Self {
        Self {
            state: kernel::State::new(0),
            active: false,
            complete: false,
            job: None,
            output: None,
            terrain_changes: Vec::new(),
            ticket: 0,
        }
    }
}
#[derive(Resource, Default)]
pub(super) struct DeferredBlasts(pub Vec<sc_world::furnace::ExplosionRequest>);

#[derive(Resource, Default)]
struct Input(Option<Resume>);
#[derive(Resource, Default)]
struct Reply(Option<Result<Option<Call>, String>>);
#[derive(ScheduleLabel, Clone, Debug, PartialEq, Eq, Hash)]
pub struct ExplosionStep;
pub fn configure(app: &mut App) {
    app.init_resource::<Runtime>()
        .init_resource::<DeferredBlasts>()
        .init_resource::<Input>()
        .init_resource::<Reply>()
        .init_schedule(ExplosionStep)
        .add_systems(ExplosionStep, advance)
        .edit_schedule(ExplosionStep, |s| {
            s.set_executor(SingleThreadedExecutor::new());
        });
}
struct TerrainView<'a>(&'a Terrain);
impl ReadWorld for TerrainView<'_> {
    fn read(&self, p: IVec3) -> u32 {
        self.0.value(p)
    }
}
#[derive(Clone, Copy)]
struct Point {
    p: IVec3,
    axis: i8,
}
#[derive(Clone, Copy)]
enum Destination {
    Current,
    Ahead,
    Delayed,
}
#[derive(Clone, Copy)]
enum Phase {
    Select,
    Seed,
    Level,
    Point,
    Neighbors,
    Rotate,
    Evaluate,
    Destroyed,
    Drops,
    Exposure,
    Exposed,
    Refresh,
    Finish,
    Done,
}
#[derive(Clone, Copy, PartialEq, Eq)]
enum Answer {
    Done,
    Drops,
    Dynamics,
}
impl Action {
    fn answer(&self) -> Answer {
        match self {
            Self::Drops(_) => Answer::Drops,
            Self::Refresh => Answer::Dynamics,
            _ => Answer::Done,
        }
    }
}
#[derive(Component)]
struct Job {
    kernel: Kernel,
    anchor: IVec3,
    listener: Vec3,
    dynamics: Option<Dynamics>,
    post: Postprocess,
    processed: Vec<BlastRequest>,
    phase: Phase,
    scan: usize,
    sound: bool,
    request: Option<BlastRequest>,
    visited: Grid<bool>,
    current: Vec<Point>,
    delayed: Vec<Point>,
    ahead: Vec<Point>,
    count: usize,
    iteration: usize,
    level: f32,
    minimum: f32,
    index: usize,
    neighbor: usize,
    pending: Point,
    destination: Destination,
    after: Phase,
    value: u32,
    pressure: f32,
    strength: f32,
    impulse: Vec3,
    exposures: Vec<(IVec3, kernel::Surrounding)>,
    exposure: usize,
    existing: usize,
    ticket: u64,
    expected: Option<(u64, Answer)>,
}
impl Job {
    fn new(
        mut state: kernel::State,
        dynamics: Dynamics,
        listener: Vec3,
        ticket: u64,
    ) -> Result<Self, String> {
        let anchor =
            IVec3::from_array(state.queued.first().ok_or("Explosion queue is empty")?.cell);
        let mut kernel = Kernel::new(anchor, 0);
        kernel.random = state.random;
        kernel.queued = std::mem::take(&mut state.queued);
        Ok(Self {
            kernel,
            anchor,
            listener,
            dynamics: Some(dynamics),
            post: Postprocess::default(),
            processed: Vec::new(),
            phase: Phase::Select,
            scan: 0,
            sound: false,
            request: None,
            visited: Grid::new(anchor, true),
            current: Vec::new(),
            delayed: Vec::new(),
            ahead: Vec::new(),
            count: 0,
            iteration: 0,
            level: 0.,
            minimum: 0.,
            index: 0,
            neighbor: 0,
            pending: Point {
                p: anchor,
                axis: -1,
            },
            destination: Destination::Current,
            after: Phase::Level,
            value: 0,
            pressure: 0.,
            strength: 0.,
            impulse: Vec3::ZERO,
            exposures: Vec::new(),
            exposure: 0,
            existing: 0,
            ticket,
            expected: None,
        })
    }
    fn accept(&mut self) {
        match self.destination {
            Destination::Current => self.current.push(self.pending),
            Destination::Ahead => self.ahead.push(self.pending),
            Destination::Delayed => self.delayed.push(self.pending),
        }
        self.visited.set(self.pending.p, true);
        self.phase = self.after;
    }
    fn receive(&mut self, resume: Option<Resume>) -> Result<Option<Vec<Slot>>, String> {
        if let Some((ticket, answer)) = self.expected {
            let resume = resume.ok_or("Explosion callback reply is missing")?;
            if resume.ticket != ticket {
                return Err("Explosion callback ticket differs".into());
            }
            let typed = matches!(
                (&resume.feedback, answer),
                (Feedback::Done, Answer::Done | Answer::Dynamics)
                    | (Feedback::Drops(_), Answer::Drops)
            );
            if !typed || resume.dynamics.is_some() != (answer == Answer::Dynamics) {
                return Err("Explosion callback reply type differs".into());
            }
            if let Some(dynamics) = resume.dynamics {
                self.dynamics = Some(dynamics);
            }
            self.expected = None;
            Ok(match resume.feedback {
                Feedback::Drops(drops) => Some(drops),
                Feedback::Done => None,
            })
        } else if resume.is_some() {
            Err("Unexpected explosion callback reply".into())
        } else {
            Ok(None)
        }
    }
    fn call(&mut self, action: Action) -> Result<Call, String> {
        self.ticket = self.ticket.wrapping_add(1);
        let answer = action.answer();
        self.expected = Some((self.ticket, answer));
        let dynamics = if answer == Answer::Dynamics {
            Some(
                self.dynamics
                    .take()
                    .ok_or("Explosion dynamics are missing")?,
            )
        } else {
            None
        };
        Ok(Call {
            ticket: self.ticket,
            action,
            dynamics,
        })
    }
    fn step(
        &mut self,
        world: &impl ReadWorld,
        propagation: kernel::Propagation,
        resume: Option<Resume>,
    ) -> Result<Option<Call>, String> {
        let mut drops = self.receive(resume)?;
        loop {
            let action = match self.phase {
                Phase::Select => {
                    let Some(request) = self.kernel.queued.get(self.scan) else {
                        self.existing = self
                            .dynamics
                            .as_ref()
                            .ok_or("Explosion dynamics are missing")?
                            .projectiles
                            .len();
                        self.post = self.kernel.particles(self.listener);
                        self.exposures = self.kernel.surrounding.ordered();
                        self.phase = Phase::Exposure;
                        continue;
                    };
                    if (IVec3::from_array(request.cell) - self.anchor)
                        .abs()
                        .max_element()
                        > 4
                    {
                        self.scan += 1;
                        continue;
                    }
                    let request = self.kernel.queued.remove(self.scan);
                    let center = IVec3::from_array(request.cell);
                    self.minimum = propagation.minimum(request.pressure);
                    self.request = Some(request);
                    self.phase = Phase::Seed;
                    Action::Change(center, 0)
                }
                Phase::Seed => {
                    let center = IVec3::from_array(
                        self.request
                            .as_ref()
                            .ok_or("Explosion request is missing")?
                            .cell,
                    );
                    self.visited = Grid::new(center, true);
                    self.current.clear();
                    self.delayed.clear();
                    self.ahead.clear();
                    self.count = 0;
                    self.iteration = 0;
                    self.pending = Point {
                        p: center,
                        axis: -1,
                    };
                    self.destination = Destination::Current;
                    self.after = Phase::Level;
                    self.phase = Phase::Evaluate;
                    continue;
                }
                Phase::Level => {
                    if self.current.is_empty() && self.delayed.is_empty() {
                        let request = self.request.take().ok_or("Explosion request is missing")?;
                        self.sound |= !request.silent;
                        self.processed.push(request);
                        self.phase = Phase::Select;
                        continue;
                    }
                    self.count += self.current.len();
                    self.iteration += 1;
                    let pressure = self
                        .request
                        .as_ref()
                        .ok_or("Explosion request is missing")?
                        .pressure;
                    self.level = propagation.pressure_at(
                        pressure,
                        self.count,
                        self.iteration,
                    );
                    self.index = 0;
                    self.phase = if self.level >= self.minimum {
                        Phase::Point
                    } else {
                        Phase::Rotate
                    };
                    continue;
                }
                Phase::Point => {
                    let Some(point) = self.current.get(self.index) else {
                        self.phase = Phase::Rotate;
                        continue;
                    };
                    self.kernel
                        .pressures
                        .set(point.p, self.level + self.kernel.pressures.get(point.p));
                    self.neighbor = 0;
                    self.phase = Phase::Neighbors;
                    continue;
                }
                Phase::Neighbors => {
                    if self.neighbor == 6 {
                        self.index += 1;
                        self.phase = Phase::Point;
                        continue;
                    }
                    let point = *self
                        .current
                        .get(self.index)
                        .ok_or("Explosion front point is missing")?;
                    let axis = (self.neighbor / 2) as i8;
                    let straight = point.axis < 0 || point.axis == axis;
                    let offset = [
                        IVec3::NEG_X,
                        IVec3::X,
                        IVec3::NEG_Y,
                        IVec3::Y,
                        IVec3::NEG_Z,
                        IVec3::Z,
                    ][self.neighbor];
                    self.neighbor += 1;
                    self.pending = Point {
                        p: point.p + offset,
                        axis: if straight { axis } else { -1 },
                    };
                    self.destination = if straight {
                        Destination::Ahead
                    } else {
                        Destination::Delayed
                    };
                    self.after = Phase::Neighbors;
                    self.phase = Phase::Evaluate;
                    continue;
                }
                Phase::Rotate => {
                    self.current.clear();
                    std::mem::swap(&mut self.current, &mut self.delayed);
                    std::mem::swap(&mut self.delayed, &mut self.ahead);
                    self.phase = Phase::Level;
                    continue;
                }
                Phase::Evaluate => {
                    let p = self.pending.p;
                    if self.visited.get(p) {
                        self.phase = self.after;
                        continue;
                    }
                    self.value = world.read(p);
                    if self.value & 1023 == 0 {
                        self.accept();
                        continue;
                    }
                    let hash = sc_core::noise::hash(
                        (p.x as u32)
                            .wrapping_add(913u32.wrapping_mul(p.y as u32))
                            .wrapping_add(217546u32.wrapping_mul(p.z as u32)),
                    ) % 100;
                    let mut multiplier = 1. + hash as f32 / 100.;
                    if hash.is_multiple_of(8) {
                        multiplier *= 3.;
                    }
                    let block = kernel::properties(self.value);
                    self.pressure = [
                        IVec3::NEG_X,
                        IVec3::X,
                        IVec3::NEG_Y,
                        IVec3::Y,
                        IVec3::NEG_Z,
                        IVec3::Z,
                    ]
                    .into_iter()
                    .map(|d| self.kernel.pressures.get(p + d))
                    .fold(0., |a, b| a + b);
                    self.strength = self.pressure / (block.resilience * multiplier).max(1.);
                    if self.strength > 1. {
                        self.phase = Phase::Destroyed;
                        Action::Change(p, 0)
                    } else {
                        let incendiary = self
                            .request
                            .as_ref()
                            .ok_or("Explosion request is missing")?
                            .incendiary;
                        self.kernel.surrounding.set(
                            p,
                            kernel::Surrounding {
                                pressure: self.pressure,
                                incendiary,
                            },
                        );
                        if block.collidable {
                            self.phase = self.after;
                        } else {
                            self.accept();
                        }
                        continue;
                    }
                }
                Phase::Destroyed => {
                    let chance = if self.strength > 5. { 0.95 } else { 0.75 };
                    if self.kernel.random.unit() < chance
                        && self.kernel.try_explode(self.pending.p, self.value)
                    {
                        self.accept();
                        continue;
                    }
                    self.impulse = self
                        .kernel
                        .impulse(
                            world,
                            self.pending.p.as_vec3() + Vec3::splat(0.5),
                            60.,
                            Some(2. * self.pressure),
                        )
                        .0;
                    self.phase = Phase::Drops;
                    Action::Drops(self.value)
                }
                Phase::Drops => {
                    let incendiary = self
                        .request
                        .as_ref()
                        .ok_or("Explosion request is missing")?
                        .incendiary;
                    self.kernel.debris_from_drops(
                        self.pending.p,
                        self.value,
                        self.pressure,
                        incendiary,
                        self.impulse,
                        drops.take().ok_or("Explosion drop reply is missing")?,
                    );
                    self.accept();
                    continue;
                }
                Phase::Exposure => {
                    let Some(&(p, exposure)) = self.exposures.get(self.exposure) else {
                        self.phase = Phase::Refresh;
                        continue;
                    };
                    self.value = world.read(p);
                    self.phase = Phase::Exposed;
                    Action::Exposure(p, exposure.pressure)
                }
                Phase::Exposed => {
                    let (p, exposure) = *self
                        .exposures
                        .get(self.exposure)
                        .ok_or("Explosion exposure is missing")?;
                    self.exposure += 1;
                    self.phase = Phase::Exposure;
                    let block = kernel::properties(self.value);
                    if block.fire_duration > 0.
                        && exposure.pressure / block.resilience > 0.2
                        && self.kernel.random.unit() < if exposure.incendiary { 0.5 } else { 0.2 }
                    {
                        let expand = if exposure.incendiary { 1. } else { 0.3 };
                        self.post.ignitions.push((p.to_array(), expand));
                        Action::Ignite(p, expand)
                    } else {
                        continue;
                    }
                }
                Phase::Refresh => {
                    self.phase = Phase::Finish;
                    Action::Refresh
                }
                Phase::Finish => {
                    let dynamics = self
                        .dynamics
                        .as_mut()
                        .ok_or("Explosion dynamics are missing")?;
                    self.kernel
                        .finish_post(world, self.sound, dynamics, &mut self.post);
                    dynamics.projectiles.splice(
                        self.existing..self.existing,
                        self.kernel.debris.iter().cloned(),
                    );
                    self.phase = Phase::Done;
                    continue;
                }
                Phase::Done => return Ok(None),
            };
            return self.call(action).map(Some);
        }
    }
}
fn advance(world: &mut World) {
    let resume = world.resource_mut::<Input>().0.take();
    let result = (|| -> Result<Option<Call>, String> {
        let runtime = world.resource::<Runtime>();
        if !runtime.active {
            return Err("No explosion batch is active".into());
        }
        if runtime.complete {
            return Ok(None);
        }
        let propagation = *world.resource::<kernel::Propagation>();
        let entity = runtime.job.ok_or("Explosion job is missing")?;
        let mut job = world
            .get_entity_mut(entity)
            .map_err(|_| "Explosion job was removed")?
            .take::<Job>()
            .ok_or("Explosion job component is missing")?;
        let result = job.step(&TerrainView(world.resource::<Terrain>()), propagation, resume);
        match result {
            Ok(None) => {
                let dynamics = job
                    .dynamics
                    .take()
                    .ok_or("Explosion dynamics are missing")?;
                let mut runtime = world.resource_mut::<Runtime>();
                runtime.state.random = job.kernel.random.clone();
                job.kernel.queued.append(&mut runtime.state.queued);
                runtime.state.queued = std::mem::take(&mut job.kernel.queued);
                runtime.ticket = job.ticket;
                runtime.complete = true;
                runtime.job = None;
                runtime.output = Some(Output {
                    post: job.post,
                    processed: job.processed,
                    dynamics,
                    kernel: job.kernel,
                });
                world.despawn(entity);
                Ok(None)
            }
            result => {
                world.entity_mut(entity).insert(job);
                result
            }
        }
    })();
    world.resource_mut::<Reply>().0 = Some(result);
}
#[derive(bevy::ecs::system::SystemParam)]
struct BlastBodies<'w, 's> {
    active: Query<'w, 's, (), With<Simulated>>,
    identities: Res<'w, Identities>,
    residents: ResMut<'w, residents::Registry>,
    catalog: Res<'w, Catalog>,
    space: ResMut<'w, SpatialIndex>,
    bodies: Query<
        'w,
        's,
        (
            &'static mut PhysicalBody,
            &'static mut Life,
            Option<&'static CreatureIdentity>,
            Has<BodyPending>,
        ),
    >,
    commands: Commands<'w, 's>,
}
impl BlastBodies<'_, '_> {
    fn prepare(
        &mut self,
        shake: Option<&kernel::Shake>,
        survival: Option<bool>,
    ) -> Result<(), String> {
        let order = self.identities.players.iter()
            .filter(|&(_, &e)| self.active.contains(e))
            .map(|(&id, entity)| (BodyId::Player(id), Some(entity)))
            .chain(
                self.residents
                    .0
                    .iter()
                    .map(|&id| (BodyId::Creature(id), self.identities.creatures.get(&id))),
            );
        for (id, entity) in order {
            let entity = entity.copied().ok_or("Blast body identity is missing")?;
            let (mut physical, mut life, creature, pending) = self
                .bodies
                .get_mut(entity)
                .map_err(|_| "Blast body is missing")?;
            let name = match id {
                BodyId::Player(_) => "Player",
                BodyId::Creature(_) => &creature.ok_or("Blast creature template is missing")?.model,
            };
            let body = &mut physical.body;
            body.profile = self
                .catalog
                .creatures
                .bodies
                .get(name)
                .copied()
                .unwrap_or_default();
            let position = Vec3::from_array(body.position);
            self.space.0.update(id, position);
            if pending {
                self.commands.entity(entity).remove::<BodyPending>();
            }
            if let Some(shake) = shake {
                body.shaking += shake.at(position);
            }
            if let Some(survival) = survival {
                // Admission used the health path with a zero amount; preserve initial
                // health state and leave actual damage to the pressure batch.
                life::injure(
                    &mut life,
                    0.,
                    matches!(id, BodyId::Player(_)) && !survival,
                    false,
                    "Blasted by explosion",
                );
            }
        }
        if survival.is_some() {
            self.residents.0.sort_unstable();
        }
        Ok(())
    }
}
fn prepare_blast_bodies(mut bodies: BlastBodies) -> Result<(), String> {
    bodies.prepare(None, None)
}
fn admit_blast(
    In((request, survival)): In<(BlastRequest, Option<bool>)>,
    mut bodies: BlastBodies,
    mut runtime: ResMut<Runtime>,
) -> Result<(), String> {
    let shake = (request.pressure > 0.).then(|| kernel::Shake::new(&request));
    bodies.prepare(shake.as_ref(), survival)?;
    if shake.is_some() {
        runtime.state.queued.push(request);
    }
    Ok(())
}
pub(super) fn admit_request(
    world: &mut World,
    request: BlastRequest,
    survival: Option<bool>,
) -> Result<(), String> {
    world
        .run_system_cached_with(admit_blast, (request, survival))
        .map_err(|error| format!("Blast admission failed: {error}"))?
}

pub(super) fn admit_deferred_blasts(
    world: &mut World,
    survival: Option<bool>,
) -> Result<bool, String> {
    let pending = std::mem::take(&mut world.resource_mut::<DeferredBlasts>().0);
    let admitted = !pending.is_empty();
    for entry in pending {
        admit_request(
            world,
            BlastRequest {
                cell: entry.cell,
                pressure: entry.pressure,
                incendiary: entry.incendiary,
                silent: false,
            },
            survival,
        )?;
    }
    world.resource_mut::<SaveRequest>().record(admitted);
    Ok(admitted)
}

pub(super) fn notify_terrain_changed(world: &mut World, cell: [i32; 3]) {
    let mut runtime = world.resource_mut::<Runtime>();
    if !runtime.terrain_changes.contains(&cell) {
        runtime.terrain_changes.push(cell);
    }
}

pub(super) fn apply_terrain_changes(world: &mut World, loose_enabled: bool) -> Result<(), String> {
    let changes = std::mem::take(&mut world.resource_mut::<Runtime>().terrain_changes);
    let mut fault = None;
    for change in changes {
        let cell = IVec3::from_array(change);
        support::update_shapes(world, cell, loose_enabled, &mut fault);
        for offset in [
            IVec3::NEG_X,
            IVec3::X,
            IVec3::NEG_Y,
            IVec3::Y,
            IVec3::NEG_Z,
            IVec3::Z,
        ] {
            let cell = cell + offset;
            let terrain = world.resource::<Terrain>();
            let value = terrain.value(cell);
            let block = kernel::properties(value);
            if (block.keg || block.detonator)
                && crate::blast::terrain_on_fire(terrain, cell)
                && let Err(error) = munitions::ignite_fuse(world, cell.to_array(), value)
            {
                fault = Some(error);
            }
        }
    }
    fault.map_or(Ok(()), Err)
}

impl AuthorityWorld {
    pub fn prepare_blast_bodies(&mut self) -> Result<(), String> {
        prepare_bodies(&mut self.world)
    }
    pub fn admit_blast(
        &mut self,
        request: BlastRequest,
        survival: Option<bool>,
    ) -> Result<(), String> {
        admit_request(&mut self.world, request, survival)
    }
    pub fn admit_deferred_blasts(&mut self, survival: Option<bool>) -> Result<bool, String> {
        admit_deferred_blasts(&mut self.world, survival)
    }

    pub fn deferred_blasts(&self) -> &[sc_world::furnace::ExplosionRequest] {
        &self.world.resource::<DeferredBlasts>().0
    }
    pub fn defer_blast(&mut self, request: sc_world::furnace::ExplosionRequest) {
        self.world.resource_mut::<DeferredBlasts>().0.push(request);
    }
    pub fn take_deferred_blasts(&mut self) -> Vec<sc_world::furnace::ExplosionRequest> {
        std::mem::take(&mut self.world.resource_mut::<DeferredBlasts>().0)
    }
    pub fn restore_deferred_blasts(
        &mut self,
        requests: Vec<sc_world::furnace::ExplosionRequest>,
    ) -> Result<(), String> {
        if requests.iter().any(|request| {
            let [x, y, z] = request.cell;
            !sc_core::is_valid_y(y)
                || x.unsigned_abs() > 1_000_000
                || z.unsigned_abs() > 1_000_000
                || !request.pressure.is_finite()
                || request.pressure <= 0.
        }) {
            return Err("Invalid saved explosion request".into());
        }
        self.world.resource_mut::<DeferredBlasts>().0 = requests;
        Ok(())
    }
    pub fn clear_deferred_blasts(&mut self) {
        self.world.resource_mut::<DeferredBlasts>().0.clear();
    }
    pub fn explosion_state(&self) -> &kernel::State {
        &self.world.resource::<Runtime>().state
    }
    pub fn has_explosions(&self) -> bool {
        has_work(&self.world)
    }
    pub fn restore_explosions(&mut self, state: kernel::State) -> Result<(), String> {
        if self.world.resource::<Runtime>().active {
            return Err("Cannot replace an active explosion batch".into());
        }
        if state
            .queued
            .iter()
            .any(|r| !r.pressure.is_finite() || r.pressure <= 0. || !sc_core::is_valid_y(r.cell[1]))
        {
            return Err("Invalid saved explosion queue".into());
        }
        let mut runtime = self.world.resource_mut::<Runtime>();
        runtime.state = state;
        runtime.terrain_changes.clear();
        Ok(())
    }
    pub fn take_explosion_terrain_changes(&mut self) -> Vec<[i32; 3]> {
        std::mem::take(&mut self.world.resource_mut::<Runtime>().terrain_changes)
    }
    pub fn queue_explosion(&mut self, request: BlastRequest, dynamics: &mut Dynamics) -> bool {
        self.world
            .resource_mut::<Runtime>()
            .state
            .add(request, dynamics)
    }
    pub fn explosion_begin(
        &mut self,
        dynamics: &mut Dynamics,
        listener: Vec3,
    ) -> Result<(), String> {
        begin(&mut self.world, dynamics, listener)
    }
    pub fn explosion_step(&mut self, resume: Option<Resume>) -> Result<Option<Call>, String> {
        step(&mut self.world, resume)
    }
    pub fn explosion_finish(&mut self) -> Result<Option<Output>, String> {
        finish(&mut self.world)
    }
}

pub(super) fn prepare_bodies(world: &mut World) -> Result<(), String> {
    world
        .run_system_cached(prepare_blast_bodies)
        .map_err(|error| format!("Blast body preparation failed: {error}"))?
}

pub(super) fn has_work(world: &World) -> bool {
    let runtime = world.resource::<Runtime>();
    runtime.active || !runtime.state.queued.is_empty()
}
pub(super) fn begin(
    world: &mut World,
    dynamics: &mut Dynamics,
    listener: Vec3,
) -> Result<(), String> {
    if world.resource::<Runtime>().active {
        return Err("Explosion batch is already active".into());
    }
    if !listener.is_finite() {
        return Err("Explosion listener must be finite".into());
    }
    let mut runtime = world.resource_mut::<Runtime>();
    runtime.active = true;
    runtime.complete = runtime.state.queued.is_empty();
    runtime.output = None;
    if runtime.complete {
        return Ok(());
    }
    let state = std::mem::replace(&mut runtime.state, kernel::State::new(0));
    let ticket = runtime.ticket;
    let job = Job::new(state, std::mem::take(dynamics), listener, ticket)?;
    let entity = world.spawn(job).id();
    world.resource_mut::<Runtime>().job = Some(entity);
    Ok(())
}
pub(super) fn step(world: &mut World, resume: Option<Resume>) -> Result<Option<Call>, String> {
    world.resource_mut::<Input>().0 = resume;
    world.run_schedule(ExplosionStep);
    world
        .resource_mut::<Reply>()
        .0
        .take()
        .ok_or("Explosion step produced no result")?
}
pub(super) fn finish(world: &mut World) -> Result<Option<Output>, String> {
    let mut runtime = world.resource_mut::<Runtime>();
    if !runtime.active || !runtime.complete {
        return Err("Explosion batch is not complete".into());
    }
    runtime.active = false;
    runtime.complete = false;
    Ok(runtime.output.take())
}

#[cfg(test)]
#[path = "exploding_tests.rs"]
mod tests;

/// Original standalone Kernel fixtures include zero/negative pressures that the
/// game queue and save decoder correctly reject. Only the fixture admission is
/// bypassed here; the exact production ECS solver handles every reference case.
pub fn seed_reference(simulation: &mut AuthorityWorld, state: kernel::State) {
    simulation.world.resource_mut::<Runtime>().state = state;
}
