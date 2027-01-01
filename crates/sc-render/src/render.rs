use bevy::{
    asset::RenderAssetUsages,
    camera::{
        primitives::{Aabb, MeshAabb},
        visibility::NoAutoAabb,
    },
    mesh::{
        Indices, MeshTag, MeshVertexAttribute, MeshVertexBufferLayoutRef, PrimitiveTopology,
        VertexFormat,
    },
    pbr::{MaterialPipeline, MaterialPipelineKey},
    prelude::*,
    render::{
        render_resource::{
            AsBindGroup, Face, RenderPipelineDescriptor, SpecializedMeshPipelineError,
        },
        storage::ShaderBuffer,
    },
    shader::ShaderRef,
    tasks::{AsyncComputeTaskPool, Task, futures::check_ready},
};
use layers::{HorizonOverrides, LayerId, SurfaceLayers, SurfaceRoutes, TerrainOverrides};
use sc_client::client::Client;
use sc_world::terrain::{Terrain, key};
use std::{
    collections::{BTreeMap, HashMap},
    sync::Arc,
};
#[cfg(test)]
#[path = "pumpkin_terrain_acceptance.rs"]
mod pumpkin_terrain_acceptance;
#[cfg(test)]
#[path = "terrain_feedback_tests.rs"]
mod terrain_feedback_tests;
#[cfg(all(target_arch = "wasm32", feature = "web-preview"))]
pub mod web_mesh;
pub mod horizon;
pub mod layers;
mod led;
mod relight;
pub mod water_pack;
pub(crate) use relight::FADE_SECONDS;
pub use relight::VertexLight;

const ATTRIBUTE_PACKED_COLOR: MeshVertexAttribute =
    MeshVertexAttribute::new("ScbPackedColor", 988_540_917, VertexFormat::Unorm8x4);
const ATTRIBUTE_PREVIOUS_COLOR: MeshVertexAttribute =
    MeshVertexAttribute::new("ScbPreviousColor", 988_540_918, VertexFormat::Unorm8x4);

pub fn install(app: &mut App) {
    if app
        .world()
        .contains_resource::<sc_client::options::Options>()
    {
        app.world_mut()
            .resource_mut::<sc_client::options::Options>()
            .graphics
            .register(
                sc_client::options::FOLIAGE,
                sc_client::options::FOLIAGE_LABEL,
                sc_client::options::FOLIAGE_LUSH,
            );
    }
    app.init_resource::<SurfaceLayers>()
        .init_resource::<TerrainOverrides>()
        .init_resource::<HorizonOverrides>()
        .init_resource::<crate::sky::ShadowRules>()
        .add_plugins(MaterialPlugin::<TerrainMaterial>::default());
}

#[derive(Clone, PartialEq, Eq, Hash)]
pub struct TerrainKey {
    fragment: Option<Handle<Shader>>,
    cull: Option<Face>,
}

#[derive(Asset, TypePath, AsBindGroup, Clone)]
#[bind_group_data(TerrainKey)]
pub struct TerrainMaterial {
    #[texture(0)]
    #[sampler(1)]
    pub(crate) image: Handle<Image>,
    #[uniform(2)]
    alpha_cutoff: f32,
    #[storage(102, read_only, visibility(fragment))]
    shared_fog: Handle<ShaderBuffer>,
    #[texture(103)]
    #[sampler(104)]
    pub(crate) reflection_texture: Handle<Image>,
    #[storage(105, read_only, visibility(fragment))]
    pub(crate) shared_reflection: Handle<ShaderBuffer>,
    key: TerrainKey,
    pub(crate) alpha: AlphaMode,
}

impl From<&TerrainMaterial> for TerrainKey {
    fn from(material: &TerrainMaterial) -> Self {
        material.key.clone()
    }
}

impl Material for TerrainMaterial {
    fn vertex_shader() -> ShaderRef {
        Self::fragment_shader()
    }

    fn fragment_shader() -> ShaderRef {
        "shaders/terrain.wesl".into()
    }

    fn alpha_mode(&self) -> AlphaMode {
        self.alpha
    }

    fn enable_prepass() -> bool {
        false
    }

    fn enable_shadows() -> bool {
        true
    }

    fn prepass_vertex_shader() -> ShaderRef {
        "shaders/terrain_prepass.wesl".into()
    }

    fn prepass_fragment_shader() -> ShaderRef {
        "shaders/terrain_prepass.wesl".into()
    }

    fn specialize(
        _: &MaterialPipeline,
        descriptor: &mut RenderPipelineDescriptor,
        layout: &MeshVertexBufferLayoutRef,
        key: MaterialPipelineKey<Self>,
    ) -> Result<(), SpecializedMeshPipelineError> {
        let TerrainKey { fragment, cull } = key.bind_group_data;
        descriptor.primitive.cull_mode = cull;
        let is_prepass = descriptor
            .vertex
            .shader_defs
            .contains(&"PREPASS_PIPELINE".into());
        if !is_prepass
            && let Some(fragment) = fragment
            && let Some(stage) = &mut descriptor.fragment
        {
            stage.shader = fragment;
        }
        if layout.0.contains(ATTRIBUTE_PACKED_COLOR) {
            let packed = layout.0.get_layout(&[
                ATTRIBUTE_PACKED_COLOR.at_shader_location(5),
                ATTRIBUTE_PREVIOUS_COLOR.at_shader_location(6),
            ])?;
            descriptor.vertex.buffers[0]
                .attributes
                .extend(packed.attributes);
            descriptor.vertex.shader_defs.push("TERRAIN_LIGHT".into());
        }
        Ok(())
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct StreamState {
    center: IVec2,
    radius: i32,
    stream_radius: i32,
    terrain_revision: u64,
    chunks: usize,
}

#[derive(Default)]
pub struct PublishedChunk {
    /// Visibility after all surfaces have finished fading and relighting.
    pub(crate) settled: Option<bool>,
    pub(crate) band: std::ops::Range<u16>,
    sky: [Option<u8>; 9],
    layers: BTreeMap<(LayerId, i32), Entity>,
}

impl PublishedChunk {
    // Corner lighting samples the whole mesh halo, whose packets can arrive separately.
    fn update_sky(&mut self, world: &Terrain, key: IVec2) -> bool {
        let mut changed = false;
        for (old, k) in self.sky.iter_mut().zip(Terrain::mesh_halo(key)) {
            let sky = world
                .chunks
                .get(&k)
                .and_then(|c| c.light.as_ref())
                .map(sc_world::sections::LightSections::sky);
            changed |= old.zip(sky).is_some_and(|(a, b)| a != b);
            *old = sky;
        }
        changed
    }

    fn ground(&self) -> impl Iterator<Item = Entity> + '_ {
        self.layers
            .range(..(LayerId::Fire, i32::MIN))
            .map(|(_, &e)| e)
    }

    pub(crate) fn surfaces(&self) -> impl Iterator<Item = (Entity, bool)> + '_ {
        self.layers
            .iter()
            .map(|(&(layer, _), &e)| (e, layer != LayerId::Fire))
    }

    fn despawn(&self, commands: &mut Commands) {
        for (entity, _) in self.surfaces() {
            commands.entity(entity).despawn();
        }
    }
}

#[derive(Resource, Default)]
pub struct Landscape {
    pub lamp_sources: HashMap<IVec2, Vec<(IVec3, u8, u8)>>,
    pub has_lamps: bool,
    materials: BTreeMap<LayerId, Handle<TerrainMaterial>>,
    pub meshes: HashMap<IVec2, PublishedChunk>,
    pub(crate) horizon: horizon::Horizon,
    jobs: MeshJobs,
    last_stream: Option<StreamState>,
    pack_water_shader: Option<Handle<Shader>>,
    pack_water_active: bool,
    last_pack_revision: Option<u64>,
}
impl Landscape {
    pub fn has_fire(&self) -> bool {
        self.meshes
            .values()
            .any(|chunk| matches!(chunk.layers.last_key_value(), Some(((LayerId::Fire, _), _))))
    }
    pub fn entities(&self, key: IVec2) -> impl Iterator<Item = Entity> + '_ {
        self.meshes
            .get(&key)
            .into_iter()
            .flat_map(PublishedChunk::ground)
    }
    pub fn reset(&mut self, commands: &mut Commands) {
        self.horizon.clear(commands);
        self.lamp_sources.clear();
        self.has_lamps = false;
        self.jobs.0.clear();
        self.last_stream = None;
        for (_, chunk) in self.meshes.drain() {
            chunk.despawn(commands);
        }
    }
}
#[expect(
    clippy::too_many_arguments,
    reason = "sets up terrain, fire, and reflection material bindings"
)]
pub fn setup(
    mut commands: Commands,
    assets: Res<AssetServer>,
    (atlas, layers): (Res<crate::world_texture::WorldAtlas>, Res<SurfaceLayers>),
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut terrain: ResMut<Assets<TerrainMaterial>>,
    reflection: Res<crate::reflection::PlanarReflection>,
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
    let mut handles = BTreeMap::new();
    let mut add = |id, image, alpha, fragment, cull| {
        let alpha_cutoff = match alpha {
            AlphaMode::Mask(cutoff) => cutoff,
            _ => 0.,
        };
        handles.insert(
            id,
            terrain.add(TerrainMaterial {
                image,
                alpha_cutoff,
                shared_fog: Handle::default(),
                reflection_texture: reflection.fallback(),
                shared_reflection: reflection.buffer(),
                key: TerrainKey { fragment, cull },
                alpha,
            }),
        );
    };
    let mask = AlphaMode::Mask(0.35);
    let back = Some(Face::Back);
    for (id, image, alpha, cull) in [
        (LayerId::Opaque, atlas.image.clone(), AlphaMode::Opaque, back),
        (LayerId::Cutout, atlas.image.clone(), mask, back),
        (LayerId::PackWater, atlas.image.clone(), AlphaMode::Blend, None),
        (LayerId::Fire, fire_texture, mask, None),
    ] {
        add(id, image, alpha, None, cull);
    }
    for (id, layer) in layers.iter() {
        add(
            LayerId::Plugin(id),
            atlas.image.clone(),
            layer.alpha,
            Some(layer.fragment.clone()),
            layer.cull,
        );
    }
    commands.insert_resource(Landscape {
        materials: handles,
        ..default()
    });
}
pub use sc_world::block_properties::wood_bark_tile;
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
fn switch_lever_flips_on_each_mount_and_uses_the_same_tile_as_the_held_switch() {
    use bevy::mesh::VertexAttributeValues::{Float32x2, Float32x3};
    let item = crate::draw_models::model(141)
        .unwrap()
        .geometry(crate::draw_models::Mode::First);
    let mesh = item.mesh();
    let Some(Float32x2(uv)) = mesh.attribute(Mesh::ATTRIBUTE_UV_0) else {
        panic!("missing held switch UVs");
    };
    let tip = &uv[24..28];
    assert!(tip.iter().all(|v| (16. * v[1]) as u8 == 9));
    let mut world = Terrain::new(42, true);
    let cell = IVec3::new(8, 90, 8);
    world.ensure(IVec2::ZERO);
    for face in 0u32..6 {
        let up = match face {
            4 => Vec3::NEG_Z,
            5 => Vec3::Z,
            _ => Vec3::Y,
        };
        for on in [false, true] {
            world.edit(cell, 141 | (face << 15) | (u32::from(on) << 14));
            let mesh = block_mesh(&world, cell);
            let Some(Float32x3(pos)) = mesh.attribute(Mesh::ATTRIBUTE_POSITION) else {
                panic!("missing switch positions");
            };
            let Some(Float32x2(uv)) = mesh.attribute(Mesh::ATTRIBUTE_UV_0) else {
                panic!("missing switch UVs");
            };
            for ((p, uv), vertex) in pos[24..28].iter().zip(&uv[24..28]).zip(tip) {
                assert_eq!(uv, vertex);
                let offset = Vec3::from(*p) - cell.as_vec3() - Vec3::splat(0.5);
                assert_eq!(offset.dot(up) > 0., on);
            }
        }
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

pub(crate) const NORMALS: [IVec3; 6] = [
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
    if !sc_world::shapes::ladders::face_transparent(value, face).unwrap_or(true) {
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
    LinearRgba::from(lit_srgb(color, intensity)).to_f32_array()
}
fn lit_srgb(color: [f32; 4], intensity: f32) -> Srgba {
    let c = Color::linear_rgba(color[0], color[1], color[2], color[3]).to_srgba();
    if intensity >= 1. {
        return c;
    }
    let scale = |v: f32| (v * intensity * 255.).floor() / 255.;
    Srgba::new(scale(c.red), scale(c.green), scale(c.blue), c.alpha)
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
                crate::draw_models::atlas_model_uv([v[3], v[4]])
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
    let mesh = chunk_mesh_with_layout(world, k, None, MeshLayout::Unified);
    (mesh.opaque.finish(), mesh.lamps)
}

#[derive(Clone, Copy)]
pub(crate) enum MeshLayout<'a> {
    Unified,
    Terrain(&'a SurfaceRoutes),
}

fn chunk_mesh_with_layout<'a>(
    world: &'a Terrain,
    k: IVec2,
    section: Option<i32>,
    layout: MeshLayout<'a>,
) -> BlockMesher<'a> {
    #[cfg(all(target_os = "android", feature = "android-profile"))]
    let cache_light = crate::android_profile::cache_corner_light();
    #[cfg(not(all(target_os = "android", feature = "android-profile")))]
    let cache_light = !cfg!(target_arch = "wasm32");
    terrain_mesh(world, k, None, section, cache_light, layout)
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
    terrain_mesh(
        world,
        key(cell),
        Some(cell),
        Some(cell.y >> 4),
        false,
        MeshLayout::Unified,
    )
    .unified()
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

struct MeshBuilder {
    compact: bool,
    pos: Vec<[f32; 3]>,
    normals: Vec<[f32; 3]>,
    uv: Vec<[f32; 2]>,
    tiles: Vec<[f32; 2]>,
    colors: Vec<[f32; 4]>,
    packed_colors: Vec<[u8; 4]>,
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

    #[inline]
    fn push_color(&mut self, color: [f32; 4], intensity: f32) {
        self.push_color_sway(color, intensity, 0.);
    }

    #[inline]
    fn push_color_sway(&mut self, color: [f32; 4], intensity: f32, sway: f32) {
        if self.compact {
            let mut rgba = lit_srgb(color, intensity).to_u8_array();
            if sway > 0. {
                // Pack sway weight into alpha [128, 255); world_fog restores exact 1.0 alpha.
                rgba[3] = (255. - sway.clamp(0., 1.) * 127.).round() as u8;
            } else {
                debug_assert!(
                    rgba[3] < 128 || rgba[3] == 255,
                    "terrain alpha {} collides with reserved sway range [128, 255)",
                    rgba[3]
                );
            }
            self.packed_colors.push(rgba);
        } else {
            self.colors.push(lit_color(color, intensity));
        }
    }

    fn push_double_sided_quad(
        &mut self,
        slot: u32,
        verts: [(Vec3, f32, f32, [f32; 4], f32, f32); 4],
    ) {
        let base = self.pos.len() as u32;
        for (p, u, v, tint, lum, sway) in verts {
            self.pos.push(p.to_array());
            self.uv.push(sc_world::fluids::atlas_uv(slot, u, v, false));
            self.push_color_sway(tint, lum, sway);
        }
        self.indices
            .extend([0, 1, 2, 0, 2, 3, 0, 2, 1, 0, 3, 2].map(|i| base + i));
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
                ATTRIBUTE_PACKED_COLOR,
                bevy::mesh::VertexAttributeValues::Unorm8x4(self.packed_colors),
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

fn terrain_mesh<'a>(
    world: &'a Terrain,
    k: IVec2,
    cell: Option<IVec3>,
    section: Option<i32>,
    cache_light: bool,
    layout: MeshLayout<'a>,
) -> BlockMesher<'a> {
    let mut output = BlockMesher::new(world, layout);
    let visible = |id| !matches!(id, 0 | 104 | 120 | sc_world::treasure::GENERATOR);
    let shaft = |coordinate: Option<i32>| coordinate.map_or(0..16, |n| (n & 15)..(n & 15) + 1);
    let sections = world.chunks[&k]
        .matching_sections(visible)
        .filter(|&sy| section.is_none_or(|s| s == sy));
    let common_opaque_cube = |id| matches!(id, 1..=4 | 6..=8);
    // Adjacent faces share corner samples. Every face touches only its two Z planes.
    const LIGHT_PLANE: usize = 17 * 17 * 6;
    let mut corner_light = cache_light.then(|| vec![u8::MAX; 2 * LIGHT_PLANE]);
    for sy in sections {
        let base = (sy * 16) as usize;
        if let Some(light) = &mut corner_light {
            light.fill(u8::MAX);
        }
        let corner_level =
            |cache: &mut Option<Vec<u8>>, x: usize, y: usize, z: usize, face: usize| {
                let read = || {
                    crate::vertex_light::level(
                        world,
                        IVec3::new(k.x * 16 + x as i32, y as i32, k.y * 16 + z as i32),
                        face,
                    )
                };
                if let Some(light) = cache {
                    let cached = &mut light[(z % 2) * LIGHT_PLANE + (x * 17 + y - base) * 6 + face];
                    if *cached == u8::MAX {
                        *cached = read();
                    }
                    *cached
                } else {
                    read()
                }
            };
        for z in shaft(cell.map(|p| p.z)) {
            if let Some(light) = &mut corner_light {
                light[((z as usize + 1) % 2) * LIGHT_PLANE..][..LIGHT_PLANE].fill(u8::MAX);
            }
            for x in shaft(cell.map(|p| p.x)) {
                let col = world.chunks[&k].section_column(sy, x, z);
                // Borrow the neighboring columns once per shaft; the mesher has a one-chunk halo.
                let neighbors: [[u16; 16]; 4] = std::array::from_fn(|i| {
                    let d = NORMALS[i];
                    let p = IVec3::new(k.x * 16 + x + d.x, 0, k.y * 16 + z + d.z);
                    world
                        .chunks
                        .get(&key(p))
                        .map_or([0; 16], |c| c.section_column(sy, p.x, p.z))
                });
                for (ly, &id) in col.iter().enumerate() {
                    let y = base + ly;
                    if cell.is_some_and(|p| p.y as usize != y) {
                        continue;
                    }
                    if !visible(id) {
                        continue;
                    }
                    if common_opaque_cube(id)
                        && (1..15).contains(&ly)
                        && common_opaque_cube(col[ly - 1])
                        && common_opaque_cube(col[ly + 1])
                        && neighbors
                            .iter()
                            .all(|column| common_opaque_cube(column[ly]))
                    {
                        continue;
                    }
                    let data = world.chunks[&k].data(x, y as i32, z);
                    let value = u32::from(id) | (data << 14);

                    let local = IVec3::new(x, y as i32, z);
                    let cell = local + IVec3::new(k.x * 16, 0, k.y * 16);
                    let neighbor = |face: usize| {
                        let next = match face {
                            4 if ly == 15 => world.get(cell + IVec3::Y),
                            4 => col[ly + 1],
                            5 if y == 0 => 1,
                            5 if ly == 0 => world.get(cell - IVec3::Y),
                            5 => col[ly - 1],
                            i => neighbors[i][ly],
                        };
                        if sc_world::shapes::block(next).is_some()
                            || sc_world::fluids::max_level(next).is_some()
                            || crate::leaves::supported(u32::from(next))
                            || next == 86
                        {
                            world.value(cell + NORMALS[face])
                        } else {
                            u32::from(next)
                        }
                    };
                    output.emit(
                        cell,
                        local.as_vec3(),
                        value,
                        |p| world.value(p),
                        neighbor,
                        |delta, face| {
                            let p = local + delta;
                            corner_level(
                                &mut corner_light,
                                p.x as usize,
                                p.y as usize,
                                p.z as usize,
                                face,
                            )
                        },
                    );
                }
            }
        }
    }
    output
}

pub(crate) struct BlockMesher<'a> {
    world: &'a Terrain,
    opaque: MeshBuilder,
    cutout: MeshBuilder,
    plugins: Vec<(LayerId, MeshBuilder)>,
    layout: MeshLayout<'a>,
    lamps: Vec<(IVec3, u8, u8)>,
    light: [f32; 16],
}
impl<'a> BlockMesher<'a> {
    pub(crate) fn new(world: &'a Terrain, layout: MeshLayout<'a>) -> Self {
        let compact = matches!(layout, MeshLayout::Terrain(_));
        Self {
            world,
            opaque: MeshBuilder::new(compact),
            cutout: MeshBuilder::new(compact),
            plugins: Vec::new(),
            layout,
            lamps: Vec::new(),
            light: sc_world::lighting::intensity_table(dark_area_brightness()),
        }
    }
    pub(crate) fn unified(self) -> Mesh {
        self.opaque.finish()
    }

    fn finish(self) -> ChunkMesh {
        let layers = [
            (LayerId::Opaque, self.opaque),
            (LayerId::Cutout, self.cutout),
        ]
        .into_iter()
        .chain(self.plugins)
        .filter(|(_, builder)| !builder.indices.is_empty())
        .map(|(id, builder)| (id, builder.finish()))
        .collect();
        ChunkMesh {
            layers,
            lamps: self.lamps,
        }
    }

    fn output(&mut self, cutout: bool) -> &mut MeshBuilder {
        if self.opaque.compact && cutout {
            &mut self.cutout
        } else {
            &mut self.opaque
        }
    }

    fn plugin(&mut self, id: u8) -> &mut MeshBuilder {
        let layer = if id == layers::PACK_WATER_ROUTE {
            LayerId::PackWater
        } else {
            LayerId::Plugin(id)
        };
        let index = self
            .plugins
            .iter()
            .position(|(key, _)| *key == layer)
            .unwrap_or_else(|| {
                self.plugins.push((layer, MeshBuilder::new(true)));
                self.plugins.len() - 1
            });
        &mut self.plugins[index].1
    }

    pub(crate) fn emit(
        &mut self,
        cell: IVec3,
        origin: Vec3,
        value: u32,
        read: impl Fn(IVec3) -> u32,
        neighbor: impl Fn(usize) -> u32,
        mut corner_level: impl FnMut(IVec3, usize) -> u8,
    ) {
        let world = self.world;
        let compact = self.opaque.compact;
        if let MeshLayout::Terrain(routes) = self.layout
            && routes.scene_values.contains(&value)
        {
            return;
        }

        let id = (value & 1023) as u16;
        let data = value >> 14;
        let light = self.light;
        let sample_light = |level: u8| light[usize::from(level.min(15))];
        let mut cell_corners = || -> [[[[f32; 2]; 2]; 2]; 6] {
            let emitted = sc_world::lighting::emitted(value);
            std::array::from_fn(|face| {
                std::array::from_fn(|dx| {
                    std::array::from_fn(|dy| {
                        std::array::from_fn(|dz| {
                            sample_light(
                                corner_level(IVec3::new(dx as i32, dy as i32, dz as i32), face)
                                    .max(emitted),
                            )
                        })
                    })
                })
            })
        };
        if crate::wire_geometry::supported(value) {
            let out = self.output(true);
            let wire = crate::wire_geometry::generate(world, cell, value, &read);
            let offset = out.pos.len() as u32;
            for v in wire.vertices {
                out.pos
                    .push((v.position - cell.as_vec3() + origin).to_array());
                if !compact {
                    out.normals.push(v.normal);
                }
                out.uv.push(v.uv);
                out.push_color(v.color, 1.);
            }
            for tri in wire.indices.chunks_exact(3) {
                out.indices
                    .extend([tri[0] + offset, tri[2] + offset, tri[1] + offset]);
            }
            if id == 133 {
                return;
            }
        }
        if id == 139 && sc_electric::electricity::intensity(value) > 0 && data & 7 < 6 {
            self.lamps.push((
                cell,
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
                sc_world::block_updates::door((read(cell + IVec3::Y) & 1023) as u16)
                    .then(|| door_transform(data))
            };
            if let Some((center, rotation, scale)) = pose
                && let Some(model) = crate::draw_models::model(u32::from(id))
            {
                let out = self.output(true);
                let geometry = model.geometry(crate::draw_models::Mode::Third);
                let origin = origin + center;
                let light = sample_light(world.display_light_at(cell));
                let order = if scale.x < 0. { [0, 1, 2] } else { [0, 2, 1] };
                for tri in geometry.indices.chunks_exact(3) {
                    let vertices = order.map(|i| geometry.vertices[tri[i] as usize]);
                    let points = vertices
                        .map(|v| origin + rotation * (Vec3::from_array(v.position) * scale));
                    let [a, b, c] = points;
                    let normal = (b - a).cross(c - a).normalize_or_zero();
                    let intensity = light * FACE_SHADE[nearest_face(normal)];
                    for (point, vertex) in points.into_iter().zip(vertices) {
                        out.indices.push(out.pos.len() as u32);
                        out.pos.push(point.to_array());
                        if !compact {
                            out.normals.push(normal.to_array());
                        }
                        out.uv.push(vertex.uv);
                        out.push_color([1.; 4], intensity);
                    }
                }
            }
            return;
        }
        if id == 86
            && let Some(model) = crate::draw_models::model(86)
        {
            let out = self.output(true);
            let geometry = model.geometry(crate::draw_models::Mode::Third);
            let face = sc_world::shapes::spike_face(value);
            let rotation = Quat::from_rotation_arc(Vec3::Y, NORMALS[face].as_vec3());

            let corners = cell_corners();
            let retracted = data & 1 != 0;
            for tri in geometry.indices.chunks_exact(3) {
                let vertices = [tri[0], tri[2], tri[1]].map(|i| geometry.vertices[i as usize]);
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
                    out.pos.push((origin + local_pos).to_array());
                    if !compact {
                        out.normals.push(NORMALS[tri_face].as_vec3().to_array());
                    }
                    out.uv.push(v.uv);
                    let [r, g, b, a] = v.color;
                    let color = Color::srgba_u8(r, g, b, a).to_linear().to_f32_array();
                    out.push_color(color, light);
                }
            }
            return;
        }
        let fluid_surface = sc_world::fluids::max_level(id).and_then(|_| {
            sc_world::fluids::surface_shape(std::array::from_fn(|i| {
                read(cell + IVec3::new((i % 3) as i32 - 1, 0, (i / 3) as i32 - 1))
            }))
        });
        if let Some(shape) = sc_world::shapes::variant(value) {
            let natural_tint = self.natural_tint();
            let out = self.output(!matches!(id, 226 | 229));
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

            let corners = (!matches!(id, 131 | 244)).then(cell_corners);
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
                    crate::draw_models::atlas_model_uv([v[3], v[4]])
                });
                let appearance = sc_world::shapes::electric::appearance(value, i);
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
                    let tint = terrain_tint_at(world, cell, 8, true, natural_tint);
                    [
                        tint[0] * base_color[0],
                        tint[1] * base_color[1],
                        tint[2] * base_color[2],
                        base_color[3],
                    ]
                } else {
                    base_color
                };
                let emissive = appearance.map_or(shape.emissive.get(i) == Some(&true), |a| a.1);
                let intensity = if emissive {
                    1.
                } else {
                    let light = corners.as_ref().map_or_else(
                        || sample_light(world.light_at(cell)),
                        |c| crate::vertex_light::trilinear(c[face], Vec3::new(v[0], v[1], v[2])),
                    );
                    let shade = if appearance.is_none() && baked_color.is_none() {
                        FACE_SHADE[face]
                    } else {
                        1.
                    };
                    light * shade
                };
                out.push_color(color, intensity);
            }
            for tri in shape.indices.chunks_exact(3) {
                let a = shape.vertices[tri[0] as usize];
                let b = shape.vertices[tri[1] as usize];
                let c = shape.vertices[tri[2] as usize];
                let face = a[5] as usize;
                let axis = [2, 0, 2, 0, 1, 1][face];
                let plane = if matches!(face, 0 | 1 | 4) { 1. } else { 0. };
                let boundary = [a, b, c].iter().all(|v| (v[axis] - plane).abs() < 0.00001);
                if boundary && occludes(read(cell + NORMALS[face]), OPPOSITE[face], id) {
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
            if matches!(id, 152 | 182 | 185 | 253 | 254) {
                led::emit(out, origin, value);
            }
            if fluid_surface.is_none()
                && (!matches!(id, 131 | 244) || (data & 7 == 0) || (data & 8 != 0 && data & 7 != 7))
            {
                return;
            }
        }
        let pumpkin = matches!(id, 131 | 244);
        let (lush_foliage, leaf_sprigs, natural_tint) = match self.layout {
            MeshLayout::Terrain(routes) => {
                (routes.lush_foliage, routes.leaf_sprigs, routes.natural_tint)
            }
            MeshLayout::Unified => (false, false, false),
        };
        if id == 197 {
            let out = self.output(true);
            let face = (data & 3) as usize;

            let tint = terrain_tint_at(world, cell, 197, true, natural_tint);
            let intensity = sample_light(world.display_light_at(cell)) * FACE_SHADE[OPPOSITE[face]];
            let base = out.pos.len() as u32;
            for (i, corner) in CORNERS[face].iter().enumerate() {
                // Separate the ivy from its support plane.
                let p =
                    origin + IVec3::from_array(*corner).as_vec3() - NORMALS[face].as_vec3() / 1024.;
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
                out.push_color(tint, intensity);
            }
            out.indices
                .extend([0, 1, 2, 2, 1, 0, 2, 3, 0, 0, 3, 2].map(|i| base + i));
            return;
        }

        let fixed = fixed_material(value, cell, natural_tint, || world.climate_at(cell));
        let plant = pumpkin || sc_world::raycast::cross(id);
        let water_plant = matches!(id, 232 | 233);
        let cube_is_opaque = !plant
            && !water_plant
            && fluid_surface.is_none()
            && !crate::leaves::supported(value)
            && !matches!(id, 17 | 44 | 60 | 61 | 168 | 208 | 261)
            && world.collidable[id as usize]
            && !sc_world::lighting::block(value).transparent;
        let route = match self.layout {
            MeshLayout::Unified => 0,
            MeshLayout::Terrain(routes) if fluid_surface.is_some() => routes.fluid[id as usize],
            MeshLayout::Terrain(routes) => routes.cube[id as usize],
        };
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
            let neighbor_value = neighbor(face);
            let next = (neighbor_value & 1023) as u16;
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
            let out = if !plant && route != 0 {
                self.plugin(route)
            } else {
                self.output(!cube_is_opaque)
            };
            let offset = out.pos.len() as u32;
            let (slot, tint) = fixed.unwrap_or_else(|| {
                face_material(
                    &world.tiles,
                    value,
                    face,
                    plant,
                    fluid_surface.map(|s| s.texture_offset),
                    |id, top| terrain_tint_at(world, cell, id, top, natural_tint),
                )
            });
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
                    origin.x + dx as f32,
                    origin.y + dy as f32 * height,
                    origin.z + dz as f32,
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
                if pumpkin && (if face == 0 { cell.x } else { cell.z }) & 1 != 0 {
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
                    corner_level(IVec3::new(dx, dy, dz), face)
                }
                .max(sc_world::lighting::emitted(value));
                let vertex_tint = if id == 8 && face == 4 {
                    terrain_tint_at(world, cell + IVec3::new(dx, 0, dz), id, true, natural_tint)
                } else {
                    tint
                };
                let root_ao = if lush_foliage && plant && !pumpkin && dy == 0 {
                    ROOT_AO
                } else {
                    1.
                };
                let sway = if !lush_foliage {
                    0.
                } else if plant {
                    if dy == 1 { 0.85 } else { 0. }
                } else if crate::leaves::supported(value) {
                    0.45
                } else {
                    0.
                };
                out.push_color_sway(vertex_tint, sample_light(level) * face_factor * root_ao, sway);
            }
            let tris = if !plant && matches!(face, 1 | 2 | 4) {
                // The diagonal also controls interpolation across non-planar fluid tops.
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
        if lush_foliage {
            self.emit_lush_foliage(
                cell,
                origin,
                value,
                leaf_sprigs,
                &neighbor,
                &mut corner_level,
            );
        }
    }

    fn emit_lush_foliage(
        &mut self,
        cell: IVec3,
        origin: Vec3,
        value: u32,
        leaf_sprigs: bool,
        neighbor: &impl Fn(usize) -> u32,
        corner_level: &mut impl FnMut(IVec3, usize) -> u8,
    ) {
        let id = (value & 1023) as u16;
        let data = value >> 14;
        let world = self.world;
        let light_table = self.light;
        let sample_light = |level: u8| light_table[usize::from(level.min(15))];
        let pad = 0.002;
        let cell_hash = sc_core::noise::hash(
            (cell.x as u32)
                .wrapping_mul(73_856_093)
                .wrapping_add((cell.y as u32).wrapping_mul(19_349_663))
                .wrapping_add((cell.z as u32).wrapping_mul(83_492_791)),
        );
        let unit = |shift: u32| ((cell_hash >> shift) & 255) as f32 / 255.;

        // (A) Short lawn grass tufts & (B) overhanging cliff-edge grass skirts on open grass blocks.
        if id == 8 && data == 0 {
            let above = neighbor(4);
            let above_id = (above & 1023) as u16;
            let open_top = !occludes(above, 5, 8) && sc_world::fluids::max_level(above_id).is_none();
            if above == 0 && (cell_hash & 255) >= 46 {
                let cx = 0.33 + 0.34 * unit(8);
                let cz = 0.33 + 0.34 * unit(16);
                let yaw = unit(24) * std::f32::consts::PI;
                let half_w = 0.31 + 0.07 * unit(4);
                let height = 0.38 + 0.14 * unit(12);
                let tint = terrain_tint_at(world, cell, 8, true, self.natural_tint());
                let intensity = sample_light(world.light_at(cell + IVec3::Y)) * 0.96;
                let out = self.output(true);
                let center = origin + Vec3::new(cx, 1., cz);
                for q in 0..2 {
                    let a = yaw + q as f32 * std::f32::consts::FRAC_PI_2;
                    let dir = Vec3::new(a.cos(), 0., a.sin()) * half_w;
                    out.push_double_sided_quad(
                        84,
                        [
                            (center - dir, pad, 1. - pad, tint, intensity * ROOT_AO, 0.),
                            (center + dir, 1. - pad, 1. - pad, tint, intensity * ROOT_AO, 0.),
                            (center + dir + Vec3::Y * height, 1. - pad, pad, tint, intensity, 0.72),
                            (center - dir + Vec3::Y * height, pad, pad, tint, intensity, 0.72),
                        ],
                    );
                }
            }
            if open_top {
                let out_dist = 0.30 + 0.06 * unit(20);
                let drop = 0.46 + 0.08 * unit(6);
                let natural_tint = self.natural_tint();
                for face in 0..4 {
                    let n_id = (neighbor(face) & 1023) as u16;
                    if n_id != 0 && !sc_world::raycast::cross(n_id) {
                        continue;
                    }
                    let c3 = CORNERS[face][3];
                    let c2 = CORNERS[face][2];
                    let n = NORMALS[face].as_vec3();
                    let r0 = origin + IVec3::from_array(c3).as_vec3() + n * 0.008;
                    let r1 = origin + IVec3::from_array(c2).as_vec3() + n * 0.008;
                    let t0 = r0 + n * out_dist - Vec3::Y * drop;
                    let t1 = r1 + n * out_dist - Vec3::Y * drop;
                    let tint0 = terrain_tint_at(world, cell + IVec3::new(c3[0], 0, c3[2]), 8, true, natural_tint);
                    let tint1 = terrain_tint_at(world, cell + IVec3::new(c2[0], 0, c2[2]), 8, true, natural_tint);
                    let l0 = sample_light(corner_level(IVec3::new(c3[0], 1, c3[2]), face));
                    let l1 = sample_light(corner_level(IVec3::new(c2[0], 1, c2[2]), face));
                    self.output(true).push_double_sided_quad(
                        84,
                        [
                            (r0, pad, 1. - pad, tint0, l0 * 0.88, 0.),
                            (r1, 1. - pad, 1. - pad, tint1, l1 * 0.88, 0.),
                            (t1, 1. - pad, pad, tint1, l1 * 0.76, 0.55),
                            (t0, pad, pad, tint0, l0 * 0.76, 0.55),
                        ],
                    );
                }
            }
            return;
        }

        // (C) Bushy 3D protruding leaf sprigs on exposed non-winter leaf cubes.
        if leaf_sprigs
            && crate::leaves::supported(value)
            && (!crate::leaves::deciduous(value) || ((value >> 17) & 3) != 2)
        {
            let (mut sum, mut count) = (0u32, 0u32);
            for (f, &normal) in NORMALS.iter().enumerate() {
                if (neighbor(f) & 1023) == 0 {
                    sum += u32::from(world.light_at(cell + normal));
                    count += 1;
                }
            }
            if count == 0 {
                return;
            }
            let sprig_slot = match crate::leaves::tile(value) {
                52 => 123,
                107 => 139,
                _ => 155,
            };
            let natural_tint = self.natural_tint();
            let base_tint = world
                .climate_at(cell)
                .map_or([1.; 4], |(t, h)| {
                    terrain_tint_color(id, t, h, cell.y, true, natural_tint)
                });
            let tint = crate::leaves::color(value, base_tint, Some(cell));
            let intensity = sample_light((sum / count) as u8) * 0.90;
            let yaw = unit(8) * std::f32::consts::TAU;
            let center = origin + Vec3::splat(0.5);
            let half = 0.72;
            let out = self.output(true);
            for (angle_y, tilt_x) in [(yaw, 0.38_f32), (yaw + std::f32::consts::FRAC_PI_2, -0.38_f32)] {
                let rot = Quat::from_rotation_y(angle_y) * Quat::from_rotation_x(tilt_x);
                let right = rot * Vec3::X * half;
                let up = rot * Vec3::Y * half;
                out.push_double_sided_quad(
                    sprig_slot,
                    [
                        (center - right - up, pad, 1. - pad, tint, intensity * 0.86, 0.90),
                        (center + right - up, 1. - pad, 1. - pad, tint, intensity * 0.86, 0.90),
                        (center + right + up, 1. - pad, pad, tint, intensity, 0.90),
                        (center - right + up, pad, pad, tint, intensity, 0.90),
                    ],
                );
            }
        }
    }

    #[inline]
    fn natural_tint(&self) -> bool {
        match self.layout {
            MeshLayout::Terrain(routes) => routes.natural_tint,
            MeshLayout::Unified => false,
        }
    }
}

const ROOT_AO: f32 = 0.68;

pub(super) fn uses_natural_tint(id: u16) -> bool {
    matches!(id, 8 | 12 | 13 | 14 | 19 | 87 | 174 | 197 | 225 | 256 | 261 | 263)
}

/// Natural vegetation biome palette aligned with realistic forest colors (leaves `sc_world` untouched).
pub(crate) fn natural_tint_srgb(id: u16, t: u8, h: u8, y: i32, top: bool) -> [u8; 3] {
    let colors = match (id, top) {
        (8, true) | (19, _) => [
            [136, 162, 148],
            [178, 171, 102],
            [136, 162, 148],
            [124, 173, 90],
        ],
        (12, _) => [[100, 144, 114], [156, 152, 76], [100, 144, 114], [88, 138, 67]],
        (13, _) => [[98, 154, 104], [160, 128, 72], [96, 164, 108], [118, 162, 86]],
        (14, _) => [[92, 132, 126], [126, 146, 78], [92, 132, 126], [66, 112, 78]],
        (225, _) => [[88, 124, 134], [118, 136, 80], [86, 124, 134], [62, 106, 74]],
        (256, _) => [
            [132, 158, 146],
            [148, 158, 140],
            [132, 158, 140],
            [126, 164, 118],
        ],
        (263, _) => [[98, 154, 104], [160, 128, 72], [92, 158, 102], [112, 158, 84]],
        (197, _) => [[96, 136, 120], [152, 146, 76], [96, 136, 120], [78, 126, 62]],
        _ => return sc_world::terrain::tint_srgb(id, t, h, y, top),
    };
    let adjustment = (if y > 64 {
        -0.0008 * ((y - 64) * (y - 64)) as f32
    } else {
        0.1 * (64 - y) as f32
    })
    .round_ties_even() as i32;
    let t = ((t as i32 + adjustment) as f32 / 8.).clamp(0., 1.);
    let h = ((h as f32 - 4.) / 10.).clamp(0., 1.);
    std::array::from_fn(|i| {
        let a = (colors[0][i] as f32 + (colors[1][i] - colors[0][i]) as f32 * t) as u8;
        let b = (colors[2][i] as f32 + (colors[3][i] - colors[2][i]) as f32 * t) as u8;
        (a as f32 + (b as f32 - a as f32) * h) as u8
    })
}

fn terrain_tint_color(id: u16, t: u8, h: u8, y: i32, top: bool, natural: bool) -> [f32; 4] {
    if !natural {
        return sc_world::terrain::tint_color(id, t, h, y, top);
    }
    let [r, g, b] = natural_tint_srgb(id, t, h, y, top);
    Color::srgb_u8(r, g, b).to_linear().to_f32_array()
}

fn terrain_tint_at(world: &Terrain, cell: IVec3, id: u16, top: bool, natural: bool) -> [f32; 4] {
    if !natural {
        return world.tint_at(cell, id, top);
    }
    world.climate_at(cell).map_or([1.; 4], |(t, h)| {
        terrain_tint_color(id, t, h, cell.y, top, true)
    })
}

fn fixed_material(
    value: u32,
    cell: IVec3,
    natural_tint: bool,
    climate: impl FnOnce() -> Option<(u8, u8)>,
) -> Option<(u32, [f32; 4])> {
    let id = (value & 1023) as u16;
    match id {
        131 | 244 => Some(if value >> 14 & 7 == 7 {
            (11, Color::srgb_u8(160, 160, 160).to_linear().to_f32_array())
        } else {
            (28, [1.; 4])
        }),
        204 => {
            let (t, h) = climate()?;
            let spec =
                sc_world::block_properties::debris(value, cell.as_vec3(), 1., t.into(), h.into())?;
            let [r, g, b, a] = spec.color;
            Some((
                spec.slot as u32,
                Color::srgba_u8(r, g, b, a).to_linear().to_f32_array(),
            ))
        }
        _ if crate::leaves::supported(value) => {
            let tint = climate().map_or([1.; 4], |(t, h)| {
                terrain_tint_color(id, t, h, cell.y, true, natural_tint)
            });
            Some((
                crate::leaves::tile(value),
                crate::leaves::color(value, tint, Some(cell)),
            ))
        }
        _ => sc_world::block_properties::terrain_paint(value),
    }
}

fn face_material<T>(
    tiles: &[u8; 1024],
    value: u32,
    face: usize,
    plant: bool,
    fluid: Option<i32>,
    tint: impl FnOnce(u16, bool) -> T,
) -> (u32, T) {
    let slot = match value & 1023 {
        232 if plant => 104,
        233 if plant => 105,
        _ => {
            let base = face_slot(tiles, value, face);
            match fluid {
                Some(offset) if face == 4 => base.wrapping_add_signed(offset),
                Some(_) if face < 4 => base + 16,
                _ => base,
            }
        }
    };
    (slot, tint(tint_id(value, fluid.is_some()), face == 4))
}

pub fn face_slot(tiles: &[u8; 1024], value: u32, face: usize) -> u32 {
    let id = (value & 1023) as u16;
    let data = value >> 14;
    match id {
        8 if data != 0 && face < 4 => 68,
        _ if let Some(bark) = wood_bark_tile(id) => {
            let cut = match data & 3 {
                0 => face >= 4,
                1 => face == 0 || face == 2,
                _ => face == 1 || face == 3,
            };
            if cut { 21 } else { bark }
        }
        17 if face == 5 => 4,
        17 => 212,
        19 => 85,
        119 => [56, 72, 73, 73, 72, 110]
            .get(data as usize)
            .copied()
            .unwrap_or(56),
        168 if face != 4 => 2,
        168 if data & 2 != 0 => 53,
        168 => 37,
        216 if face == (data & 7) as usize => 59,
        216 => 42,
        174 => rye_tile(value),
        204 => 30,
        8 => tile(id, face),
        45 => sc_world::chest::face_texture(value, face),
        _ if sc_electric::wire_through::supported(value) => {
            sc_electric::wire_through::tile(value, face)
        }
        _ => tiles[id as usize] as u32,
    }
}

fn tint_id(value: u32, fluid: bool) -> u16 {
    match (value & 1023) as u16 {
        id if fluid && sc_world::fluids::is_water(id) => 18,
        174 if value >> 14 & 8 != 0 => 19,
        261 => 12,
        id => id,
    }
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
fn fire_mesh(world: &Terrain, k: IVec2, points: impl Iterator<Item = IVec3>) -> Option<Mesh> {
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
    if indices.is_empty() {
        return None;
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

#[derive(Default)]
struct ChunkMesh {
    layers: Vec<(LayerId, Mesh)>,
    lamps: Vec<(IVec3, u8, u8)>,
}

impl ChunkMesh {
    #[cfg(test)]
    fn mesh(&self, layer: LayerId) -> Option<&Mesh> {
        self.layers
            .iter()
            .find(|(id, _)| *id == layer)
            .map(|(_, mesh)| mesh)
    }

    fn build(
        world: &Terrain,
        key: IVec2,
        sy: i32,
        fires: &[IVec3],
        routes: &SurfaceRoutes,
    ) -> Self {
        #[cfg(all(target_os = "android", feature = "android-profile"))]
        let _profile = bevy::render::android_profile::Section::enter(c"SCB build chunk mesh");
        let mut chunk =
            chunk_mesh_with_layout(world, key, Some(sy), MeshLayout::Terrain(routes)).finish();
        if let Some(fire) = fire_mesh(world, key, fires.iter().copied().filter(|p| p.y >> 4 == sy))
        {
            chunk.layers.push((LayerId::Fire, fire));
        }
        chunk
    }
}

struct MeshBatch {
    sections: Vec<i32>,
    parts: BTreeMap<i32, ChunkMesh>,
}

// Four sections share a ground mesh. A partial edit must rebuild the whole
// band, including when it removes the last block in a section.
fn mesh_band(sy: i32) -> i32 {
    sy & !3
}

impl MeshBatch {
    fn replaces(sections: &[i32], sy: i32) -> bool {
        sections.is_empty() || sections.iter().any(|&s| mesh_band(s) == mesh_band(sy))
    }

    fn build(world: &Terrain, k: IVec2, sections: &[i32], routes: &SurfaceRoutes) -> Self {
        let mut parts = BTreeMap::<i32, ChunkMesh>::new();
        let fires = world.chunks[&k].positions_of(104);
        for sy in world.chunks[&k]
            .matching_sections(|_| true)
            .filter(|&sy| Self::replaces(sections, sy))
        {
            let chunk = ChunkMesh::build(world, k, sy, &fires, routes);
            if !chunk.lamps.is_empty() {
                parts.entry(sy).or_default().lamps = chunk.lamps;
            }
            for (id, mesh) in chunk.layers {
                // Other layers can be blended and need their own depth sort keys.
                let key = match id {
                    LayerId::Opaque | LayerId::Cutout => mesh_band(sy),
                    _ => sy,
                };
                let layers = &mut parts.entry(key).or_default().layers;
                if let Some((_, existing)) = layers.iter_mut().find(|(layer, _)| *layer == id) {
                    if let Err(error) = existing.merge(&mesh) {
                        unreachable!("inconsistent {id:?} terrain mesh layout: {error}");
                    }
                } else {
                    layers.push((id, mesh));
                }
            }
        }
        Self {
            sections: sections.to_vec(),
            parts,
        }
    }
}
enum MeshJob {
    Local(Task<MeshBatch>),
    #[cfg(all(target_arch = "wasm32", feature = "web-preview"))]
    Worker(web_mesh::Job),
}

impl MeshJob {
    fn poll(&mut self) -> Option<Result<MeshBatch, ()>> {
        match self {
            Self::Local(task) => check_ready(task).map(Ok),
            #[cfg(all(target_arch = "wasm32", feature = "web-preview"))]
            Self::Worker(job) => job.poll(),
        }
    }
}

#[derive(Default)]
struct MeshJobs(HashMap<IVec2, (Vec<i32>, MeshJob)>);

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
    let chunk = ChunkMesh::build(&world, IVec2::ZERO, 5, &[], &SurfaceRoutes::default());
    let opaque = chunk.mesh(LayerId::Opaque).unwrap();
    let cutout = chunk.mesh(LayerId::Cutout).unwrap();
    assert_eq!(
        opaque.count_vertices(),
        24,
        "opaque cube has 6 faces * 4 verts"
    );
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
fn lush_foliage_emits_lawn_tufts_edge_skirts_and_sway_without_affecting_default_routes() {
    let mut world = Terrain::new(42, true);
    world
        .chunks
        .insert(IVec2::ZERO, sc_world::terrain::Chunk::empty());
    world.edit(IVec3::new(4, 90, 4), 3); // granite
    // Pick a grass cell whose deterministic hash always spawns a short lawn tuft.
    let grass_cell = (2..12)
        .map(|x| IVec3::new(x, 90, 8))
        .find(|c| {
            let h = sc_core::noise::hash(
                (c.x as u32)
                    .wrapping_mul(73_856_093)
                    .wrapping_add((c.y as u32).wrapping_mul(19_349_663))
                    .wrapping_add((c.z as u32).wrapping_mul(83_492_791)),
            );
            (h & 255) >= 46
        })
        .unwrap();
    world.edit(grass_cell, 8);
    world.edit(IVec3::new(10, 90, 12), 13); // exposed birch leaves

    let vanilla = ChunkMesh::build(&world, IVec2::ZERO, 5, &[], &SurfaceRoutes::default());
    let (combined, _) = chunk_mesh(&world, IVec2::ZERO);
    let vanilla_opaque = vanilla.mesh(LayerId::Opaque).unwrap();
    let vanilla_cutout = vanilla.mesh(LayerId::Cutout).unwrap();
    let mesh_verts = |m: &Mesh| -> Vec<([i32; 3], [i32; 2])> {
        let Some(bevy::mesh::VertexAttributeValues::Float32x3(pos)) =
            m.attribute(Mesh::ATTRIBUTE_POSITION)
        else {
            panic!("missing positions");
        };
        let Some(bevy::mesh::VertexAttributeValues::Float32x2(uv)) =
            m.attribute(Mesh::ATTRIBUTE_UV_0)
        else {
            panic!("missing uvs");
        };
        pos.iter()
            .zip(uv.iter())
            .map(|(p, u)| (p.map(|v| (v * 10000.).round() as i32), u.map(|v| (v * 10000.).round() as i32)))
            .collect()
    };
    let mut split_verts = mesh_verts(vanilla_opaque);
    split_verts.extend(mesh_verts(vanilla_cutout));
    split_verts.sort_unstable();
    let mut combined_verts = mesh_verts(&combined);
    combined_verts.sort_unstable();
    assert_eq!(split_verts, combined_verts);
    assert_eq!(
        vanilla_opaque.indices().unwrap().len() + vanilla_cutout.indices().unwrap().len(),
        combined.indices().unwrap().len()
    );
    for m in [vanilla_opaque, vanilla_cutout] {
        let Some(bevy::mesh::VertexAttributeValues::Unorm8x4(colors)) =
            m.attribute(ATTRIBUTE_PACKED_COLOR)
        else {
            panic!("vanilla missing packed colors");
        };
        assert!(colors.iter().all(|c| c[3] == 255));
    }

    let routes = SurfaceRoutes {
        lush_foliage: true,
        leaf_sprigs: true,
        natural_tint: true,
        ..default()
    };
    let rt = SurfaceRoutes::from_sparse(&routes.sparse());
    assert!(rt.lush_foliage && rt.leaf_sprigs && rt.natural_tint);
    let lush = ChunkMesh::build(&world, IVec2::ZERO, 5, &[], &rt);
    let opaque = lush.mesh(LayerId::Opaque).unwrap();
    let cutout = lush.mesh(LayerId::Cutout).unwrap();
    assert!(
        cutout.count_vertices() > vanilla_cutout.count_vertices(),
        "expected lawn tuft, overhanging grass skirt, and leaf sprig vertices"
    );
    let Some(bevy::mesh::VertexAttributeValues::Unorm8x4(opaque_colors)) =
        opaque.attribute(ATTRIBUTE_PACKED_COLOR)
    else {
        panic!("opaque missing packed colors");
    };
    assert!(opaque_colors.iter().all(|c| c[3] == 255));
    let Some(bevy::mesh::VertexAttributeValues::Float32x3(cutout_pos)) =
        cutout.attribute(Mesh::ATTRIBUTE_POSITION)
    else {
        panic!("cutout missing positions");
    };
    let Some(bevy::mesh::VertexAttributeValues::Float32x2(cutout_uv)) =
        cutout.attribute(Mesh::ATTRIBUTE_UV_0)
    else {
        panic!("cutout missing uvs");
    };
    let Some(bevy::mesh::VertexAttributeValues::Unorm8x4(cutout_colors)) =
        cutout.attribute(ATTRIBUTE_PACKED_COLOR)
    else {
        panic!("cutout missing packed colors");
    };
    // Lawn tuft stays strictly shorter than diggable TallGrassBlock (y = 92.0).
    let max_grass_y = cutout_pos
        .iter()
        .filter(|p| {
            p[0] >= grass_cell.x as f32
                && p[0] <= grass_cell.x as f32 + 1.
                && p[2] >= grass_cell.z as f32
                && p[2] <= grass_cell.z as f32 + 1.
        })
        .map(|p| p[1])
        .fold(0.0f32, f32::max);
    assert!(max_grass_y > 91.2 && max_grass_y <= 91.6, "max_grass_y={max_grass_y}");
    // Cliff edge skirt extends beyond the grass block footprint.
    assert!(cutout_pos.iter().any(|p| {
        p[0] > grass_cell.x as f32 + 1.15 && p[1] > 90.3 && p[1] < 91.0
    }));
    // Birch leaf sprig explicitly samples slot 139.
    let (su0, sv0) = ((139 % 16) as f32 / 16., (139 / 16) as f32 / 16.);
    assert!(cutout_uv.iter().any(|uv| {
        uv[0] > su0 && uv[0] < su0 + 1. / 16. && uv[1] > sv0 && uv[1] < sv0 + 1. / 16.
    }));
    // Sway alpha encoded in [128, 255) on foliage tips.
    assert!(cutout_colors.iter().any(|c| (128..255).contains(&c[3])));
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
    fn collect(&mut self, world: &mut Terrain, region: MeshRange) -> Vec<(IVec2, MeshBatch)> {
        let mut ready = Vec::new();
        self.0.retain(|&k, (_, task)| {
            if !region.contains(k) || world.chunks.get(&k).is_none_or(|c| c.light.is_none()) {
                world.meshing.remove(&k);
                return false;
            }
            let Some(result) = task.poll() else {
                return true;
            };
            // A newer packet can mark the chunk dirty again while this snapshot is meshed.
            world.meshing.remove(&k);
            match result {
                Ok(mesh) if !world.dirty.contains(&k) => ready.push((k, mesh)),
                Ok(mesh) if !mesh.sections.is_empty() => {
                    if let Some(sections) = world.partial.get_mut(&k) {
                        sections.extend(mesh.sections);
                    }
                }
                _ => {
                    world.partial.remove(&k);
                    world.dirty.insert(k);
                }
            }
            false
        });
        ready
    }

    fn queue(&mut self, world: &mut Terrain, region: MeshRange, routes: &Arc<SurfaceRoutes>) {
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
            let Some(job) = web_mesh::Job::start(world, k, routes) else {
                return true;
            };
            world.dirty.remove(&k);
            world.meshing.insert(k);
            let sections: Vec<_> = world.partial.remove(&k).into_iter().flatten().collect();
            self.0.insert(k, (sections, MeshJob::Worker(job)));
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
            let routes = routes.clone();
            let sections: Vec<_> = world.partial.remove(&k).into_iter().flatten().collect();
            let job_sections = sections.clone();
            self.0.insert(
                k,
                (
                    job_sections,
                    MeshJob::Local(
                        AsyncComputeTaskPool::get()
                            .spawn(async move { MeshBatch::build(&snapshot, k, &sections, &routes) }),
                    ),
                ),
            );
        }
    }
}

type StreamStyle<'w> = (
    Res<'w, sc_client::options::Options>,
    ResMut<'w, SurfaceLayers>,
    Res<'w, TerrainOverrides>,
    Option<Res<'w, sc_client::asset_pack::ResourcePacks>>,
    Option<ResMut<'w, Assets<Shader>>>,
    Option<Res<'w, crate::world_texture::WorldAtlas>>,
);

pub fn stream(
    mut commands: Commands,
    (mut client, time): (ResMut<Client>, Res<Time<Real>>),
    (options, mut layers, overrides, packs, mut shaders, atlas): StreamStyle,
    mut world: ResMut<Terrain>,
    mut scene: ResMut<Landscape>,
    (mut meshes, mut terrain_materials): (ResMut<Assets<Mesh>>, ResMut<Assets<TerrainMaterial>>),
    mut displayed: Query<(&MeshTag, &Visibility, Option<&mut VertexLight>)>,
    #[cfg(all(target_os = "android", feature = "android-profile"))] mut last_radius: Local<
        Option<i32>,
    >,
) {
    let fragment = overrides.0.selected(&options.graphics);
    for layer in [LayerId::Opaque, LayerId::Cutout] {
        if let Some(handle) = scene.materials.get(&layer)
            && terrain_materials
                .get(handle)
                .is_some_and(|material| material.key.fragment != fragment)
            && let Some(mut material) = terrain_materials.get_mut(handle)
        {
            material.key.fragment.clone_from(&fragment);
        }
    }
    if let (Some(packs), Some(shaders)) = (packs.as_deref(), shaders.as_deref_mut()) {
        let rev = packs.active.revision();
        if scene.last_pack_revision != Some(rev) {
            scene.last_pack_revision = Some(rev);
            let mut active = None;
            if let Some(path) = packs.active.resolve_water_shader() {
                match water_pack::read_bounded(&path)
                    .and_then(|bytes| water_pack::validate_and_wrap(&bytes))
                {
                    Ok(wrapped) => {
                        let mut shader = Shader::from_wesl(wrapped, "shaders/pack_water.wesl");
                        shader.validate_shader = bevy::shader::ValidateShader::Enabled;
                        // Reuse a single handle/path so pack toggles update in place instead of stranding pipelines.
                        let handle = match &scene.pack_water_shader {
                            Some(existing) => {
                                let _ = shaders.insert(existing.id(), shader);
                                existing.clone()
                            }
                            None => {
                                let created = shaders.add(shader);
                                scene.pack_water_shader = Some(created.clone());
                                created
                            }
                        };
                        active = Some(handle);
                    }
                    Err(err) => {
                        bevy::log::warn!(
                            "Rejecting water shader override '{}'; falling back to built-in water: {err}",
                            path.display()
                        );
                    }
                }
            }
            scene.pack_water_active = active.is_some();
            if let Some(handle) = active
                && let Some(mat_handle) = scene.materials.get(&LayerId::PackWater)
                && let Some(mut mat) = terrain_materials.get_mut(mat_handle)
            {
                mat.key.fragment = Some(handle);
            }
        }
    }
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
    let scene = &mut *scene;
    let atlas_reloading = atlas.as_deref().is_some_and(|a| a.pending_reload);
    let leaf_sprigs = atlas.as_deref().is_some_and(|a| a.has_leaf_sprigs);
    let route_diff = if atlas_reloading {
        None
    } else {
        layers.update(&options.graphics, scene.pack_water_active, leaf_sprigs)
    };
    let brightness_changed = set_dark_area_brightness(options.dark_area_brightness());
    let rebuild = brightness_changed || route_diff.is_some();
    if brightness_changed {
        scene.jobs.0.clear();
        world.meshing.clear();
        world.partial.clear();
        let Terrain { chunks, dirty, .. } = &mut *world;
        for (&k, chunk) in chunks.iter() {
            if region.contains(k) && chunk.light.is_some() {
                dirty.insert(k);
            }
        }
    } else if let Some(mask) = route_diff {
        let Terrain {
            chunks,
            dirty,
            partial,
            meshing,
            ..
        } = &mut *world;
        for (k, (sections, _)) in scene.jobs.0.drain() {
            meshing.remove(&k);
            if !region.contains(k) || chunks.get(&k).is_none_or(|c| c.light.is_none()) {
                continue;
            }
            if sections.is_empty() || !scene.meshes.contains_key(&k) {
                partial.remove(&k);
                dirty.insert(k);
            } else if dirty.insert(k) || partial.contains_key(&k) {
                partial.entry(k).or_default().extend(sections);
            }
        }
        for (&k, chunk) in chunks.iter() {
            if !region.contains(k) || chunk.light.is_none() {
                continue;
            }
            if !scene.meshes.contains_key(&k) {
                partial.remove(&k);
                dirty.insert(k);
                continue;
            }
            if dirty.contains(&k) && !partial.contains_key(&k) {
                continue;
            }
            let mut matching = chunk.matching_sections(|id| mask[usize::from(id)]).peekable();
            if matching.peek().is_some() {
                dirty.insert(k);
                partial.entry(k).or_default().extend(matching);
            }
        }
    }
    if !rebuild
        && scene.last_stream == Some(state)
        && scene.jobs.0.is_empty()
        && world.dirty.is_empty()
    {
        return;
    }
    let window_changed = scene.last_stream.is_none_or(|prev| {
        prev.center != center || prev.radius != radius || prev.stream_radius != stream_radius
    });
    let chunks_changed = scene.last_stream.is_none_or(|prev| {
        prev.terrain_revision != client.terrain_revision || prev.chunks != world.chunks.len()
    });
    if window_changed {
        scene.meshes.retain(|&key, chunk| {
            let visible = region.contains(key);
            if !visible {
                chunk.despawn(&mut commands);
            }
            visible
        });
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
        client.visits.retain_resident(in_range);
        world.chunks.retain(|k, _| in_range(k));
        world
            .partial
            .retain(|&k, _| region.contains(k) && scene.meshes.contains_key(&k));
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
    let mut lamps_updated = false;
    for (k, batch) in scene.jobs.collect(&mut world, region) {
        let chunk = scene.meshes.entry(k).or_default();
        chunk.settled = None;
        let sky_changed = chunk.update_sky(&world, k);
        // collect rejects stale snapshots. Keep the displayed band until its replacement is ready.
        if batch.sections.is_empty() {
            chunk.band = world.chunks[&k].band.clone();
        }
        let fade = chunk
            .surfaces()
            .find_map(|(e, _)| displayed.get(e).ok())
            .map(|(tag, &visibility, _)| (MeshTag::new(tag.value & !255), visibility))
            .unwrap_or((MeshTag::default(), Visibility::Hidden));
        let replace = |sy: &i32| MeshBatch::replaces(&batch.sections, *sy);
        chunk.layers.retain(|(layer, sy), entity| {
            let keep = !replace(sy)
                || batch
                    .parts
                    .get(sy)
                    .is_some_and(|part| part.layers.iter().any(|(id, _)| id == layer));
            if !keep {
                commands.entity(*entity).despawn();
            }
            keep
        });
        if let Some(lamps) = scene.lamp_sources.get_mut(&k) {
            lamps.retain(|(p, _, _)| !replace(&(p.y >> 4)));
            lamps_updated = true;
        }
        for (sy, ChunkMesh { layers: parts, lamps }) in batch.parts {
            if !lamps.is_empty() {
                scene.lamp_sources.entry(k).or_default().extend(lamps);
                scene.has_lamps = true;
            }
            for (layer, mut mesh) in parts {
                let entity = chunk.layers.entry((layer, sy)).or_insert_with(|| {
                    let is_water_or_blended = matches!(layer, LayerId::PackWater)
                        || matches!(layer, LayerId::Plugin(id) if layers.iter().any(|(i, surface)| {
                            i == id && surface.alpha == AlphaMode::Blend
                        }));
                    commands
                        .spawn((
                            MeshMaterial3d(scene.materials[&layer].clone()),
                            Transform::from_xyz((k.x * 16) as f32, 0., (k.y * 16) as f32),
                            NoAutoAabb,
                            fade.clone(),
                        ))
                        .insert_if(
                            bevy::light::NotShadowCaster,
                            || is_water_or_blended || layer == LayerId::Fire,
                        )
                        .insert_if(
                            bevy::camera::visibility::RenderLayers::layer(
                                crate::reflection::WATER_LAYER,
                            ),
                            || is_water_or_blended,
                        )
                        .id()
                });
                let mut cmd = commands.entity(*entity);
                if mesh.contains_attribute(ATTRIBUTE_PACKED_COLOR) {
                    let mut old = displayed.get_mut(*entity).ok().and_then(|(_, _, light)| light);
                    let Some(next) = VertexLight::prepare(
                        &mut mesh,
                        old.as_deref_mut(),
                        time.elapsed_secs(),
                        sky_changed,
                    ) else {
                        continue;
                    };
                    cmd.insert(next);
                }
                let mut aabb = mesh.get_aabb();
                if layer == LayerId::Cutout && layers.routes.lush_foliage && let Some(b) = &mut aabb {
                    b.half_extents += bevy::math::Vec3A::splat(0.10);
                }
                cmd.insert(Mesh3d(meshes.add(mesh)));
                if let Some(aabb) = aabb {
                    cmd.insert(aabb);
                } else {
                    cmd.remove::<Aabb>();
                }
            }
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
    jobs.queue(&mut world, region, &layers.routes);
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
