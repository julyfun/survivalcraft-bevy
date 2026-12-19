//! Campfire behavior: fuel rounding, timed decay and block lifecycles.
use sc_core::noise::Random;
use bevy::math::IVec3;
use serde::{Deserialize, Serialize};
use std::sync::{Arc, OnceLock};
pub trait World {
    fn value(&self, p: IVec3) -> u32;
    fn change(&mut self, p: IVec3, value: u32);
    fn destroy(&mut self, p: IVec3);
    fn explode(&mut self, p: IVec3, value: u32) -> bool;
    fn precipitation(&self, p: IVec3) -> (f32, i32);
    fn listener_squared(&self, p: IVec3) -> f32;
    fn sound(&mut self, p: IVec3, increase: bool);
}
#[derive(Deserialize)]
pub struct Property {
    pub transparent: bool,
    pub coolant: bool,
}
#[derive(bevy::prelude::Resource, Clone)]
pub struct Profiles(Arc<Vec<Property>>);
impl Profiles {
    pub fn load() -> Result<Self, String> {
        static DATA: OnceLock<Result<Profiles, String>> = OnceLock::new();
        DATA.get_or_init(|| Self::from_json(include_str!("../../../data/campfire24.json")))
            .as_ref()
            .cloned()
            .map_err(Clone::clone)
    }
    pub fn from_json(json: &str) -> Result<Self, String> {
        let data: Vec<Property> =
            serde_json::from_str(json).map_err(|e| format!("Invalid campfire catalog: {e}"))?;
        if data.len() != 1024 {
            return Err("Campfire catalog must contain 1024 block profiles".into());
        }
        Ok(Self(Arc::new(data)))
    }
    pub fn get(&self, value: u32) -> &Property {
        &self.0[(value & 1023) as usize]
    }
}
/// Pickable callbacks execute inside its terrain integration, before its bounce and fluid tests.
pub struct PickableWorld<'a> {
    pub terrain: &'a mut crate::terrain::Terrain,
    pub spread: &'a mut crate::spread::Spread,
    pub catalog: &'a crate::catalog::Catalog,
    pub requests: &'a mut Vec<crate::explosions::Request>,
    pub effects: &'a mut Vec<crate::blast::Effect>,
}
impl World for PickableWorld<'_> {
    fn value(&self, p: IVec3) -> u32 {
        self.terrain.value(p)
    }
    fn change(&mut self, p: IVec3, value: u32) {
        self.spread.change(self.terrain, p, value);
    }
    fn destroy(&mut self, p: IVec3) {
        self.spread.destroy(self.terrain, self.catalog, p, 0);
    }
    fn explode(&mut self, p: IVec3, value: u32) -> bool {
        let b = crate::explosions::properties(value);
        let pressure = b.pressure[((value >> 14) & 15) as usize];
        if pressure > 0. {
            self.requests.push(crate::explosions::Request {
                cell: p.to_array(),
                pressure,
                incendiary: b.incendiary,
                silent: false,
            });
            true
        } else {
            false
        }
    }
    fn precipitation(&self, p: IVec3) -> (f32, i32) {
        let shaft = crate::weather::column(self.terrain, p.x, p.z);
        (shaft.intensity, shaft.y_limit)
    }
    fn listener_squared(&self, _: IVec3) -> f32 {
        f32::MAX
    }
    fn sound(&mut self, p: IVec3, increase: bool) {
        self.effects.push(crate::blast::campfire_sound(p, increase));
    }
}
#[derive(Clone, Serialize, Deserialize)]
pub struct State {
    pub random: Random,
    pub index: i32,
    pub volume: f32,
    // Slot-retaining map enumeration reuses the most recently freed slot.
    slots: Vec<Option<[i32; 3]>>,
    free: Vec<usize>,
    modified: Vec<[i32; 3]>,
}
impl State {
    pub fn new(seed: u32) -> Self {
        Self {
            random: Random::new(seed),
            index: 0,
            volume: 0.,
            slots: Vec::new(),
            free: Vec::new(),
            modified: Vec::new(),
        }
    }
    pub fn cells(&self) -> impl Iterator<Item = &[i32; 3]> {
        self.slots.iter().flatten()
    }
    pub fn has_work(&self) -> bool {
        self.cells().next().is_some() || !self.modified.is_empty() || self.volume > 0.
    }
    pub fn has_modified(&self) -> bool {
        !self.modified.is_empty()
    }
    pub fn valid(&self) -> bool {
        let unique: std::collections::BTreeSet<_> = self.cells().collect();
        unique.len() == self.cells().count()
            && self.cells().all(|p| sc_core::is_valid_y(p[1]))
            && self.volume.is_finite()
            && self.volume >= 0.
            && self
                .free
                .iter()
                .all(|&i| self.slots.get(i).is_some_and(Option::is_none))
            && self
                .free
                .iter()
                .copied()
                .collect::<std::collections::BTreeSet<_>>()
                .len()
                == self.free.len()
            && self.slots.iter().filter(|s| s.is_none()).count() == self.free.len()
    }
    fn remove(&mut self, p: IVec3) {
        if let Some(i) = self.slots.iter().position(|v| *v == Some(p.to_array())) {
            self.slots[i] = None;
            self.free.push(i);
        }
    }
    pub fn generated(&mut self, p: IVec3, value: u32) {
        if value & 1023 == 209 && value >> 14 > 0 && !self.cells().any(|v| *v == p.to_array()) {
            if let Some(i) = self.free.pop() {
                self.slots[i] = Some(p.to_array());
            } else {
                self.slots.push(Some(p.to_array()));
            }
        }
    }
    pub fn changed(&mut self, p: IVec3, value: u32) {
        self.remove(p);
        self.generated(p, value);
        if !self.modified.contains(&p.to_array()) {
            self.modified.push(p.to_array());
        }
    }
    pub fn process_modified(&mut self, profiles: &Profiles, world: &mut impl World) {
        while !self.modified.is_empty() {
            for p in std::mem::take(&mut self.modified) {
                for d in [
                    IVec3::NEG_X,
                    IVec3::X,
                    IVec3::NEG_Y,
                    IVec3::Y,
                    IVec3::NEG_Z,
                    IVec3::Z,
                ] {
                    let q = IVec3::from_array(p) + d;
                    if world.value(q) & 1023 == 209
                        && profiles.get(world.value(q - IVec3::Y)).transparent
                    {
                        world.destroy(q);
                        self.changed(q, world.value(q));
                    }
                }
            }
        }
    }
    pub fn resize(&mut self, world: &mut impl World, p: IVec3, steps: i32, sound: bool) -> bool {
        let value = world.value(p);
        let old = (value >> 14) as i32;
        if old > 0 {
            let next = (old + steps).clamp(0, 15);
            if old != next {
                let value = (value & 0x3fff) | ((next as u32) << 14);
                world.change(p, value);
                self.changed(p, value);
                if sound {
                    world.sound(p, steps >= 0);
                }
                return true;
            }
        }
        false
    }
    pub fn fuel(
        &mut self,
        profiles: &Profiles,
        world: &mut impl World,
        p: IVec3,
        value: u32,
        count: i32,
    ) -> bool {
        if world.value(p) >> 14 > 0 {
            if world.explode(p, value) {
                return true;
            }
            if profiles.get(value).coolant {
                return self.resize(world, p, -1, true);
            }
            let fuel = crate::furnace::fuel(value);
            if fuel.heat > 0. {
                let f = count as f32 * fuel.duration.min(20.) / 5.;
                let mut steps = f as i32;
                if self.random.unit() < f - steps as f32 {
                    steps += 1;
                }
                return steps <= 0 || self.resize(world, p, steps, true);
            }
        }
        false
    }
    pub fn advance_idle(&mut self, time: f64, dt: f32) -> bool {
        if crate::spread::periodic(time, dt, 5.) {
            self.index = self.index.wrapping_add(1);
            true
        } else {
            false
        }
    }
    pub fn update(
        &mut self,
        world: &mut impl World,
        time: f64,
        dt: f32,
        real_time: f64,
        real_dt: f32,
    ) {
        if self.advance_idle(time, dt) {
            let reduce: Vec<_> = self
                .cells()
                .copied()
                .filter(|p| {
                    let p = IVec3::from_array(*p);
                    let (intensity, limit) = world.precipitation(p);
                    (intensity > 0. && p.y >= limit - 1) || self.index % 6 == 0
                })
                .collect();
            for p in reduce {
                self.resize(world, IVec3::from_array(p), -1, true);
            }
        }
        if crate::spread::periodic(real_time, real_dt, 0.5) {
            let d = self
                .cells()
                .map(|p| world.listener_squared(IVec3::from_array(*p)))
                .fold(f32::MAX, f32::min)
                .sqrt();
            self.volume = if d > 2. {
                2. / (2. + 2. * (d - 2.).max(0.))
            } else {
                1.
            };
        }
    }
    pub fn discard(&mut self, world: &mut impl World, chunk: [i32; 2]) {
        let points: Vec<_> = self
            .cells()
            .copied()
            .filter(|p| p[0].div_euclid(16) == chunk[0] && p[2].div_euclid(16) == chunk[1])
            .collect();
        for p in points {
            let p = IVec3::from_array(p);
            self.resize(world, p, -15, false);
            self.remove(p);
        }
    }
}
