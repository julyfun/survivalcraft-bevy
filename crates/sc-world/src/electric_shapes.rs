//! Original mounted collision/world geometry; simple wire strips for legible feedback.
use crate::shapes::{BlockShape, Variant};
use serde::Deserialize;
use std::sync::OnceLock;
#[derive(Deserialize)]
struct LampMaterial {
    side_count: usize,
    colors: Vec<[u8; 4]>,
    emissive: Vec<bool>,
}
fn materials() -> Result<&'static [LampMaterial; 12], &'static serde_json::Error> {
    static MATERIALS: OnceLock<Result<[LampMaterial; 12], serde_json::Error>> = OnceLock::new();
    MATERIALS
        .get_or_init(|| serde_json::from_str(include_str!("../../../data/lamp-materials24.json")))
        .as_ref()
}
/// Mesh vertex colors are independent of mounting geometry. Source generation
/// paints only the frame, while the luminous bulb retains its intensity tint.
pub fn appearance(value: u32, index: usize) -> Option<([f32; 4], bool)> {
    if value & 1023 != 139 {
        return None;
    }
    let materials = materials().ok()?;
    let d = value >> 14;
    let face = d & 7;
    if face >= 6 {
        return None;
    }
    let intensity = (d >> 3) & 15;
    let m = &materials[face as usize + if intensity > 0 { 6 } else { 0 }];
    let base = *m.colors.get(index)?;
    let tint = if index < m.side_count {
        if d & 128 != 0 {
            crate::shapes::palette(((d >> 8) & 15) as usize)?
        } else {
            [118, 56, 32]
        }
    } else if intensity > 0 {
        [
            (195 + intensity * 4) as u8,
            (180 + intensity * 5) as u8,
            (165 + intensity * 6) as u8,
        ]
    } else {
        [255; 3]
    };
    let rgb =
        std::array::from_fn::<_, 3, _>(|i| (u32::from(base[i]) * u32::from(tint[i]) / 255) as u8);
    let c = bevy::color::Color::srgba_u8(rgb[0], rgb[1], rgb[2], base[3]).to_linear();
    Some(([c.red, c.green, c.blue, c.alpha], *m.emissive.get(index)?))
}
#[derive(Deserialize)]
struct Registry {
    blocks: Vec<BlockShape>,
    fence_support_ids: Vec<u16>,
}
fn data() -> Result<&'static Registry, &'static serde_json::Error> {
    static DATA: OnceLock<Result<Registry, serde_json::Error>> = OnceLock::new();
    DATA.get_or_init(|| {
        serde_json::from_reader(flate2::read::GzDecoder::new(
            include_bytes!("../../../data/electric-shapes24.json.gz").as_slice(),
        ))
    })
    .as_ref()
}

pub fn validate_metadata() -> Result<(), String> {
    data().map_err(|error| format!("Cannot load mounted electric geometry: {error}"))?;
    let lamps = materials().map_err(|error| format!("Cannot load lamp materials: {error}"))?;
    if lamps
        .iter()
        .any(|m| m.colors.len() != m.emissive.len() || m.side_count > m.colors.len())
    {
        return Err("Lamp material attributes do not cover the geometry".into());
    }
    Ok(())
}

pub fn block(id: u16) -> Option<&'static BlockShape> {
    data().ok()?.blocks.iter().find(|b| b.id == id)
}
pub fn variant(value: u32) -> Option<&'static Variant> {
    let id = (value & 1023) as u16;
    let bits = value >> 14;
    let index = match id {
        133 => (bits & 63) as usize,
        138 => 0,
        139 => {
            let face = (bits & 7) as usize;
            if face >= 6 {
                return None;
            }
            face + if sc_electric::electricity::intensity(value) > 0 {
                6
            } else {
                0
            }
        }
        141 => {
            let face = ((bits >> 1) & 7) as usize;
            if face >= 6 {
                return None;
            }
            face + 6 * (bits & 1) as usize
        }
        142 => (bits & 7) as usize,
        _ => return None,
    };
    block(id)?.variants.get(index)
}
pub fn fence(value: u32) -> bool {
    data().is_ok_and(|d| d.fence_support_ids.contains(&((value & 1023) as u16)))
}
