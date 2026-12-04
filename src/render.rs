use crate::{
    client::Client,
    terrain::{Terrain, key},
};
use bevy::{
    asset::RenderAssetUsages,
    mesh::{Indices, PrimitiveTopology},
    prelude::*,
    tasks::{AsyncComputeTaskPool, Task, futures::check_ready},
};
use std::{collections::HashMap, sync::Arc};
#[cfg(test)]
#[path = "pumpkin_terrain_acceptance.rs"]
mod pumpkin_terrain_acceptance;
#[cfg(test)]
#[path = "terrain_feedback_tests.rs"]
mod terrain_feedback_tests;

#[derive(Resource)]
pub struct Landscape {
    pub(crate) lamp_sources: HashMap<IVec2, Vec<(IVec3, u8, u8)>>,
    material: Handle<crate::air_fog_view::FogMaterial>,
    fire_material: Handle<crate::air_fog_view::FogMaterial>,
    fire_meshes: HashMap<IVec2, Entity>,
    pub meshes: HashMap<IVec2, Entity>,
    jobs: MeshJobs,
}
impl Landscape {
    pub fn material_id(&self) -> bevy::asset::UntypedAssetId {
        self.material.id().untyped()
    }
    pub fn reset(&mut self, commands: &mut Commands) {
        self.lamp_sources.clear();
        self.jobs.0.clear();
        for (_, entity) in self.meshes.drain().chain(self.fire_meshes.drain()) {
            commands.entity(entity).despawn();
        }
    }
}
pub fn setup(
    mut commands: Commands,
    assets: Res<AssetServer>,
    atlas: Res<crate::world_texture::WorldAtlas>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut fog_materials: ResMut<Assets<crate::air_fog_view::FogMaterial>>,
    mut images: ResMut<Assets<Image>>,
    mut meshes: ResMut<Assets<Mesh>>,
) {
    let fire_texture = crate::fire_atlas::setup(
        &mut commands,
        &assets,
        &mut images,
        &mut meshes,
        &mut materials,
    );
    let material = fog_materials.add(crate::air_fog_view::material(StandardMaterial {
        base_color_texture: Some(atlas.image.clone()),
        perceptual_roughness: 1.,
        reflectance: 0.,
        // The server's propagated block light supplies terrain illumination.
        // Global PBR sunlight otherwise lights sealed caves through their roofs.
        unlit: true,
        cull_mode: None,
        alpha_mode: AlphaMode::Mask(0.35),
        ..default()
    }));
    commands.insert_resource(Landscape {
        lamp_sources: default(),
        material,
        fire_material: fog_materials.add(crate::air_fog_view::material(StandardMaterial {
            base_color_texture: Some(fire_texture),
            unlit: true,
            cull_mode: None,
            alpha_mode: AlphaMode::Mask(0.35),
            ..default()
        })),
        fire_meshes: default(),
        meshes: default(),
        jobs: default(),
    });
}
pub fn tile(id: u16, face: usize) -> u32 {
    match id {
        1 => 17,
        2 => 2,
        3 => 1,
        4 => 176,
        5 => 16,
        7 => 18,
        8 => match face {
            4 => 0,
            5 => 2,
            _ => 3,
        },
        9 => {
            if face >= 4 {
                21
            } else {
                20
            }
        }
        12 => 52,
        18 => 189,
        21 => 4,
        73 => 70,
        _ => 0,
    }
}
#[cfg(test)]
#[test]
fn placed_workbench_uses_original_mesh_instead_of_a_single_texture_cube() {
    let mut world = Terrain::new(42, true);
    let cell = IVec3::new(8, 90, 8);
    for k in [IVec2::ZERO, IVec2::X, IVec2::NEG_X, IVec2::Y, IVec2::NEG_Y] {
        world.ensure(k);
    }
    world.edit(cell, 27);
    let (mesh, _) = chunk_mesh(&world, IVec2::ZERO);
    let Some(bevy::mesh::VertexAttributeValues::Float32x3(positions)) =
        mesh.attribute(Mesh::ATTRIBUTE_POSITION)
    else {
        panic!("positions")
    };
    let n = positions
        .iter()
        .filter(|p| p[1] >= 90. && p[1] <= 91.)
        .count();
    assert_eq!(
        n, 104,
        "Source table mesh has 104 vertices; the old cube had 24"
    );
    let shape = crate::shapes::variant(27).unwrap();
    assert_eq!(shape.indices.len(), 156);
    assert_eq!(shape.boxes, vec![[0., 0., 0., 1., 1., 1.]]);
    assert!(shape.transparent_faces.iter().all(|v| *v));
    assert_eq!(shape.colors.len(), 104);
    assert!(crate::shapes::paint(27 | 0x3ffff000).is_none());
}
const NORMALS: [IVec3; 6] = [
    IVec3::Z,
    IVec3::X,
    IVec3::NEG_Z,
    IVec3::NEG_X,
    IVec3::Y,
    IVec3::NEG_Y,
];
pub(crate) fn occludes(value: u32, face: usize, current: u16) -> bool {
    if let Some(shape) = crate::shapes::variant(value) {
        return !shape.transparent_faces[face];
    }
    let next = (value & 1023) as u16;
    if crate::fluids::max_level(next).is_some() {
        if crate::fluids::same_family(next, current) {
            return true;
        }
        return next == 92 && ((value >> 14) & 16 == 0 || face == 5);
    }
    if next == 61 {
        return face == 5;
    }
    next == current
        || (next != 0
            && next != 18
            && !matches!(
                next,
                12 | 13
                    | 14
                    | 15
                    | 19
                    | 20
                    | 24
                    | 25
                    | 28
                    | 31
                    | 99
                    | 104
                    | 120
                    | 174
                    | 197
                    | 204
                    | 225
                    | 256
                    | 263
            ))
}
const OPPOSITE: [usize; 6] = [2, 3, 0, 1, 5, 4];
pub(crate) fn light_intensity(level: u8) -> f32 {
    crate::lighting::intensity(level)
}
pub(crate) fn lit_color(color: [f32; 4], intensity: f32) -> [f32; 4] {
    if intensity >= 1. {
        return color;
    }
    let c = Color::linear_rgba(color[0], color[1], color[2], color[3]).to_srgba();
    let scale = |v: f32| (v * intensity * 255.).floor() / 255.;
    Color::srgba(scale(c.red), scale(c.green), scale(c.blue), c.alpha)
        .to_linear()
        .to_f32_array()
}
pub(crate) fn standalone_shape(value: u32) -> Option<Mesh> {
    let shape = crate::shapes::block((value & 1023) as u16)?
        .variants
        .first()?;
    let paint = crate::shapes::paint(value);
    let positions: Vec<_> = shape
        .vertices
        .iter()
        .map(|v| [v[0] - 0.5, v[1] - 0.5, v[2] - 0.5])
        .collect();
    let normals: Vec<_> = shape
        .vertices
        .iter()
        .map(|v| NORMALS[v[5] as usize].as_vec3().to_array())
        .collect();
    let uvs: Vec<_> = shape
        .vertices
        .iter()
        .enumerate()
        .map(|(i, v)| {
            if paint.is_some() {
                shape.painted_uv[i]
            } else {
                [v[3], v[4]]
            }
        })
        .collect();
    let mut indices = Vec::new();
    for tri in shape.indices.chunks_exact(3) {
        let a = Vec3::from_array(positions[tri[0] as usize]);
        let b = Vec3::from_array(positions[tri[1] as usize]);
        let c = Vec3::from_array(positions[tri[2] as usize]);
        let reverse = (b - a)
            .cross(c - a)
            .dot(Vec3::from_array(normals[tri[0] as usize]))
            < 0.;
        indices.extend(if reverse {
            [tri[0], tri[2], tri[1]]
        } else {
            [tri[0], tri[1], tri[2]]
        });
    }
    Some(
        Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::RENDER_WORLD,
        )
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uvs)
        .with_inserted_attribute(
            Mesh::ATTRIBUTE_COLOR,
            (0..shape.vertices.len())
                .map(|i| {
                    paint.unwrap_or_else(|| {
                        shape.colors.get(i).map_or([1.; 4], |c| {
                            Color::srgba_u8(c[0], c[1], c[2], c[3])
                                .to_linear()
                                .to_f32_array()
                        })
                    })
                })
                .collect::<Vec<_>>(),
        )
        .with_inserted_indices(Indices::U32(indices)),
    )
}
pub(crate) const CORNERS: [[[i32; 3]; 4]; 6] = [
    [[0, 0, 1], [1, 0, 1], [1, 1, 1], [0, 1, 1]],
    [[1, 0, 1], [1, 0, 0], [1, 1, 0], [1, 1, 1]],
    [[1, 0, 0], [0, 0, 0], [0, 1, 0], [1, 1, 0]],
    [[0, 0, 0], [0, 0, 1], [0, 1, 1], [0, 1, 0]],
    [[0, 1, 1], [1, 1, 1], [1, 1, 0], [0, 1, 0]],
    [[0, 0, 0], [1, 0, 0], [1, 0, 1], [0, 0, 1]],
];
pub(crate) fn chunk_mesh(world: &Terrain, k: IVec2) -> (Mesh, Vec<(IVec3, u8, u8)>) {
    let mut lamps = Vec::new();
    let mut pos = Vec::new();
    let mut normals = Vec::new();
    let mut uv = Vec::new();
    let mut tiles = Vec::new();
    let mut colors = Vec::new();
    let mut indices = Vec::new();
    for z in 0..16 {
        for x in 0..16 {
            let col = world.column(k, x, z);
            // Borrow the neighboring columns once per shaft; the mesher has a one-chunk halo.
            let neighbors: [&[u16]; 4] = std::array::from_fn(|i| {
                let d = NORMALS[i];
                let p = IVec3::new(k.x * 16 + x + d.x, 0, k.y * 16 + z + d.z);
                world.column(key(p), p.x & 15, p.z & 15)
            });
            for (y, &id) in col.iter().enumerate() {
                if matches!(id, 0 | 104 | 120) {
                    continue;
                }
                let data = world.chunks[&k].data(x, y as i32, z);
                let value = u32::from(id) | (data << 14);
                if crate::wire_geometry::supported(value) {
                    let wire = crate::wire_geometry::generate(
                        world,
                        IVec3::new(k.x * 16 + x, y as i32, k.y * 16 + z),
                        value,
                    );
                    let offset = pos.len() as u32;
                    for v in wire.vertices {
                        pos.push(
                            (v.position - Vec3::new((k.x * 16) as f32, 0., (k.y * 16) as f32))
                                .to_array(),
                        );
                        normals.push(v.normal);
                        uv.push(v.uv);
                        colors.push(v.color);
                    }
                    indices.extend(wire.indices.into_iter().map(|i| i + offset));
                    if id == 133 {
                        continue;
                    }
                }
                if id == 139 && crate::electricity::intensity(value) > 0 && data & 7 < 6 {
                    lamps.push((
                        IVec3::new(k.x * 16 + x, y as i32, k.y * 16 + z),
                        crate::electricity::intensity(value),
                        (data & 7) as u8,
                    ));
                }
                if id == 86
                    && let Some(model) = crate::draw_models::model(86)
                {
                    // Reuse the item's original model and atlas UVs on the mounted face.
                    let geometry = model.geometry(crate::draw_models::Mode::Third);
                    let face = crate::shapes::spike_face(value);
                    let rotation = Quat::from_rotation_arc(Vec3::Y, NORMALS[face].as_vec3());
                    let cell = IVec3::new(k.x * 16 + x, y as i32, k.y * 16 + z);
                    let light = light_intensity(world.light_at(cell + NORMALS[face]));
                    let origin = Vec3::new(x as f32 + 0.5, y as f32 + 0.5, z as f32 + 0.5);
                    let retracted = data & 1 != 0;
                    let offset = pos.len() as u32;
                    for v in &geometry.vertices {
                        let mut local = Vec3::from_array(v.position);
                        if retracted {
                            local.y = local.y.min(0.10047865);
                        }
                        pos.push((origin + rotation * (local - 0.5 * Vec3::Y)).to_array());
                        normals.push(NORMALS[face].as_vec3().to_array());
                        uv.push(v.uv);
                        let [r, g, b, a] = v.color;
                        let color = Color::srgba_u8(r, g, b, a).to_linear().to_f32_array();
                        colors.push(lit_color(color, light));
                    }
                    for tri in geometry.indices.chunks_exact(3) {
                        indices.extend([offset + tri[0], offset + tri[2], offset + tri[1]]);
                    }
                    continue;
                }
                let fluid_surface = crate::fluids::level_height(value).and_then(|height| {
                    let p = IVec3::new(k.x * 16 + x, y as i32, k.y * 16 + z);
                    let mut surface = crate::fluids::surface_shape(std::array::from_fn(|i| {
                        world.value(p + IVec3::new((i % 3) as i32 - 1, 0, (i / 3) as i32 - 1))
                    }))?;
                    // The authority can publish an isolated source before its
                    // first periodic spread. Don't render that transient source
                    // as a zero-height sheet. Flow levels and physics stay intact.
                    if id == 92
                        && data & 15 == 0
                        && surface.heights == [0.; 4]
                        && !crate::fluids::same_family(id, world.get(p - IVec3::Y))
                        && (-1..=1).all(|dx| {
                            (-1..=1).all(|dz| {
                                (dx == 0 && dz == 0)
                                    || !crate::fluids::same_family(
                                        id,
                                        world.get(p + IVec3::new(dx, 0, dz)),
                                    )
                            })
                        })
                    {
                        surface.heights = [height; 4];
                    }
                    Some(surface)
                });
                if let Some(shape) = crate::shapes::variant(value) {
                    let offset = pos.len() as u32;
                    let paint = crate::shapes::paint(value);
                    let origin = Vec3::new(x as f32, y as f32, z as f32);
                    let cell = IVec3::new(k.x * 16 + x, y as i32, k.y * 16 + z);
                    let own_level = world.light_at(cell);
                    for (i, v) in shape.vertices.iter().enumerate() {
                        // Unlit furnaces are opaque cells; their original shaded
                        // mesh samples the exposed face rather than the solid
                        // cell's zero light. Transparent mesh cells use own light.
                        let level = own_level.max(if id == 64 {
                            world.light_at(cell + NORMALS[v[5] as usize])
                        } else {
                            0
                        });
                        let light = light_intensity(level);
                        pos.push((origin + Vec3::new(v[0], v[1], v[2])).to_array());
                        normals.push(NORMALS[v[5] as usize].as_vec3().to_array());
                        uv.push(if paint.is_some() {
                            shape.painted_uv[i]
                        } else {
                            [v[3], v[4]]
                        });
                        let appearance = crate::electric_shapes::appearance(value, i);
                        let color = appearance.map(|a| a.0).or(paint).unwrap_or_else(|| {
                            shape.colors.get(i).map_or([1.; 4], |c| {
                                Color::srgba_u8(c[0], c[1], c[2], c[3])
                                    .to_linear()
                                    .to_f32_array()
                            })
                        });
                        colors.push(lit_color(
                            color,
                            if appearance.map_or(shape.emissive.get(i) == Some(&true), |a| a.1) {
                                1.
                            } else {
                                light
                            },
                        ));
                    }
                    for tri in shape.indices.chunks_exact(3) {
                        let a = shape.vertices[tri[0] as usize];
                        let b = shape.vertices[tri[1] as usize];
                        let c = shape.vertices[tri[2] as usize];
                        let face = a[5] as usize;
                        let axis = [2, 0, 2, 0, 1, 1][face];
                        let plane = if matches!(face, 0 | 1 | 4) { 1. } else { 0. };
                        let boundary = [a, b, c].iter().all(|v| (v[axis] - plane).abs() < 0.00001);
                        let p = IVec3::new(k.x * 16 + x, y as i32, k.y * 16 + z);
                        if boundary && occludes(world.value(p + NORMALS[face]), OPPOSITE[face], id)
                        {
                            continue;
                        }
                        let pa = Vec3::new(a[0], a[1], a[2]);
                        let pb = Vec3::new(b[0], b[1], b[2]);
                        let pc = Vec3::new(c[0], c[1], c[2]);
                        let reverse = (pb - pa).cross(pc - pa).dot(NORMALS[face].as_vec3()) < 0.;
                        indices.extend(if reverse {
                            [offset + tri[0], offset + tri[2], offset + tri[1]]
                        } else {
                            [offset + tri[0], offset + tri[1], offset + tri[2]]
                        });
                    }
                    if !matches!(id, 131 | 244)
                        || (data & 7 == 0)
                        || (data & 8 != 0 && data & 7 != 7)
                    {
                        continue;
                    }
                }
                let pumpkin = matches!(id, 131 | 244);
                if id == 197 {
                    let face = (data & 3) as usize;
                    let cell = IVec3::new(k.x * 16 + x, y as i32, k.y * 16 + z);
                    let tint = world.tint_at(cell, 197, true);
                    let color = lit_color(
                        tint,
                        light_intensity(world.display_light_at(cell))
                            * [0.84, 0.62, 0.84, 0.62, 1., 0.5][OPPOSITE[face]],
                    );
                    let base = pos.len() as u32;
                    for (i, corner) in CORNERS[face].iter().enumerate() {
                        // Original ivy shares the support plane. A sub-mm visual
                        // offset replaces the source's separate alpha-test pass.
                        let p = Vec3::new(x as f32, y as f32, z as f32)
                            + IVec3::from_array(*corner).as_vec3()
                            - NORMALS[face].as_vec3() / 1024.;
                        pos.push(p.to_array());
                        normals.push((-NORMALS[face]).as_vec3().to_array());
                        uv.push(crate::fluids::atlas_uv(
                            world.tiles[197] as u32,
                            if matches!(i, 0 | 3) { 0.01 } else { 0.99 },
                            if i < 2 { 0.99 } else { 0.01 },
                            false,
                        ));
                        colors.push(color);
                    }
                    indices.extend([0, 1, 2, 2, 1, 0, 2, 3, 0, 0, 3, 2].map(|i| base + i));
                    continue;
                }
                let cell = IVec3::new(k.x * 16 + x, y as i32, k.y * 16 + z);
                let cotton = (id == 204)
                    .then(|| {
                        crate::block_properties::world_debris(world, value, cell.as_vec3(), 1.)
                    })
                    .flatten();
                let leaf_tint = crate::leaves::supported(value).then(|| {
                    crate::leaves::world_color(
                        world,
                        IVec3::new(k.x * 16 + x, y as i32, k.y * 16 + z),
                        value,
                    )
                });
                let plant = pumpkin || matches!(id, 19 | 20 | 24 | 25 | 28 | 99 | 174 | 204);
                let water_plant = matches!(id, 232 | 233);
                for part in 0..if water_plant {
                    8
                } else if plant {
                    2
                } else {
                    6
                } {
                    let face = if water_plant && part >= 6 {
                        part - 6
                    } else {
                        part
                    };
                    let plant = plant || (water_plant && part >= 6);
                    let fluid_surface = if plant { None } else { fluid_surface.as_ref() };
                    let next = match face {
                        4 => *col.get(y + 1).unwrap_or(&0),
                        5 => {
                            if y == 0 {
                                1
                            } else {
                                col[y - 1]
                            }
                        }
                        i => neighbors[i][y],
                    };
                    let neighbor_value = if crate::shapes::block(next).is_some()
                        || crate::fluids::max_level(next).is_some()
                        || crate::leaves::supported(u32::from(next))
                    {
                        world
                            .value(IVec3::new(k.x * 16 + x, y as i32, k.y * 16 + z) + NORMALS[face])
                    } else {
                        u32::from(next)
                    };
                    let lowered_top = face == 4
                        && fluid_surface
                            .as_ref()
                            .is_some_and(|s| s.heights.iter().any(|h| *h < 1.));
                    let winter_leaf_boundary = crate::leaves::deciduous(value)
                        && next == id
                        && (((value >> 17) & 3) == 2) != (((neighbor_value >> 17) & 3) == 2);
                    if !plant
                        && !lowered_top
                        && !winter_leaf_boundary
                        && occludes(neighbor_value, OPPOSITE[face], id)
                    {
                        continue;
                    }
                    let offset = pos.len() as u32;
                    let slot = match id {
                        131 | 244 => {
                            if data & 7 == 7 {
                                11
                            } else {
                                28
                            }
                        }
                        8 if data != 0 && face < 4 => 68,
                        9 | 10 | 11 | 255 | 262 => {
                            let cut = match data & 3 {
                                0 => face >= 4,
                                1 => face == 0 || face == 2,
                                _ => face == 1 || face == 3,
                            };
                            if cut {
                                21
                            } else {
                                match id {
                                    9 => 20,
                                    10 => 117,
                                    11 | 255 => 116,
                                    262 => 109,
                                    _ => unreachable!(),
                                }
                            }
                        }
                        19 => 85,
                        174 => rye_tile(value),
                        204 => cotton.as_ref().map_or(30, |spec| spec.slot as u32),
                        232 if plant => 104,
                        233 if plant => 105,
                        8 => tile(id, face),
                        _ if crate::leaves::supported(value) => crate::leaves::tile(value),
                        45 => crate::chest::face_texture(value, face),
                        _ if crate::wire_through::supported(value) => {
                            crate::wire_through::tile(value, face)
                        }
                        _ => {
                            let base = world.tiles[id as usize] as i32;
                            if let Some(s) = &fluid_surface {
                                (base
                                    + if face == 4 {
                                        s.texture_offset
                                    } else if face < 4 {
                                        16
                                    } else {
                                        0
                                    }) as u32
                            } else {
                                base as u32
                            }
                        }
                    };
                    let tint_id = if fluid_surface.is_some() && crate::fluids::is_water(id) {
                        18
                    } else if id == 174 && data & 8 != 0 {
                        19
                    } else {
                        id
                    };
                    let mut tint = leaf_tint.unwrap_or_else(|| {
                        world.tint_at(
                            IVec3::new(k.x * 16 + x, y as i32, k.y * 16 + z),
                            tint_id,
                            face == 4,
                        )
                    });
                    if pumpkin {
                        tint = if data & 7 == 7 {
                            Color::srgb_u8(160, 160, 160).to_linear().to_f32_array()
                        } else {
                            [1.; 4]
                        };
                    }
                    if let Some(spec) = &cotton {
                        let [r, g, b, a] = spec.color;
                        tint = Color::srgba_u8(r, g, b, a).to_linear().to_f32_array();
                    }
                    let face_factor = if plant {
                        1.
                    } else {
                        [0.84, 0.62, 0.84, 0.62, 1., 0.5][face]
                    };
                    // An MSAA fragment can shade just outside its triangle.
                    // Retain the face's atlas tile so it cannot sample a neighbor.
                    tiles.resize(offset as usize, [-1.; 2]);
                    let tile_center = if fluid_surface.is_some() {
                        [-1.; 2]
                    } else {
                        crate::fluids::atlas_uv(slot, 0.5, 0.5, false)
                    };
                    tiles.extend([tile_center; 4]);
                    for (i, vertex) in CORNERS[face].iter().enumerate() {
                        let [dx, dy, dz] = if plant {
                            let u = if i == 1 || i == 2 { 1 } else { 0 };
                            [
                                u,
                                if i >= 2 { 1 } else { 0 },
                                if face == 0 { u } else { 1 - u },
                            ]
                        } else {
                            *vertex
                        };
                        let height =
                            fluid_surface
                                .as_ref()
                                .map_or(if id == 61 { 0.125 } else { 1. }, |s| {
                                    s.heights[match (dx, dz) {
                                        (0, 0) => 0,
                                        (1, 0) => 1,
                                        (1, 1) => 2,
                                        _ => 3,
                                    }]
                                });
                        pos.push([
                            (x + dx) as f32,
                            y as f32 + dy as f32 * height,
                            (z + dz) as f32,
                        ]);
                        normals.push(NORMALS[face].as_vec3().to_array());
                        let padding = 0.001;
                        let mut u = if i == 0 || i == 3 {
                            padding
                        } else {
                            1. - padding
                        };
                        if pumpkin
                            && (if face == 0 {
                                k.x * 16 + x
                            } else {
                                k.y * 16 + z
                            }) & 1
                                != 0
                        {
                            u = 1. - u;
                        }
                        let mut v = if i < 2 { 1. - padding } else { padding };
                        if fluid_surface.is_some() && face < 4 && dy == 1 {
                            v += 1. - height;
                        }
                        uv.push(crate::fluids::atlas_uv(
                            slot,
                            u,
                            v,
                            fluid_surface.is_some() || pumpkin,
                        ));
                        let level = if plant {
                            world.light_at(cell)
                        } else {
                            crate::vertex_light::level(
                                world,
                                cell + IVec3::from_array(*vertex),
                                face,
                            )
                        }
                        .max(crate::lighting::emitted(value));
                        colors.push(lit_color(tint, light_intensity(level) * face_factor));
                    }
                    if !plant && matches!(face, 1 | 2 | 4) {
                        // Source face ordering uses the other diagonal on +X,
                        // -Z and +Y. This affects corner-light interpolation as
                        // well as the geometry of a non-planar fluid top.
                        indices.extend(crate::fluids::TOP_TRIANGLES.map(|i| offset + i));
                    } else {
                        indices.extend([
                            offset,
                            offset + 1,
                            offset + 2,
                            offset,
                            offset + 2,
                            offset + 3,
                        ]);
                    }
                }
            }
        }
    }
    tiles.resize(uv.len(), [-1.; 2]);
    (
        Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::RENDER_WORLD,
        )
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, pos)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uv)
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_1, tiles)
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, colors)
        .with_inserted_indices(Indices::U32(indices)),
        lamps,
    )
}
pub(crate) fn rye_tile(value: u32) -> u32 {
    let d = value >> 14;
    if d & 8 != 0 {
        if d & 7 > 2 { 87 } else { 86 }
    } else {
        88 + (d & 7)
    }
}
fn fire_mesh(world: &Terrain, k: IVec2) -> Option<Mesh> {
    let points = world.chunks[&k].positions_of(104);
    if points.is_empty() {
        return None;
    }
    let origin = IVec3::new(k.x * 16, 0, k.y * 16);
    let mut pos = Vec::new();
    let mut normals = Vec::new();
    let mut uv = Vec::new();
    let mut indices = Vec::new();
    for p in points {
        let p = p + origin;
        for face in
            crate::fire_geometry::geometry(p, world.value(p), u32::from(world.tiles[104]), |q| {
                world.value(q)
            })
        {
            let offset = pos.len() as u32;
            for v in face.vertices {
                pos.push([v[0] - origin.x as f32, v[1], v[2] - origin.z as f32]);
                normals.push(NORMALS[face.face].as_vec3().to_array());
                let base = u32::from(world.tiles[104]);
                uv.push([
                    v[3] / 32767. * 16. - (base % 16) as f32,
                    (v[4] / 32767. * 16. - (base / 16) as f32) / 3.,
                ]);
            }
            indices.extend(face.indices.into_iter().map(|i| i + offset));
        }
    }
    Some(
        Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::RENDER_WORLD,
        )
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, pos)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uv)
        .with_inserted_indices(Indices::U32(indices)),
    )
}
const MESH_RADIUS: i32 = 4;
const MAX_MESH_JOBS: usize = 3;

struct ChunkMesh {
    terrain: Mesh,
    lamps: Vec<(IVec3, u8, u8)>,
    fire: Option<Mesh>,
}

#[derive(Default)]
struct MeshJobs(HashMap<IVec2, Task<ChunkMesh>>);
impl MeshJobs {
    fn collect(&mut self, world: &mut Terrain, center: IVec2) -> Vec<(IVec2, ChunkMesh)> {
        let mut ready = Vec::new();
        self.0.retain(|&k, task| {
            if (k - center).abs().max_element() > MESH_RADIUS || !world.chunks.contains_key(&k) {
                world.meshing.remove(&k);
                return false;
            }
            let Some(mesh) = check_ready(task) else {
                return true;
            };
            // A newer packet can mark the chunk dirty again while this snapshot is meshed.
            world.meshing.remove(&k);
            ready.push((k, mesh));
            false
        });
        ready
    }

    fn queue(&mut self, world: &mut Terrain, center: IVec2, meshes: &HashMap<IVec2, Entity>) {
        let available = MAX_MESH_JOBS - self.0.len();
        if available == 0 {
            return;
        }
        let mut needed = Vec::new();
        for z in -MESH_RADIUS..=MESH_RADIUS {
            for x in -MESH_RADIUS..=MESH_RADIUS {
                let k = center + IVec2::new(x, z);
                if world.chunks.contains_key(&k)
                    && !self.0.contains_key(&k)
                    && (!meshes.contains_key(&k) || world.dirty.contains(&k))
                {
                    needed.push(k);
                }
            }
        }
        needed.sort_unstable_by_key(|k| ((*k - center).length_squared(), k.y, k.x));
        needed.truncate(available);
        if needed.is_empty() {
            return;
        }
        let snapshot = Arc::new(world.mesh_snapshot(needed.iter().copied()));
        for k in needed {
            world.dirty.remove(&k);
            world.meshing.insert(k);
            let snapshot = snapshot.clone();
            self.0.insert(
                k,
                AsyncComputeTaskPool::get().spawn(async move {
                    let (terrain, lamps) = chunk_mesh(&snapshot, k);
                    let fire = fire_mesh(&snapshot, k);
                    ChunkMesh {
                        terrain,
                        lamps,
                        fire,
                    }
                }),
            );
        }
    }
}

pub fn stream(
    mut commands: Commands,
    client: Res<Client>,
    mut world: ResMut<Terrain>,
    mut scene: ResMut<Landscape>,
    mut meshes: ResMut<Assets<Mesh>>,
) {
    let Some(center) = client.terrain_center() else {
        return;
    };
    scene.meshes.retain(|k, e| {
        if (*k - center).abs().max_element() <= MESH_RADIUS {
            true
        } else {
            commands.entity(*e).despawn();
            false
        }
    });
    scene.fire_meshes.retain(|k, e| {
        if (*k - center).abs().max_element() <= MESH_RADIUS {
            true
        } else {
            commands.entity(*e).despawn();
            false
        }
    });
    // The authority keeps sent chunks within this same window. Camera prediction
    // and the death camera can look across its boundary independently.
    let in_range = |k: &IVec2| (*k - center).abs().max_element() <= crate::protocol::VIEW_RADIUS;
    world.chunks.retain(|k, _| in_range(k));
    world.lights.retain(|k, _| in_range(k));
    world.dirty.retain(in_range);
    scene
        .lamp_sources
        .retain(|k, _| (*k - center).abs().max_element() <= MESH_RADIUS);
    for (
        k,
        ChunkMesh {
            terrain,
            lamps,
            fire,
        },
    ) in scene.jobs.collect(&mut world, center)
    {
        scene.lamp_sources.insert(k, lamps);
        let mesh = Mesh3d(meshes.add(terrain));
        if let Some(mesh) = fire {
            let mesh = Mesh3d(meshes.add(mesh));
            if let Some(&entity) = scene.fire_meshes.get(&k) {
                commands.entity(entity).insert(mesh);
            } else {
                let entity = commands
                    .spawn((
                        mesh,
                        MeshMaterial3d(scene.fire_material.clone()),
                        Transform::from_xyz((k.x * 16) as f32, 0., (k.y * 16) as f32),
                    ))
                    .id();
                scene.fire_meshes.insert(k, entity);
            }
        } else if let Some(entity) = scene.fire_meshes.remove(&k) {
            commands.entity(entity).despawn();
        }
        if let Some(&entity) = scene.meshes.get(&k) {
            commands.entity(entity).insert(mesh);
        } else {
            let entity = commands
                .spawn((
                    mesh,
                    MeshMaterial3d(scene.material.clone()),
                    Transform::from_xyz((k.x * 16) as f32, 0., (k.y * 16) as f32),
                ))
                .id();
            scene.meshes.insert(k, entity);
        }
    }
    let Landscape { jobs, meshes, .. } = &mut *scene;
    jobs.queue(&mut world, center, meshes);
}
