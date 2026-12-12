//! Exercise the actual terrain mesher against unmodified source-generated
//! ground geometry, independently of the standalone inventory/held model table.
use super::*;
use bevy::mesh::VertexAttributeValues;

#[test]
fn original_ground_pumpkin_mesh_includes_mature_young_seedling_and_rotten() {
    let source: serde_json::Value = serde_json::from_slice(sc_core::test_fixtures::include_json!(
        "pumpkin-terrain24/reference.json"
    ))
    .unwrap();
    let mut world = Terrain::new(42, true);
    for k in [IVec2::ZERO, IVec2::X, IVec2::NEG_X, IVec2::Y, IVec2::NEG_Y] {
        world.ensure(k);
        // The original fixture explicitly supplies light 15, independently of
        // the daylight clock. Production consumes authority light packets.
        world.chunks.get_mut(&k).unwrap().light =
            Some(sc_world::sections::LightSections::uniform(15));
    }
    let cell = IVec3::new(8, 90, 8);
    for row in source["cases"].as_array().unwrap() {
        let value = row["value"].as_u64().unwrap() as u32;
        world.edit(cell, value);
        let (mesh, _) = chunk_mesh(&world, IVec2::ZERO);
        let Some(VertexAttributeValues::Float32x3(positions)) =
            mesh.attribute(Mesh::ATTRIBUTE_POSITION)
        else {
            panic!("positions")
        };
        let Some(VertexAttributeValues::Float32x2(uvs)) = mesh.attribute(Mesh::ATTRIBUTE_UV_0)
        else {
            panic!("uvs")
        };
        let Some(VertexAttributeValues::Float32x4(colors)) = mesh.attribute(Mesh::ATTRIBUTE_COLOR)
        else {
            panic!("colors")
        };
        let actual: Vec<_> = positions
            .iter()
            .enumerate()
            .filter(|(_, p)| p[1] >= 90.)
            .map(|(i, _)| i)
            .collect();
        let expected: Vec<_> = ["opaque", "alpha"]
            .into_iter()
            .flat_map(|set| row[set]["vertices"].as_array().unwrap())
            .collect();
        assert_eq!(
            actual.len(),
            expected.len(),
            "Ground pumpkin {value} must use original mesh and plant vertices, never a cube"
        );
        for (index, vertex) in actual.iter().copied().zip(expected) {
            for axis in 0..3 {
                let expected =
                    vertex[axis].as_f64().unwrap() as f32 + if axis == 1 { 25. } else { 0. };
                assert!(
                    (positions[index][axis] - expected).abs() < 0.00002,
                    "Ground pumpkin {value}, vertex {index}, axis {axis}"
                );
            }
            for axis in 0..2 {
                let expected = vertex[axis + 3].as_f64().unwrap() as f32 / 32767.;
                assert!(
                    (uvs[index][axis] - expected).abs() < 0.00004,
                    "Ground pumpkin {value} texture coordinates"
                );
            }
            let c: [u8; 4] = std::array::from_fn(|i| vertex[i + 5].as_u64().unwrap() as u8);
            let expected = Color::srgba_u8(c[0], c[1], c[2], c[3])
                .to_linear()
                .to_f32_array();
            for (actual, expected) in colors[index].into_iter().zip(expected) {
                assert!(
                    (actual - expected).abs() < 0.00001,
                    "Ground pumpkin {value} vertex colors"
                );
            }
        }
    }
}
