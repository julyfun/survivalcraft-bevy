//! Creature loot: sorted tables, timing, probability and single-item drops.
use sc_core::noise::Random;
use serde::{Deserialize, Serialize};
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Entry {
    pub value: u32,
    pub min: i32,
    pub max: i32,
    pub probability: f32,
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Profile {
    pub normal: Vec<Entry>,
    pub burning: Vec<Entry>,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct State {
    pub dropped: bool,
    pub random: Random,
}
impl State {
    pub fn new(seed: u32) -> Self {
        Self {
            dropped: false,
            random: Random::new(seed),
        }
    }
    pub fn update(
        &mut self,
        profile: &Profile,
        age: f64,
        death: Option<f64>,
        corpse: f32,
        burning: bool,
    ) -> Vec<u32> {
        if self.dropped || !death.is_some_and(|time| age >= time + f64::from(corpse)) {
            return Vec::new();
        }
        self.dropped = true;
        let mut items = Vec::new();
        for item in if burning {
            &profile.burning
        } else {
            &profile.normal
        } {
            if self.random.unit() < item.probability {
                for _ in 0..self.random.range(item.min, item.max) {
                    items.push(item.value);
                }
            }
        }
        items
    }
}
