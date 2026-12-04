//! Original Meters.CalculateTemperature: ordered flood search, heat rays and float32 mixing.
use crate::builtin::Json;
use bevy::math::{IVec3, Vec3};
use serde::{Deserialize, Serialize};
#[derive(Deserialize)]
pub struct Property {
    pub heat: f32,
    pub heat_zero: f32,
    pub blocker: bool,
    pub blocker_open: bool,
    pub water: bool,
    pub ice: bool,
    pub transparent: bool,
    pub collidable: bool,
    pub collision: Vec<Vec<[f32; 6]>>,
}
static DATA: Json<Vec<Property>> =
    Json::new("thermal metadata", include_bytes!("data/thermal24.json")).checked(
        |data: &Vec<Property>| {
            if data.len() != 1024 {
                return Err("Invalid packed thermal table");
            }
            Ok(())
        },
    );
pub(crate) fn validate_metadata() -> std::result::Result<(), &'static str> {
    DATA.validate()
}
pub fn properties(value: u32) -> &'static Property {
    static DEFAULT: Property = Property {
        heat: 0.,
        heat_zero: 0.,
        blocker: true,
        blocker_open: true,
        water: false,
        ice: false,
        transparent: false,
        collidable: true,
        collision: Vec::new(),
    };
    DATA.get()
        .ok()
        .and_then(|data| data.get((value & 1023) as usize))
        .unwrap_or(&DEFAULT)
}
pub fn heat(value: u32) -> f32 {
    let p = properties(value);
    if value >> 14 == 0 {
        p.heat_zero
    } else {
        p.heat
    }
}
pub fn blocker(value: u32) -> bool {
    let p = properties(value);
    if value >> 14 & 4 != 0 {
        p.blocker_open
    } else {
        p.blocker
    }
}
pub fn door_boxes(value: u32) -> Option<&'static [[f32; 6]]> {
    properties(value)
        .collision
        .get((value >> 14) as usize)
        .map(Vec::as_slice)
}
pub fn height_adjustment(y: i32) -> i32 {
    let v = if y > 64 {
        -0.0008 * ((y - 64) * (y - 64)) as f32
    } else {
        0.1 * (64 - y) as f32
    };
    v.round_ties_even() as i32
}
#[derive(Clone, Copy)]
pub struct Column {
    pub temperature: f32,
    pub humidity: f32,
    pub top: i32,
    pub ready: bool,
}
pub trait World {
    fn value(&self, p: IVec3) -> u32;
    fn column(&self, x: i32, z: i32) -> Option<Column>;
    fn season(&self) -> f32;
    fn sky(&self) -> f32;
    fn rain(&self) -> f32;
    fn ray_blocked(&self, a: Vec3, b: Vec3) -> bool;
}
pub fn precipitation(world: &impl World, p: IVec3) -> (f32, i32) {
    let Some(c) = world.column(p.x, p.z) else {
        return (0., 1);
    };
    let temp = (c.temperature + world.season()).max(0.);
    let intensity =
        if temp + height_adjustment(c.top) as f32 <= 0. || temp <= 8. || c.humidity >= 8. {
            world.rain()
        } else {
            0.
        };
    (intensity, c.top + 1)
}
#[derive(Debug, Serialize, PartialEq)]
pub struct Result {
    pub target: f32,
    pub flux: f32,
    pub environment: f32,
    pub queue: Vec<i32>,
}
pub fn calculate(world: &impl World, point: IVec3, meter: f32, insulation: f32) -> Result {
    let mut visited = [0u32; 8192];
    let mut queue = Vec::with_capacity(4096);
    queue.push(133152i32);
    let (mut boundary, mut boundary_weight, mut sky, mut sky_weight, mut heat_sum, mut heat_weight) =
        (0., 0., 0., 0., 0., 0.);
    let mut i = 0;
    while i < queue.len() {
        let code = queue[i];
        i += 1;
        let bit = 1u32 << ((code as u32) & 31);
        let slot = code as usize / 32;
        if visited[slot] & bit != 0 {
            continue;
        }
        visited[slot] |= bit;
        let dx = (code & 63) - 32;
        let dy = ((code >> 6) & 63) - 32;
        let dz = ((code >> 12) & 63) - 32;
        let p = point + IVec3::new(dx, dy, dz);
        let Some(col) = world.column(p.x, p.z) else {
            continue;
        };
        if !(0..256).contains(&p.y) {
            continue;
        }
        let value = world.value(p);
        let properties = properties(value);
        let heat = heat(value);
        let distance = dx.abs() + dy.abs() + dz.abs();
        let weight = 1.
            / if distance <= 0 {
                1.
            } else {
                (4 * distance * distance + 2) as f32
            };
        if heat > 0. {
            heat_sum += weight * 36. * heat;
            heat_weight += weight;
        } else if blocker(value) {
            let mut weight = weight;
            let adjust = height_adjustment(p.y) as f32;
            let temperature = if properties.water {
                if distance == 0 {
                    weight *= 2.;
                }
                (col.temperature + world.season()).max(0.) + adjust - 4.
            } else if properties.ice {
                world.season().max(0.) + adjust
            } else {
                (col.temperature + world.season()).max(0.) + adjust
            };
            boundary += weight * temperature;
            boundary_weight += weight;
        } else if point.y >= col.top {
            let (rain, limit) = precipitation(world, point);
            let wet = if point.y >= limit {
                0. + (-2. - 0.) * rain
            } else {
                0.
            };
            let night = -6. + (0. - (-6.)) * world.sky();
            let temperature = (col.temperature + world.season()).max(0.)
                + wet
                + night
                + height_adjustment(p.y) as f32;
            sky += weight * temperature;
            sky_weight += weight;
        } else if queue.len() < 4090 {
            if dx > -30 {
                queue.push(code - 1);
            }
            if dx < 30 {
                queue.push(code + 1);
            }
            if dy > -30 {
                queue.push(code - 64);
            }
            if dy < 30 {
                queue.push(code + 64);
            }
            if dz > -30 {
                queue.push(code - 4096);
            }
            if dz < 30 {
                queue.push(code + 4096);
            }
        }
    }
    let mut radiant = 0.;
    let start = point.as_vec3() + Vec3::new(0.5, 0.75, 0.5);
    for dx in -7..=7 {
        for dz in -7..=7 {
            let Some(c) = world.column(point.x + dx, point.z + dz) else {
                continue;
            };
            if !c.ready {
                continue;
            }
            for dy in -7..=7 {
                let d = dx * dx + dy * dy + dz * dz;
                if d > 49 || d <= 0 {
                    continue;
                }
                let p = point + IVec3::new(dx, dy, dz);
                if !(0..256).contains(&p.y) {
                    continue;
                }
                let heat = heat(world.value(p));
                if heat > 0. && !world.ray_blocked(start, p.as_vec3() + Vec3::new(0.5, 0.75, 0.5)) {
                    radiant += heat * 3. / (d + 2) as f32;
                }
            }
        }
    }
    let (mut sum, mut weight) = (0., 0.);
    if radiant > 0. {
        let w = 3. * radiant;
        sum += 35. * w;
        weight += w;
    }
    if boundary_weight > 0. {
        let w = boundary_weight;
        sum += boundary / boundary_weight * w;
        weight += w;
    }
    if sky_weight > 0. {
        let w = 4. * (f64::from(sky_weight).powf(0.25) as f32);
        sum += sky / sky_weight * w;
        weight += w;
    }
    if heat_weight > 0. {
        let w = 1.5 * (f64::from(heat_weight).powf(0.25) as f32);
        sum += heat_sum / heat_weight * w;
        weight += w;
    }
    let environment = if weight > 0. { sum / weight } else { meter };
    if insulation > 0. {
        sum += meter * insulation;
        weight += insulation;
    }
    Result {
        target: if weight > 0. { sum / weight } else { meter },
        flux: 0.01 + 0.004 * (weight - insulation).max(0.),
        environment,
        queue,
    }
}
/// Original default MidSummer day starts and time offset (other world settings remain pending).
#[cfg(test)]
pub fn summer_sky(elapsed: f64) -> f32 {
    let day_start = 0.3f32;
    let duration = 0.2f32 + (0.4f32 - 0.2f32) * (0.5f32 + 0.5f32);
    let transition = (1. - (duration + 0.4)) / 2.;
    let dawn = day_start - transition;
    let dusk = day_start + duration;
    let night = dusk + transition;
    let day = (elapsed + f64::from(day_start) * 1200.) / 1200.;
    let t = (day - day.floor()) as f32;
    let interval = |a: f32, b: f32| {
        let v = b - a;
        v - v.floor()
    };
    let between = |v, a, b| interval(a, v) < interval(a, b);
    if between(t, night, dawn) {
        0.
    } else if between(t, dawn, day_start) {
        interval(dawn, t) / interval(dawn, day_start)
    } else if between(t, day_start, dusk) {
        1.
    } else {
        1. - interval(dusk, t) / interval(dusk, night)
    }
}

pub struct TerrainWorld<'a> {
    pub world: &'a crate::terrain::Terrain,
    pub time: f64,
}
impl World for TerrainWorld<'_> {
    fn value(&self, p: IVec3) -> u32 {
        self.world.value(p)
    }
    fn column(&self, x: i32, z: i32) -> Option<Column> {
        let k = crate::terrain::key(IVec3::new(x, 0, z));
        let c = self.world.chunks.get(&k)?;
        let (t, h) = c.climate[((x & 15) + 16 * (z & 15)) as usize];
        let top = self
            .world
            .column(k, x & 15, z & 15)
            .iter()
            .rposition(|v| *v != 0)
            .unwrap_or(0) as i32;
        Some(Column {
            temperature: t as f32,
            humidity: h as f32,
            top,
            ready: true,
        })
    }
    fn season(&self) -> f32 {
        self.world.environment.season_temperature as f32
    }
    fn sky(&self) -> f32 {
        self.world.environment.sky_at(self.time)
    }
    fn rain(&self) -> f32 {
        self.world.weather.precipitation
    }
    fn ray_blocked(&self, a: Vec3, b: Vec3) -> bool {
        crate::raycast::segment_matching(self.world, a, b, |v| {
            let p = properties(v);
            p.collidable && !p.transparent
        })
        .is_some()
    }
}
