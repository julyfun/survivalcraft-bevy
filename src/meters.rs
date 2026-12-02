//! Original thermometer dictionary, immediate reading and staggered update schedule.
use crate::thermal;
use bevy::math::IVec3;
use serde::{Deserialize, Serialize};
pub trait World: thermal::World {
    fn destroy(&mut self, p: IVec3);
    fn invalidate(&mut self, p: IVec3);
}
#[derive(Clone, Serialize, Deserialize)]
pub struct Meter {
    pub point: [i32; 3],
    pub reading: i32,
}
#[derive(Clone, Default, Serialize, Deserialize)]
pub struct State {
    slots: Vec<Option<Meter>>,
    free: Vec<usize>,
    pub copy: Vec<[i32; 3]>,
    pub index: usize,
    #[serde(skip)]
    modified: Vec<[i32; 3]>,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct View {
    pub cell: [i32; 3],
    pub reading: i32,
}
impl State {
    pub fn cells(&self) -> impl Iterator<Item = &Meter> {
        self.slots.iter().flatten()
    }
    pub fn has_work(&self) -> bool {
        self.cells().next().is_some() || self.index < self.copy.len() || !self.modified.is_empty()
    }
    pub fn valid(&self) -> bool {
        let unique: std::collections::BTreeSet<_> = self.cells().map(|m| m.point).collect();
        let free: std::collections::BTreeSet<_> = self.free.iter().copied().collect();
        unique.len() == self.cells().count()
            && self.cells().all(|m| {
                (0..256).contains(&m.point[1])
                    && m.point[0].unsigned_abs() <= 1_000_000
                    && m.point[2].unsigned_abs() <= 1_000_000
            })
            && self.index <= self.copy.len()
            && free.len() == self.free.len()
            && free.len() == self.slots.iter().filter(|m| m.is_none()).count()
            && free
                .iter()
                .all(|i| self.slots.get(*i).is_some_and(Option::is_none))
    }
    fn find(&self, p: IVec3) -> Option<usize> {
        self.slots
            .iter()
            .position(|m| m.as_ref().is_some_and(|m| m.point == p.to_array()))
    }
    #[cfg(test)]
    pub fn reading(&self, p: IVec3) -> i32 {
        self.find(p)
            .map_or(0, |i| self.slots[i].as_ref().unwrap().reading)
    }
    pub fn remove(&mut self, p: IVec3) {
        if let Some(i) = self.find(p) {
            self.slots[i] = None;
            self.free.push(i);
        }
    }
    pub fn simulate(&mut self, world: &mut impl World, p: IVec3) {
        let Some(i) = self.find(p) else {
            return;
        };
        let result = thermal::calculate(world, p, 0., 0.);
        let reading = result.environment.round_ties_even() as i32;
        let meter = self.slots[i].as_mut().unwrap();
        if meter.reading != reading {
            meter.reading = reading;
            world.invalidate(p);
        }
    }
    pub fn register(&mut self, world: &mut impl World, p: IVec3) {
        if world.value(p) & 1023 == 120 {
            if let Some(i) = self.find(p) {
                self.slots[i].as_mut().unwrap().reading = 0;
            } else {
                let m = Some(Meter {
                    point: p.to_array(),
                    reading: 0,
                });
                if let Some(i) = self.free.pop() {
                    self.slots[i] = m;
                } else {
                    self.slots.push(m);
                }
            }
            self.simulate(world, p);
        } else {
            self.remove(p);
        }
    }
    pub fn changed(&mut self, world: &mut impl World, p: IVec3) {
        self.register(world, p);
        if !self.modified.contains(&p.to_array()) {
            self.modified.push(p.to_array());
        }
    }
    pub fn process_modified(&mut self, world: &mut impl World) {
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
                    let value = world.value(q);
                    if !matches!(value & 1023, 120 | 121) {
                        continue;
                    }
                    if let Some(face) = [
                        IVec3::Z,
                        IVec3::X,
                        IVec3::NEG_Z,
                        IVec3::NEG_X,
                        IVec3::Y,
                        IVec3::NEG_Y,
                    ]
                    .get((value >> 14) as usize)
                    .copied()
                        && thermal::properties(world.value(q - face)).transparent
                    {
                        world.destroy(q);
                        self.changed(world, q);
                    }
                }
            }
        }
    }
    pub fn discard(&mut self, chunk: [i32; 2]) {
        let points: Vec<_> = self
            .cells()
            .filter(|m| {
                m.point[0].div_euclid(16) == chunk[0] && m.point[2].div_euclid(16) == chunk[1]
            })
            .map(|m| m.point)
            .collect();
        for p in points {
            self.remove(IVec3::from_array(p));
        }
    }
    pub fn update(&mut self, world: &mut impl World, time: f64, dt: f32) {
        if self.index < self.copy.len() {
            let period = ((4 / self.copy.len()) as f64).max(0.5);
            if crate::spread::periodic(time, dt, period) {
                let p = IVec3::from_array(self.copy[self.index]);
                self.simulate(world, p);
                self.index += 1;
            }
        } else if self.cells().next().is_some() {
            self.index = 0;
            self.copy = self.cells().map(|m| m.point).collect();
        }
    }
}
