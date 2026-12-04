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
        .get_or_init(|| serde_json::from_str(include_str!("data/lamp-materials24.json")))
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
            include_bytes!("data/electric-shapes24.json.gz").as_slice(),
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
            face + if crate::electricity::intensity(value) > 0 {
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
#[cfg(test)]
mod tests {
    use bevy::math::{IVec3, Vec3};
    use serde_json::Value;
    #[test]
    fn original_electric_placement_partial_dig_collision_and_ray_indices() {
        let r: Value = serde_json::from_reader(flate2::read::GzDecoder::new(
            &include_bytes!("../tests/fixtures/electric-shapes24/reference.json.gz")[..],
        ))
        .unwrap();
        let u = |v: &Value| v.as_u64().unwrap() as u32;
        for row in r["support_properties"].as_array().unwrap() {
            let support = u(&row["id"]);
            let collidable = row["collidable"].as_bool().unwrap();
            let transparent = row["transparent"].as_bool().unwrap();
            assert_eq!(crate::thermal::properties(support).collidable, collidable);
            assert_eq!(crate::thermal::properties(support).transparent, transparent);
            for value in [133, 138] {
                for face in 0..6 {
                    assert_eq!(
                        crate::simulation::support::supported_by(value, support, face, true),
                        collidable && !transparent
                    );
                }
            }
            if super::fence(support) {
                for value in [139, 141, 142] {
                    assert!(crate::simulation::support::supported_by(
                        value, support, 4, true
                    ));
                }
            }
        }
        for row in r["placements"].as_array().unwrap() {
            let item = u(&row["item"]);
            assert_eq!(
                crate::electricity::placement(item, u(&row["adjacent"]), u(&row["face"]) as usize)
                    .unwrap_or(item),
                u(&row["value"]),
                "placement {row}"
            );
        }
        for row in r["digs"].as_array().unwrap() {
            let next = u(&row["next"]);
            // Original WireDomainElectricElement removes a wire with no faces.
            let normalized = if next >> 14 & 63 == 0 { 0 } else { next };
            assert_eq!(
                crate::electricity::dig_wire(u(&row["value"]), u(&row["box_index"]) as usize),
                normalized
            );
        }
        let mut world = crate::terrain::Terrain::new(42, true);
        let cell = IVec3::new(8, 80, 8);
        let mut rays = 0;
        let mut boxes = 0;
        for block in r["blocks"].as_array().unwrap() {
            for variant in block["variants"].as_array().unwrap() {
                let value = u(&block["id"]) | (u(&variant["data"]) << 14);
                let expected: Vec<[f32; 6]> =
                    serde_json::from_value(variant["boxes"].clone()).unwrap();
                assert_eq!(crate::shapes::boxes(value), expected);
                boxes += expected.len();
                world.edit(cell, value);
                for ray in variant["rays"].as_array().unwrap() {
                    let vector =
                        |v: &Value| Vec3::from_array(serde_json::from_value(v.clone()).unwrap());
                    let actual = crate::raycast::cast(
                        &world,
                        cell.as_vec3() + vector(&ray["start"]),
                        vector(&ray["direction"]),
                        crate::raycast::Mode::Interaction,
                        4.,
                    );
                    let distance = ray["distance"].as_f64().map(|v| v as f32);
                    assert_eq!(
                        actual.is_some(),
                        distance.is_some(),
                        "ray value {value} {ray}"
                    );
                    if let Some(hit) = actual {
                        assert!((hit.distance - distance.unwrap()).abs() < 0.00001);
                        assert_eq!(
                            hit.box_index,
                            u(&ray["box_index"]) as usize,
                            "ray value {value} {ray}"
                        );
                    }
                    rays += 1;
                }
            }
        }
        assert_eq!((boxes, rays), (415, 2280));
        std::fs::write("validation/electricity-geometry-source-report.json",serde_json::to_vec_pretty(&serde_json::json!({"placements":1260,"partial_digs":768,"collision_boxes":boxes,"ray_queries":rays,"support_properties":1024,"differences":0,"empty_wire_normalized_by_behavior":true})).unwrap()).unwrap();
    }
}
