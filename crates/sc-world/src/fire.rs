//! Fire scanning, face timers and deferred burn/expansion.
use sc_core::noise::Random;
use bevy::math::IVec3;
use serde::{Deserialize, Serialize};
use std::sync::{Arc, OnceLock};
#[derive(bevy::prelude::Resource, Clone)]
pub struct Profiles(Arc<Vec<f32>>);
impl Profiles {
    pub fn load() -> Result<Self, String> {
        static DATA: OnceLock<Result<Profiles, String>> = OnceLock::new();
        DATA.get_or_init(|| Self::from_json(include_str!("../../../data/explosion-properties24.json")))
            .as_ref()
            .cloned()
            .map_err(Clone::clone)
    }
    pub fn from_json(json: &str) -> Result<Self, String> {
        #[derive(Deserialize)]
        struct Block {
            fire_duration: f32,
        }
        #[derive(Deserialize)]
        struct Catalog {
            blocks: Vec<Block>,
        }
        let data: Catalog =
            serde_json::from_str(json).map_err(|e| format!("Invalid fire catalog: {e}"))?;
        if data.blocks.len() != 1024
            || data
                .blocks
                .iter()
                .any(|b| !b.fire_duration.is_finite() || b.fire_duration < 0.)
        {
            return Err("Fire catalog requires 1024 finite nonnegative durations".into());
        }
        Ok(Self(Arc::new(
            data.blocks.into_iter().map(|b| b.fire_duration).collect(),
        )))
    }
    pub fn duration(&self, value: u32) -> f32 {
        self.0[(value & 1023) as usize]
    }
}
pub const FACES: [IVec3; 5] = [IVec3::Z, IVec3::X, IVec3::NEG_Z, IVec3::NEG_X, IVec3::NEG_Y];
const NOTIFY: [IVec3; 7] = [
    IVec3::ZERO,
    IVec3::NEG_X,
    IVec3::X,
    IVec3::NEG_Y,
    IVec3::Y,
    IVec3::NEG_Z,
    IVec3::Z,
];
pub trait World {
    fn value(&self, p: IVec3) -> u32;
    /// Change terrain and run other block lifecycles. Fire's own callbacks are handled by State.
    fn change(&mut self, p: IVec3, value: u32) -> bool;
    fn listener_distance_squared(&self, _p: IVec3) -> f32 {
        f32::MAX
    }
    fn view_distance(&self, _p: IVec3) -> f32 {
        f32::MAX.sqrt()
    }
    fn burnt(&mut self, _p: IVec3, _debris: bool, _pitch: Option<f32>) {}
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Data {
    pub point: [i32; 3],
    pub times: [f32; 5],
    pub expand: f32,
}
#[derive(Clone, Serialize, Deserialize)]
pub struct State {
    pub random: Random,
    // Slot-retaining map enumeration reuses the most recently freed slot.
    slots: Vec<Option<Data>>,
    free: Vec<usize>,
    pub copy: Vec<[i32; 3]>,
    pub index: usize,
    pub remainder: f32,
    pub last_time: f64,
    pub last_duration: f32,
    pub burn: Vec<([i32; 3], f32)>,
    pub expand: Vec<([i32; 3], f32)>,
    pub sound_intensity: f32,
    pub sound_volume: f32,
    modified: Vec<[i32; 3]>,
}
impl Default for State {
    fn default() -> Self {
        Self::new(0)
    }
}
pub fn expansion() -> &'static [(IVec3, f32)] {
    static DATA: OnceLock<Vec<(IVec3, f32)>> = OnceLock::new();
    DATA.get_or_init(|| {
        let mut result = Vec::new();
        for x in -2i32..=2 {
            for y in -1i32..=2 {
                for z in -2i32..=2 {
                    if x == 0 && y == 0 && z == 0 {
                        continue;
                    }
                    if ((x * x + y * y + z * z) as f32).sqrt() <= if y < 0 { 1.5 } else { 2.5 } {
                        let horizontal = ((x * x + z * z) as f32).sqrt();
                        let vertical = if y > 0 { 0.5 * y as f32 } else { -y as f32 };
                        result.push((IVec3::new(x, y, z), 0.02 / (horizontal + vertical)));
                    }
                }
            }
        }
        result
    })
}
impl State {
    pub fn new(seed: u32) -> Self {
        Self {
            random: Random::new(seed),
            slots: Vec::new(),
            free: Vec::new(),
            copy: Vec::new(),
            index: 0,
            remainder: 0.,
            last_time: 0.,
            last_duration: 0.,
            burn: Vec::new(),
            expand: Vec::new(),
            sound_intensity: 0.,
            sound_volume: 0.,
            modified: Vec::new(),
        }
    }
    pub fn cells(&self) -> impl Iterator<Item = &Data> {
        self.slots.iter().flatten()
    }
    pub fn has_work(&self) -> bool {
        self.cells().next().is_some()
            || !self.copy.is_empty()
            || !self.burn.is_empty()
            || !self.expand.is_empty()
            || !self.modified.is_empty()
    }
    pub fn has_modified(&self) -> bool {
        !self.modified.is_empty()
    }
    pub fn valid(&self) -> bool {
        use std::collections::BTreeSet;
        let points: BTreeSet<_> = self.cells().map(|f| f.point).collect();
        let empty: BTreeSet<_> = self
            .slots
            .iter()
            .enumerate()
            .filter_map(|(i, f)| f.is_none().then_some(i))
            .collect();
        points.len() == self.cells().count()
            && empty == self.free.iter().copied().collect()
            && empty.len() == self.free.len()
            && self.cells().all(|f| {
                sc_core::is_valid_y(f.point[1])
                    && f.times.iter().all(|t| t.is_finite())
                    && f.expand.is_finite()
                    && f.expand >= 0.
            })
            && (self.copy.is_empty() || self.index <= self.copy.len())
            && self.remainder.is_finite()
            && (0. ..1.).contains(&self.remainder)
            && self.last_time.is_finite()
            && self.last_time >= 0.
            && self.last_duration.is_finite()
            && self.last_duration >= 0.
            && self
                .burn
                .iter()
                .chain(&self.expand)
                .all(|(_, e)| e.is_finite() && *e >= 0.)
    }
    fn find(&self, p: [i32; 3]) -> Option<usize> {
        self.slots
            .iter()
            .position(|f| f.as_ref().is_some_and(|f| f.point == p))
    }
    fn initialize(
        profiles: &Profiles,
        world: &impl World,
        random: &mut Random,
        f: &mut Data,
        face: usize,
    ) {
        let p = IVec3::from_array(f.point) + FACES[face];
        f.times[face] = profiles.duration(world.value(p)) * (0.75 + 0.5 * random.unit());
    }
    pub fn add(&mut self, profiles: &Profiles, world: &impl World, p: IVec3, expand: f32) {
        if self.find(p.to_array()).is_some() {
            return;
        }
        let mut data = Data {
            point: p.to_array(),
            times: [0.; 5],
            expand,
        };
        for face in 0..5 {
            Self::initialize(profiles, world, &mut self.random, &mut data, face);
        }
        if let Some(i) = self.free.pop() {
            self.slots[i] = Some(data);
        } else {
            self.slots.push(Some(data));
        }
    }
    pub fn remove(&mut self, p: IVec3) {
        if let Some(i) = self.find(p.to_array()) {
            self.slots[i] = None;
            self.free.push(i);
        }
    }
    pub fn discard(&mut self, chunk: [i32; 2]) {
        let points: Vec<_> = self
            .cells()
            .filter(|f| {
                f.point[0].div_euclid(16) == chunk[0] && f.point[2].div_euclid(16) == chunk[1]
            })
            .map(|f| f.point)
            .collect();
        for p in points {
            self.remove(IVec3::from_array(p));
        }
    }
    /// Called after an external terrain change; old fire removals and new fire additions are synchronous.
    pub fn changed(&mut self, profiles: &Profiles, world: &impl World, p: IVec3) {
        if world.value(p) & 1023 == 104 {
            self.add(profiles, world, p, 1.);
        } else {
            self.remove(p);
        }
        if !self.modified.contains(&p.to_array()) {
            self.modified.push(p.to_array());
        }
    }
    fn change(&mut self, profiles: &Profiles, world: &mut impl World, p: IVec3, value: u32) {
        if world.change(p, value) {
            self.changed(profiles, world, p);
        }
    }
    pub fn ignite(
        &mut self,
        profiles: &Profiles,
        world: &mut impl World,
        p: IVec3,
        expand: f32,
    ) -> bool {
        if profiles.duration(world.value(p)) == 0. {
            return false;
        }
        let mut result = false;
        for (i, d) in [IVec3::Z, IVec3::X, IVec3::NEG_Z, IVec3::NEG_X, IVec3::Y]
            .into_iter()
            .enumerate()
        {
            let q = p + d;
            let v = world.value(q);
            if matches!(v & 1023, 0 | 104 | 61) {
                let data = (if v & 1023 == 104 { v >> 14 } else { 0 })
                    | ((1 << ((i + 2) % 4)) & if i < 4 { 15 } else { 0 });
                self.add(profiles, world, q, expand);
                self.change(profiles, world, q, 104 | (data << 14));
                result = true;
            }
        }
        result
    }
    pub fn neighbor(
        &mut self,
        profiles: &Profiles,
        world: &mut impl World,
        p: IVec3,
        changed: IVec3,
    ) {
        let mut data = world.value(p) >> 14;
        for (face, d) in FACES[..4].iter().enumerate() {
            if data & (1 << face) != 0 && profiles.duration(world.value(p + *d)) == 0. {
                data &= !(1 << face);
            }
        }
        if let Some(f) = self
            .slots
            .iter_mut()
            .flatten()
            .find(|f| f.point == p.to_array())
        {
            for (face, d) in FACES.iter().enumerate() {
                if (if face == 4 {
                    data == 0
                } else {
                    data & (1 << face) != 0
                }) && changed == p + *d
                {
                    Self::initialize(profiles, world, &mut self.random, f, face);
                }
            }
        }
        let id = if data == 0 && profiles.duration(world.value(p - IVec3::Y)) == 0. {
            0
        } else {
            104
        };
        self.change(profiles, world, p, id | (data << 14));
    }
    pub fn process_modified(&mut self, profiles: &Profiles, world: &mut impl World) {
        for p in std::mem::take(&mut self.modified) {
            let p = IVec3::from_array(p);
            for d in NOTIFY {
                let q = p + d;
                if world.value(q) & 1023 == 104 {
                    self.neighbor(profiles, world, q, p);
                }
            }
        }
    }
    pub fn advance_idle(&mut self, time: f64) {
        self.index = 0;
        self.last_duration = (time - self.last_time) as f32;
        self.last_time = time;
        self.sound_volume = 0.;
    }
    pub fn update(&mut self, profiles: &Profiles, world: &mut impl World, time: f64, dt: f32) {
        if self.copy.is_empty() {
            self.copy = self.cells().map(|f| f.point).collect();
            self.index = 0;
            self.last_duration = (time - self.last_time) as f32;
            self.last_time = time;
            if self.copy.is_empty() {
                self.sound_volume = 0.;
            }
        }
        if !self.copy.is_empty() {
            let scan = (dt * self.copy.len() as f32 + self.remainder).min(50.);
            let count = scan as usize;
            self.remainder = scan - count as f32;
            let end = (self.index + count).min(self.copy.len());
            while self.index < end {
                if let Some(f) = self
                    .slots
                    .iter_mut()
                    .flatten()
                    .find(|f| f.point == self.copy[self.index])
                {
                    let p = IVec3::from_array(f.point);
                    let data = world.value(p) >> 14;
                    self.sound_intensity += 1. / (world.listener_distance_squared(p) + 0.01);
                    for (face, d) in FACES.iter().enumerate() {
                        if if face == 4 {
                            data != 0
                        } else {
                            data & (1 << face) == 0
                        } {
                            continue;
                        }
                        f.times[face] -= self.last_duration;
                        let expand = f.expand * 0.85;
                        if f.times[face] <= 0.
                            && !self.burn.iter().any(|(q, _)| *q == (p + *d).to_array())
                        {
                            self.burn.push(((p + *d).to_array(), expand));
                        }
                        if face < 4 {
                            for &(offset, probability) in expansion() {
                                if self.random.unit() < probability * self.last_duration * f.expand
                                {
                                    let q = (p + *d + offset).to_array();
                                    if let Some((_, e)) =
                                        self.expand.iter_mut().find(|(r, _)| *r == q)
                                    {
                                        *e = expand;
                                    } else {
                                        self.expand.push((q, expand));
                                    }
                                }
                            }
                        }
                    }
                }
                self.index += 1;
            }
            if self.index >= self.copy.len() {
                self.sound_volume = 0.75 * self.sound_intensity;
                self.copy.clear();
                self.sound_intensity = 0.;
            }
        }
        if crate::spread::periodic(time, dt, 5.) {
            let (mut particles, mut sounds) = (0, 0);
            for (p, expand) in std::mem::take(&mut self.burn) {
                let p = IVec3::from_array(p);
                self.change(profiles, world, p, 0);
                if expand > 0.25 {
                    for d in [IVec3::Z, IVec3::X, IVec3::NEG_Z, IVec3::NEG_X, IVec3::Y] {
                        self.ignite(profiles, world, p + d, expand);
                    }
                }
                let distance = world.view_distance(p);
                let debris = particles < 15 && distance < 24.;
                if debris {
                    particles += 1;
                }
                let pitch = if sounds < 4 && distance < 16. {
                    sounds += 1;
                    Some(-0.25 + 0.5 * self.random.unit())
                } else {
                    None
                };
                world.burnt(p, debris, pitch);
            }
            for (p, expand) in std::mem::take(&mut self.expand) {
                self.ignite(profiles, world, IVec3::from_array(p), expand);
            }
        }
    }
}
