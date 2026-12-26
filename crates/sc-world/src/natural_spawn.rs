//! Original natural-creature rules. Logical habitat only; no renderer or input device.
use sc_core::builtin::Json;
use serde::{Deserialize, Serialize};
#[derive(Debug, Deserialize)]
pub struct Kind {
    pub name: String,
    pub location: u8,
    pub random: bool,
    pub constant: bool,
}
#[derive(Debug, Deserialize)]
pub struct Material {
    pub id: u16,
    pub collidable: bool,
    pub leaves: bool,
    pub water: bool,
}
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Defaults {
    pub auto_despawn: bool,
    pub constant: bool,
}
#[derive(Deserialize)]
pub struct Data {
    pub metadata: Vec<Kind>,
    pub traits: Vec<Material>,
}
static DATA: Json<Data> = Json::new(
    "natural creature metadata",
    include_bytes!("../../../data/natural-spawn24.json"),
)
.checked(|data: &Data| {
    if data.metadata.len() != 58
        || data.metadata.iter().any(|kind| kind.location > 2)
        || data.traits.len() != 1024
        || data
            .traits
            .iter()
            .enumerate()
            .any(|(i, material)| usize::from(material.id) != i)
    {
        return Err("Invalid spawn kind order or packed material table");
    }
    Ok(())
});

pub fn validate_metadata() -> Result<(), &'static str> {
    DATA.validate()
}

pub fn data() -> &'static Data {
    static EMPTY: Data = Data {
        metadata: Vec::new(),
        traits: Vec::new(),
    };
    DATA.get().unwrap_or(&EMPTY)
}

pub fn material(value: u32) -> &'static Material {
    static UNKNOWN: Material = Material {
        id: 0,
        collidable: true,
        leaves: false,
        water: false,
    };
    data()
        .traits
        .get((value & 1023) as usize)
        .unwrap_or(&UNKNOWN)
}
#[derive(Clone, Copy, Debug, Deserialize)]
pub struct Habitat {
    pub shore: f32,
    pub sky: f32,
    pub temperature: i32,
    pub humidity: i32,
    pub y: i32,
    pub top: i32,
    pub under: u16,
    pub light: u8,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ExtraSpawn {
    pub weight: f32,
    pub temperature: [i32; 2],
    pub humidity: [i32; 2],
    pub ground: Vec<u16>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ExtraSpawnEntry {
    pub template: String,
    pub rule: ExtraSpawn,
}

impl ExtraSpawn {
    pub fn validate(&self, name: &str) -> Result<(), String> {
        let valid_range = |[lo, hi]: [i32; 2]| 0 <= lo && lo <= hi && hi <= 15;
        if !self.weight.is_finite()
            || self.weight <= 0.
            || self.weight > 10.
            || !valid_range(self.temperature)
            || !valid_range(self.humidity)
            || self.ground.is_empty()
            || self.ground.iter().any(|&id| id >= 1024)
        {
            return Err(format!("Invalid natural_spawn for {name}"));
        }
        Ok(())
    }

    pub fn suitable(&self, h: Habitat) -> f32 {
        let [t0, t1] = self.temperature;
        let [u0, u1] = self.humidity;
        if h.shore > 20.
            && (t0..=t1).contains(&h.temperature)
            && (u0..=u1).contains(&h.humidity)
            && self.ground.contains(&h.under)
        {
            self.weight
        } else {
            0.
        }
    }
}

/// All 58 original suitability closures, in original registration order. This is
/// the base suitability; the exact-name population reduction is applied by callers.
pub fn weight(kind: usize, h: Habitat) -> f32 {
    let Habitat {
        shore: d,
        sky,
        temperature: t,
        humidity: u,
        y,
        top,
        under: b,
        light: l,
    } = h;
    let soil = matches!(b, 8 | 2);
    let rock = soil || b == 3;
    let sand = rock || b == 7;
    let snow = rock || b == 62;
    let cave = matches!(b, 3 | 67 | 4 | 66 | 2 | 7);
    let leaf = material(u32::from(b)).leaves;
    let night = sky < 0.1;
    let (ok, w) = match kind {
        0 => (
            u > 8 && t > 4 && d > 40. && y >= top && (leaf || b == 18 || soil),
            2.,
        ),
        1 => (
            (u <= 8 || t <= 4) && d > 40. && y >= top && (leaf || b == 62 || soil || b == 7),
            2.,
        ),
        2 => (
            d > -100. && d < 40. && y >= top && matches!(b, 18 | 7 | 6 | 62),
            2.,
        ),
        3 => (
            t > 3 && d > 30. && y >= top && (leaf || soil || b == 7),
            1.5,
        ),
        4 => (
            t > 3 && d > 20. && y >= top && (leaf || soil || b == 7),
            1.5,
        ),
        5 => (d > 20. && u > 8 && y < 80 && soil, 0.25),
        6 => (d > 20. && u > 4 && t >= 8 && y < 70 && soil, 0.05),
        7 => (d > 20. && u > 4 && t < 8 && y < 70 && soil, 0.05),
        8 => (d > 20. && u > 8 && t < 4 && y < 70 && soil, 0.01),
        9 => (d > 40. && u >= 8 && y < 100 && soil, 0.075),
        10 => (
            d > 40. && t > 8 && (2..8).contains(&u) && y < 100 && b == 7,
            0.075,
        ),
        11 => (d > 40. && u >= 4 && t >= 8 && y < 110 && rock, 0.1),
        12 => (d > 40. && u >= 4 && t < 8 && y < 120 && rock, 0.1),
        13 => (d > -40. && t < 8 && y < 80 && b == 62, 0.1),
        14 => (d > 20. && t > 3 && u > 6 && y < 80 && rock, 0.05),
        15 => (d > 20. && t > 8 && u < 8 && y < 80 && b == 7, 0.05),
        16 => (d > 20. && t > 6 && y < 120 && sand, 0.05),
        17 => (d > 20. && t > 8 && u > 7 && y < 75 && rock, 0.03),
        18 => (d > 40. && t > 8 && u > 7 && y < 75 && rock, 0.03),
        19 => (d > 40. && u > 8 && y < 80 && sand, 0.02),
        20 => (d > 40. && t < 2 && y < 90 && (sand || b == 62), 0.02),
        21 => (d > 40. && t > 8 && y < 80 && sand, 0.04),
        22 => (
            d > 40. && u > 8 && t > 8 && y < 100 && (sand || b == 12),
            0.03,
        ),
        23 => (d > 40. && t > 8 && y < 120 && (sand || b == 12), 0.03),
        24 => (d > 20. && t > 8 && u > 7 && y < 80 && rock, 0.05),
        25 => (d > 20. && t > 8 && y < 80 && rock, 0.05),
        26 => (t < 3 && y < 90 && snow, 0.05),
        27 => (t < 7 && y < 90 && snow, 0.1),
        28 => (t < 10 && u < 12 && y < 80 && snow, 0.1),
        29 => (
            d > 20. && t > 8 && u < 8 && y < 75 && (soil || b == 7),
            0.05,
        ),
        30 => (
            d > 20. && t > 8 && u < 12 && y < 75 && (soil || b == 7),
            0.05,
        ),
        31 => (d > 40. && t > 8 && y < 80 && (soil || b == 7), 0.05),
        32 => (cave, 1.),
        33 => (cave, 0.25),
        34 => (cave && t > 8 && u < 8, 0.25),
        35 => (cave, 0.5),
        36 => (cave, 0.25),
        37 => (cave && t > 8, 1.),
        38 => (d < -2., 0.4),
        39 => (d < -5., 0.3),
        40 => (d < -20., 0.2),
        41 => (d < -2., 0.5),
        42 => (d < -2., 1.),
        43 => (d > 10. && t >= 4, 1.),
        44 => (true, if d < 10. { 0.5 } else { 1. }),
        45 => (d > 10. && u >= 4 && t >= 7, 1.),
        46 | 47 => (d < -20., if d < -100. { 0.05 } else { 0.01 }),
        // First wolf spawn branch intentionally ignores y/light.
        48 => (
            night && ((d > 20. && u >= 8) || (t <= 8 && y < 90 && l <= 7)) && soil,
            2.,
        ),
        49 => (
            night && d > 20. && t > 8 && u < 8 && y < 90 && l <= 7 && b == 7,
            2.,
        ),
        50 => (
            night && d > 20. && u >= 4 && t >= 8 && y < 100 && l <= 7 && rock,
            0.5,
        ),
        51 => (night && d > 20. && t < 8 && y < 110 && l <= 7 && rock, 0.5),
        52 => (
            night && d > -40. && t < 8 && y < 90 && l <= 7 && b == 62,
            0.25,
        ),
        53 => (night && d > 20. && u > 8 && y < 90 && l <= 7 && rock, 0.05),
        54 => (night && d > 20. && t > 8 && y < 90 && l <= 7 && sand, 0.25),
        55 => (
            night && d > 20. && t > 8 && u > 8 && y < 100 && l <= 7 && (rock || b == 12),
            0.25,
        ),
        56 => (
            night && d > 20. && t > 8 && y < 110 && l <= 7 && (rock || b == 12),
            0.25,
        ),
        57 => (night && d > 20. && t > 8 && y < 100 && l <= 7 && sand, 1.),
        _ => panic!("Unknown original natural-creature type"),
    };
    if ok { w } else { 0. }
}
/// Logical terrain contract shared by source replay and the authority adapter.
pub trait Terrain {
    const HEIGHT: i32 = sc_core::WORLD_HEIGHT;
    fn ready(&self, key: [i32; 2]) -> bool;
    fn cell(&self, p: [i32; 3]) -> u32;
    fn light(&self, p: [i32; 3]) -> u8;
    fn sky_value(&self) -> u8;
    fn habitat(&self, p: [i32; 3]) -> Habitat;
}
pub fn test_point<T: Terrain>(w: &T, p: [i32; 3], location: u8) -> bool {
    let [x, y, z] = p;
    if y <= 3 || y >= T::HEIGHT - 3 {
        return false;
    }
    let material = |p| material(w.cell(p));
    match location {
        0 | 1 => {
            let difference = i32::from(w.sky_value()) - i32::from(w.light(p));
            if (location == 0 && difference > 3) || (location == 1 && difference < 5) {
                return false;
            }
            let below = material([x, y - 1, z]);
            let feet = material(p);
            let head = material([x, y + 1, z]);
            (below.collidable || below.water)
                && !feet.collidable
                && !feet.water
                && !head.collidable
                && !head.water
        }
        2 => {
            material(p).water
                && !material([x, y + 1, z]).collidable
                && !material([x, y + 2, z]).collidable
        }
        _ => panic!("Unknown original spawn location"),
    }
}
pub fn process_point<T: Terrain>(w: &T, p: [i32; 3], location: u8) -> Option<[i32; 3]> {
    let [x, y, z] = p;
    let y = y.clamp(1, T::HEIGHT - 2);
    if !w.ready([x >> 4, z >> 4]) {
        return None;
    }
    for offset in 0..30 {
        for y in [y + offset, y - offset] {
            let p = [x, y, z];
            if test_point(w, p, location) {
                return Some(p);
            }
        }
    }
    None
}
pub fn random_location(random: &mut sc_core::noise::Random) -> u8 {
    let n = random.unit();
    if n <= 0.3 {
        0
    } else if n <= 0.6 {
        1
    } else {
        2
    }
}
pub fn weighted(random: &mut sc_core::noise::Random, weights: &[f32]) -> Option<usize> {
    // Weight sum accumulates in f64, then casts once to f32.
    let sum = weights.iter().map(|v| f64::from(*v)).sum::<f64>() as f32;
    let mut n = random.unit() * sum.max(1.);
    for (i, &weight) in weights.iter().enumerate() {
        if n < weight {
            return Some(i);
        }
        n -= weight;
    }
    None
}
pub fn shuffle<T>(random: &mut sc_core::noise::Random, values: &mut [T]) {
    for i in (1..values.len()).rev() {
        let n = random.range(0, i as i32) as usize;
        values.swap(i, n);
    }
}
pub fn chunk_point(
    w: &impl Terrain,
    random: &mut sc_core::noise::Random,
    key: [i32; 2],
    location: u8,
) -> Option<[i32; 3]> {
    for _ in 0..5 {
        let p = [
            key[0].wrapping_mul(16).wrapping_add(random.range(0, 15)),
            random.range(10, 246),
            key[1].wrapping_mul(16).wrapping_add(random.range(0, 15)),
        ];
        if let Some(p) = process_point(w, p, location) {
            return Some(p);
        }
    }
    None
}
pub fn camera_point<T: Terrain>(
    w: &T,
    random: &mut sc_core::noise::Random,
    camera: [f32; 3],
    location: u8,
) -> Option<[i32; 3]> {
    for _ in 0..10 {
        let x = (camera[0].floor() as i32)
            .wrapping_add((random.integer() as i32 % 2 * 2 - 1) * random.range(24, 48));
        let y = ((camera[1].floor() as i32).wrapping_add(random.range(-30, 30)))
            .clamp(2, T::HEIGHT - 2);
        let z = (camera[2].floor() as i32)
            .wrapping_add((random.integer() as i32 % 2 * 2 - 1) * random.range(24, 48));
        if let Some(p) = process_point(w, [x, y, z], location) {
            return Some(p);
        }
    }
    None
}
#[cfg(test)]
#[path = "natural_spawn_tests.rs"]
mod tests;
