//! Stable thermometer save and wire data; live readings belong to ECS entities.
use serde::{Deserialize, Serialize};
#[derive(Clone, Serialize, Deserialize)]
pub struct Meter {
    pub point: [i32; 3],
    pub reading: i32,
}
#[derive(Clone, Default, Serialize, Deserialize)]
pub struct State {
    pub slots: Vec<Option<Meter>>,
    pub free: Vec<usize>,
    pub copy: Vec<[i32; 3]>,
    pub index: usize,
    #[serde(skip)]
    pub modified: Vec<[i32; 3]>,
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
    pub fn valid(&self) -> bool {
        let unique: std::collections::BTreeSet<_> = self.cells().map(|m| m.point).collect();
        let free: std::collections::BTreeSet<_> = self.free.iter().copied().collect();
        unique.len() == self.cells().count()
            && self.cells().all(|m| {
                sc_core::is_valid_y(m.point[1])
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
    pub fn reading(&self, p: bevy::math::IVec3) -> i32 {
        self.cells()
            .find(|meter| meter.point == p.to_array())
            .map_or(0, |meter| meter.reading)
    }
}
