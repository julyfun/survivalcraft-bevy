//! Four-cell corner light and shadow interpolation for block geometry.
//! This shades replica geometry; sunlight/flood propagation remains authoritative.
use sc_core::builtin::Json;
use sc_world::terrain::Terrain;
use bevy::math::{IVec3, Vec3};
use serde::Deserialize;
#[derive(Deserialize)]
struct Data {
    shadow: Vec<i32>,
    kind: Vec<u8>,
}
static DATA: Json<Data> = Json::new(
    "vertex shadow metadata",
    include_bytes!("../../../data/vertex-light24.json"),
)
.checked(|data: &Data| {
    if data.shadow.len() != 1024
        || data.kind.len() != 1024
        || data.kind.iter().any(|&kind| kind > 12)
    {
        return Err("Invalid vertex shadow table");
    }
    Ok(())
});

pub fn validate_metadata() -> Result<(), &'static str> {
    DATA.validate()
}

pub fn shadow(value: u32) -> i32 {
    let Ok(table) = DATA.get() else { return 0 };
    let id = (value & 1023) as usize;
    let base = table.shadow[id];
    let d = value >> 14;
    match table.kind[id] {
        0 => base,
        1 => 7 - (d & 7) as i32,
        2 => {
            if d & 1 != 0 {
                -99
            } else {
                base
            }
        }
        3 => match d >> 3 & 3 {
            2 => base / 3,
            3 => base / 2,
            _ => base,
        },
        4 => 2 + 2 * (d & 3) as i32,
        5 => {
            if d & 4 != 0 {
                4
            } else {
                base
            }
        }
        6 => {
            if d & 1 != 0 {
                base / 2
            } else {
                base
            }
        }
        7 => {
            if d >> 14 & 1 != 0 {
                -99
            } else {
                (d >> 12 & 3) as i32 * 3 + 1
            }
        }
        8 => base - 10 * (d >> 3 & 15) as i32,
        9 => {
            if d & 4 != 0 {
                0
            } else {
                base
            }
        }
        10 => (d & 7) as i32 + 1,
        11 => d as i32 - 128,
        12 => {
            if d & 8 != 0 {
                base / 2
            } else {
                base
            }
        }
        _ => base,
    }
}
pub fn level(world: &Terrain, point: IVec3, face: usize) -> u8 {
    corner(point, face, |p| {
        let (value, light) = world.display_sample(p);
        (light, if value & 1023 == 0 { 0 } else { shadow(value) })
    })
}
pub fn corner(point: IVec3, face: usize, mut sample: impl FnMut(IVec3) -> (u8, i32)) -> u8 {
    let mut light = 0;
    let mut shade = 0;
    for a in -1..=0 {
        for b in -1..=0 {
            let offset = match face {
                0 => IVec3::new(a, b, 0),
                1 => IVec3::new(0, a, b),
                2 => IVec3::new(a, b, -1),
                3 => IVec3::new(-1, a, b),
                4 => IVec3::new(a, 0, b),
                5 => IVec3::new(a, -1, b),
                _ => unreachable!(),
            };
            let p = point + offset;
            let (level, shadow) = sample(p);
            light = light.max(level);
            shade += shadow;
        }
    }
    (i32::from(light) - (shade / 6).max(0)).max(0) as u8
}
pub fn trilinear(corners: [[[f32; 2]; 2]; 2], p: Vec3) -> f32 {
    let (x, y, z) = (p.x.clamp(0., 1.), p.y.clamp(0., 1.), p.z.clamp(0., 1.));
    let (ix, iy, iz) = (1. - x, 1. - y, 1. - z);
    corners[0][0][0] * ix * iy * iz
        + corners[0][0][1] * ix * iy * z
        + corners[0][1][0] * ix * y * iz
        + corners[0][1][1] * ix * y * z
        + corners[1][0][0] * x * iy * iz
        + corners[1][0][1] * x * iy * z
        + corners[1][1][0] * x * y * iz
        + corners[1][1][1] * x * y * z
}
