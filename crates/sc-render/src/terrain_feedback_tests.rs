use super::layers::{Geometry, SurfaceLayer};
use super::*;
use bevy::mesh::VertexAttributeValues;
use sc_client::options::{Choice, GraphicsOptions, Options};

#[test]
fn cached_corner_light_matches_uncached_chunk_colors() {
    let mut world = empty();
    for (&chunk_key, chunk) in &mut world.chunks {
        let phase = (chunk_key.x + 3 * chunk_key.y).rem_euclid(9) as usize;
        let raw: Vec<u8> = (0..65536)
            .map(|i| ((i + i / 256 + i / 4096 + phase) % 15 + 1) as u8)
            .collect();
        chunk.light = Some({
            let mut light = sc_world::sections::LightSections::default();
            for (i, v) in raw.into_iter().enumerate() {
                light.set_index(i, v);
            }
            light
        });
    }
    for z in 0..16 {
        for x in 0..16 {
            let y = 62 + (x / 3 + z / 3) % 3;
            world.edit(IVec3::new(x, y, z), if x % 5 == 0 { 12 } else { 8 });
            world.edit(IVec3::new(x, y - 1, z), 3);
        }
    }
    world.edit(IVec3::new(15, sc_core::WORLD_HEIGHT - 1, 15), 3);
    let reference =
        terrain_mesh(&world, IVec2::ZERO, None, None, false, MeshLayout::Unified).unified();
    let cached = terrain_mesh(&world, IVec2::ZERO, None, None, true, MeshLayout::Unified).unified();
    let colors = |mesh: Mesh| match mesh.attribute(Mesh::ATTRIBUTE_COLOR).unwrap() {
        VertexAttributeValues::Float32x4(values) => values.clone(),
        _ => panic!("Missing terrain vertex colors"),
    };
    assert_eq!(colors(cached), colors(reference));
}

#[test]
fn enclosed_terrain_cubes_keep_faces_next_to_transparent_cells() {
    let mut world = empty();
    let cell = IVec3::new(15, 90, 15);
    world.edit(cell, 8 | (1 << 14));
    for (normal, id) in NORMALS.into_iter().zip([1, 2, 3, 4, 6, 7]) {
        world.edit(cell + normal, id);
    }
    assert_eq!(block_mesh(&world, cell).indices().unwrap().len(), 0);

    for next in [0, 18] {
        world.edit(cell + IVec3::X, next);
        assert_eq!(block_mesh(&world, cell).indices().unwrap().len(), 6);
    }
}

#[test]
fn ivy_never_culls_the_solid_support_face_in_any_mounting_direction() {
    assert!(sc_world::thermal::properties(197).transparent);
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
        let indices: Vec<usize> = mesh.indices().unwrap().iter().collect();
        let axis = if n.x != 0 { 0 } else { 2 };
        let plane = p[axis] as f32 + if n[axis] > 0 { 1. } else { 0. };
        let count = indices
            .chunks_exact(3)
            .filter(|tri| {
                tri.iter().all(|&i| {
                    normals[i] == (-n).as_vec3().to_array()
                        && (positions[i][axis] - plane).abs() < 0.00001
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
        w.chunks.insert(k, sc_world::terrain::Chunk::empty());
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
    let indices: Vec<usize> = mesh.indices().unwrap().iter().collect();
    indices
        .chunks_exact(3)
        .filter(|tri| {
            tri.iter().all(|&i| {
                normals[i] == [0., 1., 0.] && (pos[i][1] - height).abs() < 0.00001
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
            let shape = sc_world::shapes::variant(value).unwrap();
            assert_eq!(shape.boxes.as_slice(), sc_world::shapes::torch::boxes(value).unwrap());
            assert!(!shape.vertices.is_empty());
            assert!(shape.emissive.contains(&true));
        }
    }
}
#[test]
fn freshly_poured_liquid_is_a_plane_before_spreading() {
    for id in [18, 92] {
        let mut world = empty();
        let p = IVec3::new(8, 90, 8);
        world.edit(p - IVec3::Y, 3);
        sc_world::spread::Spread::default().change(&mut world, p, id);
        assert_eq!(world.value(p), id | (16 << 14));
        let mesh = block_mesh(&world, p);
        let Some(VertexAttributeValues::Float32x3(pos)) = mesh.attribute(Mesh::ATTRIBUTE_POSITION)
        else {
            panic!("positions")
        };
        assert!(!pos.is_empty() && pos.iter().all(|v| v[1] == 90.));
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
    sc_client::client::apply_light(
        &mut world,
        Some(1),
        sc_world::protocol::lighting::Packet {
            key: [0, 0],
            revision: 1,
            terrain_revision: 1,
            data: sc_world::terrain_wire::encode_light(
                &sc_world::sections::LightSections::uniform(15),
            ),
        },
    )
    .unwrap();
    assert!(world.dirty.contains(&IVec2::ZERO));
    assert_eq!(world.light_at(p), 15);
    let bright = max_rgb(&chunk_mesh(&world, IVec2::ZERO).0);
    assert!(bright > 0.9 && bright > dark * 100.);
    sc_client::client::apply_chunk(
        &mut world,
        sc_world::protocol::ChunkData {
            key: [0, 0],
            revision: 2,
            data: sc_world::terrain_wire::encode_chunk(&sc_world::terrain::Chunk::empty()),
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
fn packet(world: &Terrain, k: IVec2) -> sc_world::protocol::ChunkData {
    sc_world::protocol::ChunkData {
        key: k.to_array(),
        revision: 2,
        data: sc_world::terrain_wire::encode_chunk(&world.chunks[&k]),
    }
}
#[test]
fn replica_remeshes_only_columns_with_changed_blocks_or_light() {
    use sc_client::client::{apply_chunk, apply_light};

    let k = IVec2::ZERO;
    let grass = IVec3::new(8, 65, 8);
    let corner = IVec3::new(15, 65, 0);
    let mut source = empty();
    source.edit(grass, 19);
    source.edit(corner, 12);
    let mut replica = empty();
    apply_chunk(&mut replica, packet(&source, k)).unwrap();

    let mut light = sc_world::protocol::lighting::Packet {
        key: k.to_array(),
        revision: 1,
        terrain_revision: 2,
        data: sc_world::terrain_wire::encode_light(&sc_world::sections::LightSections::uniform(15)),
    };
    apply_light(&mut replica, Some(2), light.clone()).unwrap();
    replica.dirty.clear();

    source.edit(grass, 0);
    apply_chunk(&mut replica, packet(&source, k)).unwrap();
    assert_eq!(replica.get(grass), 0);
    assert_eq!(replica.partial[&k], [4].into_iter().collect());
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

    let index = sc_world::sections::cell_index(corner.x, corner.y, corner.z);
    light.revision = 4;
    let mut levels = sc_world::sections::LightSections::uniform(15);
    levels.set_index(index as usize, 14);
    light.data = sc_world::terrain_wire::encode_light(&levels);
    apply_light(&mut replica, Some(2), light).unwrap();
    assert_eq!(replica.light_at(corner), 14);
    assert_eq!(replica.dirty, affected, "changed light at a corner");
}
#[test]
fn partial_mesh_keeps_adjacent_ground_and_separate_water_draws() {
    let mut world = empty();
    let mut routes = SurfaceRoutes::default();
    routes.fluid[18] = layers::PACK_WATER_ROUTE;
    for y in [65, 81, 129] {
        world.edit(IVec3::new(5, y, 5), 3);
        world.edit(IVec3::new(9, y, 9), 18);
    }
    let k = IVec2::ZERO;
    let batch = MeshBatch::build(&world, k, &[5], &routes);
    let ground = batch.parts[&4].mesh(LayerId::Opaque).unwrap();
    assert_eq!(ground.count_vertices(), 48);
    assert_eq!(ground.indices().unwrap().iter().max(), Some(47));
    assert!(!batch.parts.contains_key(&8));
    for sy in [4, 5] {
        assert_eq!(batch.parts[&sy].mesh(LayerId::PackWater).unwrap().count_vertices(), 24);
    }

    world.edit(IVec3::new(5, 81, 5), 0);
    let edited = MeshBatch::build(&world, k, &[5], &routes);
    let remaining = edited.parts[&4].mesh(LayerId::Opaque).unwrap();
    assert_eq!(remaining.count_vertices(), 24);
    assert!(MeshBatch::replaces(&edited.sections, 4));
    assert!(!MeshBatch::replaces(&edited.sections, 8));
}

#[test]
fn terrain_mesh_jobs_keep_edits_received_while_a_mesh_is_pending() {
    use bevy::tasks::{AsyncComputeTaskPool, TaskPoolBuilder};
    use std::time::{Duration, Instant};

    AsyncComputeTaskPool::get_or_init(|| TaskPoolBuilder::new().num_threads(2).build());
    let radius = sc_world::protocol::VIEW_RADIUS - 1;
    let k = IVec2::ZERO;
    let region = MeshRange {
        center: k,
        radius,
        radial: false,
    };
    let grass = IVec3::new(8, 65, 8);
    let mut world = empty();
    world.replica = true;
    world.chunks.get_mut(&k).unwrap().light = Some(sc_world::sections::LightSections::uniform(15));
    let mut jobs = MeshJobs::default();
    let collect = |jobs: &mut MeshJobs, world: &mut Terrain| {
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            let ready = jobs.collect(world, region);
            if jobs.0.is_empty() {
                return ready;
            }
            assert!(Instant::now() < deadline, "terrain mesh job timed out");
            std::thread::sleep(Duration::from_millis(1));
        }
    };

    world.edit(grass, 19);
    jobs.queue(&mut world, region, &Arc::default());
    assert!(world.mesh_pending(k));
    world.edit(grass + 16 * IVec3::Y, 3);
    assert!(collect(&mut jobs, &mut world).is_empty());
    assert!(world.mesh_pending(k), "new edit remains queued");

    jobs.queue(&mut world, region, &Arc::default());
    let after_edit = collect(&mut jobs, &mut world);
    assert_eq!(after_edit[0].0, k);
    assert_eq!(after_edit[0].1.sections, [4, 5]);
    assert!(after_edit[0].1.parts[&4].mesh(LayerId::Cutout).is_some());
    assert!(after_edit[0].1.parts[&mesh_band(5)].mesh(LayerId::Opaque).is_some());
    assert!(!world.mesh_pending(k));

    world.edit(grass, 0);
    jobs.queue(&mut world, region, &Arc::default());
    assert!(
        jobs.collect(
            &mut world,
            MeshRange {
                center: IVec2::splat(20),
                ..region
            }
        )
        .is_empty()
    );
    assert!(!world.mesh_pending(k));
}
#[test]
fn mesh_jobs_wait_for_initial_light() {
    use bevy::tasks::TaskPoolBuilder;
    AsyncComputeTaskPool::get_or_init(|| TaskPoolBuilder::new().num_threads(2).build());
    let mut world = empty();
    world.replica = true;
    let key = IVec2::ZERO;
    world.dirty.insert(key);
    let radius = sc_world::protocol::VIEW_RADIUS - 1;
    let region = MeshRange {
        center: key,
        radius,
        radial: false,
    };
    let mut jobs = MeshJobs::default();
    jobs.queue(&mut world, region, &Arc::default());
    assert!(jobs.0.is_empty());

    sc_client::client::apply_light(
        &mut world,
        Some(1),
        sc_world::protocol::lighting::Packet {
            key: key.to_array(),
            revision: 1,
            terrain_revision: 1,
            data: sc_world::terrain_wire::encode_light(
                &sc_world::sections::LightSections::uniform(15),
            ),
        },
    )
    .unwrap();
    jobs.queue(&mut world, region, &Arc::default());
    assert_eq!(jobs.0.len(), 1);
    assert!(world.meshing.contains(&key));
}

#[test]
fn excavation_retains_authoritative_light_until_update() {
    let mut world = empty();
    let p = IVec3::new(0, 90, 0);
    world.edit(p, 3);
    world.chunks.get_mut(&IVec2::ZERO).unwrap().light =
        Some(sc_world::sections::LightSections::uniform(0));
    sc_client::client::apply_chunk(&mut world, packet(&empty(), IVec2::ZERO)).unwrap();
    assert_eq!(world.display_light_at(p), 0);
    assert!(world.dirty.contains(&IVec2::new(-1, -1)));
}
#[test]
fn cube_face_interpolates_corner_light_with_identical_shared_vertices() {
    let mut world = empty();
    world.edit(IVec3::new(8, 90, 8), 3);
    world.edit(IVec3::new(9, 90, 8), 3);
    let chunk = world.chunks.get_mut(&IVec2::ZERO).unwrap();
    let mut light = sc_world::sections::LightSections::uniform(0);
    light.set_index(sc_world::lighting::index(7, 91, 7), 15);
    chunk.light = Some(light);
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
        serde_json::from_slice(sc_core::test_fixtures::include_json!("presentation24.json")).unwrap();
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
    let indices: Vec<usize> = mesh.indices().unwrap().iter().collect();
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
            .filter(|tri| normals[tri[0]] == NORMALS[f].as_vec3().to_array())
            .map(|tri| {
                let mut p = std::array::from_fn(|i| {
                    (Vec3::from_array(pos[tri[i]]).as_ivec3() - origin).to_array()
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
    let shape = sc_world::shapes::variant(127).unwrap();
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
        let indices: Vec<usize> = mesh.indices().unwrap().iter().collect();
        let count = indices
            .chunks_exact(3)
            .filter(|t| {
                t.iter()
                    .all(|i| normals[*i] == (-n).as_vec3().to_array())
            })
            .count();
        assert!(count >= 2, "support face {face}");
    }
}
#[test]
fn leaf_seasons_match_original_item_colors_and_do_not_amplify_blue_channels() {
    // Reference leaves item color probes, environment [8,15].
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
            sc_world::terrain::tint_color((value & 1023) as u16, 8, 15, 64, true),
            None,
        );
        assert_eq!(crate::leaves::bytes(c), rgb, "leaf {value}");
        assert_eq!(crate::leaves::tile(value), slot);
    }
    let catalog = sc_world::catalog::Catalog::load(std::path::Path::new("assets")).unwrap();
    let mut cache = crate::dropped::DropMeshes::default();
    let mut meshes = Assets::default();
    for t in [0, 8, 15] {
        for h in [0, 15] {
            let value = 12 | (15 << 14);
            let tint = sc_world::terrain::tint_color(12, t, h, 64, true);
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

const WATER: &str = "water";
const DAWN: Choice = Choice {
    id: "dawnlight",
    label: "dawnlight",
};

fn water_options() -> GraphicsOptions {
    let mut graphics = GraphicsOptions::default();
    graphics.register(WATER, WATER, DAWN);
    graphics.set_default(WATER, DAWN.id);
    graphics
}

fn fluid_layer() -> SurfaceLayer {
    SurfaceLayer {
        option: WATER,
        enabled_value: DAWN.id,
        geometry: Geometry::Fluid,
        matches: sc_world::fluids::is_water,
        fragment: Handle::default(),
        alpha: AlphaMode::Blend,
        cull: Some(Face::Back),
    }
}

#[test]
fn water_layer_only_moves_liquid_faces() {
    let mut layers = SurfaceLayers::default();
    layers.register(fluid_layer());
    layers.update(&water_options(), false, false);
    for id in [18, 226, 229, 232, 233, 92] {
        let mut world = empty();
        world.edit(IVec3::new(8, 90, 8), id);
        let original = ChunkMesh::build(&world, IVec2::ZERO, 5, &[], &SurfaceRoutes::default());
        let enhanced = ChunkMesh::build(&world, IVec2::ZERO, 5, &[], &layers.routes);
        let water = LayerId::Plugin(1);
        let vertices = |chunk: &ChunkMesh, layer| chunk.mesh(layer).map_or(0, Mesh::count_vertices);
        assert_eq!(
            vertices(&enhanced, water),
            if id == 92 { 0 } else { 24 },
            "{id}"
        );
        assert_eq!(
            vertices(&enhanced, LayerId::Cutout),
            match id {
                232 | 233 => 8,
                92 => 24,
                _ => 0,
            },
            "{id}"
        );
        assert_eq!(
            vertices(&original, LayerId::Cutout),
            vertices(&enhanced, water) + vertices(&enhanced, LayerId::Cutout)
        );
        assert_eq!(
            vertices(&original, LayerId::Opaque),
            vertices(&enhanced, LayerId::Opaque)
        );
        assert_eq!(
            vertices(&enhanced, LayerId::Opaque) > 0,
            matches!(id, 226 | 229)
        );
        if let Some(water) = enhanced.mesh(water) {
            assert_eq!(water.indices().unwrap().len(), 6 * 2 * 2 * 3);
        }
    }
}

#[test]
fn routes_keep_stable_ids_across_choices_and_worker_transfer() {
    let mut layers = SurfaceLayers::default();
    layers.register(fluid_layer());
    const LEAVES: &str = "leaves";
    let dynamic = Choice {
        id: "dynamic",
        label: "dynamic",
    };
    layers.register(SurfaceLayer {
        option: LEAVES,
        enabled_value: dynamic.id,
        geometry: Geometry::Cube,
        matches: |id| crate::leaves::deciduous(u32::from(id)),
        fragment: Handle::default(),
        alpha: AlphaMode::Mask(0.35),
        ..fluid_layer()
    });
    let mut graphics = water_options();
    graphics.register(LEAVES, LEAVES, dynamic);
    graphics.cycle(LEAVES);
    assert_eq!(graphics.slots().count(), 2);
    assert!(layers.update(&graphics, false, false).is_some());
    let before = layers.routes.clone();
    assert!(layers.update(&graphics, false, false).is_none());
    assert!(Arc::ptr_eq(&before, &layers.routes));
    let mut world = empty();
    for (x, id) in [(2, 12), (4, 14), (6, 18)] {
        world.edit(IVec3::new(x, 90, 8), id);
    }
    let routes = SurfaceRoutes::from_sparse(&before.sparse());
    let chunk = ChunkMesh::build(&world, IVec2::ZERO, 5, &[], &routes);
    assert_eq!(chunk.layers.len(), 3);
    for id in [LayerId::Cutout, LayerId::Plugin(1), LayerId::Plugin(2)] {
        assert_eq!(chunk.mesh(id).unwrap().count_vertices(), 24);
    }
    for (option, water, leaves) in [(WATER, 0, 2), (LEAVES, 0, 0), (WATER, 1, 0), (LEAVES, 1, 2)] {
        graphics.cycle(option);
        assert!(layers.update(&graphics, false, false).is_some());
        assert_eq!(layers.routes.fluid[18], water);
        assert_eq!(layers.routes.cube[12], leaves);
    }
    assert_eq!(before.fluid[18], 1);
    let ids = [
        LayerId::Opaque,
        LayerId::Cutout,
        LayerId::Plugin(1),
        LayerId::Plugin(254),
        LayerId::PackWater,
        LayerId::Fire,
    ];
    assert!(ids.is_sorted());
    for id in ids {
        assert_eq!(LayerId::from_code(id.code()), id);
    }
    assert!(layers.update(&graphics, true, false).is_some());
    assert_eq!(layers.routes.fluid[18], layers::PACK_WATER_ROUTE);
    let pack_routes = SurfaceRoutes::from_sparse(&layers.routes.sparse());
    assert_eq!(pack_routes.fluid[18], layers::PACK_WATER_ROUTE);
    let water_chunk = ChunkMesh::build(&world, IVec2::ZERO, 5, &[], &pack_routes);
    assert_eq!(water_chunk.mesh(LayerId::PackWater).unwrap().count_vertices(), 24);
    assert!(water_chunk.mesh(LayerId::Plugin(1)).is_none());
    assert!(layers.update(&graphics, true, false).is_none());
    assert!(layers.update(&graphics, false, false).is_some());
    assert_eq!(layers.routes.fluid[18], 1);
}

#[test]
fn water_choices_share_one_slot_and_route_exclusively() {
    let mut graphics = GraphicsOptions::default();
    let mut layers = SurfaceLayers::default();
    let stylized = Choice {
        id: "stylized",
        label: "stylized",
    };
    for choice in [DAWN, stylized] {
        graphics.register(WATER, WATER, choice);
        layers.register(SurfaceLayer {
            enabled_value: choice.id,
            ..fluid_layer()
        });
    }
    assert!(graphics.slots().eq([(WATER, WATER)]));
    assert_eq!(graphics.selected(WATER).id, "vanilla");
    assert!(layers.update(&graphics, false, false).is_none());
    for (value, route) in [(DAWN.id, 1), (stylized.id, 2), ("vanilla", 0)] {
        graphics.cycle(WATER);
        assert_eq!(graphics.selected(WATER).id, value);
        assert!(layers.update(&graphics, false, false).is_some());
        assert_eq!(layers.routes.fluid[18], route);
    }
    assert_eq!(
        serde_json::to_value(graphics).unwrap(),
        serde_json::json!({})
    );
}

#[test]
#[should_panic(expected = "conflicting Fluid layers for block 18")]
fn overlapping_active_routes_are_rejected() {
    let mut layers = SurfaceLayers::default();
    layers.register(fluid_layer());
    layers.register(SurfaceLayer {
        option: "other",
        ..fluid_layer()
    });
    let mut graphics = water_options();
    graphics.register("other", "other", DAWN);
    layers.update(&graphics, false, false);
    graphics.cycle("other");
    layers.update(&graphics, false, false);
}

#[test]
fn water_and_magma_preserve_zero_height_corners_on_a_ledge() {
    for id in [18, 92] {
        let mut w = empty();
        let p = IVec3::new(8, 90, 8);
        for z in -2..=2 {
            for x in -2..=2 {
                w.edit(p + IVec3::new(x, if x <= 0 { -1 } else { -2 }, z), 3);
            }
        }
        w.edit(p + IVec3::new(1, -1, 0), id | (16 << 14));
        for z in -1i32..=1 {
            w.edit(p + IVec3::Z * z, id | ((16 + z.unsigned_abs()) << 14));
        }
        for z in -1..=1 {
            let mesh = block_mesh(&w, p + IVec3::Z * z);
            let VertexAttributeValues::Float32x3(pos) =
                mesh.attribute(Mesh::ATTRIBUTE_POSITION).unwrap()
            else {
                panic!("fluid mesh omitted positions");
            };
            assert!(!pos.is_empty() && pos.iter().all(|v| v[1] == 90.));
        }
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

fn stream_app(mut terrain: Terrain) -> App {
    terrain.replica = true;
    let welcome = sc_client::client::Welcome::menu();
    let mut player = welcome.you;
    player.position = [0.5, 72., 0.5];
    let mut client = Client::dormant();
    client.avatar = Some(sc_client::client::AvatarTarget::from(&player));

    let mut app = App::new();
    app.add_plugins(bevy::app::TaskPoolPlugin::default())
        .init_resource::<Time<Real>>()
        .insert_resource(client)
        .insert_resource(terrain)
        .init_resource::<sc_client::options::Options>()
        .init_resource::<Assets<Mesh>>()
        .init_resource::<Assets<TerrainMaterial>>()
        .init_resource::<SurfaceLayers>()
        .init_resource::<super::layers::TerrainOverrides>()
        .insert_resource(Landscape {
            materials: [
                LayerId::Opaque,
                LayerId::Cutout,
                LayerId::Plugin(1),
                LayerId::Plugin(2),
                LayerId::Fire,
            ]
            .map(|id| (id, Handle::default()))
            .into(),
            ..default()
        })
        .add_systems(Update, stream);
    app
}

fn wait_for_meshes(app: &mut App, keys: &[IVec2]) {
    use std::time::{Duration, Instant};

    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        app.update();
        let terrain = app.world().resource::<Terrain>();
        if !keys.iter().any(|&k| terrain.mesh_pending(k)) {
            break;
        }
        assert!(Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(1));
    }
}

#[test]
fn only_sky_changes_fade_across_chunk_edges() {
    use sc_world::sections::LightSections;

    let key = IVec2::ZERO;
    let mut terrain = empty();
    terrain.edit(IVec3::new(15, 70, 8), 3);
    for k in [key, IVec2::X] {
        terrain.chunks.get_mut(&k).unwrap().light = Some(LightSections::uniform(0));
    }
    let mut app = stream_app(terrain);
    wait_for_meshes(&mut app, &[key]);
    let entity = app
        .world()
        .resource::<Landscape>()
        .entities(key)
        .next()
        .unwrap();
    let mut update = |revision, levels: LightSections| {
        sc_client::client::apply_light(
            &mut app.world_mut().resource_mut::<Terrain>(),
            Some(1),
            sc_world::protocol::lighting::Packet {
                key: IVec2::X.to_array(),
                revision,
                terrain_revision: 1,
                data: sc_world::terrain_wire::encode_light(&levels),
            },
        )
        .unwrap();
        wait_for_meshes(&mut app, &[key]);
        app.world_mut()
            .get_mut::<VertexLight>(entity)
            .unwrap()
            .weight(0.)
    };
    let mut lit = LightSections::uniform(0);
    lit.set_index(sc_world::lighting::index(0, 70, 8), 15);
    assert_eq!(update(1, lit), 0);
    assert_eq!(update(2, LightSections::uniform(0)), 0);
    assert_eq!(update(3, LightSections::uniform(10)), 255);
}

#[test]
fn water_layer_follows_plugin_presence_and_graphics_choice() {
    let key = IVec2::ZERO;
    let mut terrain = empty();
    let cell = IVec3::new(8, 70, 8);
    terrain.edit(cell, 18);
    terrain.chunks.get_mut(&key).unwrap().light =
        Some(sc_world::sections::LightSections::uniform(15));
    let mut app = stream_app(terrain);
    app.world_mut().resource_mut::<Options>().graphics = water_options();
    let check_layers = |app: &mut App, expected: &[(LayerId, i32)]| {
        wait_for_meshes(app, &[key]);
        let chunk = &app.world().resource::<Landscape>().meshes[&key];
        assert!(chunk.layers.keys().eq(expected));
        assert_eq!(chunk.ground().count(), expected.len());
        assert_eq!(
            app.world_mut().query::<&Mesh3d>().iter(app.world()).count(),
            expected.len()
        );
    };
    let vanilla = [(LayerId::Cutout, 4)];
    let enhanced = [(LayerId::Plugin(1), 4)];
    check_layers(&mut app, &vanilla);
    app.world_mut()
        .resource_mut::<SurfaceLayers>()
        .register(fluid_layer());
    check_layers(&mut app, &enhanced);
    for expected in [&vanilla, &enhanced] {
        app.world_mut()
            .resource_mut::<Options>()
            .graphics
            .cycle(WATER);
        check_layers(&mut app, expected);
    }
    app.world_mut().resource_mut::<Terrain>().edit(cell, 0);
    check_layers(&mut app, &[]);
}

#[test]
fn terrain_overrides_hot_swap_fragment_shader_without_remeshing() {
    let mut app = stream_app(empty());
    let custom_shader = Handle::from(bevy::asset::uuid::Uuid::from_u128(0xdead_beef_cafe_1234));
    let (opaque, cutout) = {
        let mut materials = app.world_mut().resource_mut::<Assets<TerrainMaterial>>();
        let mut mk = |alpha| {
            materials.add(TerrainMaterial {
                image: Handle::default(),
                alpha_cutoff: 0.5,
                shared_fog: Handle::default(),
                reflection_texture: Handle::default(),
                shared_reflection: Handle::default(),
                key: TerrainKey {
                    fragment: None,
                    cull: None,
                },
                alpha,
            })
        };
        (mk(AlphaMode::Opaque), mk(AlphaMode::Mask(0.5)))
    };
    {
        let mut landscape = app.world_mut().resource_mut::<Landscape>();
        landscape.materials.insert(LayerId::Opaque, opaque.clone());
        landscape.materials.insert(LayerId::Cutout, cutout.clone());
    }
    app.world_mut().resource_mut::<Options>().graphics = water_options();
    app.world_mut()
        .resource_mut::<super::layers::TerrainOverrides>()
        .0
        .register(super::layers::FragmentOverride {
            option: WATER,
            enabled_value: DAWN.id,
            fragment: custom_shader.clone(),
        });

    app.update();
    for h in [&opaque, &cutout] {
        assert_eq!(
            app.world().resource::<Assets<TerrainMaterial>>().get(h).unwrap().key.fragment,
            Some(custom_shader.clone())
        );
    }

    app.world_mut().resource_mut::<Options>().graphics.cycle(WATER);
    app.update();
    for h in [&opaque, &cutout] {
        assert_eq!(
            app.world().resource::<Assets<TerrainMaterial>>().get(h).unwrap().key.fragment,
            None
        );
    }
}

#[test]
fn client_waits_for_first_light_before_meshing_received_chunks() {
    use std::time::{Duration, Instant};

    let mut terrain = Terrain::new(42, true);
    let available = IVec2::new(4, 0);
    let published = IVec2::new(sc_world::protocol::VIEW_RADIUS, 0);
    let stale = published + IVec2::X;
    for key in [available, published, stale] {
        terrain
            .chunks
            .insert(key, sc_world::terrain::Chunk::empty());
    }
    terrain.edit(IVec3::new(available.x * 16, 70, 0), 7);
    let mut app = stream_app(terrain);
    app.update();
    {
        let terrain = app.world().resource::<Terrain>();
        assert!(terrain.chunks[&available].light.is_none());
        assert!(terrain.chunks.contains_key(&published));
        assert!(!terrain.chunks.contains_key(&stale));
        assert!(!terrain.dirty.contains(&available));
        assert!(!terrain.meshing.contains(&available));
        assert!(
            !app.world()
                .resource::<Landscape>()
                .meshes
                .contains_key(&available)
        );
    }

    // Even an all-zero first light packet (moonless night) unlocks initial meshing.
    sc_client::client::apply_light(
        &mut app.world_mut().resource_mut::<Terrain>(),
        Some(1),
        sc_world::protocol::lighting::Packet {
            key: available.to_array(),
            revision: 1,
            terrain_revision: 1,
            data: sc_world::terrain_wire::encode_light(
                &sc_world::sections::LightSections::uniform(0),
            ),
        },
    )
    .unwrap();
    assert!(app.world().resource::<Terrain>().dirty.contains(&available));
    let deadline = Instant::now() + Duration::from_secs(5);
    while !app
        .world()
        .resource::<Landscape>()
        .meshes
        .contains_key(&available)
    {
        assert!(
            Instant::now() < deadline,
            "lit replica chunk did not finish meshing"
        );
        app.update();
        std::thread::sleep(Duration::from_millis(1));
    }
    assert!(!app.world().resource::<Terrain>().mesh_pending(available));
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
            Some(sc_world::sections::LightSections::uniform(15));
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

#[test]
fn all_placeable_creative_items_align_with_icon_geometry() {
    let catalog = sc_world::catalog::Catalog::load(std::path::Path::new("../../assets")).unwrap();
    let cell = IVec3::new(8, 70, 8);
    let mut mismatches = Vec::new();
    let mut checked = 0usize;

    for entry in &sc_world::creative::catalog().entries {
        let id = (entry.value & 1023) as u16;
        if !catalog.blocks.get(&id).is_some_and(|b| b.placeable) {
            continue;
        }
        // Thermometer(120) renders via thermometer_view; Seeds(173) become plants; Furniture(227) is dynamic.
        if matches!(id, 120 | 173 | 227) {
            continue;
        }
        let placed = [4usize, 0]
            .into_iter()
            .find_map(|face| {
                let value = sc_electric::logic_gates::placement(entry.value, face, [0., 0., -1.])
                    .or_else(|| {
                        sc_electric::electricity::rotatable(entry.value)
                        .then(|| {
                            sc_electric::logic_gates::mounted_placement(
                                entry.value,
                                face,
                                [0., 0., -1.],
                            )
                        })
                    })
                    .or_else(|| {
                        sc_electric::wire_through::placement(entry.value, [0., 0., -1.])
                    })
                    .or_else(|| sc_electric::electricity::placement(entry.value, 0, face))
                    .unwrap_or_else(|| {
                        sc_world::shapes::placement(entry.value, 0, face, 0.5, Vec3::NEG_Z).0
                    });
                (value & 1023 != 0).then_some(value)
            })
            .unwrap_or(entry.value);

        let mut world = empty();
        world.edit(cell, placed);
        if sc_world::block_updates::door(id) {
            world.edit(cell + IVec3::Y, placed);
        }
        let mesh = block_mesh(&world, cell);
        let Some(VertexAttributeValues::Float32x3(pos)) = mesh.attribute(Mesh::ATTRIBUTE_POSITION)
        else {
            mismatches.push(format!("{} ({}): missing positions", entry.name, entry.value));
            continue;
        };
        if pos.is_empty() {
            mismatches.push(format!("{} ({}): empty placed mesh", entry.name, entry.value));
            continue;
        }
        let mut pmin = Vec3::splat(f32::INFINITY);
        let mut pmax = Vec3::splat(f32::NEG_INFINITY);
        for p in pos {
            let v = Vec3::from_array(*p) - cell.as_vec3();
            pmin = pmin.min(v);
            pmax = pmax.max(v);
        }
        let placed_is_unit_cube = pos.len() == 24
            && (pmin - Vec3::ZERO).abs().max_element() < 0.01
            && (pmax - Vec3::ONE).abs().max_element() < 0.01;

        if let Some(model) = crate::draw_models::model(entry.value) {
            let geom = model.geometry(crate::draw_models::Mode::Ui);
            let mut imin = Vec3::splat(f32::INFINITY);
            let mut imax = Vec3::splat(f32::NEG_INFINITY);
            for v in &geom.vertices {
                let p = Vec3::from_array(v.position);
                imin = imin.min(p);
                imax = imax.max(p);
            }
            let icon_size = imax - imin;
            let icon_is_unit_cube = geom.vertices.len() == 24
                && (icon_size - Vec3::ONE).abs().max_element() < 0.05;
            if !icon_is_unit_cube && placed_is_unit_cube {
                mismatches.push(format!(
                    "{} (id={id}, val={}): icon has {} verts size=({:.2},{:.2},{:.2}) but placed mesh is a fallback 24-vert unit cube",
                    entry.name,
                    entry.value,
                    geom.vertices.len(),
                    icon_size.x,
                    icon_size.y,
                    icon_size.z,
                ));
            }
        }
        checked += 1;
    }

    assert!(checked > 200, "expected to check all placeable creative items, got {checked}");
    assert!(
        mismatches.is_empty(),
        "Placed block model mismatches ({}):\n{}",
        mismatches.len(),
        mismatches.join("\n")
    );
}

#[test]
fn christmas_tree_fences_kegs_and_carpet_use_original_placed_models() {
    let cell = IVec3::new(8, 70, 8);
    // Christmas tree (63): tall non-cube mesh (> 1m tall)
    {
        let mut world = empty();
        world.edit(cell, 63);
        let mesh = block_mesh(&world, cell);
        let VertexAttributeValues::Float32x3(pos) = mesh.attribute(Mesh::ATTRIBUTE_POSITION).unwrap() else { panic!() };
        let max_y = pos.iter().map(|p| p[1] - cell.y as f32).fold(0.0f32, f32::max);
        assert!(pos.len() > 24 && max_y > 1.5, "Christmas tree mesh too small: {} verts, max_y={max_y}", pos.len());
    }
    // Fences (94, 163, 164, 193, 202): post + connected variant differ
    for id in [94u32, 163, 164, 193, 202] {
        let mut world = empty();
        world.edit(cell, id);
        let post = block_mesh(&world, cell).count_vertices();
        let connected_val = sc_world::shapes::fence_connections(id, [true, false, true, false]);
        world.edit(cell, connected_val);
        let connected = block_mesh(&world, cell).count_vertices();
        assert!(connected > post, "Fence {id} connected ({connected}) should have more verts than post ({post})");
    }
    // Gunpowder & incendiary kegs (105..=107, 234..=236): non-cube meshes
    for id in [105u32, 106, 107, 234, 235, 236] {
        let mut world = empty();
        world.edit(cell, id);
        let verts = block_mesh(&world, cell).count_vertices();
        assert!(verts > 24, "Keg {id} should use barrel mesh, got {verts} verts");
    }
    // Carpet (208): thin 0.0625 height
    {
        let mut world = empty();
        world.edit(cell, 208);
        let mesh = block_mesh(&world, cell);
        let VertexAttributeValues::Float32x3(pos) = mesh.attribute(Mesh::ATTRIBUTE_POSITION).unwrap() else { panic!() };
        let max_y = pos.iter().map(|p| p[1] - cell.y as f32).fold(0.0f32, f32::max);
        assert!((max_y - 0.0625).abs() < 1e-4, "Carpet height should be 0.0625, got {max_y}");
        assert_eq!(sc_world::shapes::boxes(208), &[[0., 0., 0., 1., 0.0625, 1.]]);
    }
}

#[test]
fn placed_models_and_fallen_leaves_do_not_cull_ground_underneath() {
    let ground = IVec3::new(8, 70, 8);
    let above = ground + IVec3::Y;

    // Non-full placed models & fallen leaves must never occlude ground below or identical neighbors.
    for id in [
        63u32, 87, 94, 97, 98, 105, 106, 107, 132, 152, 163, 164, 166, 167, 189, 193, 194, 202,
        210, 211, 226, 229, 234, 235, 236, 258, 261,
    ] {
        let is_fluid = sc_world::fluids::max_level(id as u16).is_some();
        for face in 0..6 {
            assert!(!occludes(id, face, 8), "block {id} should not occlude face {face} of grass");
            if !is_fluid {
                assert!(
                    !occludes(id, face, id as u16),
                    "block {id} should not cull same-id neighbor face {face}"
                );
            }
        }
        let mut world = empty();
        world.edit(ground, 8);
        world.edit(above, id);
        let mesh = block_mesh(&world, ground);
        let VertexAttributeValues::Float32x3(normals) =
            mesh.attribute(Mesh::ATTRIBUTE_NORMAL).unwrap()
        else {
            panic!()
        };
        assert!(
            normals.iter().any(|n| n[1] > 0.5),
            "block {id} culled top face of ground block underneath"
        );
    }

    // Solid-bottom thin floor blocks still occlude face 5 (ground top), not sides/top.
    for id in [61u32, 168, 208] {
        assert!(occludes(id, 5, 8), "block {id} should occlude ground top");
        for face in 0..5 {
            assert!(!occludes(id, face, 8), "block {id} should not occlude face {face}");
            assert!(!occludes(id, face, id as u16), "block {id} should not cull side {face} of self");
        }
    }

    // Slabs, pistons, magma, and same-id transparent full cubes preserve upstream occlusion.
    assert!(occludes(52, 5, 8)); // bottom slab occludes ground top
    assert!(!occludes(52, 4, 8));
    assert!(occludes(52 | (1 << 14), 4, 8)); // top slab occludes ceiling bottom
    assert!(!occludes(52 | (1 << 14), 5, 8));
    assert!(occludes(237, 5, 8)); // retracted piston is a full cube
    assert!(!occludes(237 | (1 << 14), 5, 8)); // extended piston face 0 exposes bottom
    assert!(occludes(92, 4, 8)); // full magma occludes all faces
    assert!(!occludes(92 | (16 << 14), 4, 8)); // falling/flowing magma top is transparent
    assert!(occludes(92 | (16 << 14), 5, 8)); // magma bottom is opaque
    assert!(occludes(15, 0, 15)); // glass-glass culls interior
    assert!(!occludes(15, 0, 8)); // glass-grass does not cull
    assert!(occludes(12, 0, 12)); // leaves-leaves culls interior
    assert!(!occludes(12, 0, 8));
}

#[test]
fn uses_natural_tint_matches_all_direct_and_indirect_callers() {
    for id in 0..1024u16 {
        let mut differs = false;
        for data in [0u32, 8 << 14] {
            let mapped = tint_id(u32::from(id) | data, false);
            for top in [false, true] {
                for t in [0u8, 4, 8, 15] {
                    for h in [0u8, 6, 12, 15] {
                        if natural_tint_srgb(mapped, t, h, 64, top)
                            != sc_world::terrain::tint_srgb(mapped, t, h, 64, top)
                        {
                            differs = true;
                        }
                    }
                }
            }
        }
        let indirect_grass_shape = id == 87;
        assert_eq!(
            super::uses_natural_tint(id),
            differs || indirect_grass_shape,
            "natural tint predicate mismatch for block id {id}"
        );
    }
}

#[test]
fn route_changes_mark_only_affected_sections_and_defer_while_atlas_reloads() {
    let key = IVec2::ZERO;
    let full_key = IVec2::new(1, 0);
    let mut terrain = empty();
    terrain.edit(IVec3::new(4, 20, 4), 3); // granite in section 1
    terrain.edit(IVec3::new(4, 70, 4), 12); // oak leaves in section 4
    terrain.chunks.get_mut(&key).unwrap().light =
        Some(sc_world::sections::LightSections::uniform(15));
    terrain.ensure(full_key);
    terrain.edit(IVec3::new(20, 70, 4), 12);
    terrain.chunks.get_mut(&full_key).unwrap().light =
        Some(sc_world::sections::LightSections::uniform(15));
    let mut app = stream_app(terrain);
    app.world_mut()
        .resource_mut::<SurfaceLayers>()
        .register_natural_tint(WATER, DAWN.id);
    app.world_mut().resource_mut::<Options>().graphics = water_options();
    app.world_mut().insert_resource(crate::world_texture::WorldAtlas {
        image: default(),
        source: default(),
        source_pixels: vec![],
        has_leaf_sprigs: true,
        pending_reload: false,
        reload_queued: false,
        averages: default(),
    });
    // Drain initial full build so both chunks exist in scene.meshes.
    wait_for_meshes(&mut app, &[key, full_key]);

    // While the atlas is reloading, route updates must wait instead of queueing a double rebuild.
    app.world_mut()
        .resource_mut::<crate::world_texture::WorldAtlas>()
        .bypass_change_detection()
        .pending_reload = true;
    app.world_mut().resource_mut::<Options>().graphics.cycle(WATER);
    app.update();
    assert!(!app.world().resource::<Terrain>().mesh_pending(key));
    assert!(app.world().resource::<SurfaceLayers>().natural_tint());

    // Pre-mark full_key as a full rebuild; route diff must not downgrade it to partial.
    {
        let mut t = app.world_mut().resource_mut::<Terrain>();
        t.dirty.insert(full_key);
        t.partial.remove(&full_key);
    }

    // Once reload finishes, only section 4 (leaves) is queued for `key`; full_key stays full-dirty.
    app.world_mut()
        .resource_mut::<crate::world_texture::WorldAtlas>()
        .bypass_change_detection()
        .pending_reload = false;
    app.world_mut()
        .resource_mut::<crate::world_texture::WorldAtlas>()
        .bypass_change_detection()
        .has_leaf_sprigs = false;
    app.update();
    assert!(!app.world().resource::<SurfaceLayers>().natural_tint());
    assert_eq!(app.world().resource::<Landscape>().jobs.0[&key].0, vec![4]);
    assert!(app.world().resource::<Landscape>().jobs.0[&full_key].0.is_empty());

    // Canceling an in-flight partial job while another section is dirty must union both scopes,
    // and canceling a full in-flight job must never downgrade it.
    app.world_mut()
        .resource_mut::<Terrain>()
        .partial
        .entry(key)
        .or_default()
        .insert(1);
    app.world_mut().resource_mut::<Options>().graphics.cycle(WATER);
    app.update();
    assert!(app.world().resource::<Landscape>().jobs.0[&full_key].0.is_empty());
    let mut sections = app.world().resource::<Landscape>().jobs.0[&key].0.clone();
    sections.sort_unstable();
    assert_eq!(sections, vec![1, 4]);
}
