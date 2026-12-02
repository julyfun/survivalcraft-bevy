use super::*;
use bevy::mesh::VertexAttributeValues;
#[test]
fn ivy_never_culls_the_solid_support_face_in_any_mounting_direction() {
    assert!(crate::thermal::properties(197).transparent);
    for face in 0..4 {
        let mut w = empty();
        let p = IVec3::new(8, 90, 8);
        let n = NORMALS[face];
        w.edit(p + n, 3);
        w.edit(p, 197 | ((face as u32) << 14));
        let (mesh, _) = chunk_mesh(&w, IVec2::ZERO);
        let VertexAttributeValues::Float32x3(positions) =
            mesh.attribute(Mesh::ATTRIBUTE_POSITION).unwrap()
        else {
            panic!()
        };
        let VertexAttributeValues::Float32x3(normals) =
            mesh.attribute(Mesh::ATTRIBUTE_NORMAL).unwrap()
        else {
            panic!()
        };
        let Indices::U32(indices) = mesh.indices().unwrap() else {
            panic!()
        };
        let axis = if n.x != 0 { 0 } else { 2 };
        let plane = p[axis] as f32 + if n[axis] > 0 { 1. } else { 0. };
        let count = indices
            .chunks_exact(3)
            .filter(|tri| {
                tri.iter().all(|&i| {
                    normals[i as usize] == (-n).as_vec3().to_array()
                        && (positions[i as usize][axis] - plane).abs() < 0.00001
                })
            })
            .count();
        assert_eq!(
            count, 2,
            "Solid support face disappeared behind ivy direction {face}"
        );
        assert!(!occludes(197 | ((face as u32) << 14), OPPOSITE[face], 3));
    }
}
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
fn packet(world: &Terrain, k: IVec2) -> crate::protocol::ChunkData {
    let mut runs: Vec<(u32, u32)> = Vec::new();
    for z in 0..16 {
        for x in 0..16 {
            for y in 0..256 {
                let value = world.value(IVec3::new(k.x * 16 + x, y, k.y * 16 + z));
                if let Some((count, v)) = runs.last_mut()
                    && *v == value
                {
                    *count += 1;
                } else {
                    runs.push((1, value));
                }
            }
        }
    }
    crate::protocol::ChunkData {
        key: k.to_array(),
        revision: 2,
        runs,
        climate: vec![(12, 12); 256],
    }
}
#[test]
fn excavation_has_immediate_bounded_visual_light_then_yields_to_authority() {
    let mut world = empty();
    let p = IVec3::new(0, 90, 0);
    world.edit(p, 3);
    world.edit(p - IVec3::Y, 3);
    let mut changed = empty();
    changed.edit(p - IVec3::Y, 3);
    let data = packet(&changed, IVec2::ZERO);
    let index = |p: IVec3| (p.y + 256 * ((p.x & 15) + 16 * (p.z & 15))) as usize;
    world.chunks.get_mut(&IVec2::ZERO).unwrap().light = Some(vec![0; 65536].into_boxed_slice());
    world
        .chunks
        .get_mut(&IVec2::ZERO)
        .unwrap()
        .light
        .as_mut()
        .unwrap()[index(p + IVec3::Y)] = 15;
    crate::client::apply_chunk(&mut world, data).unwrap();
    assert_eq!(
        world.light_at(p),
        0,
        "Never overwrite server light with the visual estimate"
    );
    assert_eq!(world.display_light_at(p), 14);
    assert!(
        world.dirty.contains(&IVec2::new(-1, -1)),
        "Corner sampling also invalidates diagonal meshes"
    );
    assert!(
        crate::vertex_light::level(&world, p, 4) >= 13,
        "First exposed face cannot flash black"
    );
    crate::client::apply_light(
        &mut world,
        Some(2),
        crate::lighting_wire::Packet {
            key: [0, 0],
            revision: 2,
            terrain_revision: 2,
            runs: vec![(65536, 0)],
            shafts: vec![0; 256],
        },
    )
    .unwrap();
    assert_eq!(
        world.display_light_at(p),
        0,
        "Matching server light completely replaces the estimate"
    );
    assert!(world.chunks[&IVec2::ZERO].light_preview.is_empty());
    let mut dark = empty();
    dark.edit(p, 3);
    crate::client::apply_chunk(&mut dark, packet(&empty(), IVec2::ZERO)).unwrap();
    assert_eq!(
        dark.display_light_at(p),
        0,
        "Excavation cannot invent sunlight in a dark cave"
    );
}
#[test]
fn cube_face_interpolates_corner_light_with_identical_shared_vertices() {
    let mut world = empty();
    world.edit(IVec3::new(8, 90, 8), 3);
    world.edit(IVec3::new(9, 90, 8), 3);
    let chunk = world.chunks.get_mut(&IVec2::ZERO).unwrap();
    let mut light = vec![0; 65536];
    light[91 + 256 * (7 + 16 * 7)] = 15;
    chunk.light = Some(light.into_boxed_slice());
    let (mesh, _) = chunk_mesh(&world, IVec2::ZERO);
    let VertexAttributeValues::Float32x3(pos) = mesh.attribute(Mesh::ATTRIBUTE_POSITION).unwrap()
    else {
        panic!()
    };
    let VertexAttributeValues::Float32x3(normals) = mesh.attribute(Mesh::ATTRIBUTE_NORMAL).unwrap()
    else {
        panic!()
    };
    let VertexAttributeValues::Float32x4(colors) = mesh.attribute(Mesh::ATTRIBUTE_COLOR).unwrap()
    else {
        panic!()
    };
    let top: Vec<_> = pos
        .iter()
        .enumerate()
        .filter(|(i, _)| normals[*i] == [0., 1., 0.])
        .collect();
    let values: Vec<_> = top.iter().map(|(i, _)| colors[*i][0]).collect();
    assert!(
        values.iter().copied().fold(0., f32::max) > values.iter().copied().fold(1., f32::min) + 0.5,
        "Need a gradient inside a single face"
    );
    for &(i, p) in &top {
        for &(j, q) in &top {
            if p == q {
                assert_eq!(colors[i], colors[j]);
            }
        }
    }
}
#[test]
fn all_six_face_diagonals_match_original_generated_cube_triangles() {
    let reference: serde_json::Value =
        serde_json::from_str(include_str!("../tests/fixtures/presentation24.json")).unwrap();
    let mut world = empty();
    let origin = IVec3::new(8, 90, 8);
    world.edit(origin, 3);
    let (mesh, _) = chunk_mesh(&world, IVec2::ZERO);
    let VertexAttributeValues::Float32x3(pos) = mesh.attribute(Mesh::ATTRIBUTE_POSITION).unwrap()
    else {
        panic!()
    };
    let VertexAttributeValues::Float32x3(normals) = mesh.attribute(Mesh::ATTRIBUTE_NORMAL).unwrap()
    else {
        panic!()
    };
    let Indices::U32(indices) = mesh.indices().unwrap() else {
        panic!()
    };
    for face in reference["cube"].as_array().unwrap() {
        let f = face["face"].as_u64().unwrap() as usize;
        let vertices: Vec<[i32; 3]> = face["vertices"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| std::array::from_fn(|i| v[i].as_f64().unwrap() as i32))
            .collect();
        let mut expected: Vec<[[i32; 3]; 3]> = face["indices"]
            .as_array()
            .unwrap()
            .chunks_exact(3)
            .map(|tri| {
                let mut p = std::array::from_fn(|i| vertices[tri[i].as_u64().unwrap() as usize]);
                p.sort_unstable();
                p
            })
            .collect();
        let mut actual: Vec<[[i32; 3]; 3]> = indices
            .chunks_exact(3)
            .filter(|tri| normals[tri[0] as usize] == NORMALS[f].as_vec3().to_array())
            .map(|tri| {
                let mut p = std::array::from_fn(|i| {
                    (Vec3::from_array(pos[tri[i] as usize]).as_ivec3() - origin).to_array()
                });
                p.sort_unstable();
                p
            })
            .collect();
        expected.sort_unstable();
        actual.sort_unstable();
        assert_eq!(actual, expected, "face{f}");
    }
}
