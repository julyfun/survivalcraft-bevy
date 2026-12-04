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
fn replica_remeshes_only_columns_with_changed_blocks_or_light() {
    use crate::client::{apply_chunk, apply_light};

    let k = IVec2::ZERO;
    let grass = IVec3::new(8, 65, 8);
    let corner = IVec3::new(15, 65, 0);
    let mut source = empty();
    source.edit(grass, 19);
    source.edit(corner, 12);
    let mut replica = empty();
    apply_chunk(&mut replica, packet(&source, k)).unwrap();

    let mut light = crate::lighting_wire::Packet {
        key: k.to_array(),
        revision: 1,
        terrain_revision: 2,
        runs: vec![(65536, 15)],
        shafts: vec![0; 256],
    };
    apply_light(&mut replica, Some(2), light.clone()).unwrap();
    replica.dirty.clear();

    source.edit(grass, 0);
    apply_chunk(&mut replica, packet(&source, k)).unwrap();
    assert_eq!(replica.get(grass), 0);
    assert_eq!(replica.dirty, [k].into_iter().collect());
    replica.dirty.clear();

    light.revision = 2;
    apply_light(&mut replica, Some(2), light.clone()).unwrap();
    assert!(
        replica.dirty.is_empty(),
        "unchanged light after a terrain edit"
    );
    light.revision = 3;
    apply_light(&mut replica, Some(2), light.clone()).unwrap();
    assert_eq!(replica.lights[&k].revision, 3);
    assert!(replica.dirty.is_empty(), "unchanged neighboring light");

    let affected = [k, IVec2::X, IVec2::NEG_Y, IVec2::new(1, -1)]
        .into_iter()
        .collect();
    source.edit(corner, 12 | (16 << 14));
    apply_chunk(&mut replica, packet(&source, k)).unwrap();
    assert_eq!(replica.value(corner), 12 | (16 << 14));
    assert_eq!(replica.dirty, affected, "packed variant at a corner");
    replica.dirty.clear();

    let index = (corner.y + 256 * corner.x) as u32;
    light.revision = 4;
    light.runs = vec![(index, 15), (1, 14), (65536 - index - 1, 15)];
    apply_light(&mut replica, Some(2), light).unwrap();
    assert_eq!(replica.light_at(corner), 14);
    assert_eq!(replica.dirty, affected, "changed light at a corner");
}
#[test]
fn terrain_mesh_jobs_keep_edits_received_while_a_mesh_is_pending() {
    use bevy::tasks::{AsyncComputeTaskPool, TaskPoolBuilder};
    use std::time::{Duration, Instant};

    AsyncComputeTaskPool::get_or_init(|| TaskPoolBuilder::new().num_threads(2).build());
    let k = IVec2::ZERO;
    let grass = IVec3::new(8, 65, 8);
    let mut world = empty();
    let meshes = world
        .chunks
        .keys()
        .map(|&key| (key, Entity::PLACEHOLDER))
        .collect();
    let mut jobs = MeshJobs::default();
    let collect = |jobs: &mut MeshJobs, world: &mut Terrain| {
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            if let Some((key, mesh)) = jobs.collect(world, k).pop() {
                assert_eq!(key, k);
                return mesh;
            }
            assert!(Instant::now() < deadline, "terrain mesh job timed out");
            std::thread::sleep(Duration::from_millis(1));
        }
    };

    world.edit(grass, 19);
    jobs.queue(&mut world, k, &meshes);
    assert!(world.mesh_pending(k));
    world.edit(grass, 0);
    let before_edit = collect(&mut jobs, &mut world);
    assert!(
        before_edit.terrain.count_vertices() > 0,
        "worker sees its snapshot"
    );
    assert!(world.mesh_pending(k), "new edit remains queued");

    jobs.queue(&mut world, k, &meshes);
    let after_edit = collect(&mut jobs, &mut world);
    assert_eq!(after_edit.terrain.count_vertices(), 0);
    assert!(!world.mesh_pending(k));

    world.edit(grass, 19);
    jobs.queue(&mut world, k, &meshes);
    assert!(jobs.collect(&mut world, IVec2::splat(20)).is_empty());
    assert!(!world.mesh_pending(k));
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
    world.dirty.clear();
    let above = index(p + IVec3::Y) as u32;
    crate::client::apply_light(
        &mut world,
        Some(2),
        crate::lighting_wire::Packet {
            key: [0, 0],
            revision: 2,
            terrain_revision: 2,
            runs: vec![(above, 0), (1, 15), (65536 - above - 1, 0)],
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
    assert!(world.dirty.contains(&IVec2::new(-1, -1)));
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

#[test]
fn cactus_uses_original_alpha_mesh_and_preserves_each_neighbor_support_face() {
    let shape = crate::shapes::variant(127).unwrap();
    assert_eq!(shape.vertices.len(), 24);
    assert!(shape.transparent_faces.iter().all(|v| *v));
    for (face, &n) in NORMALS.iter().enumerate() {
        let mut w = empty();
        let p = IVec3::new(8, 90, 8);
        w.edit(p, 127);
        w.edit(p + n, 3);
        assert!(!occludes(127, face, 3));
        let (mesh, _) = chunk_mesh(&w, IVec2::ZERO);
        let VertexAttributeValues::Float32x3(normals) =
            mesh.attribute(Mesh::ATTRIBUTE_NORMAL).unwrap()
        else {
            panic!()
        };
        let Indices::U32(indices) = mesh.indices().unwrap() else {
            panic!()
        };
        let count = indices
            .chunks_exact(3)
            .filter(|t| {
                t.iter()
                    .all(|i| normals[*i as usize] == (-n).as_vec3().to_array())
            })
            .count();
        assert!(count >= 2, "support face {face}");
    }
}
#[test]
fn leaf_seasons_match_original_item_colors_and_do_not_amplify_blue_channels() {
    // Actual Leaves.GetLeavesItemColor probes, 2.4.40.8, environment [8,15].
    for (value, slot, rgb) in [
        (12, 52, [30, 191, 1]),
        (196620, 52, [255, 184, 10]),
        (245772, 52, [242, 105, 10]),
        (262156, 106, [255, 255, 255]),
        (393228, 107, [160, 255, 90]),
        (13, 107, [77, 235, 96]),
        (245773, 107, [237, 200, 50]),
        (262157, 106, [255, 255, 255]),
    ] {
        let c = crate::leaves::color(
            value,
            crate::terrain::tint_color((value & 1023) as u16, 8, 15, 64, true),
            None,
        );
        assert_eq!(crate::leaves::bytes(c), rgb, "leaf {value}");
        assert_eq!(crate::leaves::tile(value), slot);
    }
    let catalog = crate::catalog::Catalog::load(std::path::Path::new("assets")).unwrap();
    let mut cache = crate::dropped::DropMeshes::default();
    let mut meshes = Assets::default();
    for t in [0, 8, 15] {
        for h in [0, 15] {
            let value = 12 | (15 << 14);
            let tint = crate::terrain::tint_color(12, t, h, 64, true);
            let handle =
                crate::dropped::lit_mesh(value, &catalog, &mut cache, &mut meshes, tint, 15);
            let VertexAttributeValues::Float32x4(colors) = meshes
                .get(&handle)
                .unwrap()
                .attribute(Mesh::ATTRIBUTE_COLOR)
                .unwrap()
            else {
                panic!()
            };
            assert!(colors.iter().all(|c|c.iter().all(|n|n.is_finite()&&*n>=0.&&*n<=1.)&&c[2]<0.01));
        }
    }
}

#[test]
fn magma_source_stops_the_isolated_volume_override_once_a_flow_neighbor_exists() {
    for d in [IVec3::X, IVec3::NEG_X, IVec3::Z, IVec3::NEG_Z] {
        let mut w = empty();
        let p = IVec3::new(8, 90, 8);
        w.edit(p - IVec3::Y, 3);
        w.edit(p, 92 | (16 << 14));
        w.edit(p + d, 92 | (17 << 14));
        let (mesh, _) = chunk_mesh(&w, IVec2::ZERO);
        let VertexAttributeValues::Float32x3(pos) =
            mesh.attribute(Mesh::ATTRIBUTE_POSITION).unwrap()
        else {
            panic!()
        };
        assert!(
            pos.iter().all(|v| v[1] <= 90.),
            "Source and its zero-height first-flow neighbor must agree, direction {d:?}"
        );
    }
}

#[test]
fn birch_winter_summer_boundary_keeps_both_original_alpha_faces() {
    for (data, triangles) in [(0, 20), (15, 20), (16, 24)] {
        let mut w = empty();
        w.edit(IVec3::new(8, 90, 8), 13);
        w.edit(IVec3::new(9, 90, 8), 13 | (data << 14));
        assert_eq!(
            chunk_mesh(&w, IVec2::ZERO).0.indices().unwrap().len() / 3,
            triangles
        );
    }
}

#[test]
fn client_meshes_available_chunks_without_waiting_for_missing_neighbors() {
    use std::time::{Duration, Instant};

    let mut terrain = Terrain::new(42, true);
    let available = IVec2::new(4, 0);
    let published = IVec2::new(crate::protocol::VIEW_RADIUS, 0);
    let stale = published + IVec2::X;
    for key in [available, published, stale] {
        terrain.chunks.insert(key, crate::terrain::Chunk::empty());
    }
    terrain.edit(IVec3::new(available.x * 16, 70, 0), 7);
    let mut player = crate::client::Welcome::menu().you;
    player.position = [0.5, 72., 0.5];
    let mut client = Client::dormant();
    client.avatar = Some(crate::client::AvatarTarget::from(&player));

    let mut app = App::new();
    app.add_plugins(bevy::app::TaskPoolPlugin::default())
        .insert_resource(client)
        .insert_resource(terrain)
        .init_resource::<Assets<Mesh>>()
        .insert_resource(Landscape {
            material: default(),
            fire_material: default(),
            meshes: default(),
            fire_meshes: default(),
            lamp_sources: default(),
            jobs: default(),
        })
        .add_systems(Update, stream);
    let deadline = Instant::now() + Duration::from_secs(5);
    while !app
        .world()
        .resource::<Landscape>()
        .meshes
        .contains_key(&available)
    {
        assert!(
            Instant::now() < deadline,
            "available terrain mesh timed out"
        );
        app.update();
        std::thread::sleep(Duration::from_millis(1));
    }

    let terrain = app.world().resource::<Terrain>();
    assert!(terrain.chunks.contains_key(&published));
    assert!(!terrain.chunks.contains_key(&stale));
    assert!(!terrain.mesh_pending(available));
}

#[test]
fn cotton_uses_packed_growth_and_wild_climate_tint_in_the_terrain_mesh() {
    for (value, slot, wild) in [
        (204, 11, false),
        (204 | (2 << 14), 30, false),
        (204 | (10 << 14), 30, true),
    ] {
        let mut terrain = empty();
        let p = IVec3::new(8, 70, 8);
        terrain.edit(p, value);
        terrain.chunks.get_mut(&IVec2::ZERO).unwrap().light =
            Some(vec![15; 65536].into_boxed_slice());
        let (mesh, _) = chunk_mesh(&terrain, IVec2::ZERO);
        let VertexAttributeValues::Float32x2(uv) = mesh.attribute(Mesh::ATTRIBUTE_UV_0).unwrap()
        else {
            panic!()
        };
        let VertexAttributeValues::Float32x4(color) =
            mesh.attribute(Mesh::ATTRIBUTE_COLOR).unwrap()
        else {
            panic!()
        };
        assert_eq!(uv.len(), 8);
        assert!(
            uv.iter()
                .all(|uv| (uv[0] * 16.).floor() as i32 + 16 * (uv[1] * 16.).floor() as i32 == slot)
        );
        for tint in color {
            assert_eq!(tint[1] > tint[0] && tint[1] > tint[2], wild);
        }
    }
}
