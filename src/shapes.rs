//! Original slab/stair CPU meshes and collision boxes, exported from 2.4.40.8.
use bevy::math::{IVec3, Vec3};
use serde::Deserialize;
use std::{collections::HashMap, sync::OnceLock};

#[derive(Deserialize, PartialEq)]
pub struct Variant {
    pub boxes: Vec<[f32; 6]>,
    pub vertices: Vec<[f32; 6]>, // xyz, atlas uv, original face
    pub painted_uv: Vec<[f32; 2]>,
    pub indices: Vec<u32>,
    pub transparent_faces: [bool; 6],
    #[serde(default)]
    pub colors: Vec<[u8; 4]>,
    #[serde(default)]
    pub emissive: Vec<bool>,
}
#[derive(Deserialize, PartialEq)]
pub struct BlockShape {
    pub id: u16,
    pub kind: String,
    pub full_block: u16,
    pub full_paintable: bool,
    pub variants: Vec<Variant>,
}
#[derive(Deserialize)]
struct Export {
    blocks: Vec<BlockShape>,
    palette: [[u8; 3]; 16],
    corners: Vec<u8>,
}
struct Registry {
    blocks: HashMap<u16, BlockShape>,
    palette: [[u8; 3]; 16],
    corners: Vec<u8>,
}
fn registry() -> &'static Registry {
    static REGISTRY: OnceLock<Registry> = OnceLock::new();
    REGISTRY.get_or_init(|| {
        let reader =
            flate2::read::GzDecoder::new(&include_bytes!("data/block-shapes24.json.gz")[..]);
        let export: Export = serde_json::from_reader(reader).expect("embedded original shapes");
        Registry {
            blocks: export.blocks.into_iter().map(|b| (b.id, b)).collect(),
            palette: export.palette,
            corners: export.corners,
        }
    })
}
pub fn block(id: u16) -> Option<&'static BlockShape> {
    if id == 127 {
        static CACTUS: OnceLock<BlockShape> = OnceLock::new();
        return Some(CACTUS.get_or_init(|| {
            serde_json::from_str(include_str!("data/cactus-shape24.json"))
                .expect("original cactus mesh")
        }));
    }
    if id == 31 {
        static TORCH: OnceLock<BlockShape> = OnceLock::new();
        return Some(TORCH.get_or_init(|| {
            serde_json::from_str(include_str!("data/torch-shapes24.json"))
                .expect("original five torch meshes")
        }));
    }
    if matches!(id, 131 | 244) {
        static PUMPKINS: OnceLock<Vec<BlockShape>> = OnceLock::new();
        return PUMPKINS
            .get_or_init(|| {
                serde_json::from_str(include_str!("data/pumpkin-shapes24.json"))
                    .expect("original pumpkin meshes")
            })
            .iter()
            .find(|b| b.id == id);
    }
    if id == 27 {
        static WORKBENCH: OnceLock<BlockShape> = OnceLock::new();
        return Some(WORKBENCH.get_or_init(|| {
            serde_json::from_str(include_str!("data/workbench-shape24.json"))
                .expect("original workbench mesh")
        }));
    }
    if crate::signal_converter::supported(u32::from(id)) {
        return crate::converter_shapes::block(id);
    }
    if crate::stateful_electric::supported(u32::from(id)) {
        return crate::stateful_shapes::block(id);
    }
    if crate::delay_gates::supported(u32::from(id)) {
        return crate::delay_shapes::block(id);
    }
    if crate::logic_gates::supported(u32::from(id)) {
        return crate::logic_shapes::block(id);
    }
    if matches!(id, 133 | 138 | 139 | 141 | 142) {
        return crate::electric_shapes::block(id);
    }
    if matches!(id, 59 | 213) {
        return crate::ladders::block(id);
    }
    if id == 209 {
        static CAMPFIRE: OnceLock<BlockShape> = OnceLock::new();
        return Some(CAMPFIRE.get_or_init(|| {
            serde_json::from_str(include_str!("data/campfire-shapes24.json"))
                .expect("original campfire shapes")
        }));
    }
    if matches!(id, 64 | 65) {
        static FURNACE: OnceLock<BlockShape> = OnceLock::new();
        return Some(FURNACE.get_or_init(|| {
            serde_json::from_str(include_str!("data/furnace-shapes24.json"))
                .expect("original furnace shapes")
        }));
    }
    // Avoid initializing/decompressing the table for every ordinary terrain cell.
    if !matches!(id, 48..=55 | 69..=70 | 75..=76 | 95..=96 | 136 | 217 | 259..=260) {
        return None;
    }
    registry().blocks.get(&id)
}
pub(crate) fn palette(index: usize) -> [u8; 3] {
    registry().palette[index]
}
pub fn variant(value: u32) -> Option<&'static Variant> {
    if crate::signal_converter::supported(value) {
        return crate::converter_shapes::variant(value);
    }
    if crate::stateful_electric::supported(value) {
        return crate::stateful_shapes::variant(value);
    }
    if crate::delay_gates::supported(value) {
        return crate::delay_shapes::variant(value);
    }
    if crate::logic_gates::supported(value) {
        return crate::logic_shapes::variant(value);
    }
    if crate::electricity::supported(value) {
        return crate::electric_shapes::variant(value);
    }
    let b = block((value & 1023) as u16)?;
    let data = value >> 14;
    b.variants.get(if b.kind == "pumpkin" {
        data & 7
    } else if b.kind == "workbench" {
        0
    } else if b.kind == "torch" {
        data
    } else if b.kind == "ladder" {
        data.min(4)
    } else if b.kind == "cactus" {
        0
    } else if matches!(b.kind.as_str(), "furnace" | "campfire") {
        data
    } else if b.kind == "slab" {
        data & 1
    } else {
        data & 31
    } as usize)
}
pub fn paint(value: u32) -> Option<[f32; 4]> {
    if crate::electricity::supported(value) {
        return None;
    }
    let b = block((value & 1023) as u16)?;
    if matches!(
        b.kind.as_str(),
        "furnace" | "campfire" | "ladder" | "workbench" | "pumpkin" | "torch" | "cactus"
    ) {
        return None;
    }
    let data = value >> 14;
    let index = if b.kind == "slab" {
        if data & 2 == 0 {
            return None;
        }
        (data >> 2) & 15
    } else {
        if data & 32 == 0 {
            return None;
        }
        (data >> 6) & 15
    };
    let rgb = registry().palette[index as usize];
    let color = bevy::color::Color::srgb_u8(rgb[0], rgb[1], rgb[2]).to_linear();
    Some([color.red, color.green, color.blue, 1.])
}
pub fn stair_direction(value: u32) -> Option<IVec3> {
    if block((value & 1023) as u16)?.kind != "stairs" {
        return None;
    }
    Some([IVec3::NEG_Z, IVec3::NEG_X, IVec3::Z, IVec3::X][(value >> 14 & 3) as usize])
}
pub fn corner(value: u32, front: u32, back: u32) -> u32 {
    if stair_direction(value).is_none() {
        return value;
    }
    let current = (value >> 14 & 31) as usize;
    if current >= 24 {
        return value;
    }
    let index = |v| {
        if stair_direction(v).is_some() && v >> 14 & 31 < 24 {
            (v >> 14 & 31) as usize
        } else {
            24
        }
    };
    let next = registry().corners[current * 625 + index(front) * 25 + index(back)];
    (value & !(31 << 14)) | (u32::from(next) << 14)
}
pub const CUBE: [[f32; 6]; 1] = [[0., 0., 0., 1., 1., 1.]];
const SNOW: [[f32; 6]; 1] = [[0., 0., 0., 1., 0.125, 1.]];
pub fn boxes(value: u32) -> &'static [[f32; 6]] {
    if let Some(boxes) = crate::torch::boxes(value) {
        return boxes;
    }
    if let Some(boxes) = crate::pathfinding::extra_boxes(value) {
        return boxes;
    }
    if let Some(boxes) = crate::thermometer::boxes(value) {
        return boxes;
    }
    if let Some(boxes) = crate::thermal::door_boxes(value) {
        return boxes;
    }
    if let Some(boxes) = crate::fluids::interaction_boxes(value) {
        return boxes;
    }
    if value & 1023 == 61 {
        return &SNOW;
    }
    variant(value).map_or(&CUBE, |v| v.boxes.as_slice())
}
pub fn intersects(value: u32, cell: IVec3, min: Vec3, max: Vec3) -> bool {
    let origin = cell.as_vec3();
    boxes(value).iter().any(|b| {
        let lo = origin + Vec3::new(b[0], b[1], b[2]);
        let hi = origin + Vec3::new(b[3], b[4], b[5]);
        max.cmpgt(lo).all() && min.cmplt(hi).all()
    })
}
/// Original slab merge/top selection and stairs orientation on placement.
pub fn placement(item: u32, target: u32, face: usize, hit_y: f32, forward: Vec3) -> (u32, bool) {
    if let Some(placed) = crate::torch::placement(item, face) {
        return (placed, false);
    }
    if item & 1023 == 120 {
        return (
            if face < 4 {
                120 | ((face as u32) << 14)
            } else {
                0
            },
            false,
        );
    }
    if item & 1023 == 209 {
        return (209 | (3 << 14), false);
    }
    if matches!(item & 1023, 45 | 64 | 65) {
        let scores = [forward.z, forward.x, -forward.z, -forward.x];
        let best = scores.into_iter().fold(f32::NEG_INFINITY, f32::max);
        let rotation = [2, 3, 0, 1][scores.iter().position(|v| *v == best).unwrap_or(0)];
        return (
            (if item & 1023 == 45 { 45 } else { 64 }) | (rotation << 14),
            false,
        );
    }
    let Some(b) = block((item & 1023) as u16) else {
        return (item, false);
    };
    if b.kind == "ladder" {
        return (
            if face < 4 {
                item & 1023 | ((face as u32) << 14)
            } else {
                0
            },
            false,
        );
    }
    let data = item >> 14;
    if matches!(b.kind.as_str(), "pumpkin" | "workbench") {
        return (item, false);
    }
    if b.kind == "slab" {
        if item & 1023 == target & 1023
            && ((target >> 14 & 1 != 0 && face == 5) || (target >> 14 & 1 == 0 && face == 4))
        {
            // Painted slabs transfer the held slab's paint onto the combined full block.
            let paint = if b.full_paintable && data & 2 != 0 {
                1 | ((data >> 2 & 15) << 1)
            } else {
                0
            };
            return (u32::from(b.full_block) | (paint << 14), true);
        }
        let top = if face >= 4 { face == 5 } else { hit_y > 0.5 };
        (item & 1023 | (((data & !1) | u32::from(top)) << 14), false)
    } else {
        let scores = [forward.z, forward.x, -forward.z, -forward.x];
        let best = scores.into_iter().fold(f32::NEG_INFINITY, f32::max);
        let rotation = [2, 3, 0, 1][scores.iter().position(|v| *v == best).unwrap_or(0)];
        let upside = if face == 5 { 4 } else { 0 };
        (
            item & 1023 | (((data & !7) | rotation | upside) << 14),
            false,
        )
    }
}
