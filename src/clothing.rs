//! Original layered clothing inventory and ordered insulation/density recalculation.
use crate::{inventory::Slot, noise::Random};
use serde::{Deserialize, Serialize};
use std::sync::OnceLock;
pub const FIRST: usize = 48;
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct View {
    pub layers: [Vec<u32>; 4],
    pub insulation: f32,
    pub least: usize,
    pub steed: f32,
    pub density: f32,
    pub movement: f32,
}
impl Default for View {
    fn default() -> Self {
        Self::from(&State::default())
    }
}
impl From<&State> for View {
    fn from(s: &State) -> Self {
        Self {
            layers: s.layers.clone(),
            insulation: s.insulation,
            least: s.least,
            steed: s.steed,
            density: s.density,
            movement: s.movement_factor(),
        }
    }
}
impl View {
    pub fn slot(&self, s: usize) -> Slot {
        let value = self.layers.get(s).and_then(|v| v.last()).copied();
        Slot {
            value: value.unwrap_or(0),
            count: u32::from(value.is_some()),
        }
    }
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub enum Effect {
    Drop(u32),
    Debris,
    Message(String),
    Sound { directory: String, pitch: f32 },
}
#[derive(Deserialize)]
pub struct Garment {
    pub index: u32,
    pub name: String,
    pub slot: usize,
    pub armor: f32,
    pub sturdiness: f32,
    pub insulation: f32,
    pub movement: f32,
    pub steed: f32,
    pub density: f32,
    pub outer: bool,
    pub texture: String,
    pub layer: i32,
    pub level: u32,
    pub impact: String,
}
#[derive(Deserialize)]
struct Metadata {
    metadata: Vec<Garment>,
    starter: [Vec<u32>; 4],
}
fn metadata() -> &'static Metadata {
    static DATA: OnceLock<Metadata> = OnceLock::new();
    DATA.get_or_init(|| {
        serde_json::from_str(include_str!("data/clothing24.json"))
            .expect("original clothing metadata")
    })
}
pub fn garments() -> &'static [Garment] {
    &metadata().metadata
}
pub fn garment(value: u32) -> Option<&'static Garment> {
    if value & 1023 != 203 {
        return None;
    }
    let index = (value >> 14) & 255;
    metadata()
        .metadata
        .get(index as usize)
        .filter(|g| g.index == index)
}
#[cfg(test)]
pub fn nutrition(value: u32) -> f32 {
    crate::food::properties(value).map_or(0., |p| p.nutrition)
}
#[derive(Clone, Serialize, Deserialize)]
pub struct State {
    pub layers: [Vec<u32>; 4],
    pub insulation: f32,
    pub least: usize,
    pub steed: f32,
    pub density: f32,
    pub applied: f32,
    pub random: Random,
    pub last_time: Option<f64>,
}
impl Default for State {
    fn default() -> Self {
        Self::new(42)
    }
}
impl State {
    pub fn starter(seed: u32) -> Self {
        let mut s = Self::new(seed);
        for (slot, items) in metadata().starter.iter().enumerate() {
            s.set(slot, items.clone());
        }
        s
    }
    pub fn new(seed: u32) -> Self {
        Self {
            layers: Default::default(),
            insulation: 0.,
            least: 3,
            steed: 1.,
            density: 0.8,
            applied: 0.,
            random: Random::new(seed),
            last_time: None,
        }
    }
    pub fn valid(&self) -> bool {
        self.least < 4
            && self.density.is_finite()
            && self.density > 0.
            && self.applied.is_finite()
            && self.insulation.is_finite()
            && self.insulation >= 0.
            && self.steed.is_finite()
            && self.steed > 0.
            && self.last_time.is_none_or(f64::is_finite)
            && self.layers.iter().enumerate().all(|(s, vs)| {
                vs.len() <= 16 && vs.iter().all(|v| garment(*v).is_some_and(|g| g.slot == s))
            })
    }
    pub fn slot(&self, s: usize) -> Slot {
        let value = self.layers.get(s).and_then(|v| v.last()).copied();
        Slot {
            value: value.unwrap_or(0),
            count: u32::from(value.is_some()),
        }
    }
    pub fn set(&mut self, s: usize, values: Vec<u32>) {
        if self.layers[s] == values {
            return;
        }
        self.layers[s] = values;
        let mut density = 0.;
        for layer in &self.layers {
            for &v in layer {
                density += garment(v).expect("valid clothing index").density;
            }
        }
        let delta = density - self.applied;
        self.applied += delta;
        self.density += delta;
        self.steed = 1.;
        let mut parts = [2., 0.2, 0.4, 2.];
        for (s, layer) in self.layers.iter().enumerate() {
            for &v in layer {
                let g = garment(v).unwrap();
                parts[s] += g.insulation;
                self.steed *= g.steed;
            }
        }
        self.insulation = 1. / (1. / parts[0] + 1. / parts[1] + 1. / parts[2] + 1. / parts[3]);
        let min = parts.into_iter().fold(f32::INFINITY, f32::min);
        self.least = parts.iter().position(|v| *v == min).unwrap();
    }
    pub fn can_wear(&self, value: u32) -> bool {
        garment(value).is_some_and(|g| {
            self.layers[g.slot]
                .last()
                .is_none_or(|last| g.layer > garment(*last).unwrap().layer)
        })
    }
    #[cfg(test)]
    pub fn process_capacity(&self, value: u32) -> u32 {
        u32::from(nutrition(value) > 0. || self.can_wear(value))
    }
    /// The original processing method assumes the caller checked capacity; its slot
    /// argument does not choose the body part. The garment's metadata does.
    pub fn process_clothing(&mut self, value: u32, process_count: u32) -> Slot {
        if process_count == 1
            && let Some(g) = garment(value)
        {
            let mut values = self.layers[g.slot].clone();
            values.push(value);
            self.set(g.slot, values);
        }
        Slot::default()
    }
    pub fn remove(&mut self, s: usize, count: u32) -> u32 {
        if count != 1 || self.layers[s].is_empty() {
            return 0;
        }
        let mut values = self.layers[s].clone();
        values.pop();
        self.set(s, values);
        1
    }
    pub fn movement_factor(&self) -> f32 {
        let mut factor = 1.;
        for layer in &self.layers {
            for &v in layer {
                factor *= garment(v).unwrap().movement;
            }
        }
        factor
    }
    pub fn armor(&mut self, mut power: f32, creative: bool) -> (f32, Vec<Effect>) {
        let mut effects = Vec::new();
        let roll = self.random.unit();
        let slot = if roll < 0.1 {
            3
        } else if roll < 0.3 {
            2
        } else if roll < 0.9 {
            1
        } else {
            0
        };
        let durability = (crate::item_damage::properties(203).durability + 1) as f32;
        let mut values = self.layers[slot].clone();
        for value in &mut values {
            let g = garment(*value).unwrap();
            let limit =
                (durability - crate::item_damage::get(*value) as f32) / durability * g.sturdiness;
            let absorbed = (power * g.armor.clamp(0., 1.)).min(limit);
            if absorbed > 0. {
                power -= absorbed;
                if !creative {
                    let damage = absorbed / g.sturdiness * durability + 0.001;
                    let count = damage.floor() as u32
                        + u32::from(self.random.unit() < damage - damage.floor());
                    *value = crate::item_damage::damage(*value, count);
                }
                if !g.impact.is_empty() {
                    effects.push(Effect::Sound {
                        directory: g.impact.clone(),
                        pitch: -0.3 + 0.6 * self.random.unit(),
                    });
                }
            }
        }
        values.retain(|v| {
            let keep = v & 1023 == 203;
            if !keep {
                effects.push(Effect::Debris);
            }
            keep
        });
        self.set(slot, values);
        (power.max(0.), effects)
    }
    #[allow(clippy::too_many_arguments)] // Original subsystem inputs stay explicit for reference replay.
    pub fn update(
        &mut self,
        time: f64,
        dt: f32,
        level: f32,
        creative: bool,
        mechanics: bool,
        moving: bool,
        wet: f32,
    ) -> Vec<Effect> {
        let mut effects = Vec::new();
        if !creative && mechanics && crate::spread::periodic(time, dt, 0.5) {
            for slot in 0..4 {
                let mut values = self.layers[slot].clone();
                values.retain(|v| {
                    let g = garment(*v).unwrap();
                    let keep = g.level as f32 <= level;
                    if !keep {
                        effects.push(Effect::Message(format!(
                            "Must be level {} to wear {}",
                            g.level, g.name
                        )));
                        effects.push(Effect::Drop(*v));
                    }
                    keep
                });
                self.set(slot, values);
            }
        }
        if !creative && mechanics && crate::spread::periodic(time, dt, 2.) && moving {
            if let Some(previous) = self.last_time {
                for slot in 0..4 {
                    let mut values = self.layers[slot].clone();
                    let mut changed = false;
                    for v in &mut values {
                        let g = garment(*v).unwrap();
                        let period = if wet > 0. {
                            10. * g.sturdiness
                        } else {
                            20. * g.sturdiness
                        };
                        if (time / f64::from(period)).floor()
                            > (previous / f64::from(period)).floor()
                            && self.random.unit() < 0.75
                        {
                            *v = crate::item_damage::damage(*v, 1);
                            changed = true;
                        }
                    }
                    values.retain(|v| {
                        let keep = v & 1023 == 203;
                        if !keep {
                            effects.push(Effect::Debris);
                            effects.push(Effect::Message("Your clothing has worn out".into()));
                        }
                        keep
                    });
                    if changed {
                        self.set(slot, values);
                    }
                }
            }
            self.last_time = Some(time);
        }
        effects
    }
}
