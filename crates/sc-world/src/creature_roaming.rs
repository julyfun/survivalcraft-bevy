//! Original FlyAround and SwimAround. Pure environment queries and shared path commands.
use sc_core::builtin::Json;
use crate::{
    creature_path::DirectPath,
    navigation::{self, Pilot, Target},
};
use sc_core::noise::Random;
use bevy::math::{Vec2, Vec3};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
#[derive(Deserialize)]
pub struct Profile {
    pub walk: bool,
    pub look: bool,
    pub fly: bool,
    pub swim: bool,
    pub water_turn: f32,
    pub water_sway: f32,
}
static DATA: Json<BTreeMap<String, Profile>> =
    Json::new("roaming metadata", include_bytes!("../../../data/roaming24.json"));

pub fn validate_metadata() -> Result<(), &'static str> {
    DATA.validate()
}

pub fn profiles() -> &'static BTreeMap<String, Profile> {
    static EMPTY: BTreeMap<String, Profile> = BTreeMap::new();
    DATA.get().unwrap_or(&EMPTY)
}
pub trait World {
    fn height(&self, x: i32, z: i32) -> i32;
    fn water_exit(&self, start: Vec3, end: Vec3) -> Option<f32>;
}
fn float(r: &mut Random, min: f32, max: f32) -> f32 {
    min + r.unit() * (max - min)
}
fn one() -> f32 {
    1.
}
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Phase {
    #[default]
    Uninitialized,
    Inactive,
    Moving,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct State {
    pub random: Random,
    #[serde(skip)]
    pub phase: Phase,
    #[serde(skip, default = "one")]
    pub importance: f32,
    #[serde(skip)]
    pub active: bool,
    #[serde(skip)]
    pub angle: f32,
}
impl State {
    pub fn new(seed: u32) -> Self {
        Self {
            random: Random::new(seed),
            phase: Phase::Uninitialized,
            importance: 1.,
            active: false,
            angle: 0.,
        }
    }
    pub fn phase_name(&self, fly: bool) -> Option<&'static str> {
        match self.phase {
            Phase::Uninitialized => None,
            Phase::Inactive => Some("Inactive"),
            Phase::Moving => Some(if fly { "Fly" } else { "Swim" }),
        }
    }
    fn enter(&mut self, path: &mut DirectPath, pilot: &mut Pilot, position: Vec3, fly: bool) {
        self.phase = Phase::Moving;
        if fly {
            self.angle = float(&mut self.random, 0., std::f32::consts::TAU);
        }
        path.stop(pilot, position);
    }
    /// Returns idle sound requests; sound RNG belongs to the caller.
    pub fn update(
        &mut self,
        w: &impl World,
        path: &mut DirectPath,
        pilot: &mut Pilot,
        c: &Context,
    ) -> u8 {
        if self.phase == Phase::Uninitialized {
            self.phase = Phase::Inactive;
        }
        self.active = c.active;
        if self.random.unit() < 0.05 * c.dt {
            self.importance = float(&mut self.random, 1., if c.fly { 2. } else { 3. });
        }
        if !c.active {
            self.phase = Phase::Inactive;
            return 0;
        }
        if self.phase == Phase::Inactive {
            self.enter(path, pilot, c.position, c.fly);
            return 0;
        }
        if path.target.point.is_none() {
            if c.fly {
                let delta = if self.random.unit() < 0.2 {
                    float(&mut self.random, 0.4, 0.6)
                } else {
                    -float(&mut self.random, 0.4, 0.6)
                };
                self.angle = normalize_angle(self.angle + delta);
                let direction = Vec2::new(
                    -(f64::from(self.angle).sin() as f32),
                    f64::from(self.angle).cos() as f32,
                );
                let mut target = c.position + Vec3::new(direction.x, 0., direction.y) * 10.;
                target.y = estimate_height(w, Vec2::new(target.x, target.z), 8, &mut self.random)
                    as f32
                    + float(&mut self.random, 3., 5.);
                path.set(Target {
                    point: Some(target),
                    speed: float(&mut self.random, 0.6, 1.05),
                    range: 6.,
                    ignore_height: true,
                    ..Default::default()
                });
                if self.random.unit() < 0.15 {
                    return 1;
                }
            } else if let Some(target) = find_swim_destination(w, c.center, &mut self.random) {
                path.set(Target {
                    point: Some(target),
                    speed: float(&mut self.random, 0.3, 0.4),
                    range: 1.,
                    ignore_height: true,
                    ..Default::default()
                });
            } else {
                self.importance = 1.;
            }
        } else if path.stuck {
            // Stuck.Enter immediately transitions again. Fly's coin is AFTER Fly.Enter;
            // Swim's coin is BEFORE Swim.Enter. Preserve that parent RNG order.
            if c.fly {
                self.enter(path, pilot, c.position, true);
                if self.random.unit() < 0.5 {
                    self.importance = 1.;
                    return 1;
                }
            } else {
                if self.random.unit() < 0.5 {
                    self.importance = 1.;
                }
                self.enter(path, pilot, c.position, false);
            }
        }
        0
    }
}
pub struct Context {
    pub position: Vec3,
    pub center: Vec3,
    pub dt: f32,
    pub active: bool,
    pub fly: bool,
}
pub fn normalize_angle(angle: f32) -> f32 {
    let tau = f64::from(std::f32::consts::TAU);
    let a = f64::from(angle);
    let mut result = (a - (a / tau).round_ties_even() * tau) as f32;
    if result == 0. {
        result = 0f32.copysign(angle);
    }
    if result > std::f32::consts::PI {
        result -= std::f32::consts::TAU;
    } else if result <= -std::f32::consts::PI {
        result += std::f32::consts::TAU;
    }
    result
}
pub fn estimate_height(w: &impl World, p: Vec2, radius: i32, r: &mut Random) -> i32 {
    let mut height = 0;
    for _ in 0..15 {
        let x = p.x.floor() as i32 + r.range(-radius, radius);
        let z = p.y.floor() as i32 + r.range(-radius, radius);
        height = height.max(w.height(x, z));
    }
    height
}
pub fn random_direction(r: &mut Random) -> Vec2 {
    loop {
        let x = 2. * r.unit() - 1.;
        let y = 2. * r.unit() - 1.;
        let xx = x * x;
        let yy = y * y;
        let sum = xx + yy;
        if sum < 1. {
            let inverse = 1. / sum;
            let unit = navigation::normalize2(Vec2::new((xx - yy) * inverse, 2. * x * y * inverse));
            let _length_draw = r.unit();
            return unit;
        }
    }
}
pub fn find_swim_destination(w: &impl World, center: Vec3, r: &mut Random) -> Option<Vec3> {
    let mut score = 2.;
    let mut result = None;
    let distance = float(r, 10., 16.);
    for _ in 0..16 {
        let d = random_direction(r);
        let y = 0.3 * float(r, -0.9, 1.);
        let direction = navigation::normalize(Vec3::new(d.x, y, d.y));
        let end = center + distance * direction;
        if let Some(hit) = w.water_exit(center, end) {
            if hit > score {
                result = Some(center + direction * hit);
                score = hit;
            }
        } else if distance > score {
            result = Some(end);
            score = distance;
        }
    }
    result
}

impl World for crate::terrain::Terrain {
    fn height(&self, x: i32, z: i32) -> i32 {
        self.top_height(x, z)
    }
    fn water_exit(&self, start: Vec3, end: Vec3) -> Option<f32> {
        crate::raycast::segment_matching_with_air(self, start, end, |v| {
            !crate::natural_spawn::material(v).water
        })
        .map(|h| h.distance)
    }
}

impl crate::creature_escape::World for crate::terrain::Terrain {
    fn perch(&self, x: i32, z: i32) -> Option<f32> {
        (0..=self.top_height(x, z))
            .rev()
            .find(|&y| {
                let v = self.get(bevy::math::IVec3::new(x, y, z));
                self.collidable[v as usize] || v == 18
            })
            .map(|y| y as f32 + 1.1)
    }
}
