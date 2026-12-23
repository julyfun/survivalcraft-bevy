//! Fluid sampling and the shared, persistent random-flow cache.
use sc_core::noise;
use crate::terrain::Terrain;
use bevy::math::{IVec3, Vec2};
use serde::{Deserialize, Serialize};

pub const FULL_SURFACE_HEIGHT: f32 = 0.875;

pub fn max_level(id: u16) -> Option<f32> {
    match id {
        18 | 226 | 229 | 232 | 233 => Some(7.),
        92 => Some(4.),
        _ => None,
    }
}
pub fn is_water(id: u16) -> bool {
    max_level(id).is_some() && id != 92
}
pub fn level_height(value: u32) -> Option<f32> {
    let max = max_level((value & 1023) as u16)?;
    Some(height_at_level((value >> 14) & 15, max))
}
fn height_at_level(level: u32, max: f32) -> f32 {
    FULL_SURFACE_HEIGHT * (1. - level as f32 / max).clamp(0., 1.)
}
pub fn interaction_boxes(value: u32) -> Option<&'static [[f32; 6]]> {
    let id = (value & 1023) as u16;
    max_level(id)?;
    if matches!(id, 226 | 229) {
        #[derive(Deserialize)]
        struct Entry {
            id: u32,
            data: u32,
            boxes: Vec<[f32; 6]>,
        }
        #[derive(Deserialize)]
        struct Data {
            shapes: Vec<Entry>,
        }
        type AttachedShapes = std::collections::BTreeMap<u32, Vec<[f32; 6]>>;
        static ATTACHED: std::sync::OnceLock<Option<AttachedShapes>> = std::sync::OnceLock::new();
        let all = ATTACHED
            .get_or_init(|| {
                match serde_json::from_slice::<Data>(include_bytes!("../../../data/fluid-interaction24.json")) {
                    Ok(data) => Some(
                        data.shapes
                            .into_iter()
                            .map(|e| (e.id | e.data << 14, e.boxes))
                            .collect(),
                    ),
                    Err(error) => {
                        bevy::log::error!("Invalid attached fluid geometry: {error}");
                        None
                    }
                }
            })
            .as_ref()?;
        return all
            .get(&(u32::from(id) | ((value >> 14) & 0x1f00) << 14))
            .map(Vec::as_slice);
    }
    static LEVELS: std::sync::OnceLock<[[[f32; 6]; 1]; 32]> = std::sync::OnceLock::new();
    let all = LEVELS.get_or_init(|| {
        std::array::from_fn(|i| {
            let max = if i < 16 { 7. } else { 4. };
            [[0., 0., 0., 1., height_at_level((i % 16) as u32, max), 1.]]
        })
    });
    Some(&all[if id == 92 { 16 } else { 0 } + ((value >> 14) & 15) as usize])
}
pub fn same_family(a: u16, b: u16) -> bool {
    max_level(a).is_some() && max_level(a) == max_level(b)
}
pub struct SurfaceShape {
    // (x,z): 00, 10, 11, 01.
    pub heights: [f32; 4],
    pub texture_offset: i32,
}
pub const TOP_TRIANGLES: [u32; 6] = [3, 1, 2, 1, 3, 0];
pub fn atlas_uv(slot: u32, u: f32, v: f32, quantized: bool) -> [f32; 2] {
    let uv = [
        ((slot % 16) as f32 + u) / 16.,
        ((slot / 16) as f32 + v) / 16.,
    ];
    if quantized {
        uv.map(|v| (v * 32767.) as i16 as f32 / 32767.)
    } else {
        uv
    }
}
pub fn surface_shape(values: [u32; 9]) -> Option<SurfaceShape> {
    let center = values[4];
    let id = (center & 1023) as u16;
    let max = max_level(id)?;
    let height = height_at_level((center >> 14) & 15, max);
    if (center >> 14) & 16 == 0 {
        return Some(SurfaceShape {
            heights: [1.; 4],
            texture_offset: 0,
        });
    }
    let mut h = values.map(|v| {
        let neighbor = (v & 1023) as u16;
        if max_level(neighbor) == Some(max) {
            if (v >> 14) & 16 != 0 {
                height_at_level((v >> 14) & 15, max)
            } else {
                1.
            }
        } else if neighbor == 0 {
            0.01
        } else {
            0.
        }
    });
    h[4] = height;
    let corner = |a: [usize; 4]| {
        let values = a.map(|i| h[i]);
        let max = values.into_iter().fold(f32::NEG_INFINITY, f32::max);
        if max >= 1. {
            1.
        } else if values.contains(&0.01) {
            0.
        } else {
            max
        }
    };
    let subst = |v| if v == 0. { height } else { v };
    let sign = |v: f32| {
        if v > 0. {
            1
        } else if v < 0. {
            -1
        } else {
            0
        }
    };
    Some(SurfaceShape {
        heights: [
            corner([0, 1, 3, 4]),
            corner([1, 2, 4, 5]),
            corner([4, 5, 7, 8]),
            corner([3, 4, 6, 7]),
        ],
        texture_offset: -sign(subst(h[5]) - subst(h[3])) - 16 * sign(subst(h[7]) - subst(h[1])),
    })
}
pub fn surface(world: &Terrain, mut p: IVec3) -> Option<(f32, u16)> {
    if !(0..sc_core::WORLD_HEIGHT - 1).contains(&p.y) {
        return None;
    }
    while p.y + 1 < sc_core::WORLD_HEIGHT {
        if max_level(world.get(p + IVec3::Y)).is_none() {
            let value = world.value(p);
            return level_height(value).map(|h| (p.y as f32 + h, (value & 1023) as u16));
        }
        p.y += 1;
    }
    None
}
#[derive(Default, Clone, Serialize, Deserialize)]
pub struct Fluids {
    // Array keys cannot be JSON object keys. Preserve the actual cache, not just its seed.
    random_flow: Vec<([i32; 3], [f32; 2])>,
}
impl Fluids {
    pub fn valid(&self) -> bool {
        let mut keys = std::collections::BTreeSet::new();
        self.random_flow.len() <= 1000
            && self.random_flow.iter().all(|(key, v)| {
                keys.insert(*key) && v.iter().all(|x| x.is_finite() && x.abs() <= 0.051)
            })
    }
    pub fn flow(&mut self, world: &Terrain, mut p: IVec3, time: f64) -> Option<Vec2> {
        p.y = surface(world, p)?.0 as i32;
        let value = world.value(p);
        let id = (value & 1023) as u16;
        max_level(id)?;
        let level = ((value >> 14) & 15) as i32;
        let sample = |step| {
            let v = world.value(p + step);
            if (v & 1023) as u16 == id {
                ((v >> 14) & 15) as i32
            } else {
                level
            }
        };
        let sign = |n: i32| n.signum() as f32;
        let mut flow = Vec2::new(
            sign(level - sample(IVec3::NEG_X)) - sign(level - sample(IVec3::X)),
            sign(level - sample(IVec3::NEG_Z)) - sign(level - sample(IVec3::Z)),
        );
        if flow.length_squared() > 1. {
            flow = flow.normalize();
        }
        let key = p.to_array();
        let random = if let Some((_, v)) = self.random_flow.iter().find(|(k, _)| *k == key) {
            Vec2::from_array(*v)
        } else {
            let x = p.x as f32 + 0.2 * time as f32;
            let v = Vec2::new(
                0.05 * (2. * noise::oct(x, p.z as f32, 0.1, 1, 1., 1.) - 1.),
                0.05 * (2. * noise::oct(x + 100., p.z as f32, 0.1, 1, 1., 1.) - 1.),
            );
            if self.random_flow.len() < 1000 {
                self.random_flow.push((key, v.to_array()));
            } else {
                self.random_flow.clear();
            }
            v
        };
        Some((flow + random) * 2.)
    }
}
