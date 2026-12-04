//! Ordered projectile integration on real ECS bodies. Legacy side effects yield
//! synchronously; continuation data and entity identity remain in the authority world.
use super::weapons::ProjectileBody;
use super::*;
use crate::{
    explosions::{self, length, normalized, pow, random_direction},
    noise::Random,
    projectiles::{self as kernel, BodyHit, Effect, Lifecycle},
    terrain::RayHit,
};
use bevy::ecs::schedule::SingleThreadedExecutor;

pub enum Action {
    Ready(IVec3),
    BodyRay {
        start: Vec3,
        end: Vec3,
    },
    HitAs {
        terrain: Option<RayHit>,
        body: Option<BodyHit>,
    },
    HitBy(RayHit),
    Attack {
        id: u64,
        point: Vec3,
        direction: Vec3,
        power: f32,
        owner: Option<u64>,
    },
    CanBurn(u64),
    Burn {
        id: u64,
        duration: f32,
        owner: Option<u64>,
    },
    Destroy(IVec3),
    Ignite(IVec3),
    Pickable {
        value: u32,
        position: [f32; 3],
        stuck: Option<[f32; 16]>,
    },
    Effect(Effect),
}
#[derive(Clone, Copy, PartialEq, Eq)]
enum Answer {
    Done,
    Bool,
    Body,
    HitAs,
    HitBy,
}
impl Action {
    fn answer(&self) -> Answer {
        match self {
            Self::Ready(_) | Self::CanBurn(_) => Answer::Bool,
            Self::BodyRay { .. } => Answer::Body,
            Self::HitAs { .. } => Answer::HitAs,
            Self::HitBy(_) => Answer::HitBy,
            _ => Answer::Done,
        }
    }
}
pub enum Feedback {
    Done,
    Bool(bool),
    Body(Option<BodyHit>),
}
pub struct Resume {
    ticket: u64,
    projectile: Option<ProjectileBody>,
    feedback: Feedback,
}
pub struct Call {
    ticket: u64,
    projectile: Option<ProjectileBody>,
    action: Action,
}
pub type Signal = Option<Call>;
/// The adapter preserves every original hook location, including the two mutable
/// projectile hooks. Only collision snapshots are copied; bodies move by ownership.
pub fn dispatch(mut call: Call, world: &mut impl kernel::World) -> Result<Resume, String> {
    let feedback = match call.action {
        Action::Ready(p) => Feedback::Bool(world.ready(p)),
        Action::BodyRay { start, end } => Feedback::Body(world.body_ray(start, end)),
        Action::HitAs { terrain, body } => Feedback::Bool(
            world.on_hit_as(
                terrain.as_ref(),
                body.as_ref(),
                &mut call
                    .projectile
                    .as_mut()
                    .ok_or("Projectile hit owner is missing")?
                    .state,
            ),
        ),
        Action::HitBy(hit) => {
            world.on_hit_by(
                &hit,
                &mut call
                    .projectile
                    .as_mut()
                    .ok_or("Projectile hit owner is missing")?
                    .state,
            );
            Feedback::Done
        }
        Action::Attack {
            id,
            point,
            direction,
            power,
            owner,
        } => {
            world.attack(id, point, direction, power, owner);
            Feedback::Done
        }
        Action::CanBurn(id) => Feedback::Bool(world.can_burn_body(id)),
        Action::Burn {
            id,
            duration,
            owner,
        } => {
            world.burn_body(id, duration, owner);
            Feedback::Done
        }
        Action::Destroy(p) => {
            world.destroy(p);
            Feedback::Done
        }
        Action::Ignite(p) => {
            world.ignite(p, 1.);
            Feedback::Done
        }
        Action::Pickable {
            value,
            position,
            stuck,
        } => {
            world.pickable(value, position, stuck);
            Feedback::Done
        }
        Action::Effect(effect) => {
            world.effect(effect);
            Feedback::Done
        }
    };
    Ok(Resume {
        ticket: call.ticket,
        projectile: call.projectile,
        feedback,
    })
}
#[derive(Clone, Copy)]
enum NoiseNext {
    Contact,
    Water,
}
#[derive(Clone, Copy)]
enum Stage {
    Start,
    Ready,
    BodyRay,
    HitAs,
    SelectContact,
    BodyBurnQuery,
    BodyBurn,
    BodyBounce,
    HitBy,
    DestroyImpact,
    IgniteHit,
    IgniteRays(u8),
    Impact,
    Bounce,
    HitNoise,
    NoiseAck(NoiseNext),
    Contact,
    Dropped,
    Integrate,
    Trail,
    TrailPosition,
    Water,
    SplashSound,
    SplashNoise,
    SetWater,
    Magma,
    MagmaSound,
    MagmaExplode,
    Fire,
    FireExplode,
    Done,
}
struct Flight {
    stage: Stage,
    block: u32,
    position: Vec3,
    velocity: Vec3,
    angular: Vec3,
    next: Vec3,
    body: Option<BodyHit>,
    terrain: Option<RayHit>,
    disintegrates: bool,
    stuck: Option<Vec3>,
    target: u32,
    speed: f32,
    ignite_start: Vec3,
    water: bool,
}
impl Default for Flight {
    fn default() -> Self {
        Self {
            stage: Stage::Start,
            block: 0,
            position: Vec3::ZERO,
            velocity: Vec3::ZERO,
            angular: Vec3::ZERO,
            next: Vec3::ZERO,
            body: None,
            terrain: None,
            disintegrates: false,
            stuck: None,
            target: 0,
            speed: 0.,
            ignite_start: Vec3::ZERO,
            water: false,
        }
    }
}
enum Step {
    Call(Action),
    Finished(Lifecycle),
}
fn boolean(feedback: &mut Option<Feedback>) -> Result<bool, String> {
    match feedback.take() {
        Some(Feedback::Bool(v)) => Ok(v),
        _ => Err("Projectile boolean reply is missing".into()),
    }
}
fn ray(terrain: &Terrain, start: Vec3, end: Vec3, collidable: bool) -> Option<RayHit> {
    crate::raycast::segment_matching(terrain, start, end, |v| {
        !collidable || terrain.collidable[(v & 1023) as usize]
    })
}
impl Flight {
    fn noise(&mut self, p: &kernel::Projectile, time: f64, next: NoiseNext) -> Option<Step> {
        if time - p.last_noise > 0.5 {
            self.stage = Stage::NoiseAck(next);
            Some(Step::Call(Action::Effect(Effect::Noise {
                position: Vec3::from_array(p.position),
            })))
        } else {
            None
        }
    }
    fn explosion(p: &kernel::Projectile) -> Option<Step> {
        let props = explosions::properties(p.value);
        let pressure = props.pressure[((p.value >> 14) & 15) as usize];
        (pressure > 0.).then(|| {
            Step::Call(Action::Effect(Effect::Explosion(explosions::Request {
                cell: Vec3::from_array(p.position).floor().as_ivec3().to_array(),
                pressure,
                incendiary: props.incendiary,
                silent: false,
            })))
        })
    }
    fn advance(
        &mut self,
        p: &mut kernel::Projectile,
        profiles: &kernel::Profiles,
        random: &mut Random,
        terrain: &Terrain,
        clock: (f64, f32),
        mut feedback: Option<Feedback>,
    ) -> Result<Step, String> {
        let (time, dt) = clock;
        loop {
            match self.stage {
                Stage::Start => {
                    if p.removed {
                        return Ok(Step::Finished(Lifecycle::Retire));
                    }
                    self.block = p.value;
                    if time - p.creation_time > 40. {
                        p.removed = true;
                    }
                    self.stage = Stage::Ready;
                    return Ok(Step::Call(Action::Ready(
                        Vec3::from_array(p.position).floor().as_ivec3(),
                    )));
                }
                Stage::Ready => {
                    if !boolean(&mut feedback)? {
                        p.no_chunk = true;
                        if let Some(trail) = &mut p.trail {
                            trail.stopped = true;
                        }
                        return Ok(Step::Finished(Lifecycle::Keep));
                    }
                    p.no_chunk = false;
                    self.position = Vec3::from_array(p.position);
                    self.velocity = Vec3::from_array(p.velocity);
                    self.angular = Vec3::from_array(p.angular);
                    self.next = self.position + self.velocity * dt;
                    let tip = normalized(self.velocity) * profiles.get(self.block).tip;
                    self.stage = Stage::BodyRay;
                    return Ok(Step::Call(Action::BodyRay {
                        start: self.position + tip,
                        end: self.next + tip,
                    }));
                }
                Stage::BodyRay => {
                    self.body = match feedback.take() {
                        Some(Feedback::Body(body)) => body,
                        _ => return Err("Projectile body-ray reply is missing".into()),
                    };
                    let tip = normalized(self.velocity) * profiles.get(self.block).tip;
                    self.terrain = ray(terrain, self.position + tip, self.next + tip, true);
                    self.disintegrates = profiles.get(self.block).disintegrates;
                    if self.terrain.is_some() || self.body.is_some() {
                        self.stage = Stage::HitAs;
                        return Ok(Step::Call(Action::HitAs {
                            terrain: self.terrain,
                            body: self.body,
                        }));
                    }
                    self.stage = Stage::SelectContact;
                }
                Stage::HitAs => {
                    self.disintegrates |= boolean(&mut feedback)?;
                    p.removed |= self.disintegrates;
                    self.velocity = Vec3::from_array(p.velocity);
                    self.angular = Vec3::from_array(p.angular);
                    self.stage = Stage::SelectContact;
                }
                Stage::SelectContact => {
                    if let Some(hit) = self
                        .body
                        .filter(|b| self.terrain.is_none_or(|t| b.distance < t.distance))
                    {
                        self.stage = Stage::BodyBurnQuery;
                        if length(self.velocity) > 10. {
                            return Ok(Step::Call(Action::Attack {
                                id: hit.id,
                                point: hit.point,
                                direction: normalized(self.velocity),
                                power: profiles.get(self.block).power
                                    [((p.value >> 14) & 15) as usize],
                                owner: p.owner,
                            }));
                        }
                    } else if let Some(hit) = self.terrain {
                        self.target = terrain.value(hit.cell);
                        self.speed = length(self.velocity);
                        self.stage = Stage::HitBy;
                        return Ok(Step::Call(Action::HitBy(hit)));
                    } else {
                        self.stage = Stage::Contact;
                    }
                }
                Stage::BodyBurnQuery => {
                    self.stage = Stage::BodyBounce;
                    if p.incendiary
                        && let Some(hit) = self.body
                    {
                        self.stage = Stage::BodyBurn;
                        return Ok(Step::Call(Action::CanBurn(hit.id)));
                    }
                }
                Stage::BodyBurn => {
                    self.stage = Stage::BodyBounce;
                    if boolean(&mut feedback)?
                        && let Some(hit) = self.body
                    {
                        return Ok(Step::Call(Action::Burn {
                            id: hit.id,
                            duration: 6. + 2. * random.unit(),
                            owner: p.owner,
                        }));
                    }
                }
                Stage::BodyBounce => {
                    self.next = self.position;
                    self.velocity *= -0.05;
                    self.velocity += random_direction(random) * (0.33 * length(self.velocity));
                    self.angular *= -0.05;
                    self.stage = Stage::Contact;
                }
                Stage::HitBy => {
                    self.velocity = Vec3::from_array(p.velocity);
                    self.angular = Vec3::from_array(p.angular);
                    self.stage = Stage::IgniteHit;
                    if self.speed > 10.
                        && random.unit() > profiles.get(self.target).resilience
                        && let Some(hit) = self.terrain
                    {
                        self.stage = Stage::DestroyImpact;
                        return Ok(Step::Call(Action::Destroy(hit.cell)));
                    }
                }
                Stage::DestroyImpact => {
                    self.stage = Stage::IgniteHit;
                    return Ok(Step::Call(Action::Effect(Effect::Impact {
                        value: self.target,
                        position: self.position,
                    })));
                }
                Stage::IgniteHit => {
                    self.stage = Stage::Impact;
                    if p.incendiary
                        && let Some(hit) = self.terrain
                    {
                        self.stage = Stage::IgniteRays(0);
                        return Ok(Step::Call(Action::Ignite(hit.cell)));
                    }
                }
                Stage::IgniteRays(i) => {
                    if i == 8 {
                        self.stage = Stage::Impact;
                        continue;
                    }
                    if i == 0 {
                        self.ignite_start = self.position - normalized(self.velocity) * 0.75;
                    }
                    let direction = if i == 0 {
                        normalized(self.velocity)
                    } else {
                        random_direction(random) * 1.5
                    };
                    self.stage = Stage::IgniteRays(i + 1);
                    if let Some(hit) = ray(
                        terrain,
                        self.ignite_start,
                        self.ignite_start + direction,
                        false,
                    ) {
                        return Ok(Step::Call(Action::Ignite(hit.cell)));
                    }
                }
                Stage::Impact => {
                    self.stage = Stage::Bounce;
                    if self.speed > 5. {
                        return Ok(Step::Call(Action::Effect(Effect::Impact {
                            value: self.target,
                            position: self.position,
                        })));
                    }
                }
                Stage::Bounce => {
                    let hit = self
                        .terrain
                        .ok_or("Projectile terrain contact is missing")?;
                    if profiles.get(self.block).stickable
                        && self.speed > 10.
                        && random.unit() < profiles.get(self.target).stick_probability
                    {
                        let direction = normalized(self.velocity);
                        let depth = 0.1 + 0.1 * ((self.speed - 15.) / 20.).clamp(0., 1.);
                        self.stuck =
                            Some(self.position + direction * hit.distance + direction * depth);
                    } else {
                        self.next = self.position;
                        self.velocity *= match hit.face {
                            1 | 3 => Vec3::new(-0.3, 0.3, 0.3),
                            4 | 5 => Vec3::new(0.3, -0.3, 0.3),
                            _ => Vec3::new(0.3, 0.3, -0.3),
                        };
                        let speed = length(self.velocity);
                        let direction = random_direction(random);
                        let size = speed / 6. + (speed / 3. - speed / 6.) * random.unit();
                        self.velocity = normalized(self.velocity + direction * size) * speed;
                        self.angular *= -0.3;
                    }
                    self.stage = Stage::HitNoise;
                }
                Stage::HitNoise => {
                    self.stage = Stage::Contact;
                    if let Some(step) = self.noise(p, time, NoiseNext::Contact) {
                        return Ok(step);
                    }
                }
                Stage::NoiseAck(next) => {
                    p.last_noise = time;
                    self.stage = match next {
                        NoiseNext::Contact => Stage::Contact,
                        NoiseNext::Water => Stage::SetWater,
                    };
                }
                Stage::Contact => {
                    self.stage = Stage::Integrate;
                    if self.terrain.is_some() || self.body.is_some() {
                        if self.disintegrates {
                            return Ok(Step::Call(Action::Effect(Effect::Debris {
                                value: p.value,
                                position: Vec3::from_array(p.position),
                            })));
                        } else if !p.removed && (self.stuck.is_some() || length(self.velocity) < 1.)
                        {
                            match p.stop {
                                0 => {
                                    let value = crate::item_damage::damage(p.value, 1);
                                    if value != 0 {
                                        self.stage = Stage::Dropped;
                                        return Ok(Step::Call(Action::Pickable {
                                            value,
                                            position: if self.stuck.is_some() {
                                                p.position
                                            } else {
                                                self.position.to_array()
                                            },
                                            stuck: self.stuck.map(|position| {
                                                kernel::align_matrix(position, self.velocity)
                                            }),
                                        }));
                                    }
                                    p.removed = true;
                                }
                                1 => p.removed = true,
                                _ => {}
                            }
                        }
                    }
                }
                Stage::Dropped => {
                    p.removed = true;
                    self.stage = Stage::Integrate;
                }
                Stage::Integrate => {
                    let damping = pow(
                        if p.water {
                            0.001
                        } else {
                            profiles.get(self.block).damping
                        },
                        dt,
                    );
                    self.velocity.y += -10. * dt;
                    self.velocity *= damping;
                    self.angular *= damping;
                    p.velocity = self.velocity.to_array();
                    p.angular = self.angular.to_array();
                    p.position = self.next.to_array();
                    p.rotation = (Vec3::from_array(p.rotation) + self.angular * dt).to_array();
                    self.stage = Stage::Trail;
                }
                Stage::Trail => {
                    self.stage = Stage::Water;
                    if p.trail.is_some() {
                        self.stage = Stage::TrailPosition;
                        return Ok(Step::Call(Action::Effect(Effect::Trail {
                            id: p.id,
                            stopped: false,
                        })));
                    }
                }
                Stage::TrailPosition => {
                    if let Some(trail) = &mut p.trail {
                        let offset = Vec3::from_array(trail.offset);
                        trail.position = (self.next
                            + if offset != Vec3::ZERO {
                                kernel::rotate_offset(offset, Vec3::from_array(p.rotation))
                            } else {
                                Vec3::ZERO
                            })
                        .to_array();
                        if p.water {
                            trail.stopped = true;
                        }
                    }
                    self.stage = Stage::Water;
                }
                Stage::Water => {
                    self.water = crate::fluids::is_water(
                        (terrain.value(self.next.floor().as_ivec3()) & 1023) as u16,
                    );
                    self.stage = Stage::SetWater;
                    if p.water != self.water && self.water {
                        let x = self.velocity.x + self.velocity.z;
                        let horizontal = (x * x + x * x).sqrt();
                        if horizontal > 6. && horizontal > 4. * self.velocity.y.abs() {
                            self.velocity *= 0.5;
                            self.velocity.y *= -1.;
                            self.water = false;
                        } else {
                            self.velocity *= 0.2;
                        }
                        p.velocity = self.velocity.to_array();
                        if let Some((surface, _)) =
                            crate::fluids::surface(terrain, self.next.floor().as_ivec3())
                        {
                            self.stage = Stage::SplashSound;
                            return Ok(Step::Call(Action::Effect(Effect::Splash {
                                magma: false,
                                position: Vec3::new(self.next.x, surface, self.next.z),
                            })));
                        }
                    }
                }
                Stage::SplashSound => {
                    self.stage = Stage::SplashNoise;
                    return Ok(Step::Call(Action::Effect(Effect::Sound {
                        kind: "splash",
                        pitch: -0.2 + 0.4 * random.unit(),
                        position: self.next,
                    })));
                }
                Stage::SplashNoise => {
                    self.stage = Stage::SetWater;
                    if let Some(step) = self.noise(p, time, NoiseNext::Water) {
                        return Ok(step);
                    }
                }
                Stage::SetWater => {
                    p.water = self.water;
                    self.stage = Stage::Magma;
                }
                Stage::Magma => {
                    self.stage = Stage::Fire;
                    if terrain.value(self.next.floor().as_ivec3()) & 1023 == 92 {
                        self.stage = Stage::MagmaSound;
                        return Ok(Step::Call(Action::Effect(Effect::Splash {
                            magma: true,
                            position: self.next,
                        })));
                    }
                }
                Stage::MagmaSound => {
                    self.stage = Stage::MagmaExplode;
                    return Ok(Step::Call(Action::Effect(Effect::Sound {
                        kind: "sizzle",
                        pitch: -0.2 + 0.4 * random.unit(),
                        position: self.next,
                    })));
                }
                Stage::MagmaExplode => {
                    p.removed = true;
                    self.stage = Stage::Fire;
                    if let Some(step) = Self::explosion(p) {
                        return Ok(step);
                    }
                }
                Stage::Fire => {
                    let sample = Vec3::new(self.next.x, self.next.y + 0.1, self.next.z)
                        .floor()
                        .as_ivec3();
                    self.stage = Stage::Done;
                    if kernel::periodic(time, dt, (p.id % 100) as f64 / 100.)
                        && (crate::blast::terrain_on_fire(terrain, sample)
                            || crate::blast::terrain_on_fire(terrain, sample - IVec3::Y))
                    {
                        self.stage = Stage::FireExplode;
                        return Ok(Step::Call(Action::Effect(Effect::Sound {
                            kind: "sizzle",
                            pitch: -0.2 + 0.4 * random.unit(),
                            position: self.next,
                        })));
                    }
                }
                Stage::FireExplode => {
                    p.removed = true;
                    self.stage = Stage::Done;
                    if let Some(step) = Self::explosion(p) {
                        return Ok(step);
                    }
                }
                Stage::Done => return Ok(Step::Finished(Lifecycle::Keep)),
            }
        }
    }
}
/// Canonical insertion order. Physics, weapons and bomb timers share these entities.
#[derive(Resource, Default)]
pub(crate) struct Registry {
    pub(crate) order: Vec<Entity>,
    pub(crate) next_order: usize,
}
impl Registry {
    pub(crate) fn insert(&mut self, entity: Entity, order: usize) {
        self.order.push(entity);
        self.next_order = self.next_order.max(order + 1);
    }
}
#[derive(Resource)]
struct RandomStream(Random);
impl Default for RandomStream {
    fn default() -> Self {
        Self(Random::new(0))
    }
}
#[derive(Default)]
enum Pass {
    #[default]
    Walk,
    RetireTrail,
    RetireNotice,
    Complete,
}
#[derive(Resource, Default)]
struct Runtime {
    active: bool,
    time: f64,
    dt: f32,
    order: Vec<Entity>,
    index: usize,
    flight: Flight,
    retired: Vec<Entity>,
    retire_index: usize,
    pass: Pass,
    ticket: u64,
    expected: Option<(u64, Answer)>,
}
#[derive(Resource, Default)]
struct Request(Option<Resume>);
#[derive(Resource, Default)]
struct Reply(Option<Result<Signal, String>>);
#[derive(ScheduleLabel, Clone, Debug, PartialEq, Eq, Hash)]
pub struct ProjectileStep;
pub fn configure(app: &mut App) {
    app.init_resource::<Registry>()
        .init_resource::<super::weapons::Launcher>()
        .init_resource::<RandomStream>()
        .init_resource::<Runtime>()
        .init_resource::<Request>()
        .init_resource::<Reply>()
        .init_schedule(ProjectileStep)
        .add_systems(ProjectileStep, advance)
        .edit_schedule(ProjectileStep, |schedule| {
            schedule.set_executor(SingleThreadedExecutor::new());
        });
}
fn advance_inner(
    world: &mut World,
    runtime: &mut Runtime,
    random: &mut Random,
    terrain: &Terrain,
    profiles: &kernel::Profiles,
    resume: Option<Resume>,
) -> Result<Signal, String> {
    if !runtime.active {
        return Err("No projectile frame is active".into());
    }
    let mut feedback = None;
    if let Some((ticket, answer)) = runtime.expected {
        let resume = resume.ok_or("Projectile callback reply is missing")?;
        if resume.ticket != ticket {
            return Err("Projectile callback ticket differs".into());
        }
        let typed = match answer {
            Answer::Done | Answer::HitBy => matches!(resume.feedback, Feedback::Done),
            Answer::Bool | Answer::HitAs => matches!(resume.feedback, Feedback::Bool(_)),
            Answer::Body => matches!(resume.feedback, Feedback::Body(_)),
        };
        if !typed || resume.projectile.is_some() != matches!(answer, Answer::HitAs | Answer::HitBy)
        {
            return Err("Projectile callback reply type differs".into());
        }
        if let Some(projectile) = resume.projectile {
            let entity = *runtime
                .order
                .get(runtime.index)
                .ok_or("Projectile callback entity is missing")?;
            world
                .get_entity_mut(entity)
                .map_err(|_| "Projectile callback entity was removed")?
                .insert(projectile);
        }
        feedback = Some(resume.feedback);
        runtime.expected = None;
    } else if resume.is_some() {
        return Err("Unexpected projectile callback reply".into());
    }
    loop {
        let action = match runtime.pass {
            Pass::Walk => {
                let Some(&entity) = runtime.order.get(runtime.index) else {
                    runtime.pass = Pass::RetireTrail;
                    continue;
                };
                let mut projectile = world
                    .get_mut::<ProjectileBody>(entity)
                    .ok_or("Projectile body is missing")?;
                match runtime.flight.advance(
                    &mut projectile.state,
                    profiles,
                    random,
                    terrain,
                    (runtime.time, runtime.dt),
                    feedback.take(),
                )? {
                    Step::Call(action) => action,
                    Step::Finished(lifecycle) => {
                        if lifecycle == Lifecycle::Retire {
                            runtime.retired.push(entity);
                        }
                        runtime.index += 1;
                        runtime.flight = Flight::default();
                        continue;
                    }
                }
            }
            Pass::RetireTrail => {
                let Some(&entity) = runtime.retired.get(runtime.retire_index) else {
                    runtime.pass = Pass::Complete;
                    continue;
                };
                runtime.pass = Pass::RetireNotice;
                let p = &world
                    .get::<ProjectileBody>(entity)
                    .ok_or("Retired projectile body is missing")?
                    .state;
                if p.trail.is_none() {
                    continue;
                }
                Action::Effect(Effect::Trail {
                    id: p.id,
                    stopped: true,
                })
            }
            Pass::RetireNotice => {
                let entity = *runtime
                    .retired
                    .get(runtime.retire_index)
                    .ok_or("Retired projectile order is missing")?;
                let id = world
                    .get::<ProjectileBody>(entity)
                    .ok_or("Retired projectile body is missing")?
                    .state
                    .id;
                world
                    .resource_mut::<super::weapons::Launcher>()
                    .bombs
                    .remove(&id);
                runtime.retire_index += 1;
                runtime.pass = Pass::RetireTrail;
                Action::Effect(Effect::Removed { id })
            }
            Pass::Complete => return Ok(None),
        };
        runtime.ticket = runtime.ticket.wrapping_add(1);
        let answer = action.answer();
        runtime.expected = Some((runtime.ticket, answer));
        let projectile = if matches!(answer, Answer::HitAs | Answer::HitBy) {
            let entity = *runtime
                .order
                .get(runtime.index)
                .ok_or("Projectile hit entity is missing")?;
            Some(
                world
                    .get_entity_mut(entity)
                    .map_err(|_| "Projectile hit entity was removed")?
                    .take::<ProjectileBody>()
                    .ok_or("Projectile hit component is missing")?,
            )
        } else {
            None
        };
        return Ok(Some(Call {
            ticket: runtime.ticket,
            projectile,
            action,
        }));
    }
}
fn advance(world: &mut World) {
    let resume = world.resource_mut::<Request>().0.take();
    let profiles = world.resource::<kernel::Profiles>().clone();
    let result = world.resource_scope(|world, mut runtime: Mut<Runtime>| {
        world.resource_scope(|world, mut random: Mut<RandomStream>| {
            world.resource_scope(|world, terrain: Mut<Terrain>| {
                advance_inner(
                    world,
                    &mut runtime,
                    &mut random.0,
                    &terrain,
                    &profiles,
                    resume,
                )
            })
        })
    });
    world.resource_mut::<Reply>().0 = Some(result);
}
pub(super) fn begin(world: &mut World, time: f64, dt: f32) -> Result<(), String> {
    if !time.is_finite() || !dt.is_finite() || dt < 0. {
        return Err("Invalid projectile frame clock".into());
    }
    if world.resource::<Runtime>().active {
        return Err("Projectile frame is already active".into());
    }
    let order = world.resource::<Registry>().order.clone();
    if order
        .iter()
        .any(|&e| world.get::<ProjectileBody>(e).is_none())
    {
        return Err("Resident projectile component is missing".into());
    }
    let ticket = world.resource::<Runtime>().ticket;
    *world.resource_mut::<Runtime>() = Runtime {
        active: true,
        time,
        dt,
        order,
        ticket,
        ..Default::default()
    };
    Ok(())
}
pub(super) fn step(world: &mut World, resume: Option<Resume>) -> Result<Signal, String> {
    world.resource_mut::<Request>().0 = resume;
    world.run_schedule(ProjectileStep);
    world
        .resource_mut::<Reply>()
        .0
        .take()
        .ok_or("Projectile step produced no result")?
}
pub(super) fn finish(world: &mut World) -> Result<(), String> {
    let runtime = world.resource::<Runtime>();
    if !runtime.active || !matches!(runtime.pass, Pass::Complete) || runtime.expected.is_some() {
        return Err("Projectile frame is not complete".into());
    }
    let retired: BTreeSet<_> = runtime.retired.iter().copied().collect();
    for &entity in &retired {
        world.despawn(entity);
    }
    world
        .resource_mut::<Registry>()
        .order
        .retain(|e| !retired.contains(e));
    let ticket = world.resource::<Runtime>().ticket;
    *world.resource_mut::<Runtime>() = Runtime {
        ticket,
        ..Default::default()
    };
    Ok(())
}
impl AuthorityWorld {
    pub fn flight_begin(&mut self, time: f64, dt: f32) -> Result<(), String> {
        begin(&mut self.world, time, dt)
    }
    pub fn flight_step(&mut self, resume: Option<Resume>) -> Result<Signal, String> {
        step(&mut self.world, resume)
    }
    pub fn flight_finish(&mut self) -> Result<(), String> {
        finish(&mut self.world)
    }
    pub fn has_projectiles(&self) -> bool {
        has_projectiles(&self.world)
    }
    #[cfg(test)]
    pub fn projectile_count(&self) -> usize {
        self.world.resource::<Registry>().order.len()
    }
    pub fn projectiles(&self) -> impl Iterator<Item = &kernel::Projectile> {
        projectiles(&self.world)
    }
    /// Immutable save/oracle projection; never used as live simulation ownership.
    pub fn projectile_snapshot(&self) -> kernel::State {
        kernel::State {
            random: self.projectile_random().clone(),
            items: self.projectiles().cloned().collect(),
        }
    }
    pub fn saved_projectiles(&self) -> Vec<kernel::SavedProjectile> {
        self.projectiles()
            .map(kernel::SavedProjectile::from)
            .collect()
    }
    pub fn projectile_random(&self) -> &Random {
        &self.world.resource::<RandomStream>().0
    }
    pub fn projectile_next(&self) -> u64 {
        self.world.resource::<super::weapons::Launcher>().next
    }
    pub fn restore_projectiles(
        &mut self,
        state: kernel::State,
        next: u64,
        bombs: BTreeSet<u64>,
    ) -> Result<(), String> {
        if self.world.resource::<Runtime>().active {
            return Err("Cannot replace an active projectile frame".into());
        }
        let mut ids = BTreeSet::new();
        if next == 0
            || state.items.iter().any(|p| {
                p.id == 0
                    || p.id >= next
                    || !ids.insert(p.id)
                    || !Vec3::from_array(p.position).is_finite()
                    || !Vec3::from_array(p.velocity).is_finite()
                    || !p.creation_time.is_finite()
            })
        {
            return Err("Invalid resident projectile import".into());
        }
        let old = std::mem::take(&mut *self.world.resource_mut::<Registry>());
        for entity in old.order {
            self.world.despawn(entity);
        }
        self.world.resource_mut::<RandomStream>().0 = state.random;
        let mut launcher = self.world.resource_mut::<super::weapons::Launcher>();
        launcher.next = next;
        launcher.bombs = bombs;
        launcher.pending.clear();
        for state in state.items {
            insert_projectile(&mut self.world, state);
        }
        Ok(())
    }
    #[cfg(test)]
    pub fn add_projectile(
        &mut self,
        debris: explosions::Debris,
        time: f64,
        owner: Option<u64>,
    ) -> Result<u64, String> {
        add_projectile(&mut self.world, debris, time, owner)
    }
}
pub(super) fn has_projectiles(world: &World) -> bool {
    !world.resource::<Registry>().order.is_empty()
}

pub(super) fn projectiles(world: &World) -> impl Iterator<Item = &kernel::Projectile> {
    world
        .resource::<Registry>()
        .order
        .iter()
        .filter_map(|&entity| world.get::<ProjectileBody>(entity).map(|body| &body.state))
}

fn insert_projectile(world: &mut World, state: kernel::Projectile) -> Entity {
    let order = world.resource::<Registry>().next_order;
    let entity = world.spawn(ProjectileBody { state, order }).id();
    world.resource_mut::<Registry>().insert(entity, order);
    entity
}
pub(super) fn add_projectile(
    world: &mut World,
    debris: explosions::Debris,
    time: f64,
    owner: Option<u64>,
) -> Result<u64, String> {
    let id = world.resource::<super::weapons::Launcher>().next;
    let next = id
        .checked_add(1)
        .filter(|_| id != 0)
        .ok_or("Projectile identifiers exhausted")?;
    let water = crate::fluids::is_water(
        (world
            .resource::<Terrain>()
            .value(Vec3::from_array(debris.position).floor().as_ivec3())
            & 1023) as u16,
    );
    let mut state = kernel::Projectile::create(id, debris, time, owner, water);
    let mut launcher = world.resource_mut::<super::weapons::Launcher>();
    launcher.next = next;
    if crate::bomb::supported(state.value) && launcher.bombs.insert(id) {
        crate::bomb::register(&mut state);
    }
    insert_projectile(world, state);
    Ok(id)
}
pub(super) fn apply_projectile_dynamics(
    world: &mut World,
    dynamics: &[explosions::Debris],
) -> Result<(), String> {
    let order = world.resource::<Registry>().order.clone();
    for (entity, after) in order.into_iter().zip(dynamics) {
        world
            .get_mut::<ProjectileBody>(entity)
            .ok_or("Explosion projectile is missing")?
            .state
            .velocity = after.velocity;
    }
    Ok(())
}

#[cfg(test)]
#[path = "flight_tests.rs"]
mod tests;
