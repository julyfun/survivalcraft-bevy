//! Creature flee behavior and safe-place scoring, owned by the authority.
use sc_core::builtin::Json;
use crate::{
    creature_behavior::DirectPath,
    locomotion::BodyId,
    navigation,
    terrain::Terrain,
};
use sc_core::noise::Random;
use bevy::math::{IVec3, Vec2, Vec3};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Deserialize)]
pub struct Profile {
    pub run: bool,
    pub herd: String,
    pub herd_range: f32,
    pub pain: String,
    pub pain_minimum: f32,
    pub attack: String,
    pub attack_minimum: f32,
}
#[derive(Deserialize)]
pub struct Data {
    pub profiles: BTreeMap<String, Profile>,
    pub directories: BTreeMap<String, Vec<String>>,
}
static DATA: Json<Data> = Json::new("creature fear metadata", include_bytes!("../../../data/fear24.json"))
    .checked(|data: &Data| {
        for p in data.profiles.values() {
            if !p.herd_range.is_finite() || p.herd_range < 0. {
                return Err("Invalid herd range");
            }
            for (directory, minimum) in [(&p.pain, p.pain_minimum), (&p.attack, p.attack_minimum)] {
                if !minimum.is_finite()
                    || minimum < 0.
                    || !directory.is_empty() && !data.directories.contains_key(directory)
                {
                    return Err("Invalid fear sound directory or distance");
                }
            }
        }
        Ok(())
    });

pub fn validate_metadata() -> Result<(), &'static str> {
    DATA.validate()
}

pub fn data() -> &'static Data {
    static EMPTY: Data = Data {
        profiles: BTreeMap::new(),
        directories: BTreeMap::new(),
    };
    DATA.get().unwrap_or(&EMPTY)
}
fn distance(a: Vec2, b: Vec2) -> f32 {
    let d = a - b;
    navigation::sqrt(d.x * d.x + d.y * d.y)
}
pub fn segment_distance(start: Vec2, end: Vec2, point: Vec2) -> f32 {
    let d = end - start;
    let a = start - point;
    let b = end - point;
    let dot = a.x * d.x + a.y * d.y;
    if dot * (b.x * d.x + b.y * d.y) <= 0. {
        let length = d.x * d.x + d.y * d.y;
        if length == 0. {
            return distance(point, start);
        }
        let q = point - start;
        return (q.x * d.y - q.y * d.x).abs() / navigation::sqrt(length);
    }
    if dot > 0. {
        navigation::sqrt(a.x * a.x + a.y * a.y)
    } else {
        navigation::sqrt(b.x * b.x + b.y * b.y)
    }
}
pub fn score(
    current: Vec3,
    safe: Vec3,
    attacker: Option<Vec3>,
    herd: Option<Vec3>,
    noise: Option<Vec3>,
    contents: u16,
) -> f32 {
    let start = Vec2::new(current.x, current.z);
    let end = Vec2::new(safe.x, safe.z);
    let horizontal = |p: Vec3| Vec2::new(p.x, p.z);
    let mut score = 0.;
    if let Some(attacker) = attacker {
        let point = horizontal(attacker);
        score += distance(point, end) + 3. * segment_distance(start, end, point);
    } else {
        score += 2. * distance(start, end);
    }
    score -= herd.map_or(0., |p| segment_distance(start, end, horizontal(p)));
    score += 1.5 * noise.map_or(0., |p| segment_distance(start, end, horizontal(p)));
    if contents == 18 {
        score -= 4.;
    }
    score
}
pub fn find_safe_place(
    world: &Terrain,
    position: Vec3,
    attacker: Option<Vec3>,
    mut herd: Option<Vec3>,
    noise: Option<Vec3>,
    random: &mut Random,
) -> Vec3 {
    if herd.is_some_and(|p| navigation::dot(p - position, p - position) < 144.) {
        herd = None;
    }
    let mut best = f32::NEG_INFINITY;
    let mut result = position;
    for _ in 0..30 {
        let x = (position.x + crate::combat::float(random, -25., 25.)).floor() as i32;
        let z = (position.z + crate::combat::float(random, -25., 25.)).floor() as i32;
        for y in (0..=world.top_height(x, z)).rev() {
            let contents = world.get(IVec3::new(x, y, z));
            if world.collidable[contents as usize] || contents == 18 {
                let point = Vec3::new(x as f32 + 0.5, y as f32 + 1.1, z as f32 + 0.5);
                let value = score(position, point, attacker, herd, noise, contents);
                if value > best {
                    best = value;
                    result = point;
                }
                break;
            }
        }
    }
    result
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct State {
    pub random: Random,
    #[serde(skip)]
    pub active: bool,
    #[serde(skip)]
    pub running: bool,
    #[serde(skip)]
    pub importance: f32,
    #[serde(skip)]
    pub attacker: Option<BodyId>,
    #[serde(skip)]
    last_attacker: Option<Attacker>,
    #[serde(skip)]
    removed: bool,
    #[serde(skip)]
    pub forget: f32,
    #[serde(skip)]
    pub heard: bool,
    #[serde(skip)]
    pub noise: Option<Vec3>,
}
#[derive(Clone, Debug)]
pub struct Attacker {
    pub position: Vec3,
    pub added: bool,
    pub health: f32,
}
pub struct Context {
    pub position: Vec3,
    pub health: f32,
    pub change: f32,
    pub dt: f32,
    pub attacker: Option<Attacker>,
    pub herd: Option<Vec3>,
}
impl State {
    pub fn new(seed: u32) -> Self {
        Self {
            random: Random::new(seed),
            active: false,
            running: false,
            importance: 0.,
            attacker: None,
            last_attacker: None,
            removed: false,
            forget: 0.,
            heard: false,
            noise: None,
        }
    }
    pub fn attacked(&mut self, attacker: BodyId, position: Vec3) {
        self.attacker = Some(attacker);
        self.last_attacker = Some(Attacker {
            position,
            health: 1.,
            added: true,
        });
        self.removed = false;
        self.forget = crate::combat::float(&mut self.random, 10., 20.);
    }
    pub fn entity_removed(&mut self, id: BodyId) {
        if self.attacker == Some(id) {
            self.removed = true;
            if let Some(a) = self.last_attacker.as_mut() {
                a.added = false;
            }
        }
    }
    pub fn hear(&mut self, position: Vec3, loudness: f32) {
        if loudness >= 1. {
            self.heard = true;
            self.noise = Some(position);
        }
    }
    /// Returns the entry-frame PainSound + 0.25/6m noise request.
    pub fn update(&mut self, world: &Terrain, path: &mut DirectPath, c: &Context) -> bool {
        if self.attacker.is_some() && !self.removed {
            if let Some(a) = &c.attacker {
                self.last_attacker = Some(a.clone());
            } else {
                self.removed = true;
                if let Some(a) = self.last_attacker.as_mut() {
                    a.added = false;
                }
            }
        }
        let remembered = self.last_attacker.as_ref();
        let mut pain = false;
        if !self.running {
            if self.attacker.is_some() {
                self.forget -= c.dt;
                if self.forget <= 0. {
                    self.attacker = None;
                }
            }
            let near = self.attacker.is_some()
                && remembered.is_some_and(|a| {
                    navigation::dot(a.position - c.position, a.position - c.position) < 36.
                });
            if c.change < 0. || near {
                self.importance = self
                    .importance
                    .max(if c.health < 0.33 { 300. } else { 100. });
            } else if self.heard {
                self.importance = self.importance.max(5.);
            } else if !self.active {
                self.importance = 0.;
            }
            if self.active {
                self.running = true;
                let attacker = self.attacker.and(remembered.map(|a| a.position));
                let point = find_safe_place(
                    world,
                    c.position,
                    attacker,
                    c.herd,
                    self.noise,
                    &mut self.random,
                );
                path.set(navigation::Target {
                    point: Some(point),
                    speed: 1.,
                    range: 1.,
                    ignore_height: true,
                    ..Default::default()
                });
                pain = true;
            }
        } else if !self.active {
            self.running = false;
            self.importance = 0.;
            self.noise = None;
        } else if path.target.point.is_none() || path.stuck {
            self.importance = 0.;
        } else if self.attacker.is_some() && remembered.is_none_or(|a| !a.added || a.health == 0.) {
            self.importance = 0.;
            self.attacker = None;
        }
        self.heard = false;
        pain
    }
}
