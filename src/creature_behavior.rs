//! Original WalkAround/LookAround and direct Pathfinding states on the authority.
//! A-star, random escape, herd/fear/feeding/attack behaviors are separate callers.
use crate::{
    creature_motion::Motion,
    navigation::{self, Pilot, Target},
    noise::Random,
    terrain::Terrain,
};
use bevy::math::{IVec3, Vec2, Vec3};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, sync::OnceLock};

#[derive(Deserialize)]
pub struct Profile {
    pub walk: bool,
    pub look: bool,
    pub idle: String,
    pub rare: String,
    pub minimum: f32,
    pub rare_minimum: f32,
    pub rare_probability: f32,
}
#[derive(Deserialize)]
pub struct Data {
    pub profiles: BTreeMap<String, Profile>,
    pub directories: BTreeMap<String, Vec<String>>,
}
pub fn data() -> &'static Data {
    static DATA: OnceLock<Data> = OnceLock::new();
    DATA.get_or_init(|| serde_json::from_str(include_str!("data/behavior24.json")).unwrap())
}
fn no_sound_time() -> f64 {
    -1000.
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Voice {
    pub random: Random,
    #[serde(skip, default = "no_sound_time")]
    pub last: f64,
}
impl Voice {
    pub fn new(seed: u32) -> Self {
        Self {
            random: Random::new(seed),
            last: no_sound_time(),
        }
    }
    pub fn idle<'a>(
        &mut self,
        profile: &'a Profile,
        skip_recent: bool,
        time: f64,
    ) -> Option<(&'a str, f32, f32)> {
        let rare = !profile.rare.is_empty() && self.random.unit() < profile.rare_probability;
        let (directory, minimum) = if rare {
            (&profile.rare, profile.rare_minimum)
        } else {
            (&profile.idle, profile.minimum)
        };
        if !directory.is_empty() && time > self.last + if skip_recent { 12. } else { 1. } {
            self.last = time;
            Some((directory, float(&mut self.random, -0.1, 0.1), minimum))
        } else {
            None
        }
    }
    pub fn call<'a>(
        &mut self,
        directory: &'a str,
        minimum: f32,
        time: f64,
    ) -> Option<(&'a str, f32, f32)> {
        if !directory.is_empty() && time > self.last + 1. {
            self.last = time;
            Some((directory, float(&mut self.random, -0.1, 0.1), minimum))
        } else {
            None
        }
    }
}

fn float(random: &mut Random, min: f32, max: f32) -> f32 {
    min + random.unit() * (max - min)
}
fn random_direction(random: &mut Random) -> Vec2 {
    loop {
        let x = 2. * random.unit() - 1.;
        let y = 2. * random.unit() - 1.;
        let xx = x * x;
        let yy = y * y;
        let sum = xx + yy;
        if sum < 1. {
            let inverse = 1. / sum;
            return navigation::normalize2(Vec2::new((xx - yy) * inverse, 2. * x * y * inverse));
        }
    }
}
pub fn find_destination(world: &Terrain, position: Vec3, random: &mut Random) -> Vec3 {
    let mut score = 0.;
    let mut result = position;
    for _ in 0..16 {
        // Random.Vector2(1) normalizes, and FindDestination normalizes again.
        let direction = navigation::normalize2(random_direction(random));
        let delta = direction * float(random, 6., 12.);
        let mut destination = Vec3::new(position.x + delta.x, 0., position.z + delta.y);
        let (x, z) = (destination.x.floor() as i32, destination.z.floor() as i32);
        destination.y = (world.top_height(x, z) + 1) as f32;
        let mut candidate = 8. - (position.y - destination.y).abs();
        if world.get(IVec3::new(x, destination.y.floor() as i32 - 1, z)) == 18 {
            candidate -= 5.;
        }
        if candidate > score {
            score = candidate;
            result = destination;
        }
    }
    result
}
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum PathState {
    #[default]
    Stopped,
    MovingDirect,
    Stuck,
}
impl PathState {
    pub fn name(self) -> &'static str {
        match self {
            Self::Stopped => "Stopped",
            Self::MovingDirect => "MovingDirect",
            Self::Stuck => "Stuck",
        }
    }
}
#[derive(Clone, Debug, Default)]
pub struct DirectPath {
    pub state: PathState,
    pub target: Target,
    pub stuck: bool,
    pub next: f64,
    pub changed: bool,
    pub congestion: f32,
}
impl DirectPath {
    pub fn set(&mut self, target: Target) {
        self.target = target;
        self.changed = true;
        self.next = 0.;
    }
    pub fn stop(&mut self, pilot: &mut Pilot, position: Vec3) {
        self.set(Target::default());
        pilot.stop(position);
        self.stuck = false;
    }
    fn transition(&mut self, state: PathState, pilot: &mut Pilot, position: Vec3) {
        if self.state == state {
            return;
        }
        self.state = state;
        match state {
            PathState::Stopped => self.stop(pilot, position),
            PathState::MovingDirect => {
                self.stuck = false;
                self.changed = true;
            }
            PathState::Stuck => self.stuck = true,
        }
    }
    pub fn update(&mut self, random: &mut Random, pilot: &mut Pilot, time: f64, position: Vec3) {
        if time < self.next {
            return;
        }
        let dt = float(random, 0.08, 0.12);
        self.next = time + f64::from(dt);
        self.congestion = (self.congestion - 20. * dt).max(0.);
        match self.state {
            PathState::Stopped => {
                if self.target.point.is_some() {
                    self.transition(PathState::MovingDirect, pilot, position);
                }
            }
            PathState::MovingDirect => {
                if self.target.point.is_none() {
                    self.transition(PathState::Stopped, pilot, position);
                } else if self.changed {
                    let mut target = self.target.clone();
                    target.risk = target.speed >= 1.;
                    pilot.set(target, position);
                    self.changed = false;
                } else if pilot.target.point.is_none() {
                    self.transition(PathState::Stopped, pilot, position);
                } else if pilot.stuck {
                    self.transition(PathState::Stuck, pilot, position);
                }
            }
            PathState::Stuck => {
                if self.target.point.is_none() {
                    self.transition(PathState::Stopped, pilot, position);
                } else if self.changed {
                    self.changed = false;
                    self.transition(PathState::MovingDirect, pilot, position);
                }
            }
        }
    }
}
#[derive(Clone, Debug, Default)]
pub struct Behavior {
    pub active: bool,
    pub running: bool,
    pub importance: f32,
    pub remaining: f32,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct State {
    pub walk_random: Random,
    pub look_random: Random,
    pub path_random: Random,
    pub model_random: Random,
    #[serde(skip)]
    pub walk: Behavior,
    #[serde(skip)]
    pub look: Behavior,
    #[serde(skip)]
    pub path: DirectPath,
    #[serde(skip)]
    pub random_look_point: Vec3,
    #[serde(skip)]
    pub look_random_order: bool,
    #[serde(skip)]
    initialized: bool,
}
pub struct Context {
    pub position: Vec3,
    pub standing: bool,
    pub immersion: f32,
    pub health: f32,
    pub embedded: bool,
    pub time: f64,
    pub dt: f32,
}
impl State {
    pub fn new(seeds: [u32; 4]) -> Self {
        Self {
            walk_random: Random::new(seeds[0]),
            look_random: Random::new(seeds[1]),
            path_random: Random::new(seeds[2]),
            model_random: Random::new(seeds[3]),
            walk: Behavior::default(),
            look: Behavior::default(),
            path: DirectPath::default(),
            random_look_point: Vec3::ZERO,
            look_random_order: false,
            initialized: false,
        }
    }
    pub fn initialize(&mut self, pilot: &mut Pilot, position: Vec3) {
        if !self.initialized {
            self.walk.importance = self.walk_random.unit();
            self.look.importance = self.look_random.unit();
            self.path.stop(pilot, position);
            self.initialized = true;
        }
    }
    fn inactive(behavior: &mut Behavior, random: &mut Random) {
        if behavior.running {
            behavior.running = false;
            behavior.importance = random.unit();
        }
    }
    fn enter_walk(&mut self, world: &Terrain, c: &Context) {
        if !self.walk.running {
            self.walk.running = true;
            let speed = if c.immersion > 0.5 {
                1.
            } else {
                float(&mut self.walk_random, 0.25, 0.35)
            };
            self.path.set(Target {
                point: Some(find_destination(world, c.position, &mut self.walk_random)),
                speed,
                range: 1.,
                ignore_height: true,
                ..Default::default()
            });
        }
    }
    /// Stable server order for original equal-priority updates: selector, walk,
    /// look, path. Original Default-order ties use process-specific hash codes.
    /// Returns calls to PlayIdleSound(false), including transition-frame calls.
    pub fn update(&mut self, world: &Terrain, pilot: &mut Pilot, c: &Context) -> u8 {
        self.update_with_other(world, pilot, c, 0.)
    }
    pub fn update_with_other(
        &mut self,
        world: &Terrain,
        pilot: &mut Pilot,
        c: &Context,
        other: f32,
    ) -> u8 {
        self.initialize(pilot, c.position);
        let alive = c.health > 0. && !c.embedded;
        self.walk.active = alive
            && self.walk.importance > 0.
            && self.walk.importance >= self.look.importance
            && self.walk.importance >= other;
        self.look.active = alive
            && self.look.importance > 0.
            && !self.walk.active
            && self.look.importance >= other;
        let mut idle = 0;
        if !self.walk.running {
            if self.walk_random.unit() < 0.05 * c.dt {
                self.walk.importance = float(&mut self.walk_random, 1., 2.);
            }
            if self.walk.active {
                self.enter_walk(world, c);
            }
        } else {
            if self.path.stuck || !self.walk.active {
                Self::inactive(&mut self.walk, &mut self.walk_random);
            }
            if self.path.target.point.is_none() {
                if self.walk_random.unit() < 0.5 {
                    Self::inactive(&mut self.walk, &mut self.walk_random);
                } else {
                    // Transition through null forces Walk.Enter even if Walk was current.
                    self.walk.running = false;
                    self.enter_walk(world, c);
                }
            }
            if self.walk_random.unit() < 0.1 * c.dt {
                idle += 1;
            }
            self.look_random_order = true;
        }
        if !self.look.running {
            if c.standing && self.look_random.unit() < 0.05 * c.dt {
                self.look.importance = float(&mut self.look_random, 1., 5.);
            }
            if self.look.active {
                self.look.running = true;
                self.look.remaining = float(&mut self.look_random, 8., 15.);
            }
        } else {
            if !self.look.active {
                Self::inactive(&mut self.look, &mut self.look_random);
            } else if self.look.remaining <= 0. {
                self.look.importance = 0.;
            } else if self.look_random.unit() < 0.1 * c.dt {
                idle += 1;
            }
            self.look_random_order = true;
            self.look.remaining -= c.dt;
        }
        self.path
            .update(&mut self.path_random, pilot, c.time, c.position);
        idle
    }
    pub fn update_look(&mut self, position: Vec3, size: Vec3, motion: &mut Motion, dt: f32) {
        if self.look_random_order {
            let axes = motion.rotation.axes();
            let forward = -axes[2];
            let eye = position + axes[1] * 0.95 * size.y + forward * 0.45 * size.z;
            let direction = navigation::normalize(self.random_look_point - eye);
            if self.model_random.unit() < 0.25 * dt || navigation::dot(forward, direction) < 0.2 {
                let x = float(&mut self.model_random, -5., 5.);
                let y = float(&mut self.model_random, -1., 1.);
                let z = float(&mut self.model_random, 3., 8.);
                self.random_look_point = eye + z * forward + y * axes[1] + x * axes[0];
            }
            let delta = self.random_look_point - eye;
            motion.look_order = Vec2::new(
                navigation::angle(Vec2::new(forward.x, forward.z), Vec2::new(delta.x, delta.z)),
                f64::from(0.99 * navigation::normalize(delta).y).asin() as f32,
            ) - motion.look;
        }
        self.look_random_order = false;
    }
}
