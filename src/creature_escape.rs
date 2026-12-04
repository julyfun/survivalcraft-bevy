//! Original FlyAway/SwimAway decisions. Authority owns events and environment queries.
use crate::builtin::Json;
use crate::{
    creature_path::DirectPath,
    locomotion::BodyId,
    navigation::{self, Target},
    noise::Random,
};
use bevy::math::{Vec2, Vec3};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
#[derive(Deserialize)]
pub struct Profile {
    pub category: u32,
    pub fly: bool,
    pub swim: bool,
}
#[derive(Deserialize)]
pub struct Data {
    pub profiles: BTreeMap<String, Profile>,
    pub wings: Vec<String>,
}
static DATA: Json<Data> = Json::new("escape metadata", include_bytes!("data/escape24.json"));

pub(crate) fn validate_metadata() -> Result<(), &'static str> {
    DATA.validate()
}

pub fn data() -> &'static Data {
    static EMPTY: Data = Data {
        profiles: BTreeMap::new(),
        wings: Vec::new(),
    };
    DATA.get().unwrap_or(&EMPTY)
}
pub trait World: crate::creature_roaming::World {
    fn perch(&self, x: i32, z: i32) -> Option<f32>;
}
fn float(r: &mut Random, min: f32, max: f32) -> f32 {
    min + r.unit() * (max - min)
}
fn length(v: Vec3) -> f32 {
    navigation::sqrt(navigation::dot(v, v))
}
fn distance2(a: Vec2, b: Vec2) -> f32 {
    let v = a - b;
    navigation::sqrt(v.x * v.x + v.y * v.y)
}
#[derive(Clone, Copy)]
pub struct Threat {
    pub position: Vec3,
    pub category: u32,
    pub mine: bool,
}
pub fn fly_score(current: Vec3, safe: Vec3, look: Option<Vec3>, bodies: &[Threat]) -> f32 {
    let mut score = 16.;
    for b in bodies {
        if b.mine || !matches!(b.category, 1 | 2 | 4) {
            continue;
        }
        let mut delta = safe - b.position;
        if look.is_none_or(|look| -navigation::dot(look, delta) > 0.) {
            if delta.y >= 4. {
                delta *= 2.;
            }
            score = f32::min(score, length(delta));
        }
    }
    let travel = length(current - safe);
    if travel < 8. {
        score * 0.5
    } else {
        score * (1. + (0.75 - 1.) * (travel / 20.).clamp(0., 1.))
    }
}
pub fn fly_destination(
    world: &impl World,
    position: Vec3,
    bodies: &[Threat],
    random: &mut Random,
) -> Vec3 {
    let mut best = f32::NEG_INFINITY;
    let mut result = position;
    for _ in 0..20 {
        let x = (position.x + float(random, -20., 20.)).floor() as i32;
        let z = (position.z + float(random, -20., 20.)).floor() as i32;
        if let Some(y) = world.perch(x, z) {
            let point = Vec3::new(x as f32 + 0.5, y, z as f32 + 0.5);
            let score = fly_score(position, point, None, bodies);
            if score > best {
                best = score;
                result = point;
            }
        }
    }
    result
}
pub fn swim_score(current: Vec3, safe: Vec3, attacker: Option<Vec3>, herd: Option<Vec3>) -> f32 {
    let start = Vec2::new(current.x, current.z);
    let end = Vec2::new(safe.x, safe.z);
    let segment = |p: Vec3| crate::creature_fear::segment_distance(start, end, Vec2::new(p.x, p.z));
    let herd = herd.map_or(0., segment);
    if let Some(at) = attacker {
        distance2(Vec2::new(at.x, at.z), end) + 1.5 * segment(at) - herd
    } else {
        1.5 * distance2(start, end) - herd
    }
}
pub fn swim_destination(
    world: &impl World,
    center: Vec3,
    attacker: Option<Vec3>,
    herd: Option<Vec3>,
    random: &mut Random,
) -> Vec3 {
    let mut best = f32::NEG_INFINITY;
    let mut result = center;
    for _ in 0..40 {
        let d = crate::creature_roaming::random_direction(random);
        let y = 0.4 * float(random, -1., 1.);
        let direction = navigation::normalize(Vec3::new(d.x, y, d.y));
        let end = center + direction * float(random, 10., 20.);
        let point = world
            .water_exit(center, end)
            .map_or(end, |d| center + direction * d);
        let score = swim_score(center, point, attacker, herd);
        if score > best {
            best = score;
            result = point;
        }
    }
    result
}
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum FlyPhase {
    #[default]
    Looking,
    Danger,
    Running,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Fly {
    pub random: Random,
    #[serde(skip)]
    pub phase: FlyPhase,
    #[serde(skip)]
    pub active: bool,
    #[serde(skip)]
    pub importance: f32,
    #[serde(skip)]
    pub next: f64,
}
#[derive(Default)]
pub struct FlyActions {
    pub wings: Option<f32>,
}
pub struct FlyContext<'a> {
    pub position: Vec3,
    pub forward: Vec3,
    pub health: f32,
    pub change: f32,
    pub time: f64,
    pub active: bool,
    pub threats: &'a [Threat],
}
impl Fly {
    pub fn new(seed: u32) -> Self {
        Self {
            random: Random::new(seed),
            phase: FlyPhase::Looking,
            active: false,
            importance: 0.,
            next: 0.,
        }
    }
    pub fn danger(&mut self, health: f32) {
        if self.phase != FlyPhase::Danger {
            self.phase = FlyPhase::Danger;
            self.importance = if health < 0.33 { 300. } else { 100. };
            self.next = 0.;
        }
    }
    pub fn hear(&mut self, health: f32, loudness: f32) {
        if loudness >= 0.25 && self.phase != FlyPhase::Running {
            self.danger(health);
        }
    }
    pub fn collided(&mut self, health: f32) {
        if self.phase != FlyPhase::Running {
            self.danger(health);
        }
    }
    pub fn update(
        &mut self,
        world: &impl World,
        path: &mut DirectPath,
        c: &FlyContext<'_>,
    ) -> FlyActions {
        if c.active && !self.active {
            self.next = 0.;
        }
        self.active = c.active;
        if c.change < 0. {
            self.danger(c.health);
        }
        let mut actions = FlyActions::default();
        if c.time < self.next {
            return actions;
        }
        self.next = c.time + f64::from(float(&mut self.random, 0.5, 1.));
        match self.phase {
            FlyPhase::Looking => {
                if fly_score(c.position, c.position, Some(c.forward), c.threats) < 7. {
                    self.danger(c.health);
                }
            }
            FlyPhase::Danger => {
                if self.active {
                    self.phase = FlyPhase::Running;
                    path.set(Target {
                        point: Some(fly_destination(
                            world,
                            c.position,
                            c.threats,
                            &mut self.random,
                        )),
                        speed: 1.,
                        range: 1.,
                        ignore_height: true,
                        ..Default::default()
                    });
                    actions.wings = Some(float(&mut self.random, -0.1, 0.2));
                    self.next = 0.;
                }
            }
            FlyPhase::Running => {
                if !self.active || path.target.point.is_none() || path.stuck {
                    self.phase = FlyPhase::Looking;
                    self.importance = 0.;
                } else if let Some(point) = path.target.point
                    && fly_score(c.position, point, None, c.threats) < 4.
                {
                    path.set(Target {
                        point: Some(fly_destination(
                            world,
                            c.position,
                            c.threats,
                            &mut self.random,
                        )),
                        speed: 1.,
                        range: 0.5,
                        ignore_height: true,
                        ..Default::default()
                    });
                }
            }
        }
        actions
    }
}
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum SwimPhase {
    #[default]
    Inactive,
    Swimming,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Swim {
    pub random: Random,
    #[serde(skip)]
    pub phase: SwimPhase,
    #[serde(skip)]
    pub active: bool,
    #[serde(skip)]
    pub importance: f32,
    #[serde(skip)]
    pub attacker: Option<BodyId>,
    #[serde(skip)]
    pub last_attacker: Option<Vec3>,
    #[serde(skip)]
    pub forget: f32,
}
pub struct SwimContext {
    pub position: Vec3,
    pub center: Vec3,
    pub health: f32,
    pub change: f32,
    pub dt: f32,
    pub active: bool,
    pub attacker: Option<Vec3>,
    pub herd: Option<Vec3>,
}
impl Swim {
    pub fn new(seed: u32) -> Self {
        Self {
            random: Random::new(seed),
            phase: SwimPhase::Inactive,
            active: false,
            importance: 0.,
            attacker: None,
            last_attacker: None,
            forget: 0.,
        }
    }
    pub fn attacked(&mut self, id: BodyId, position: Vec3) {
        self.attacker = Some(id);
        self.last_attacker = Some(position);
        self.forget = float(&mut self.random, 10., 20.);
    }
    pub fn update(&mut self, world: &impl World, path: &mut DirectPath, c: &SwimContext) {
        self.active = c.active;
        if self.attacker.is_some()
            && let Some(position) = c.attacker
        {
            self.last_attacker = Some(position);
        }
        match self.phase {
            SwimPhase::Inactive => {
                if self.attacker.is_some() {
                    self.forget -= c.dt;
                    if self.forget <= 0. {
                        self.attacker = None;
                        self.last_attacker = None;
                    }
                }
                if c.change < 0. {
                    self.importance = if c.health < 0.33 { 300. } else { 100. };
                } else if self
                    .last_attacker
                    .is_some_and(|p| navigation::dot(p - c.position, p - c.position) < 25.)
                {
                    self.importance = 100.;
                }
                if self.active {
                    self.phase = SwimPhase::Swimming;
                    path.set(Target {
                        point: Some(swim_destination(
                            world,
                            c.center,
                            self.last_attacker,
                            c.herd,
                            &mut self.random,
                        )),
                        speed: 1.,
                        range: 1.,
                        ignore_height: true,
                        ..Default::default()
                    });
                }
            }
            SwimPhase::Swimming => {
                if !self.active || path.target.point.is_none() || path.stuck {
                    self.phase = SwimPhase::Inactive;
                    self.importance = 0.;
                    self.attacker = None;
                    self.last_attacker = None;
                }
            }
        }
    }
}
#[cfg(test)]
#[path = "creature_escape_tests.rs"]
mod tests;
