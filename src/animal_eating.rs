//! Original dropped-food diet, candidate slots and EatPickable state machine.
use crate::builtin::Json;
use crate::{
    creature_path::DirectPath,
    navigation::{self, Target},
    noise::Random,
    pickables::Pickable,
};
use bevy::math::Vec3;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
#[derive(Deserialize)]
pub struct Data {
    pub profiles: BTreeMap<String, [f32; 6]>,
    pub food_types: Vec<u8>,
}
static DATA: Json<Data> = Json::new(
    "animal food metadata",
    include_bytes!("data/animal-food24.json"),
)
.checked(|data: &Data| {
    if data.food_types.len() != 1024 || data.food_types.iter().any(|&kind| kind >= 6) {
        return Err("Invalid food type table");
    }
    Ok(())
});

pub(crate) fn validate_metadata() -> Result<(), &'static str> {
    DATA.validate()
}

pub fn data() -> &'static Data {
    static EMPTY: Data = Data {
        profiles: BTreeMap::new(),
        food_types: Vec::new(),
    };
    DATA.get().unwrap_or(&EMPTY)
}
pub fn accepts(profile: &[f32; 6], value: u32) -> bool {
    data()
        .food_types
        .get((value & 1023) as usize)
        .is_some_and(|&kind| profile[usize::from(kind)] > 0.)
}
#[derive(Clone, Debug, Default)]
pub struct Cache {
    slots: Vec<Option<u64>>,
    free: Vec<usize>,
}
impl Cache {
    pub fn contains(&self, id: u64) -> bool {
        self.slots.contains(&Some(id))
    }
    pub fn ids(&self) -> impl Iterator<Item = u64> + '_ {
        self.slots.iter().filter_map(|&id| id)
    }
    fn add(&mut self, id: u64) {
        if self.contains(id) {
            return;
        }
        if let Some(slot) = self.free.pop() {
            self.slots[slot] = Some(id)
        } else {
            self.slots.push(Some(id))
        }
    }
    fn remove(&mut self, id: u64) {
        if let Some(slot) = self.slots.iter().position(|&p| p == Some(id)) {
            self.slots[slot] = None;
            self.free.push(slot);
        }
    }
    fn clear(&mut self) {
        self.slots.clear();
        self.free.clear();
    }
}
// Slice storage is retained only as an adapter for the original scalar oracle.
#[cfg(test)]
pub struct Items<'a> {
    pub all: &'a mut [Pickable],
    pub index: &'a std::collections::HashMap<u64, usize>,
}
/// Stable point-item access; storage may be a legacy slice or ECS components.
pub trait Food {
    fn visit(&self, visitor: impl FnMut(&Pickable));
    fn get(&self, id: u64) -> Option<&Pickable>;
    fn get_mut(&mut self, id: u64) -> Option<&mut Pickable>;
}
#[cfg(test)]
impl Food for Items<'_> {
    fn visit(&self, visitor: impl FnMut(&Pickable)) {
        self.all.iter().for_each(visitor);
    }
    fn get(&self, id: u64) -> Option<&Pickable> {
        self.all.get(*self.index.get(&id)?)
    }
    fn get_mut(&mut self, id: u64) -> Option<&mut Pickable> {
        self.all.get_mut(*self.index.get(&id)?)
    }
}
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Phase {
    #[default]
    Inactive,
    Move,
    Moved,
    Eat,
}
impl Phase {
    #[cfg(test)]
    pub fn name(self) -> &'static str {
        match self {
            Self::Inactive => "Inactive",
            Self::Move => "Move",
            Self::Moved => "PickableMoved",
            Self::Eat => "Eat",
        }
    }
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct State {
    pub random: Random,
    #[serde(skip)]
    pub phase: Phase,
    #[serde(skip)]
    pub importance: f32,
    #[serde(skip)]
    pub cache: Cache,
    #[serde(skip)]
    pub current: Option<u64>,
    #[serde(skip)]
    pub next_find: f64,
    #[serde(skip)]
    pub next_refresh: f64,
    #[serde(skip)]
    pub satiation: f32,
    #[serde(skip)]
    pub eat_time: f64,
    #[serde(skip)]
    pub blocked_time: f32,
    #[serde(skip)]
    pub blocked_count: u32,
    #[serde(skip)]
    pub feed: bool,
}
pub struct Context {
    pub position: Vec3,
    pub eye: Vec3,
    pub time: f64,
    pub dt: f32,
    pub active: bool,
    pub periodic: bool,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Sound {
    IdleRecent,
    Footstep,
}
#[derive(Default)]
pub struct Actions {
    pub sounds: Vec<Sound>,
    pub look_at: Option<Vec3>,
    pub look_random: bool,
    pub consumed: bool,
}
fn squared(a: Vec3, b: Vec3) -> f32 {
    let d = a - b;
    navigation::dot(d, d)
}
fn distance(a: Vec3, b: Vec3) -> f32 {
    navigation::sqrt(squared(a, b))
}
fn float(r: &mut Random, min: f32, max: f32) -> f32 {
    min + r.unit() * (max - min)
}
impl State {
    pub fn new(seed: u32) -> Self {
        Self {
            random: Random::new(seed),
            phase: Phase::Inactive,
            importance: 0.,
            cache: Cache::default(),
            current: None,
            next_find: 0.,
            next_refresh: 0.,
            satiation: 0.,
            eat_time: 0.,
            blocked_time: 0.,
            blocked_count: 0,
            feed: false,
        }
    }
    pub fn added(&mut self, id: u64, value: u32, at: Vec3, position: Vec3, profile: &[f32; 6]) {
        if accepts(profile, value) && squared(at, position) < 256. {
            self.cache.add(id);
            if self.current.is_none() {
                self.current = Some(id)
            }
        }
    }
    pub fn removed(&mut self, id: u64) {
        self.cache.remove(id);
        if self.current == Some(id) {
            self.current = None
        }
    }
    pub fn find(
        &mut self,
        items: &impl Food,
        profile: &[f32; 6],
        position: Vec3,
        time: f64,
    ) -> Option<u64> {
        if time > self.next_refresh {
            self.next_refresh = time + f64::from(float(&mut self.random, 2., 4.));
            self.cache.clear();
            items.visit(|p| {
                if accepts(profile, p.value)
                    && squared(Vec3::from_array(p.position), position) < 256.
                {
                    self.cache.add(p.id);
                }
            });
            if self.current.is_some_and(|id| !self.cache.contains(id)) {
                self.current = None;
            }
        }
        for id in self.cache.ids() {
            if let Some(p) = items.get(id)
                && self.random.unit() > squared(position, Vec3::from_array(p.position)) / 256.
            {
                return Some(id);
            }
        }
        None
    }
    fn transition(
        &mut self,
        phase: Phase,
        path: &mut DirectPath,
        items: &impl Food,
        c: &Context,
        a: &mut Actions,
    ) {
        if self.phase == phase {
            return;
        }
        self.phase = phase;
        match phase {
            Phase::Inactive => {
                self.importance = 0.;
                self.current = None;
            }
            Phase::Move => {
                if let Some(p) = self.current.and_then(|id| items.get(id)) {
                    let speed = if self.satiation == 0. {
                        float(&mut self.random, 0.5, 0.7)
                    } else {
                        0.5
                    };
                    path.set_search(
                        Target {
                            point: Some(Vec3::from_array(p.position)),
                            speed,
                            range: 1. + distance(c.eye, c.position),
                            ray: true,
                            ..Default::default()
                        },
                        if self.satiation == 0. { 1000 } else { 500 },
                        true,
                    );
                    if self.random.unit() < 0.66 {
                        a.sounds.push(Sound::IdleRecent);
                    }
                }
            }
            Phase::Moved => {}
            Phase::Eat => {
                self.eat_time = f64::from(float(&mut self.random, 4., 5.));
                self.blocked_time = 0.;
            }
        }
    }
    pub fn update(
        &mut self,
        path: &mut DirectPath,
        items: &mut impl Food,
        profile: &[f32; 6],
        c: &Context,
    ) -> Actions {
        self.feed = false;
        let mut a = Actions::default();
        if self.satiation > 0. {
            self.satiation = (self.satiation - 0.01 * c.dt).max(0.);
        }
        match self.phase {
            Phase::Inactive => {
                if self.satiation < 1. {
                    if self.current.is_none() {
                        if c.time > self.next_find {
                            self.next_find = c.time + f64::from(float(&mut self.random, 2., 4.));
                            self.current = self.find(items, profile, c.position, c.time);
                        }
                    } else {
                        self.importance = float(&mut self.random, 5., 10.);
                    }
                }
                if c.active {
                    self.transition(Phase::Move, path, items, c, &mut a);
                    self.blocked_count = 0;
                }
            }
            Phase::Move => {
                if !c.active {
                    self.transition(Phase::Inactive, path, items, c, &mut a);
                } else if self.current.is_none() {
                    self.importance = 0.;
                } else if path.stuck {
                    self.importance = 0.;
                    self.satiation += 0.75;
                } else if path.target.point.is_none() {
                    self.transition(Phase::Eat, path, items, c, &mut a);
                } else if path
                    .target
                    .point
                    .zip(self.current.and_then(|id| items.get(id)))
                    .is_some_and(|(point, p)| squared(point, Vec3::from_array(p.position)) > 0.0625)
                {
                    self.transition(Phase::Moved, path, items, c, &mut a);
                }
                if self.random.unit() < 0.1 * c.dt {
                    a.sounds.push(Sound::IdleRecent);
                }
                a.look_at = self
                    .current
                    .and_then(|id| items.get(id))
                    .map(|p| Vec3::from_array(p.position));
                a.look_random = a.look_at.is_none();
            }
            Phase::Moved => {
                a.look_at = self
                    .current
                    .and_then(|id| items.get(id))
                    .map(|p| Vec3::from_array(p.position));
                if c.periodic {
                    self.transition(Phase::Move, path, items, c, &mut a);
                }
            }
            Phase::Eat => {
                if !c.active {
                    self.transition(Phase::Inactive, path, items, c, &mut a);
                }
                if self.current.is_none() {
                    self.importance = 0.;
                }
                if let Some(p) = self.current.and_then(|id| items.get_mut(id)) {
                    let at = Vec3::from_array(p.position);
                    if squared(Vec3::new(c.eye.x, c.position.y, c.eye.z), at) < 0.64000005 {
                        self.eat_time -= f64::from(c.dt);
                        self.blocked_time = 0.;
                        if self.eat_time <= 0. {
                            self.satiation += 1.;
                            p.count = p.count.saturating_sub(1);
                            a.consumed = true;
                            if p.count == 0 {
                                p.removed = true;
                                self.importance = 0.;
                            } else if self.random.unit() < 0.5 {
                                self.importance = 0.;
                            }
                        }
                    } else {
                        path.set(Target {
                            point: Some(at),
                            speed: 0.3,
                            range: 0.5 + distance(c.eye, c.position),
                            ignore_height: true,
                            ..Default::default()
                        });
                        self.blocked_time += c.dt;
                    }
                    if self.blocked_time > 3. {
                        self.blocked_count += 1;
                        if self.blocked_count >= 3 {
                            self.importance = 0.;
                            self.satiation += 0.75;
                        } else {
                            self.transition(Phase::Move, path, items, c, &mut a);
                        }
                    }
                }
                self.feed = true;
                if self.random.unit() < 0.1 * c.dt {
                    a.sounds.push(Sound::IdleRecent);
                }
                if self.random.unit() < 1.5 * c.dt {
                    a.sounds.push(Sound::Footstep);
                }
            }
        }
        a
    }
}

#[cfg(test)]
#[path = "animal_eating_tests.rs"]
mod tests;
