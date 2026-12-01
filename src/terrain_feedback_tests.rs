use super::*;
use bevy::mesh::VertexAttributeValues;
fn empty() -> Terrain {
    let mut w = Terrain::new(42, true);
    for k in [IVec2::ZERO, IVec2::X, IVec2::NEG_X, IVec2::Y, IVec2::NEG_Y] {
        w.chunks.insert(k, crate::terrain::Chunk::empty());
    }
    w
}
fn ground_triangles(mesh: &Mesh, height: f32) -> usize {
    let Some(VertexAttributeValues::Float32x3(pos)) = mesh.attribute(Mesh::ATTRIBUTE_POSITION)
    else {
        panic!("positions")
    };
    let Some(VertexAttributeValues::Float32x3(normals)) = mesh.attribute(Mesh::ATTRIBUTE_NORMAL)
    else {
        panic!("normals")
    };
    let Indices::U32(indices) = mesh.indices().unwrap() else {
        panic!("indices")
    };
    indices
        .chunks_exact(3)
        .filter(|tri| {
            tri.iter().all(|&i| {
                normals[i as usize] == [0., 1., 0.] && (pos[i as usize][1] - height).abs() < 0.00001
            })
        })
        .count()
}
#[test]
fn torch_five_models_and_glass_preserve_visible_support_faces() {
    let mut world = empty();
    let p = IVec3::new(8, 90, 8);
    for value in [
        15,
        31,
        31 | (1 << 14),
        31 | (2 << 14),
        31 | (3 << 14),
        31 | (4 << 14),
    ] {
        world.edit(p, value);
        world.edit(p - IVec3::Y, 3);
        let (mesh, _) = chunk_mesh(&world, IVec2::ZERO);
        assert!(
            ground_triangles(&mesh, 90.) >= 2,
            "Support face was removed below {value}"
        );
        if value & 1023 == 31 {
            let shape = crate::shapes::variant(value).unwrap();
            assert_eq!(shape.boxes.as_slice(), crate::torch::boxes(value).unwrap());
            assert!(!shape.vertices.is_empty());
            assert!(shape.emissive.contains(&true));
        }
    }
}
#[test]
fn freshly_poured_magma_has_volume_before_any_spread_tick() {
    for data in [0, 16] {
        let mut world = empty();
        let p = IVec3::new(8, 90, 8);
        world.edit(p, 92 | (data << 14));
        world.edit(p - IVec3::Y, 3);
        let (mesh, _) = chunk_mesh(&world, IVec2::ZERO);
        let Some(VertexAttributeValues::Float32x3(pos)) = mesh.attribute(Mesh::ATTRIBUTE_POSITION)
        else {
            panic!("positions")
        };
        assert!(
            pos.iter().any(|v| v[1] > 90.8),
            "Fresh source collapsed to its bottom (data={data})"
        );
        assert!(pos.iter().any(|v| v[1] == 90.));
        assert_eq!(
            world.value(p),
            92 | (data << 14),
            "Presentation cannot change fluid state"
        );
    }
}
#[test]
fn authority_light_arrival_recolors_caves_without_using_global_daylight() {
    let mut world = empty();
    let p = IVec3::new(8, 90, 8);
    world.edit(p, 3);
    let max_rgb = |mesh: &Mesh| {
        let Some(VertexAttributeValues::Float32x4(colors)) = mesh.attribute(Mesh::ATTRIBUTE_COLOR)
        else {
            panic!("colors")
        };
        colors
            .iter()
            .flat_map(|v| &v[..3])
            .copied()
            .fold(0f32, f32::max)
    };
    let dark = max_rgb(&chunk_mesh(&world, IVec2::ZERO).0);
    assert!(
        dark < 0.005,
        "Unlit caves must stay dark even before light packets arrive"
    );
    world.dirty.clear();
    crate::client::apply_light(
        &mut world,
        Some(1),
        crate::lighting_wire::Packet {
            key: [0, 0],
            revision: 1,
            terrain_revision: 1,
            runs: vec![(65536, 15)],
            shafts: vec![0; 256],
        },
    )
    .unwrap();
    assert!(world.dirty.contains(&IVec2::ZERO));
    assert_eq!(world.light_at(p), 15);
    let bright = max_rgb(&chunk_mesh(&world, IVec2::ZERO).0);
    assert!(bright > 0.9 && bright > dark * 100.);
    crate::client::apply_chunk(
        &mut world,
        crate::protocol::ChunkData {
            key: [0, 0],
            revision: 2,
            runs: vec![(65536, 0)],
            climate: vec![(12, 12); 256],
        },
    )
    .unwrap();
    assert!(
        world.lights.is_empty(),
        "Old packet metadata cannot match a new terrain revision"
    );
    assert_eq!(
        world.light_at(p),
        15,
        "Retain the last authority light while waiting for a new packet"
    );
}
