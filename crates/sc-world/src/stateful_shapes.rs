//! Original counter and SR latch meshes and mounting/rotation collision geometry.
use crate::shapes::{BlockShape, Variant};
use std::sync::OnceLock;
fn data() -> Result<&'static Vec<BlockShape>, &'static String> {
    static DATA: OnceLock<Result<Vec<BlockShape>, String>> = OnceLock::new();
    DATA.get_or_init(|| {
        crate::shapes::load_mounted_shapes(
            include_bytes!("../../../data/stateful-electric-shapes24.json.gz"),
            "stateful electric",
        )
    })
    .as_ref()
}

pub fn validate_metadata() -> Result<(), String> {
    data().map(|_| ()).map_err(String::clone)
}

pub fn block(id: u16) -> Option<&'static BlockShape> {
    data().ok()?.iter().find(|b| b.id == id)
}
pub fn variant(value: u32) -> Option<&'static Variant> {
    block((value & 1023) as u16)?
        .variants
        .get(((value >> 14) & 31) as usize)
}
#[cfg(test)]
mod tests {
    use super::*;
    use bevy::math::{IVec3, Vec3};
    use serde_json::{Value, json};
    #[test]
    fn original_stateful_electric_meshes_collision_and_rays() {
        let r: Value = serde_json::from_reader(flate2::read::GzDecoder::new(
            &sc_core::test_fixtures::include_fixture_bytes!("stateful-electric24/reference.json.gz")[..],
        ))
        .unwrap();
        let mut terrain = crate::terrain::Terrain::new(42, true);
        let cell = IVec3::new(8, 80, 8);
        let mut rays = 0;
        let mut vertices = 0;
        for b in r["shapes"].as_array().unwrap() {
            for v in b["variants"].as_array().unwrap() {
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
        assert_eq!((rays, vertices), (1152, 1152));
        std::fs::write(
            sc_core::test_fixtures::workspace_path("validation/stateful-electric-source-geometry.json"),
            serde_json::to_vec_pretty(
                &json!({"blocks":2,"variants":48,"vertices":vertices,"rays":rays,"differences":0}),
            )
            .unwrap(),
        )
        .unwrap();
    }
}
