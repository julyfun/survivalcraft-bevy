//! Block CPU meshes and collision boxes.
use bevy::math::{IVec3, Vec3};
use sc_electric::piston;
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
fn registry() -> Result<&'static Registry, &'static String> {
    static REGISTRY: OnceLock<Result<Registry, String>> = OnceLock::new();
    REGISTRY
        .get_or_init(|| {
            let export: Export = serde_json::from_reader(flate2::read::GzDecoder::new(
                include_bytes!("../../../data/block-shapes24.json.gz").as_slice(),
            ))
            .map_err(|error| format!("Cannot load slab and stair geometry: {error}"))?;
            if export.corners.len() != 24 * 25 * 25
                || export.corners.iter().any(|&corner| corner >= 24)
            {
                return Err("Invalid stair corner table".into());
            }
            let mut blocks: HashMap<_, _> = export.blocks.into_iter().map(|b| (b.id, b)).collect();
            for (name, geometry) in [
                ("cactus", include_str!("../../../data/cactus-shape24.json")),
                ("torch", include_str!("../../../data/torch-shapes24.json")),
                ("workbench", include_str!("../../../data/workbench-shape24.json")),
                ("campfire", include_str!("../../../data/campfire-shapes24.json")),
                ("furnace", include_str!("../../../data/furnace-shapes24.json")),
            ] {
                let block: BlockShape = serde_json::from_str(geometry)
                    .map_err(|error| format!("Cannot load {name} geometry: {error}"))?;
                blocks.insert(block.id, block);
            }
            let pumpkins: Vec<BlockShape> =
                serde_json::from_str(include_str!("../../../data/pumpkin-shapes24.json"))
                    .map_err(|error| format!("Cannot load pumpkin geometry: {error}"))?;
            blocks.extend(pumpkins.into_iter().map(|b| (b.id, b)));
            for (name, geometry) in [
                (
                    "placed block",
                    include_bytes!("../../../data/placed-shapes24.json.gz").as_slice(),
                ),
                (
                    "converter",
                    include_bytes!("../../../data/converters-shapes24.json.gz"),
                ),
                (
                    "stateful electric",
                    include_bytes!("../../../data/stateful-electric-shapes24.json.gz"),
                ),
                (
                    "delay gate",
                    include_bytes!("../../../data/delay-gates-shapes24.json.gz"),
                ),
                (
                    "logic gate",
                    include_bytes!("../../../data/logic-gates-shapes24.json.gz"),
                ),
            ] {
                let mounted: Vec<BlockShape> =
                    serde_json::from_reader(flate2::read::GzDecoder::new(geometry))
                        .map_err(|error| format!("Cannot load {name} geometry: {error}"))?;
                blocks.extend(mounted.into_iter().map(|b| (b.id, b)));
            }
            Ok(Registry {
                blocks,
                palette: export.palette,
                corners: export.corners,
            })
        })
        .as_ref()
}

pub fn validate_metadata() -> Result<(), String> {
    registry().map_err(String::clone)?;
    crate::electric_shapes::validate_metadata()?;
    crate::ladders::validate_metadata()?;
    Ok(())
}

fn uses_electric_shapes(id: u16) -> bool {
    matches!(id, 133 | 138 | 139 | 141 | 142)
}

pub fn block(id: u16) -> Option<&'static BlockShape> {
    if uses_electric_shapes(id) {
        return crate::electric_shapes::block(id);
    }
    if matches!(id, 59 | 213) {
        return crate::ladders::block(id);
    }
    let id = if id == 65 { 64 } else { id };
    registry().ok()?.blocks.get(&id)
}

pub fn palette(index: usize) -> Option<[u8; 3]> {
    registry().ok()?.palette.get(index).copied()
}
pub fn variant(value: u32) -> Option<&'static Variant> {
    let id = (value & 1023) as u16;
    if uses_electric_shapes(id) {
        return crate::electric_shapes::variant(value);
    }
    let b = block(id)?;
    let data = value >> 14;
    let index = if matches!(id, 226 | 229) {
        ((data >> 8) & 7) * 4 + ((data >> 11) & 3)
    } else {
        match b.kind.as_str() {
            "pumpkin" | "mounted_face" => data & 7,
            "workbench" | "cactus" | "grass_trap" | "keg" | "single" => 0,
            "torch" | "furnace" | "campfire" => data,
            "ladder" => data.min(4),
            "slab" | "christmas_tree" | "magnet" => data & 1,
            "attached_sign" | "jack_o_lantern" | "wall_face" => data & 3,
            "fence" | "fence_gate" | "posted_sign" | "pressure_plate" | "gravestone" => data & 15,
            "led" | "piston" => data & 63,
            "rotateable_mounted" => ((data >> 2) & 7) * 4 + (data & 3),
            _ => data & 31,
        }
    } as usize;
    let variant = b.variants.get(index)?;
    (!variant.vertices.is_empty()).then_some(variant)
}
// The painted flag and four palette bits follow geometry and device state.
fn paint_shift(value: u32) -> Option<u32> {
    let bits = match value & 1023 {
        133 => 6,
        139 => 7,
        _ => match crate::block_properties::profile(value)?.factory.as_str() {
            "PaintedCubeBlock" => 0,
            "SlabBlock" => 1,
            "AttachedSignBlock" => 2,
            "FenceBlock" | "FenceGateBlock" | "PostedSignBlock" => 4,
            "StairsBlock" => 5,
            _ => return None,
        },
    };
    Some(14 + bits)
}
pub fn repaint(value: u32, color: Option<u32>) -> u32 {
    let Some(shift) = paint_shift(value) else {
        return value;
    };
    let paint = color.map_or(0, |index| 1 | ((index & 15) << 1));
    (value & !(31 << shift)) | (paint << shift)
}
pub fn paint(value: u32) -> Option<[f32; 4]> {
    let paint = value >> paint_shift(value)?;
    if paint & 1 == 0 {
        return None;
    }
    let index = (paint >> 1) & 15;
    let rgb = palette(index as usize)?;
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
    let variant = current * 625 + index(front) * 25 + index(back);
    registry()
        .ok()
        .and_then(|table| table.corners.get(variant))
        .map_or(value, |&next| {
            (value & !(31 << 14)) | (u32::from(next) << 14)
        })
}
pub const CUBE: [[f32; 6]; 1] = [[0., 0., 0., 1., 1., 1.]];
const SNOW: [[f32; 6]; 1] = [[0., 0., 0., 1., 0.125, 1.]];
const THIN_FLOOR: [[f32; 6]; 1] = [[0., 0., 0., 1., 0.0625, 1.]];
const SOIL: [[f32; 6]; 1] = [[0., 0., 0., 1., 0.9375, 1.]];

pub fn is_fence(value: u32) -> bool {
    matches!(value & 1023, 94 | 163 | 164 | 193 | 202)
}

pub fn fence_connections(value: u32, neighbors: [bool; 4]) -> u32 {
    if !is_fence(value) {
        return value;
    }
    let mask = neighbors
        .into_iter()
        .enumerate()
        .fold(0u32, |bits, (i, connected)| bits | (u32::from(connected) << i));
    (value & !(15 << 14)) | (mask << 14)
}
// Initialized SpikedPlankBlock bounds, in packed-data order. Rounded off
// the original rotations' floating point error at integer cell boundaries.
const SPIKE_BOXES: [[[f32; 6]; 1]; 12] = [
    [[0., 0., 0., 1., 0.5625, 1.]],
    [[0., 0., 0., 1., 0.10047865, 1.]],
    [[0., 0.4375, 0., 1., 1., 1.]],
    [[0., 0.89952135, 0., 1., 1., 1.]],
    [[0., 0., 0., 1., 1., 0.5625]],
    [[0., 0., 0., 1., 1., 0.10047865]],
    [[0., 0., 0., 0.5625, 1., 1.]],
    [[0., 0., 0., 0.10047865, 1., 1.]],
    [[0., 0., 0.4375, 1., 1., 1.]],
    [[0., 0., 0.89952135, 1., 1., 1.]],
    [[0.4375, 0., 0., 1., 1., 1.]],
    [[0.89952135, 0., 0., 1., 1., 1.]],
];

pub fn spike_face(value: u32) -> usize {
    (((value >> 15) + 4) % 6) as usize
}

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
    if value & 1023 == 86 {
        return SPIKE_BOXES.get((value >> 14) as usize).unwrap_or(&CUBE);
    }
    if value & 1023 == 61 {
        return &SNOW;
    }
    if matches!(value & 1023, 208 | 261) {
        return &THIN_FLOOR;
    }
    if value & 1023 == 168 {
        return &SOIL;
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
fn placement_rotation(forward: Vec3) -> u32 {
    let scores = [forward.z, forward.x, -forward.z, -forward.x];
    let best = scores.into_iter().fold(f32::NEG_INFINITY, f32::max);
    [2, 3, 0, 1][scores.iter().position(|&score| score == best).unwrap_or(0)]
}

fn sign_rotation(forward: Vec3) -> u32 {
    let (x, z) = (-forward.x, -forward.z);
    let a = (x + z) * std::f32::consts::FRAC_1_SQRT_2;
    let b = (x - z) * std::f32::consts::FRAC_1_SQRT_2;
    let scores = [z, a, x, b, -z, -a, -x, -b];
    (1..8).fold(0, |best, i| if scores[i] > scores[best] { i } else { best }) as u32
}

/// Original block orientation and merge rules on placement.
pub fn placement(item: u32, target: u32, face: usize, hit_y: f32, forward: Vec3) -> (u32, bool) {
    let id = item & 1023;
    let data = item >> 14;
    if id == 173 {
        let plant = match (face, data) {
            (4, 0) => 19 | (8 << 14),
            (4, 1) => 20 | (1 << 14),
            (4, 2) => 24 | (1 << 14),
            (4, 3) => 25 | (1 << 14),
            (4, 4 | 5) => 174,
            (4, 6) => 204,
            (4, 7) => 131 | (7 << 14),
            _ => 0,
        };
        return (plant, false);
    }
    if crate::block_properties::wood_bark_tile(id as u16).is_some() {
        let axis = match face {
            0 | 2 => 1,
            1 | 3 => 2,
            _ => 0,
        };
        return (id | (((data & !3) | axis) << 14), false);
    }
    if let Some(placed) = crate::torch::placement(item, face) {
        return (placed, false);
    }
    if id == 197 {
        return (
            if face < 4 {
                197 | (([2u32, 3, 0, 1][face]) << 14)
            } else {
                0
            },
            false,
        );
    }
    if matches!(id, 120 | 199) {
        return (if face < 4 { id | ((face as u32) << 14) } else { 0 }, false);
    }
    if id == 185 {
        return (
            if face < 4 {
                185 | (((data & !3) | face as u32) << 14)
            } else {
                0
            },
            false,
        );
    }
    if id == 86 {
        return (86 | (((face as u32 + 2) % 6) << 15), false);
    }
    if id == 209 {
        return (209 | (3 << 14), false);
    }
    if sc_electric::trapdoor::is_trapdoor(id as u16) {
        let (rotation, inverted) = if face < 4 {
            (face as u32, hit_y > 0.5)
        } else {
            (placement_rotation(forward), face == 5)
        };
        return (
            id | ((rotation | (u32::from(inverted) << 3)) << 14),
            false,
        );
    }
    if matches!(id, 45 | 64 | 65) {
        let rotation = placement_rotation(forward);
        return (
            (if id == 45 { 45 } else { 64 }) | (rotation << 14),
            false,
        );
    }
    if id == 216 {
        let facing = u32::from(piston::placement_face(forward.to_array()));
        return (id | (((data & !7) | facing) << 14), false);
    }
    let Some(b) = block(id as u16) else {
        return (item, false);
    };
    match b.kind.as_str() {
        "ladder" | "wall_face" => {
            return (if face < 4 { id | ((face as u32) << 14) } else { 0 }, false);
        }
        "attached_sign" => {
            return (
                if face < 4 {
                    id | (((data & !3) | face as u32) << 14)
                } else {
                    0
                },
                false,
            );
        }
        "mounted_face" | "led" => return (id | (((data & !7) | face as u32) << 14), false),
        "pressure_plate" => {
            return (id | (((data & 1) | ((face as u32) << 1)) << 14), false);
        }
        "rotateable_mounted" => {
            return (
                sc_electric::logic_gates::mounted_placement(item, face, forward.to_array()),
                false,
            );
        }
        "jack_o_lantern" => return (id | (placement_rotation(forward) << 14), false),
        "fence_gate" => {
            return (id | (((data & !15) | placement_rotation(forward)) << 14), false);
        }
        "posted_sign" => {
            if face < 4 {
                let attached = if id == 97 { 98 } else { 211 };
                let color = data >> 4;
                return (attached | (((color << 2) | face as u32) << 14), false);
            }
            let hanging = u32::from(face == 5) << 3;
            return (
                id | (((data & !15) | sign_rotation(forward) | hanging) << 14),
                false,
            );
        }
        "magnet" => return (id | ((placement_rotation(forward) & 1) << 14), false),
        "gravestone" => {
            let axis = u32::from(forward.x.abs() >= forward.z.abs());
            return (id | (((data & !8) | (axis << 3)) << 14), false);
        }
        "piston" => {
            let facing = piston::placement_face(forward.to_array());
            return (piston::with_face(piston::with_extended(item, false), facing), false);
        }
        "pumpkin" | "workbench" | "cactus" | "christmas_tree" | "grass_trap" | "keg"
        | "fence" | "single" => return (item, false),
        _ => {}
    }
    if b.kind == "slab" {
        if id == target & 1023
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
        (id | (((data & !1) | u32::from(top)) << 14), false)
    } else {
        let rotation = placement_rotation(forward);
        let upside = if face == 5 { 4 } else { 0 };
        (
            id | (((data & !7) | rotation | upside) << 14),
            false,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sc_core::test_fixtures::{read_gz_fixture, workspace_path};
    use serde_json::{Value, json};

    fn check_geometry(name: &str, expected_rays: usize, expected_vertices: usize) {
        let data = read_gz_fixture(&format!("{name}24/reference.json"));
        let r: Value = serde_json::from_slice(&data).unwrap();
        let shapes = r["shapes"].as_array().unwrap();
        let mut variants = 0;
        let mut terrain = crate::terrain::Terrain::new(42, true);
        let cell = IVec3::new(8, 80, 8);
        let mut rays = 0;
        let mut vertices = 0;
        for b in shapes {
            for v in b["variants"].as_array().unwrap() {
                variants += 1;
                let value =
                    b["id"].as_u64().unwrap() as u32 | (v["data"].as_u64().unwrap() as u32) << 14;
                let actual = variant(value).unwrap();
                let boxes: Vec<[f32; 6]> = serde_json::from_value(v["boxes"].clone()).unwrap();
                assert_eq!(crate::shapes::boxes(value), boxes);
                let expected: Vec<[f32; 6]> =
                    serde_json::from_value(v["vertices"].clone()).unwrap();
                assert_eq!(actual.vertices.len(), expected.len());
                for (a, e) in actual.vertices.iter().zip(&expected) {
                    for (a, e) in a.iter().zip(e) {
                        assert_eq!(a.to_bits(), e.to_bits());
                    }
                }
                assert_eq!(
                    actual.indices,
                    serde_json::from_value::<Vec<u32>>(v["indices"].clone()).unwrap()
                );
                assert_eq!(
                    actual.transparent_faces,
                    serde_json::from_value::<[bool; 6]>(v["transparent_faces"].clone()).unwrap()
                );
                vertices += expected.len();
                terrain.edit(cell, value);
                for ray in v["rays"].as_array().unwrap() {
                    let vector =
                        |v: &Value| Vec3::from_array(serde_json::from_value(v.clone()).unwrap());
                    let hit = crate::raycast::cast(
                        &terrain,
                        cell.as_vec3() + vector(&ray["start"]),
                        vector(&ray["direction"]),
                        crate::raycast::Mode::Interaction,
                        4.,
                    );
                    let expected = ray["distance"].as_f64().map(|v| v as f32);
                    assert_eq!(hit.is_some(), expected.is_some(), "{value} {ray}");
                    if let Some(hit) = hit {
                        assert!((hit.distance - expected.unwrap()).abs() < 0.00001);
                        assert_eq!(hit.box_index, ray["box_index"].as_u64().unwrap() as usize);
                    }
                    rays += 1;
                }
            }
        }
        assert_eq!((rays, vertices), (expected_rays, expected_vertices));
        let report = json!({
            "blocks": shapes.len(), "variants": variants, "vertices": vertices,
            "rays": rays, "differences": 0
        });
        std::fs::write(
            workspace_path(format!("validation/{name}-source-geometry.json")),
            serde_json::to_vec_pretty(&report).unwrap(),
        )
        .unwrap();
    }

    #[test]
    fn original_converters_meshes_collision_and_rays() {
        check_geometry("converters", 1152, 1152);
    }

    #[test]
    fn original_stateful_electric_meshes_collision_and_rays() {
        check_geometry("stateful-electric", 1152, 1152);
    }

    #[test]
    fn original_delay_gate_meshes_collision_and_rays() {
        check_geometry("delay-gates", 1152, 864);
    }

    #[test]
    fn original_logic_gate_meshes_collision_and_rays() {
        check_geometry("logic-gates", 3456, 6864);
    }
}
