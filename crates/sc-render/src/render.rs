use sc_client::client::Client;
use sc_world::terrain::{Terrain, key};
use bevy::{
    asset::RenderAssetUsages,
    camera::{
        primitives::{Aabb, MeshAabb},
        visibility::NoAutoAabb,
    },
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
#[cfg(all(target_arch = "wasm32", feature = "web-preview"))]
pub mod web_mesh;

#[derive(Clone, Copy, PartialEq, Eq)]
struct StreamState {
    center: IVec2,
    radius: i32,
    stream_radius: i32,
    terrain_revision: u64,
    chunks: usize,
}

#[derive(Resource)]
pub struct Landscape {
    pub lamp_sources: HashMap<IVec2, Vec<(IVec3, u8, u8)>>,
    pub has_lamps: bool,
    material: Handle<crate::air_fog_view::FogMaterial>,
    cutout_material: Handle<crate::air_fog_view::FogMaterial>,
    fire_material: Handle<crate::air_fog_view::FogMaterial>,
    cutout_meshes: HashMap<IVec2, Entity>,
    fire_meshes: HashMap<IVec2, Entity>,
    pub meshes: HashMap<IVec2, Entity>,
    jobs: MeshJobs,
    last_stream: Option<StreamState>,
}
impl Landscape {
    pub fn has_fire(&self) -> bool {
        !self.fire_meshes.is_empty()
    }
    pub fn material_id(&self) -> bevy::asset::UntypedAssetId {
        self.material.id().untyped()
    }
    pub fn cutout_material_id(&self) -> bevy::asset::UntypedAssetId {
        self.cutout_material.id().untyped()
    }
    pub fn cutout_entity(&self, key: IVec2) -> Option<Entity> {
        self.cutout_meshes.get(&key).copied()
    }
    pub fn reset(&mut self, commands: &mut Commands) {
        self.lamp_sources.clear();
        self.has_lamps = false;
        self.jobs.0.clear();
        self.last_stream = None;
        for (_, entity) in self
            .meshes
            .drain()
            .chain(self.cutout_meshes.drain())
            .chain(self.fire_meshes.drain())
        {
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
    let material = fog_materials.add(crate::air_fog_view::terrain_material(StandardMaterial {
        base_color_texture: Some(atlas.image.clone()),
        perceptual_roughness: 1.,
        reflectance: 0.,
        // The server's propagated block light supplies terrain illumination.
        // Global PBR sunlight otherwise lights sealed caves through their roofs.
        unlit: true,
        alpha_mode: AlphaMode::Opaque,
        ..default()
    }));
    let cutout_material =
        fog_materials.add(crate::air_fog_view::terrain_material(StandardMaterial {
            base_color_texture: Some(atlas.image.clone()),
            perceptual_roughness: 1.,
            reflectance: 0.,
            unlit: true,
            alpha_mode: AlphaMode::Mask(0.35),
            ..default()
        }));
    let fire_material = fog_materials.add(crate::air_fog_view::material(StandardMaterial {
        base_color_texture: Some(fire_texture),
        unlit: true,
        cull_mode: None,
        alpha_mode: AlphaMode::Mask(0.35),
        ..default()
    }));
    commands.insert_resource(Landscape {
        lamp_sources: default(),
        has_lamps: false,
        material,
        cutout_material,
        fire_material,
        cutout_meshes: default(),
        fire_meshes: default(),
        meshes: default(),
        jobs: default(),
        last_stream: None,
    });
}
pub fn wood_bark_tile(id: u16) -> Option<u32> {
    match id {
        9 => Some(20),
        10 => Some(117),
        11 | 255 => Some(116),
        262 => Some(109),
        _ => None,
    }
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
    let shape = sc_world::shapes::variant(27).unwrap();
    assert_eq!(shape.indices.len(), 156);
    assert_eq!(shape.boxes, vec![[0., 0., 0., 1., 1., 1.]]);
    assert!(shape.transparent_faces.iter().all(|v| *v));
    assert_eq!(shape.colors.len(), 104);
    assert!(sc_world::shapes::paint(27 | 0x3ffff000).is_none());
}

#[cfg(test)]
#[test]
fn mounted_spikes_only_hide_the_support_face() {
    let mut world = Terrain::new(42, true);
    world
        .chunks
        .insert(IVec2::ZERO, sc_world::terrain::Chunk::empty());
    let cell = IVec3::new(8, 90, 8);
    for normal in NORMALS {
        world.edit(cell + normal, 3);
    }
    for data in 0..12 {
        let value = 86 | (data << 14);
        world.edit(cell, value);
        let support = OPPOSITE[sc_world::shapes::spike_face(value)];
        for (face, normal) in NORMALS.into_iter().enumerate() {
            let side = block_mesh(&world, cell + normal);
            assert_eq!(side.count_vertices(), if face == support { 20 } else { 24 });
        }
    }
}

#[cfg(test)]
#[test]
fn placed_painted_planks_use_the_painted_tile_and_palette() {
    use bevy::mesh::VertexAttributeValues::{Float32x2, Float32x4};
    let mut world = Terrain::new(42, true);
    world.tiles[21] = 4;
    world
        .chunks
        .insert(IVec2::ZERO, sc_world::terrain::Chunk::empty());
    let cell = IVec3::new(8, 90, 8);
    let (painted, merge) = sc_world::shapes::placement(21 | (29 << 14), 0, 4, 0., Vec3::NEG_Z);
    assert!(!merge);
    assert_eq!(painted, 21 | (29 << 14));
    for (value, tile, is_red) in [(21, 4, false), (painted, 23, true)] {
        world.edit(cell, value);
        let mesh = block_mesh(&world, cell);
        let Some(Float32x2(tiles)) = mesh.attribute(Mesh::ATTRIBUTE_UV_1) else {
            panic!("Terrain has no tile coordinates");
        };
        let Some(Float32x4(colors)) = mesh.attribute(Mesh::ATTRIBUTE_COLOR) else {
            panic!("Terrain has no vertex colors");
        };
        assert_eq!(tiles.len(), 24);
        assert!(
            tiles
                .iter()
                .all(|uv| *uv == sc_world::fluids::atlas_uv(tile, 0.5, 0.5, false))
        );
        assert!(
            colors
                .iter()
                .all(|[r, g, b, _]| (r > g && g == b) == is_red)
        );
    }
}

#[cfg(test)]
#[test]
fn placed_doors_reuse_atlas_uvs_and_match_both_halves_of_the_collision_shape() {
    let mut world = Terrain::new(42, true);
    world
        .chunks
        .insert(IVec2::ZERO, sc_world::terrain::Chunk::empty());
    let bottom = IVec3::new(8, 90, 8);
    let top = bottom + IVec3::Y;
    for id in 56..=58 {
        let source = crate::draw_models::model(id)
            .unwrap()
            .geometry(crate::draw_models::Mode::Third);
        for data in 0..16 {
            let value = id | (data << 14);
            world.edit(bottom, value);
            world.edit(top, value);
            let mesh = block_mesh(&world, top);
            let Some(bevy::mesh::VertexAttributeValues::Float32x3(positions)) =
                mesh.attribute(Mesh::ATTRIBUTE_POSITION)
            else {
                panic!("missing door positions");
            };
            let Some(bevy::mesh::VertexAttributeValues::Float32x2(uv)) =
                mesh.attribute(Mesh::ATTRIBUTE_UV_0)
            else {
                panic!("missing door UVs");
            };
            assert_eq!(positions.len(), source.indices.len());
            assert!(
                uv.iter()
                    .all(|uv| source.vertices.iter().any(|v| v.uv == *uv))
            );
            let [x0, y0, z0, x1, _, z1] = sc_world::shapes::boxes(value)[0];
            let origin = bottom.as_vec3();
            let min = positions
                .iter()
                .fold(Vec3::splat(f32::INFINITY), |min, &p| {
                    min.min(Vec3::from_array(p))
                });
            let max = positions
                .iter()
                .fold(Vec3::splat(f32::NEG_INFINITY), |max, &p| {
                    max.max(Vec3::from_array(p))
                });
            assert!(min.abs_diff_eq(origin + Vec3::new(x0, y0, z0), 0.00001));
            assert!(max.abs_diff_eq(origin + Vec3::new(x1, 2., z1), 0.00001));
            assert_eq!(
                chunk_mesh(&world, IVec2::ZERO).0.count_vertices(),
                positions.len()
            );
        }
    }
}

#[cfg(test)]
#[test]
fn terrain_trapdoor_mesh_matches_the_original_collision_panel() {
    let mut world = Terrain::new(42, true);
    let cell = IVec3::new(8, 90, 8);
    world.ensure(IVec2::ZERO);
    for id in [83, 84] {
        for data in 0..16 {
            let value = id | (data << 14);
            world.edit(cell, value);
            let mesh = block_mesh(&world, cell);
            let Some(bevy::mesh::VertexAttributeValues::Float32x3(vertices)) =
                mesh.attribute(Mesh::ATTRIBUTE_POSITION)
            else {
                panic!("missing trapdoor mesh for {id}/{data}");
            };
            let min = vertices
                .iter()
                .map(|&p| Vec3::from_array(p))
                .reduce(Vec3::min)
                .unwrap();
            let max = vertices
                .iter()
                .map(|&p| Vec3::from_array(p))
                .reduce(Vec3::max)
                .unwrap();
            let [x0, y0, z0, x1, y1, z1] = sc_world::shapes::boxes(value)[0];
            assert!(
                min.abs_diff_eq(cell.as_vec3() + Vec3::new(x0, y0, z0), 0.00002),
                "{id}/{data}: {min:?}"
            );
            assert!(
                max.abs_diff_eq(cell.as_vec3() + Vec3::new(x1, y1, z1), 0.00002),
                "{id}/{data}: {max:?}"
            );
        }
    }
}

#[cfg(test)]
#[test]
fn surface_overlays_can_reuse_non_cubic_terrain_geometry() {
    let mut world = Terrain::new(42, true);
    let cell = IVec3::new(8, 90, 8);
    world.ensure(IVec2::ZERO);
    world.edit(cell, 209);
    let mesh = block_mesh(&world, cell);
    let Some(bevy::mesh::VertexAttributeValues::Float32x3(positions)) =
        mesh.attribute(Mesh::ATTRIBUTE_POSITION)
    else {
        panic!("campfire mesh omitted positions")
    };
    assert!(!positions.is_empty());
    assert!(positions.iter().all(|p| p[1] < 91.));
}

const NORMALS: [IVec3; 6] = [
    IVec3::Z,
    IVec3::X,
    IVec3::NEG_Z,
    IVec3::NEG_X,
    IVec3::Y,
    IVec3::NEG_Y,
];
pub fn occludes(value: u32, face: usize, current: u16) -> bool {
    let next = (value & 1023) as u16;
    if sc_world::fluids::max_level(next).is_some()
        && sc_world::fluids::same_family(next, current)
    {
        return true;
    }
    if !sc_world::ladders::face_transparent(value, face).unwrap_or(true) {
        return true;
    }
    next == current
        && next != 0
        && sc_world::shapes::block(next).is_none()
        && !sc_world::block_updates::door(next)
        && !sc_electric::trapdoor::is_trapdoor(next)
        && !matches!(next, 61 | 86 | 168 | 208 | 261)
}
const OPPOSITE: [usize; 6] = [2, 3, 0, 1, 5, 4];
const FACE_SHADE: [f32; 6] = [0.84, 0.62, 0.84, 0.62, 1., 0.5];
fn nearest_face(n: Vec3) -> usize {
    let a = n.abs();
    if a.y >= a.x && a.y >= a.z {
        if n.y >= 0. { 4 } else { 5 }
    } else if a.x >= a.z {
        if n.x >= 0. { 1 } else { 3 }
    } else if n.z >= 0. {
        0
    } else {
        2
    }
}
static DARK_AREA_BRIGHTNESS: std::sync::atomic::AtomicU32 =
    std::sync::atomic::AtomicU32::new(sc_world::lighting::DEFAULT_BRIGHTNESS.to_bits());
pub fn dark_area_brightness() -> f32 {
    f32::from_bits(DARK_AREA_BRIGHTNESS.load(std::sync::atomic::Ordering::Relaxed))
}
pub fn set_dark_area_brightness(brightness: f32) -> bool {
    let bits = brightness.clamp(0., 1.).to_bits();
    DARK_AREA_BRIGHTNESS.swap(bits, std::sync::atomic::Ordering::Relaxed) != bits
}
pub fn light_intensity(level: u8) -> f32 {
    sc_world::lighting::intensity_with(level, dark_area_brightness())
}
pub fn lit_color(color: [f32; 4], intensity: f32) -> [f32; 4] {
    if intensity >= 1. {
        return color;
    }
    let c = Color::linear_rgba(color[0], color[1], color[2], color[3]).to_srgba();
    let scale = |v: f32| (v * intensity * 255.).floor() / 255.;
    Color::srgba(scale(c.red), scale(c.green), scale(c.blue), c.alpha)
        .to_linear()
        .to_f32_array()
}
pub fn standalone_shape(value: u32) -> Option<Mesh> {
    let shape = sc_world::shapes::block((value & 1023) as u16)?
        .variants
        .first()?;
    let paint = sc_world::shapes::paint(value);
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
pub const CORNERS: [[[i32; 3]; 4]; 6] = [
    [[0, 0, 1], [1, 0, 1], [1, 1, 1], [0, 1, 1]],
    [[1, 0, 1], [1, 0, 0], [1, 1, 0], [1, 1, 1]],
    [[1, 0, 0], [0, 0, 0], [0, 1, 0], [1, 1, 0]],
    [[0, 0, 0], [0, 0, 1], [0, 1, 1], [0, 1, 0]],
    [[0, 1, 1], [1, 1, 1], [1, 1, 0], [0, 1, 0]],
    [[0, 0, 0], [1, 0, 0], [1, 0, 1], [0, 0, 1]],
];
pub fn chunk_mesh(world: &Terrain, k: IVec2) -> (Mesh, Vec<(IVec3, u8, u8)>) {
    let (mesh, _, lamps) = chunk_mesh_with_layout(world, k, false, false);
    (mesh, lamps)
}

fn chunk_mesh_with_layout(
    world: &Terrain,
    k: IVec2,
    compact: bool,
    split: bool,
) -> (Mesh, Option<Mesh>, Vec<(IVec3, u8, u8)>) {
    #[cfg(all(target_os = "android", feature = "android-profile"))]
    let cache_light = crate::android_profile::cache_corner_light();
    #[cfg(not(all(target_os = "android", feature = "android-profile")))]
    let cache_light = !cfg!(target_arch = "wasm32");
    terrain_mesh(world, k, None, cache_light, compact, split)
}

pub fn block_mesh(world: &Terrain, cell: IVec3) -> Mesh {
    let below = cell - IVec3::Y;
    let cell = if sc_world::block_updates::door(world.get(cell))
        && sc_world::block_updates::door(world.get(below))
    {
        below
    } else {
        cell
    };
    terrain_mesh(world, key(cell), Some(cell), false, false, false).0
}

fn door_transform(data: u32) -> (Vec3, Quat, Vec3) {
    let hinge = if data & 8 == 0 { -1. } else { 1. };
    let facing = Quat::from_rotation_y((data & 3) as f32 * std::f32::consts::FRAC_PI_2);
    let swing = Quat::from_rotation_y(if data & 4 != 0 {
        hinge * std::f32::consts::FRAC_PI_2
    } else {
        0.
    });
    let pivot = Vec3::new(-hinge, 0., 1.) * (7. / 16.);
    let center = Vec3::new(0.5, 1., 0.5) + facing * (pivot + swing * (Vec3::Z * pivot.z - pivot));
    (
        center,
        facing * swing,
        Vec3::new(-hinge, 1., 1.) * (4. / 3.),
    )
}

#[inline]
fn pack_unorm16x4(c: [f32; 4]) -> [u16; 4] {
    c.map(|v| (v.clamp(0., 1.) * 65535. + 0.5) as u16)
}

struct MeshBuilder {
    compact: bool,
    pos: Vec<[f32; 3]>,
    normals: Vec<[f32; 3]>,
    uv: Vec<[f32; 2]>,
    tiles: Vec<[f32; 2]>,
    colors: Vec<[f32; 4]>,
    packed_colors: Vec<[u16; 4]>,
    indices: Vec<u32>,
}

impl MeshBuilder {
    fn new(compact: bool) -> Self {
        Self {
            compact,
            pos: Vec::new(),
            normals: Vec::new(),
            uv: Vec::new(),
            tiles: Vec::new(),
            colors: Vec::new(),
            packed_colors: Vec::new(),
            indices: Vec::new(),
        }
    }

    fn is_empty(&self) -> bool {
        self.indices.is_empty()
    }

    #[inline]
    fn push_color(&mut self, c: [f32; 4]) {
        if self.compact {
            self.packed_colors.push(pack_unorm16x4(c));
        } else {
            self.colors.push(c);
        }
    }

    fn finish(mut self) -> Mesh {
        let indices = compact_indices(self.indices, self.pos.len());
        let mut mesh = Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::RENDER_WORLD,
        )
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, self.pos)
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, self.uv)
        .with_inserted_indices(indices);
        if self.compact {
            mesh.insert_attribute(
                crate::air_fog_view::ATTRIBUTE_PACKED_COLOR,
                bevy::mesh::VertexAttributeValues::Unorm16x4(self.packed_colors),
            );
        } else {
            self.tiles.resize(mesh.count_vertices(), [-1.; 2]);
            mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, self.normals);
            mesh.insert_attribute(Mesh::ATTRIBUTE_UV_1, self.tiles);
            mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, self.colors);
        }
        mesh
    }
}

fn terrain_mesh(
    world: &Terrain,
    k: IVec2,
    cell: Option<IVec3>,
    cache_light: bool,
    compact: bool,
    split: bool,
) -> (Mesh, Option<Mesh>, Vec<(IVec3, u8, u8)>) {
    let mut lamps = Vec::new();
    let light_table = sc_world::lighting::intensity_table(dark_area_brightness());
    let sample_light = |level: u8| light_table[usize::from(level.min(15))];
    let mut opaque = MeshBuilder::new(compact);
    let mut cutout = MeshBuilder::new(compact);
    let shaft = |coordinate: Option<i32>| coordinate.map_or(0..16, |n| (n & 15)..(n & 15) + 1);
    let y = if let Some(p) = cell {
        p.y as usize..p.y as usize + 1
    } else {
        let mask = world.chunks[&k].section_mask(|id| !matches!(id, 0 | 104 | 120));
        if mask == 0 {
            return (opaque.finish(), None, lamps);
        }
        let start = mask.trailing_zeros() as usize * 16;
        let end = (16 - mask.leading_zeros() as usize) * 16;
        start..end
    };
    let common_opaque_cube = |id| matches!(id, 1..=4 | 6..=8);
    // Adjacent faces share corner samples. Every face touches only its two Z planes.
    const LIGHT_PLANE: usize = 17 * 257 * 6;
    let mut corner_light = cache_light.then(|| vec![u8::MAX; 2 * LIGHT_PLANE]);
    let corner_level = |cache: &mut Option<Vec<u8>>, x: usize, y: usize, z: usize, face: usize| {
        let read = || {
            crate::vertex_light::level(
                world,
                IVec3::new(k.x * 16 + x as i32, y as i32, k.y * 16 + z as i32),
                face,
            )
        };
        if let Some(light) = cache {
            let cached = &mut light[(z % 2) * LIGHT_PLANE + (x * 257 + y) * 6 + face];
            if *cached == u8::MAX {
                *cached = read();
            }
            *cached
        } else {
            read()
        }
    };
    let cell_corners =
        |cache: &mut Option<Vec<u8>>, x: usize, y: usize, z: usize, emitted: u8| -> [[[[f32; 2]; 2]; 2]; 6] {
        std::array::from_fn(|face| {
            std::array::from_fn(|dx| {
                std::array::from_fn(|dy| {
                    std::array::from_fn(|dz| {
                        sample_light(corner_level(cache, x + dx, y + dy, z + dz, face).max(emitted))
                    })
                })
            })
        })
    };
    for z in shaft(cell.map(|p| p.z)) {
        if let Some(light) = &mut corner_light {
            light[((z as usize + 1) % 2) * LIGHT_PLANE..][..LIGHT_PLANE].fill(u8::MAX);
        }
        for x in shaft(cell.map(|p| p.x)) {
            let col = world.column(k, x, z);
            // Borrow the neighboring columns once per shaft; the mesher has a one-chunk halo.
            let neighbors: [[u16; 256]; 4] = std::array::from_fn(|i| {
                let d = NORMALS[i];
                let p = IVec3::new(k.x * 16 + x + d.x, 0, k.y * 16 + z + d.z);
                world.column(key(p), p.x & 15, p.z & 15)
            });
            for (y, &id) in col.iter().enumerate().skip(y.start).take(y.len()) {
                if matches!(id, 0 | 104 | 120) {
                    continue;
                }
                if common_opaque_cube(id)
                    && (1..255).contains(&y)
                    && common_opaque_cube(col[y - 1])
                    && common_opaque_cube(col[y + 1])
                    && neighbors.iter().all(|column| common_opaque_cube(column[y]))
                {
                    continue;
                }
                let data = world.chunks[&k].data(x, y as i32, z);
                let value = u32::from(id) | (data << 14);
                if crate::wire_geometry::supported(value) {
                    let out = if split { &mut cutout } else { &mut opaque };
                    let wire = crate::wire_geometry::generate(
                        world,
                        IVec3::new(k.x * 16 + x, y as i32, k.y * 16 + z),
                        value,
                    );
                    let offset = out.pos.len() as u32;
                    for v in wire.vertices {
                        out.pos.push(
                            (v.position - Vec3::new((k.x * 16) as f32, 0., (k.y * 16) as f32))
                                .to_array(),
                        );
                        if !compact {
                            out.normals.push(v.normal);
                        }
                        out.uv.push(v.uv);
                        out.push_color(v.color);
                    }
                    for tri in wire.indices.chunks_exact(3) {
                        out.indices
                            .extend([tri[0] + offset, tri[2] + offset, tri[1] + offset]);
                    }
                    if id == 133 {
                        continue;
                    }
                }
                if id == 139 && sc_electric::electricity::intensity(value) > 0 && data & 7 < 6 {
                    lamps.push((
                        IVec3::new(k.x * 16 + x, y as i32, k.y * 16 + z),
                        sc_electric::electricity::intensity(value),
                        (data & 7) as u8,
                    ));
                }
                if sc_world::block_updates::door(id) || sc_electric::trapdoor::is_trapdoor(id) {
                    let pose = if sc_electric::trapdoor::is_trapdoor(id) {
                        (data < 16).then(|| {
                            let (center, rotation) = sc_electric::trapdoor::transform(data);
                            (center, rotation, Vec3::ONE)
                        })
                    } else {
                        col.get(y + 1)
                            .is_some_and(|&above| sc_world::block_updates::door(above))
                            .then(|| door_transform(data))
                    };
                    if let Some((center, rotation, scale)) = pose
                        && let Some(model) = crate::draw_models::model(u32::from(id))
                    {
                        let out = if split { &mut cutout } else { &mut opaque };
                        let geometry = model.geometry(crate::draw_models::Mode::Third);
                        let origin = Vec3::new(x as f32, y as f32, z as f32) + center;
                        let light = sample_light(world.display_light_at(IVec3::new(
                            k.x * 16 + x,
                            y as i32,
                            k.y * 16 + z,
                        )));
                        let order = if scale.x < 0. { [0, 1, 2] } else { [0, 2, 1] };
                        for tri in geometry.indices.chunks_exact(3) {
                            let vertices = order.map(|i| geometry.vertices[tri[i] as usize]);
                            let points = vertices.map(|v| {
                                origin + rotation * (Vec3::from_array(v.position) * scale)
                            });
                            let [a, b, c] = points;
                            let normal = (b - a).cross(c - a).normalize_or_zero();
                            let color = lit_color([1.; 4], light * FACE_SHADE[nearest_face(normal)]);
                            for (point, vertex) in points.into_iter().zip(vertices) {
                                out.indices.push(out.pos.len() as u32);
                                out.pos.push(point.to_array());
                                if !compact {
                                    out.normals.push(normal.to_array());
                                }
                                out.uv.push(vertex.uv);
                                out.push_color(color);
                            }
                        }
                    }
                    continue;
                }
                if id == 86
                    && let Some(model) = crate::draw_models::model(86)
                {
                    let out = if split { &mut cutout } else { &mut opaque };
                    let geometry = model.geometry(crate::draw_models::Mode::Third);
                    let face = sc_world::shapes::spike_face(value);
                    let rotation = Quat::from_rotation_arc(Vec3::Y, NORMALS[face].as_vec3());
                    let cell_origin = Vec3::new(x as f32, y as f32, z as f32);
                    let corners = cell_corners(
                        &mut corner_light,
                        x as usize,
                        y,
                        z as usize,
                        sc_world::lighting::emitted(value),
                    );
                    let retracted = data & 1 != 0;
                    for tri in geometry.indices.chunks_exact(3) {
                        let vertices = [tri[0], tri[2], tri[1]]
                            .map(|i| geometry.vertices[i as usize]);
                        let unclipped = vertices.map(|v| {
                            Vec3::splat(0.5) + rotation * (Vec3::from_array(v.position) - 0.5 * Vec3::Y)
                        });
                        let normal = (unclipped[1] - unclipped[0])
                            .cross(unclipped[2] - unclipped[0])
                            .normalize_or_zero();
                        let tri_face = if normal.length_squared() > 0. {
                            nearest_face(normal)
                        } else {
                            face
                        };
                        for (v, base_local) in vertices.into_iter().zip(unclipped) {
                            let local_pos = if retracted {
                                let mut local = Vec3::from_array(v.position);
                                local.y = local.y.min(0.10047865);
                                Vec3::splat(0.5) + rotation * (local - 0.5 * Vec3::Y)
                            } else {
                                base_local
                            };
                            let light = crate::vertex_light::trilinear(corners[tri_face], local_pos);
                            out.indices.push(out.pos.len() as u32);
                            out.pos.push((cell_origin + local_pos).to_array());
                            if !compact {
                                out.normals.push(NORMALS[tri_face].as_vec3().to_array());
                            }
                            out.uv.push(v.uv);
                            let [r, g, b, a] = v.color;
                            let color = Color::srgba_u8(r, g, b, a).to_linear().to_f32_array();
                            out.push_color(lit_color(color, light));
                        }
                    }
                    continue;
                }
                let fluid_surface = sc_world::fluids::max_level(id).and_then(|_| {
                    let p = IVec3::new(k.x * 16 + x, y as i32, k.y * 16 + z);
                    sc_world::fluids::surface_shape(std::array::from_fn(|i| {
                        world.value(p + IVec3::new((i % 3) as i32 - 1, 0, (i / 3) as i32 - 1))
                    }))
                });
                if let Some(shape) = sc_world::shapes::variant(value) {
                    let out = if split && !matches!(id, 226 | 229) {
                        &mut cutout
                    } else {
                        &mut opaque
                    };
                    let offset = out.pos.len() as u32;
                    let paint = sc_world::shapes::paint(value);
                    let sucker_tint = match id {
                        226 => Some(
                            [[20, 20, 20], [50, 20, 20], [80, 30, 30], [20, 20, 40]]
                                [((data >> 11) & 3) as usize],
                        ),
                        229 => Some(
                            [[100, 40, 20], [90, 30, 20], [100, 30, 30], [80, 20, 10]]
                                [((data >> 11) & 3) as usize],
                        ),
                        _ => None,
                    }
                    .map(|[r, g, b]| Color::srgb_u8(r, g, b).to_linear().to_f32_array());
                    let origin = Vec3::new(x as f32, y as f32, z as f32);
                    let cell = IVec3::new(k.x * 16 + x, y as i32, k.y * 16 + z);
                    let corners = (!matches!(id, 131 | 244)).then(|| {
                        cell_corners(
                            &mut corner_light,
                            x as usize,
                            y,
                            z as usize,
                            sc_world::lighting::emitted(value),
                        )
                    });
                    for (i, v) in shape.vertices.iter().enumerate() {
                        let face = v[5] as usize;
                        out.pos
                            .push((origin + Vec3::new(v[0], v[1], v[2])).to_array());
                        if !compact {
                            out.normals.push(NORMALS[face].as_vec3().to_array());
                        }
                        out.uv.push(if paint.is_some() {
                            shape.painted_uv[i]
                        } else {
                            [v[3], v[4]]
                        });
                        let appearance = sc_world::electric_shapes::appearance(value, i);
                        let baked_color = shape.colors.get(i);
                        let base_color = baked_color.map_or([1.; 4], |c| {
                            Color::srgba_u8(c[0], c[1], c[2], c[3])
                                .to_linear()
                                .to_f32_array()
                        });
                        let color = if let Some((c, _)) = appearance {
                            c
                        } else if let Some(p) = paint {
                            [
                                p[0] * base_color[0],
                                p[1] * base_color[1],
                                p[2] * base_color[2],
                                p[3] * base_color[3],
                            ]
                        } else if let Some(tint) = sucker_tint {
                            [
                                tint[0] * base_color[0],
                                tint[1] * base_color[1],
                                tint[2] * base_color[2],
                                base_color[3],
                            ]
                        } else if id == 87 {
                            let tint = world.tint_at(cell, 8, true);
                            [
                                tint[0] * base_color[0],
                                tint[1] * base_color[1],
                                tint[2] * base_color[2],
                                base_color[3],
                            ]
                        } else {
                            base_color
                        };
                        let emissive =
                            appearance.map_or(shape.emissive.get(i) == Some(&true), |a| a.1);
                        let intensity = if emissive {
                            1.
                        } else {
                            let light = corners.as_ref().map_or_else(
                                || sample_light(world.light_at(cell)),
                                |c| {
                                    crate::vertex_light::trilinear(
                                        c[face],
                                        Vec3::new(v[0], v[1], v[2]),
                                    )
                                },
                            );
                            let shade = if appearance.is_none() && baked_color.is_none() {
                                FACE_SHADE[face]
                            } else {
                                1.
                            };
                            light * shade
                        };
                        out.push_color(lit_color(color, intensity));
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
                        out.indices.extend(if reverse {
                            [offset + tri[0], offset + tri[2], offset + tri[1]]
                        } else {
                            [offset + tri[0], offset + tri[1], offset + tri[2]]
                        });
                    }
                    if fluid_surface.is_none()
                        && (!matches!(id, 131 | 244)
                            || (data & 7 == 0)
                            || (data & 8 != 0 && data & 7 != 7))
                    {
                        continue;
                    }
                }
                let pumpkin = matches!(id, 131 | 244);
                if id == 197 {
                    let out = if split { &mut cutout } else { &mut opaque };
                    let face = (data & 3) as usize;
                    let cell = IVec3::new(k.x * 16 + x, y as i32, k.y * 16 + z);
                    let tint = world.tint_at(cell, 197, true);
                    let color = lit_color(
                        tint,
                        sample_light(world.display_light_at(cell)) * FACE_SHADE[OPPOSITE[face]],
                    );
                    let base = out.pos.len() as u32;
                    for (i, corner) in CORNERS[face].iter().enumerate() {
                        // Original ivy shares the support plane. A sub-mm visual
                        // offset replaces the source's separate alpha-test pass.
                        let p = Vec3::new(x as f32, y as f32, z as f32)
                            + IVec3::from_array(*corner).as_vec3()
                            - NORMALS[face].as_vec3() / 1024.;
                        out.pos.push(p.to_array());
                        if !compact {
                            out.normals.push((-NORMALS[face]).as_vec3().to_array());
                        }
                        out.uv.push(sc_world::fluids::atlas_uv(
                            world.tiles[197] as u32,
                            if matches!(i, 0 | 3) { 0.01 } else { 0.99 },
                            if i < 2 { 0.99 } else { 0.01 },
                            false,
                        ));
                        out.push_color(color);
                    }
                    out.indices
                        .extend([0, 1, 2, 2, 1, 0, 2, 3, 0, 0, 3, 2].map(|i| base + i));
                    continue;
                }
                let cell = IVec3::new(k.x * 16 + x, y as i32, k.y * 16 + z);
                let cotton = (id == 204)
                    .then(|| {
                        sc_world::block_properties::world_debris(world, value, cell.as_vec3(), 1.)
                    })
                    .flatten();
                let leaf_tint = crate::leaves::supported(value).then(|| {
                    crate::leaves::world_color(
                        world,
                        IVec3::new(k.x * 16 + x, y as i32, k.y * 16 + z),
                        value,
                    )
                });
                let plant = pumpkin || matches!(id, 19 | 20 | 24 | 25 | 28 | 99 | 119 | 174 | 204);
                let water_plant = matches!(id, 232 | 233);
                let paint = sc_world::block_properties::terrain_paint(value);
                let cube_is_opaque = !plant
                    && !water_plant
                    && fluid_surface.is_none()
                    && leaf_tint.is_none()
                    && !matches!(id, 17 | 44 | 60 | 61 | 168 | 208 | 261)
                    && world.collidable[id as usize]
                    && !sc_world::lighting::block(value).transparent;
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
                    let neighbor_value = if sc_world::shapes::block(next).is_some()
                        || sc_world::fluids::max_level(next).is_some()
                        || crate::leaves::supported(u32::from(next))
                        || next == 86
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
                    let out = if split && !cube_is_opaque {
                        &mut cutout
                    } else {
                        &mut opaque
                    };
                    let offset = out.pos.len() as u32;
                    let slot = match id {
                        _ if let Some((slot, _)) = paint => slot,
                        131 | 244 => {
                            if data & 7 == 7 {
                                11
                            } else {
                                28
                            }
                        }
                        8 if data != 0 && face < 4 => 68,
                        _ if let Some(bark) = wood_bark_tile(id) => {
                            let cut = match data & 3 {
                                0 => face >= 4,
                                1 => face == 0 || face == 2,
                                _ => face == 1 || face == 3,
                            };
                            if cut { 21 } else { bark }
                        }
                        17 => {
                            if face == 5 {
                                4
                            } else {
                                212
                            }
                        }
                        19 => 85,
                        119 => [56, 72, 73, 73, 72, 110]
                            .get(data as usize)
                            .copied()
                            .unwrap_or(56),
                        168 => {
                            if face == 4 {
                                if data & 2 != 0 { 53 } else { 37 }
                            } else {
                                2
                            }
                        }
                        216 => {
                            if face == (data & 7) as usize {
                                59
                            } else {
                                42
                            }
                        }
                        174 => rye_tile(value),
                        204 => cotton.as_ref().map_or(30, |spec| spec.slot as u32),
                        232 if plant => 104,
                        233 if plant => 105,
                        8 => tile(id, face),
                        _ if crate::leaves::supported(value) => crate::leaves::tile(value),
                        45 => sc_world::chest::face_texture(value, face),
                        _ if sc_electric::wire_through::supported(value) => {
                            sc_electric::wire_through::tile(value, face)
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
                    let tint_id = if fluid_surface.is_some() && sc_world::fluids::is_water(id) {
                        18
                    } else if id == 174 && data & 8 != 0 {
                        19
                    } else if id == 261 {
                        12
                    } else {
                        id
                    };
                    let mut tint =
                        paint
                            .map(|(_, color)| color)
                            .or(leaf_tint)
                            .unwrap_or_else(|| {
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
                    let face_factor = if plant { 1. } else { FACE_SHADE[face] };
                    // An MSAA fragment can shade just outside its triangle.
                    // Retain the face's atlas tile so it cannot sample a neighbor.
                    if !compact {
                        out.tiles.resize(offset as usize, [-1.; 2]);
                        let tile_center = if fluid_surface.is_some() {
                            [-1.; 2]
                        } else {
                            sc_world::fluids::atlas_uv(slot, 0.5, 0.5, false)
                        };
                        out.tiles.extend([tile_center; 4]);
                    }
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
                        let height = fluid_surface.as_ref().map_or(
                            match id {
                                61 => 0.125,
                                208 | 261 => 0.0625,
                                168 => 0.9375,
                                _ => 1.,
                            },
                            |s| {
                                s.heights[match (dx, dz) {
                                    (0, 0) => 0,
                                    (1, 0) => 1,
                                    (1, 1) => 2,
                                    _ => 3,
                                }]
                            },
                        );
                        out.pos.push([
                            (x + dx) as f32,
                            y as f32 + dy as f32 * height,
                            (z + dz) as f32,
                        ]);
                        if !compact {
                            out.normals.push(NORMALS[face].as_vec3().to_array());
                        }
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
                        out.uv.push(sc_world::fluids::atlas_uv(
                            slot,
                            u,
                            v,
                            fluid_surface.is_some() || pumpkin,
                        ));
                        let level = if plant {
                            world.light_at(cell)
                        } else {
                            corner_level(
                                &mut corner_light,
                                (x + dx) as usize,
                                y + dy as usize,
                                (z + dz) as usize,
                                face,
                            )
                        }
                        .max(sc_world::lighting::emitted(value));
                        let vertex_tint = if id == 8 && face == 4 {
                            world.tint_at(cell + IVec3::new(dx, 0, dz), id, true)
                        } else {
                            tint
                        };
                        out.push_color(lit_color(
                            vertex_tint,
                            sample_light(level) * face_factor,
                        ));
                    }
                    let tris = if !plant && matches!(face, 1 | 2 | 4) {
                        // Source face ordering uses the other diagonal on +X,
                        // -Z and +Y. This affects corner-light interpolation as
                        // well as the geometry of a non-planar fluid top.
                        let [a, b, c, d, e, f] = sc_world::fluids::TOP_TRIANGLES.map(|i| offset + i);
                        [[a, b, c], [d, e, f]]
                    } else {
                        [
                            [offset, offset + 1, offset + 2],
                            [offset, offset + 2, offset + 3],
                        ]
                    };
                    let double_sided = plant || fluid_surface.is_some();
                    for [a, b, c] in tris {
                        out.indices.extend([a, b, c]);
                        if double_sided {
                            out.indices.extend([a, c, b]);
                        }
                    }
                }
            }
        }
    }
    let cutout_mesh = (split && !cutout.is_empty()).then(|| cutout.finish());
    (opaque.finish(), cutout_mesh, lamps)
}
fn compact_indices(indices: Vec<u32>, vertex_count: usize) -> Indices {
    if vertex_count <= usize::from(u16::MAX) {
        Indices::U16(indices.into_iter().map(|i| i as u16).collect())
    } else {
        Indices::U32(indices)
    }
}

pub fn rye_tile(value: u32) -> u32 {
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
    let indices = compact_indices(indices, pos.len());
    Some(
        Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::RENDER_WORLD,
        )
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, pos)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uv)
        .with_inserted_indices(indices),
    )
}
// Limit browser work and uploads to one complete chunk at a time.
const MAX_MESH_JOBS: usize = if cfg!(target_arch = "wasm32") { 1 } else { 4 };

struct ChunkMesh {
    terrain: Mesh,
    cutout: Option<Mesh>,
    lamps: Vec<(IVec3, u8, u8)>,
    fire: Option<Mesh>,
}

impl ChunkMesh {
    fn build(world: &Terrain, key: IVec2) -> Self {
        #[cfg(all(target_os = "android", feature = "android-profile"))]
        let _profile = bevy_render::android_profile::Section::enter(c"SCB build chunk mesh");
        let (terrain, cutout, lamps) = chunk_mesh_with_layout(world, key, true, true);
        Self {
            terrain,
            cutout,
            lamps,
            fire: fire_mesh(world, key),
        }
    }
}

enum MeshJob {
    Local(Task<ChunkMesh>),
    #[cfg(all(target_arch = "wasm32", feature = "web-preview"))]
    Worker(web_mesh::Job),
}

impl MeshJob {
    fn poll(&mut self) -> Option<Result<ChunkMesh, ()>> {
        match self {
            Self::Local(task) => check_ready(task).map(Ok),
            #[cfg(all(target_arch = "wasm32", feature = "web-preview"))]
            Self::Worker(job) => job.poll(),
        }
    }
}

#[derive(Default)]
struct MeshJobs(HashMap<IVec2, MeshJob>);

#[derive(Clone, Copy)]
struct MeshRange {
    center: IVec2,
    radius: i32,
    radial: bool,
}

impl MeshRange {
    fn contains(self, key: IVec2) -> bool {
        if self.radial {
            sc_world::terrain::in_radial_mesh_range(self.center, key, self.radius)
        } else {
            (key - self.center).abs().max_element() <= self.radius
        }
    }
}

#[test]
fn split_chunk_mesh_routes_opaque_cubes_and_cutout_blocks_separately() {
    let mut world = Terrain::new(42, true);
    world
        .chunks
        .insert(IVec2::ZERO, sc_world::terrain::Chunk::empty());
    world.edit(IVec3::new(4, 90, 4), 3); // granite (opaque solid cube)
    world.edit(IVec3::new(8, 90, 8), 12); // oak leaves (cutout)
    world.edit(IVec3::new(10, 90, 10), 19); // tall grass (crossed plant)
    world.collidable[23] = false;
    world.edit(IVec3::new(12, 90, 12), 23); // non-collidable stick block -> cutout
    let (opaque, cutout, _) = chunk_mesh_with_layout(&world, IVec2::ZERO, true, true);
    let cutout = cutout.expect("cutout mesh should be generated for leaves and plants");
    assert_eq!(opaque.count_vertices(), 24, "opaque cube has 6 faces * 4 verts");
    assert!(
        cutout.count_vertices() >= 48,
        "leaves + plant + non-collidable block should be in cutout mesh"
    );
    let (combined, _) = chunk_mesh(&world, IVec2::ZERO);
    assert_eq!(
        opaque.count_vertices() + cutout.count_vertices(),
        combined.count_vertices()
    );
}

#[test]
fn radial_terrain_keeps_chunks_touching_the_view_distance() {
    let center = IVec2::new(-12, 24);
    let region = MeshRange {
        center,
        radius: 8,
        radial: true,
    };
    assert!(region.contains(center + IVec2::new(8, 0)));
    assert!(region.contains(center + IVec2::new(-8, 4)));
    assert!(!region.contains(center + IVec2::new(-8, 8)));
    assert!(
        MeshRange {
            radial: false,
            ..region
        }
        .contains(center + IVec2::new(-8, 8))
    );
}

impl MeshJobs {
    fn collect(&mut self, world: &mut Terrain, region: MeshRange) -> Vec<(IVec2, ChunkMesh)> {
        let mut ready = Vec::new();
        self.0.retain(|&k, task| {
            if !region.contains(k) || !world.chunks.contains_key(&k) {
                world.meshing.remove(&k);
                return false;
            }
            let Some(result) = task.poll() else {
                return true;
            };
            // A newer packet can mark the chunk dirty again while this snapshot is meshed.
            world.meshing.remove(&k);
            match result {
                Ok(mesh) => ready.push((k, mesh)),
                Err(()) => {
                    world.dirty.insert(k);
                }
            }
            false
        });
        ready
    }

    fn queue(&mut self, world: &mut Terrain, region: MeshRange) {
        let available = MAX_MESH_JOBS - self.0.len();
        if available == 0 || world.dirty.is_empty() {
            return;
        }
        let MeshRange { center, .. } = region;
        let mut needed: Vec<IVec2> = world
            .dirty
            .iter()
            .copied()
            .filter(|&k| {
                region.contains(k)
                    // Wait for the chunk's first authoritative light so unlit terrain never
                    // flashes black or meshes twice; edits retain their previous light cache.
                    && world.chunks.get(&k).is_some_and(|c| c.light.is_some())
                    && !self.0.contains_key(&k)
            })
            .collect();
        let near_first = |k: &IVec2| ((*k - center).length_squared(), k.y, k.x);
        if needed.len() > available {
            needed.select_nth_unstable_by_key(available, near_first);
            needed.truncate(available);
        }
        needed.sort_unstable_by_key(near_first);
        if needed.is_empty() {
            return;
        }
        #[cfg(all(target_arch = "wasm32", feature = "web-preview"))]
        needed.retain(|&k| {
            let Some(job) = web_mesh::Job::start(world, k) else {
                return true;
            };
            world.dirty.remove(&k);
            world.meshing.insert(k);
            self.0.insert(k, MeshJob::Worker(job));
            false
        });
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
                MeshJob::Local(
                    AsyncComputeTaskPool::get()
                        .spawn(async move { ChunkMesh::build(&snapshot, k) }),
                ),
            );
        }
    }
}

pub fn stream(
    mut commands: Commands,
    mut client: ResMut<Client>,
    options: Res<sc_client::options::Options>,
    mut world: ResMut<Terrain>,
    mut scene: ResMut<Landscape>,
    mut meshes: ResMut<Assets<Mesh>>,
    #[cfg(all(target_os = "android", feature = "android-profile"))] mut last_radius: Local<
        Option<i32>,
    >,
) {
    let Some(center) = client.terrain_center() else {
        return;
    };
    let radius = options.mesh_radius(&client);
    #[cfg(all(target_os = "android", feature = "android-profile"))]
    if *last_radius != Some(radius) {
        bevy::log::info!("SCB benchmark effective view distance: {} m", radius * 16);
        *last_radius = Some(radius);
    }
    #[cfg(all(target_os = "android", feature = "android-profile"))]
    let radial = crate::android_profile::radial_terrain();
    #[cfg(not(all(target_os = "android", feature = "android-profile")))]
    let radial = true;
    let region = MeshRange {
        center,
        radius,
        radial,
    };
    let stream_radius = client.stream_radius();
    let state = StreamState {
        center,
        radius,
        stream_radius,
        terrain_revision: client.terrain_revision,
        chunks: world.chunks.len(),
    };
    let brightness_changed = set_dark_area_brightness(options.dark_area_brightness());
    let scene = &mut *scene;
    if brightness_changed {
        scene.jobs.0.clear();
        world.meshing.clear();
        let Terrain { chunks, dirty, .. } = &mut *world;
        for (&k, chunk) in chunks.iter() {
            if region.contains(k) && chunk.light.is_some() {
                dirty.insert(k);
            }
        }
    }
    if !brightness_changed
        && scene.last_stream == Some(state)
        && scene.jobs.0.is_empty()
        && world.dirty.is_empty()
    {
        return;
    }
    let window_changed = scene.last_stream.is_none_or(|prev| {
        prev.center != center || prev.radius != radius || prev.stream_radius != stream_radius
    });
    let chunks_changed = scene
        .last_stream
        .is_none_or(|prev| prev.terrain_revision != client.terrain_revision || prev.chunks != world.chunks.len());
    if window_changed {
        for geometry in [&mut scene.meshes, &mut scene.cutout_meshes, &mut scene.fire_meshes] {
            geometry.retain(|&key, &mut entity| {
                let visible = region.contains(key);
                if !visible {
                    commands.entity(entity).despawn();
                }
                visible
            });
        }
        scene.lamp_sources.retain(|&k, _| region.contains(k));
        scene.has_lamps = scene.lamp_sources.values().any(|v| !v.is_empty());
    }
    if window_changed || chunks_changed {
        // The authority keeps sent chunks within this same window. Camera prediction
        // and the death camera can look across its boundary independently.
        let in_range = |k: &IVec2| {
            if radial {
                sc_world::terrain::in_radial_stream_range(center, *k, stream_radius)
            } else {
                (*k - center).abs().max_element() <= stream_radius
            }
        };
        world.chunks.retain(|k, _| in_range(k));
        world.lights.retain(|k, _| in_range(k));
        client.retain_revisions(in_range);
        let Terrain { chunks, dirty, .. } = &mut *world;
        for (&k, chunk) in chunks.iter() {
            if region.contains(k)
                && chunk.light.is_some()
                && !scene.meshes.contains_key(&k)
                && !scene.jobs.0.contains_key(&k)
            {
                dirty.insert(k);
            }
        }
    }
    if !world.dirty.is_empty() {
        let Terrain { chunks, dirty, .. } = &mut *world;
        dirty.retain(|k| {
            region.contains(*k) && chunks.get(k).is_some_and(|c| c.light.is_some())
        });
    }
    let sync_optional_layer = |commands: &mut Commands,
                               meshes: &mut Assets<Mesh>,
                               layer: &mut HashMap<IVec2, Entity>,
                               material: &Handle<crate::air_fog_view::FogMaterial>,
                               k: IVec2,
                               mesh: Option<Mesh>| {
        if let Some(mesh) = mesh {
            let aabb = mesh.get_aabb();
            let mesh = Mesh3d(meshes.add(mesh));
            if let Some(&entity) = layer.get(&k) {
                let mut cmd = commands.entity(entity);
                cmd.insert(mesh);
                if let Some(aabb) = aabb {
                    cmd.insert(aabb);
                } else {
                    cmd.remove::<Aabb>();
                }
            } else {
                let mut cmd = commands.spawn((
                    mesh,
                    MeshMaterial3d(material.clone()),
                    Transform::from_xyz((k.x * 16) as f32, 0., (k.y * 16) as f32),
                    NoAutoAabb,
                ));
                if let Some(aabb) = aabb {
                    cmd.insert(aabb);
                }
                layer.insert(k, cmd.id());
            }
        } else if let Some(entity) = layer.remove(&k) {
            commands.entity(entity).despawn();
        }
    };
    let mut lamps_updated = false;
    for (
        k,
        ChunkMesh {
            terrain,
            cutout,
            lamps,
            fire,
        },
    ) in scene.jobs.collect(&mut world, region)
    {
        if !lamps.is_empty() {
            scene.lamp_sources.insert(k, lamps);
            scene.has_lamps = true;
        } else if scene.lamp_sources.remove(&k).is_some() {
            lamps_updated = true;
        }
        let terrain_aabb = terrain.get_aabb();
        let mesh = Mesh3d(meshes.add(terrain));
        sync_optional_layer(
            &mut commands,
            &mut meshes,
            &mut scene.cutout_meshes,
            &scene.cutout_material,
            k,
            cutout,
        );
        sync_optional_layer(
            &mut commands,
            &mut meshes,
            &mut scene.fire_meshes,
            &scene.fire_material,
            k,
            fire,
        );
        if let Some(&entity) = scene.meshes.get(&k) {
            let mut cmd = commands.entity(entity);
            cmd.insert(mesh);
            if let Some(aabb) = terrain_aabb {
                cmd.insert(aabb);
            } else {
                cmd.remove::<Aabb>();
            }
        } else {
            let mut cmd = commands.spawn((
                mesh,
                MeshMaterial3d(scene.material.clone()),
                Transform::from_xyz((k.x * 16) as f32, 0., (k.y * 16) as f32),
                NoAutoAabb,
            ));
            if let Some(aabb) = terrain_aabb {
                cmd.insert(aabb);
            }
            scene.meshes.insert(k, cmd.id());
        }
    }
    if lamps_updated {
        scene.has_lamps = scene.lamp_sources.values().any(|v| !v.is_empty());
    }
    let Landscape {
        jobs,
        last_stream,
        ..
    } = scene;
    jobs.queue(&mut world, region);
    *last_stream = Some(StreamState {
        chunks: world.chunks.len(),
        ..state
    });
}

#[cfg(test)]
mod srgb_lighting_parity_tests {
    use super::{light_intensity, lit_color};
    use bevy::color::Color;

    fn linear_to_srgb(c: f32) -> f32 {
        let c = c.max(0.);
        if c <= 0.0031308 {
            c * 12.92
        } else {
            1.055 * c.powf(1. / 2.4) - 0.055
        }
    }

    fn srgb_to_linear(c: f32) -> f32 {
        let c = c.max(0.);
        if c <= 0.04045 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    }

    #[test]
    fn unlit_srgb_multiply_matches_source_within_one_8bit_step() {
        for level in 0..=15u8 {
            for face in [1.0f32, 0.84, 0.62, 0.5] {
                let v_lin = lit_color([1.; 4], light_intensity(level) * face);
                let expected_v = (255. * light_intensity(level) * face).floor() / 255.;
                for tex_byte in [32u8, 89, 128, 204, 255] {
                    let tex_srgb = f32::from(tex_byte) / 255.;
                    let tex_lin = Color::srgb(tex_srgb, tex_srgb, tex_srgb).to_linear().red;
                    let shader_out_lin =
                        srgb_to_linear(linear_to_srgb(v_lin[0]) * linear_to_srgb(tex_lin));
                    let got_byte = (linear_to_srgb(shader_out_lin) * 255.).round();
                    let want_byte = (expected_v * tex_srgb * 255.).round();
                    assert!(
                        (got_byte - want_byte).abs() <= 1.,
                        "level={level} face={face} tex={tex_byte}: got={got_byte} want={want_byte}"
                    );
                }
            }
        }
    }
}
