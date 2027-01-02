//! Original male meshes, texture layering order and default fabric tints.
mod shadow;

use sc_client::{
    Session,
    client::{AvatarAngles, AvatarPose, Client, Gait, PlayerAvatar},
};
use crate::{air_fog_view::Uniform, item_lighting::ModelLight};
use sc_world::clothing;
use bevy::{
    asset::RenderAssetUsages,
    camera::{RenderTarget, visibility::RenderLayers},
    core_pipeline::tonemapping::{DebandDither, Tonemapping},
    mesh::{Indices, PrimitiveTopology},
    pbr::{ExtendedMaterial, MaterialExtension, MaterialExtensionKey, MaterialExtensionPipeline},
    prelude::*,
    render::{
        render_resource::{
            AsBindGroup, Extent3d, RenderPipelineDescriptor, SpecializedMeshPipelineError,
            TextureDimension, TextureFormat,
        },
        renderer::RenderDevice,
        storage::ShaderBuffer,
    },
    shader::{ShaderDefVal, ShaderRef},
};
use serde::Deserialize;
use std::{collections::BTreeMap, sync::OnceLock};

pub const PORTRAIT_SIZE: UVec2 = UVec2::new(
    (2. * sc_client::bridge::BODY_WIDTH) as u32,
    (2. * sc_client::bridge::BODY_HEIGHT) as u32,
);
const SKIN_PREVIEW_SIZE: UVec2 = UVec2::new(80, 144);
const SKIN_PREVIEW_SPACING: f32 = 10.;

pub fn portrait_image(data: &[u8]) -> Option<Image> {
    let row_bytes = PORTRAIT_SIZE.x as usize * 4;
    let stride = RenderDevice::align_copy_bytes_per_row(row_bytes);
    if data.len() != stride * PORTRAIT_SIZE.y as usize {
        return None;
    }
    let rgba = data
        .chunks_exact(stride)
        .flat_map(|row| row[..row_bytes].iter().copied())
        .collect();
    Some(Image::new(
        Extent3d {
            width: PORTRAIT_SIZE.x,
            height: PORTRAIT_SIZE.y,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        rgba,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::default(),
    ))
}

pub type ClothingMaterial = ExtendedMaterial<StandardMaterial, ClothingExtension>;
#[derive(Asset, AsBindGroup, Reflect, Debug, Clone, Default)]
#[bind_group_data(ClothingPipelineKey)]
#[uniform(101, Uniform)]
pub struct ClothingExtension {
    world: bool,
    pub fog: Uniform,
    #[storage(102, read_only, visibility(fragment))]
    shared_fog: Handle<ShaderBuffer>,
    pub fixed: bool,
}
impl From<&ClothingExtension> for Uniform {
    fn from(extension: &ClothingExtension) -> Self {
        extension.fog.material(extension.fixed, true)
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ClothingPipelineKey(bool);
impl From<&ClothingExtension> for ClothingPipelineKey {
    fn from(extension: &ClothingExtension) -> Self {
        Self(extension.world)
    }
}
impl MaterialExtension for ClothingExtension {
    fn fragment_shader() -> ShaderRef {
        "shaders/clothing.wesl".into()
    }
    fn enable_prepass() -> bool {
        false
    }
    fn specialize(
        _pipeline: &MaterialExtensionPipeline,
        descriptor: &mut RenderPipelineDescriptor,
        _layout: &bevy::mesh::MeshVertexBufferLayoutRef,
        key: MaterialExtensionKey<Self>,
    ) -> Result<(), SpecializedMeshPipelineError> {
        // Portrait preview uses premultiplied blending with default depth
        // testing/writes and discards alpha <= 0. Transparent faces must neither
        // hide the skin nor let the inner body paint over outer garments.
        if let Some(depth) = descriptor.depth_stencil.as_mut() {
            depth.depth_write_enabled = Some(true);
        }
        if let Some(fragment) = &mut descriptor.fragment {
            fragment.shader_defs.push(ShaderDefVal::Bool(
                "WORLD_AVATAR".into(),
                key.bind_group_data.0,
            ));
        }
        Ok(())
    }
}
type Vertex = [f32; 8];

#[derive(Deserialize, Default)]
pub struct Model {
    pub vertices: Vec<Vertex>,
    pub indices: Vec<u32>,
}
#[derive(Deserialize)]
pub struct Geometry {
    pub models: Vec<Model>,
    pub fabric: [[u8; 4]; 16],
    pub camera_position: [f32; 3],
    pub camera_target: [f32; 3],
    pub camera_fov: f32,
}
impl Geometry {
    pub fn fabric_tint(&self, value: u32) -> [u8; 4] {
        self.fabric[((value >> 26) & 15) as usize]
    }
}
pub fn geometry() -> Result<&'static Geometry, String> {
    static DATA: OnceLock<Result<Geometry, String>> = OnceLock::new();
    DATA.get_or_init(|| {
        let geometry: Geometry = serde_json::from_reader(flate2::read::GzDecoder::new(
            include_bytes!("../../../data/clothing-geometry24.json.gz").as_slice(),
        ))
        .map_err(|error| format!("Invalid clothing geometry: {error}"))?;
        if geometry.models.len() != RIG_LAYERS.len()
            || geometry
                .models
                .iter()
                .zip(RIG_LAYERS)
                .any(|(model, parts)| {
                    model.indices.len() != parts.iter().map(|(_, count)| count).sum::<usize>()
                        || model
                            .indices
                            .iter()
                            .any(|&i| i as usize >= model.vertices.len())
                })
        {
            return Err("Invalid clothing mesh layout".into());
        }
        Ok(geometry)
    })
    .as_ref()
    .map_err(Clone::clone)
}
pub fn model_mesh(m: &Model) -> Mesh {
    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::MAIN_WORLD | RenderAssetUsages::RENDER_WORLD,
    )
    .with_inserted_attribute(
        Mesh::ATTRIBUTE_POSITION,
        m.vertices
            .iter()
            .map(|v| [v[0], v[1], v[2]])
            .collect::<Vec<_>>(),
    )
    .with_inserted_attribute(
        Mesh::ATTRIBUTE_NORMAL,
        m.vertices
            .iter()
            .map(|v| [v[3], v[4], v[5]])
            .collect::<Vec<_>>(),
    )
    .with_inserted_attribute(
        Mesh::ATTRIBUTE_UV_0,
        m.vertices.iter().map(|v| [v[6], v[7]]).collect::<Vec<_>>(),
    )
    .with_inserted_indices(Indices::U32(
        m.indices
            .chunks_exact(3)
            .flat_map(|t| [t[0], t[2], t[1]])
            .collect(),
    ))
}

const KNEE: f32 = 0.36;
const LEG_X: f32 = 0.09;
const ELBOW: Vec3 = Vec3::new(0.237, 0.966, -0.003);

fn mirrored(point: Vec3, side: f32) -> Vec3 {
    point.with_x(point.x * side)
}
use sc_world::slash::{PELVIS, SHOULDER, WRIST, arm_scale};

impl Model {
    fn triangle(&mut self, face: [Vertex; 3]) {
        for v in face {
            let i = self
                .vertices
                .iter()
                .position(|&p| p == v)
                .unwrap_or_else(|| {
                    self.vertices.push(v);
                    self.vertices.len() - 1
                });
            self.indices.push(i as u32);
        }
    }

    // Close each cut on its own UV chart. The bevels overlap as the joint folds.
    fn cap(&mut self, a: Vertex, b: Vertex, center: Vec3, depth: f32) {
        let y = depth.signum();
        let bevel = |mut v: Vertex| {
            v[0] = center.x.lerp(v[0], 0.8);
            v[1] += depth * 0.68;
            v[2] = center.z.lerp(v[2], 0.8);
            let n = (Vec3::new(v[3], v[4], v[5]) + y * Vec3::Y).normalize_or_zero();
            v[3..6].copy_from_slice(&n.to_array());
            v
        };
        let tip = [
            center.x,
            center.y + depth,
            center.z,
            0.,
            y,
            0.,
            (a[6] + b[6]) * 0.5,
            (a[7] + b[7]) * 0.5,
        ];
        let (p, q) = (bevel(a), bevel(b));
        self.triangle([a, p, q]);
        self.triangle([a, q, b]);
        self.triangle([p, tip, q]);
    }

    fn split_limb(faces: impl Iterator<Item = [Vertex; 3]>, center: Vec3, depth: f32) -> [Self; 2] {
        let mut halves = [Self::default(), Self::default()];
        for mut v in faces {
            let below = |i: usize| v[i][1] < center.y;
            // Rotate the lone vertex to the front without changing winding.
            let Some(i) =
                (0..3).find(|&i| below(i) != below((i + 1) % 3) && below(i) != below((i + 2) % 3))
            else {
                halves[usize::from(below(0))].triangle(v);
                continue;
            };
            v.rotate_left(i);
            let [a, b, c] = v;
            let cut = |p: Vertex| {
                let (lo, hi) = if a[1] < center.y { (a, p) } else { (p, a) };
                let t = (center.y - lo[1]) / (hi[1] - lo[1]);
                let mut hit = std::array::from_fn(|j| lo[j].lerp(hi[j], t));
                hit[1] = center.y;
                hit
            };
            let (p, q) = (cut(b), cut(c));
            let [top, bottom] = &mut halves;
            let (single, pair, extension) = if a[1] < center.y {
                (bottom, top, depth)
            } else {
                (top, bottom, -depth)
            };
            single.triangle([a, p, q]);
            single.cap(p, q, center, extension);
            pair.triangle([p, b, c]);
            pair.triangle([p, c, q]);
            pair.cap(q, p, center, -extension);
        }
        halves
    }
}

#[derive(Component, Clone, Copy)]
pub enum Bone {
    Body,
    Head,
    Arm(usize),
    Forearm(usize),
    Thigh(usize),
    Shin(usize),
    Grip,
}

struct RigPart {
    mesh: Handle<Mesh>,
    layer: usize,
    bone: Bone,
}

#[derive(Component)]
pub struct AvatarHeldItem;

fn spawn_rig(
    commands: &mut Commands,
    root: Entity,
    rig: &[RigPart],
    materials: &[Handle<ClothingMaterial>],
    layers: RenderLayers,
) {
    for part in rig {
        if let Some(material) = materials.get(part.layer) {
            commands.spawn((
                Mesh3d(part.mesh.clone()),
                MeshMaterial3d(material.clone()),
                part.bone,
                layers.clone(),
                ChildOf(root),
            ));
        }
    }
}

const RIG_LAYERS: [&[(Bone, usize)]; 2] = {
    use Bone::*;
    [
        &[
            (Arm(1), 60),
            (Head, 96),
            (Thigh(1), 72),
            (Thigh(0), 72),
            (Arm(0), 60),
            (Body, 192),
        ],
        &[(Thigh(1), 102), (Head, 90), (Thigh(0), 102), (Body, 144)],
    ]
};

fn avatar_rig(geometry: &Geometry, meshes: &mut Assets<Mesh>) -> Vec<RigPart> {
    let mut parts = Vec::new();
    for (layer, (model, ranges)) in geometry.models.iter().zip(RIG_LAYERS).enumerate() {
        let mut add = |bone, part: &Model| {
            parts.push(RigPart {
                mesh: meshes.add(model_mesh(part)),
                layer,
                bone,
            })
        };
        let mut indices = model.indices.as_slice();
        for &(bone, count) in ranges {
            let (part, remaining) = indices.split_at(count);
            indices = remaining;
            let faces = part
                .as_chunks::<3>()
                .0
                .iter()
                .map(|tri| tri.map(|i| model.vertices[i as usize]));
            let (lower, pivot, depth) = match bone {
                Bone::Thigh(i) => (
                    Bone::Shin(i),
                    Vec3::new(LEG_X, KNEE, PELVIS.z),
                    [0.072, 0.092][layer],
                ),
                Bone::Arm(i) => (Bone::Forearm(i), ELBOW, 0.055),
                _ => {
                    let mut piece = Model::default();
                    for face in faces {
                        piece.triangle(face);
                    }
                    add(bone, &piece);
                    continue;
                }
            };
            let side = if matches!(bone, Bone::Thigh(0) | Bone::Arm(0)) {
                -1.
            } else {
                1.
            };
            let [upper, end] = Model::split_limb(faces, mirrored(pivot, side), depth);
            add(bone, &upper);
            add(lower, &end);
        }
    }
    parts
}

type Layers = [Vec<u32>; 4];
#[derive(Resource, Default)]
pub struct Presentation {
    pub audit: bool,
    audit_frames: u32,
    was_open: bool,
    pub target: Option<Handle<Image>>,
    camera: Option<Entity>,
    rig: Vec<RigPart>,
    textures: BTreeMap<String, Handle<Image>>,
    portraits: Option<(Entity, Visual)>,
    skin_previews: Vec<SkinPreview>,
    avatars: BTreeMap<u64, WorldVisual>,
}
struct SkinPreview {
    target: Handle<Image>,
    camera: Entity,
    entity: Entity,
    material: Handle<ClothingMaterial>,
    skin: String,
    female: bool,
}
struct HeldVisual {
    entity: Entity,
    cache: Option<(u32, u8, u32)>,
    texture: String,
    material: Option<Handle<crate::air_fog_view::FogMaterial>>,
}
struct WorldVisual {
    root: Entity,
    visual: Visual,
    held: HeldVisual,
    shadow: Option<shadow::Contact>,
    light: ModelLight,
}
struct Visual {
    layers: Layers,
    skin: String,
    female: bool,
    materials: [Handle<ClothingMaterial>; 2],
    textures: [Handle<Image>; 2],
}
impl Presentation {
    pub fn has_active_views(&self) -> bool {
        self.was_open || !self.avatars.is_empty()
    }
    pub fn skin_target(&self, slot: usize) -> Option<&Handle<Image>> {
        self.skin_previews.get(slot).map(|preview| &preview.target)
    }
    pub fn portrait_ready(&self, assets: &AssetServer) -> bool {
        self.target.is_some()
            && self.portraits.is_some()
            && self
                .textures
                .values()
                .all(|h| assets.is_loaded_with_dependencies(h.id()))
    }
    pub fn audited(audit: bool) -> Self {
        Self { audit, ..default() }
    }
}
fn compose(
    layers: &Layers,
    skin_path: &str,
    outer: bool,
    textures: &BTreeMap<String, Handle<Image>>,
    images: &Assets<Image>,
) -> Option<Image> {
    let geometry = geometry().ok()?;
    let skin = images.get(textures.get(skin_path)?)?;
    let width = skin.width();
    let height = skin.height();
    let mut data = vec![0u8; (width * height * 4) as usize];
    if !outer {
        let pixels = skin
            .data
            .as_ref()
            .filter(|pixels| pixels.len() == data.len())?;
        data.copy_from_slice(pixels);
    }
    for slot in if outer { [0, 1, 2, 3] } else { [0, 1, 3, 2] } {
        for &value in &layers[slot] {
            let g = clothing::garment(value)?;
            if g.outer != outer {
                continue;
            }
            let texture = images.get(textures.get(&g.texture)?)?;
            let raw = texture.data.as_ref()?;
            if texture.width() != width || texture.height() != height || raw.len() != data.len() {
                return None;
            }
            let tint = geometry.fabric_tint(value);
            for (target, source) in data.chunks_exact_mut(4).zip(raw.chunks_exact(4)) {
                blend(target, source, tint);
            }
        }
    }
    Some(Image::new(
        Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        data,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::MAIN_WORLD | RenderAssetUsages::RENDER_WORLD,
    ))
}
/// NonPremultiplied uses source alpha for *both* RGB and alpha in the original.
pub fn blend(destination: &mut [u8], source: &[u8], tint: [u8; 4]) {
    let alpha = source[3] as f32 / 255. * (tint[3] as f32 / 255.);
    for channel in 0..4 {
        let src = source[channel] as f32 * (tint[channel] as f32 / 255.);
        destination[channel] = (src * alpha + destination[channel] as f32 * (1. - alpha))
            .round_ties_even()
            .clamp(0., 255.) as u8;
    }
}
fn visual(
    layers: &Layers,
    skin_path: &str,
    female: bool,
    textures: &BTreeMap<String, Handle<Image>>,
    images: &mut Assets<Image>,
    materials: &mut Assets<ClothingMaterial>,
    terrain_tint: Option<Color>,
) -> Option<Visual> {
    let inner = compose(layers, skin_path, false, textures, images)?;
    let outer = compose(layers, skin_path, true, textures, images)?;
    let textures = [images.add(inner), images.add(outer)];
    let materials = textures
        .each_ref()
        .map(|texture| materials.add(clothing_material(texture.clone(), terrain_tint)));
    Some(Visual {
        layers: layers.clone(),
        skin: skin_path.into(),
        female,
        materials,
        textures,
    })
}
fn clothing_material(texture: Handle<Image>, terrain_tint: Option<Color>) -> ClothingMaterial {
    ClothingMaterial {
        base: StandardMaterial {
            fog_enabled: terrain_tint.is_some(),
            base_color_texture: Some(texture),
            base_color: terrain_tint.unwrap_or(Color::WHITE),
            perceptual_roughness: 1.,
            reflectance: 0.,
            // The shadow pass must cut out transparent pixels on the outer clothing layer.
            alpha_mode: if terrain_tint.is_some() {
                AlphaMode::Mask(0.001)
            } else {
                AlphaMode::Premultiplied
            },
            cull_mode: None,
            ..default()
        },
        extension: ClothingExtension {
            world: terrain_tint.is_some(),
            ..default()
        },
    }
}
fn release(
    world: WorldVisual,
    images: &mut Assets<Image>,
    materials: &mut Assets<ClothingMaterial>,
    fog_materials: &mut Assets<crate::air_fog_view::FogMaterial>,
) {
    let v = world.visual;
    for h in v.materials {
        materials.remove(h.id());
    }
    for h in v.textures {
        images.remove(h.id());
    }
    if let Some(h) = world.held.material {
        fog_materials.remove(h.id());
    }
}
fn third_person_held_transform(
    in_hand: sc_world::catalog::InHand,
    hand_offset: Vec3,
    hand_rotation: Vec3,
) -> Transform {
    let bone_bind = Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2);
    let rot = Vec3::from_array(in_hand.rotation.map(f32::to_radians)) + hand_rotation;
    let item_rot = Quat::from_euler(EulerRot::XZY, rot.x, rot.z, rot.y);
    let bone_offset =
        Vec3::new(0.05, 0.05, -WRIST) + Vec3::from_array(in_hand.offset) + hand_offset;
    Transform::from_translation(bone_bind * bone_offset)
        .with_rotation(bone_bind * item_rot)
        .with_scale(Vec3::splat(in_hand.scale))
}
#[expect(
    clippy::too_many_arguments,
    reason = "syncs per-avatar held item mesh, material, lighting and hand transform"
)]
fn sync_held_item(
    commands: &mut Commands,
    held_visual: &mut HeldVisual,
    pose: &AvatarPose,
    light: u8,
    catalog: &sc_world::catalog::Catalog,
    assets: &AssetServer,
    meshes: &mut Assets<Mesh>,
    fog_materials: &mut Assets<crate::air_fog_view::FogMaterial>,
) {
    let entity = held_visual.entity;
    let value = pose.held();
    let Some(in_hand) = catalog
        .blocks
        .get(&((value & 1023) as u16))
        .filter(|_| value != 0)
        .map(|b| b.in_hand)
    else {
        commands.entity(entity).insert(Visibility::Hidden);
        return;
    };
    let model = crate::draw_models::model(value);
    let key = model.map_or(value, |m| m.value);
    let texture = model.map_or("Textures/Blocks.png", |m| {
        m.texture(crate::draw_models::Mode::Third)
    });
    if held_visual.material.is_none() || held_visual.texture != texture {
        let handle = fog_materials.add(crate::air_fog_view::material(StandardMaterial {
            base_color_texture: Some(assets.load(format!("imported/{texture}"))),
            alpha_mode: AlphaMode::Mask(0.001),
            unlit: true,
            ..default()
        }));
        if let Some(old) = held_visual.material.replace(handle.clone()) {
            fog_materials.remove(old.id());
        }
        held_visual.texture = texture.to_owned();
        commands.entity(entity).insert(MeshMaterial3d(handle));
    }
    let brightness = crate::render::dark_area_brightness().to_bits();
    if held_visual.cache != Some((key, light, brightness)) {
        let mut mesh =
            crate::first_person::held_mesh(value, crate::draw_models::Mode::Third, catalog);
        crate::item_lighting::shade(&mut mesh, key, light);
        commands.entity(entity).insert(Mesh3d(meshes.add(mesh)));
        held_visual.cache = Some((key, light, brightness));
    }
    let local = third_person_held_transform(in_hand, pose.hand_offset(), pose.hand_rotation());
    commands.entity(entity).insert((local, Visibility::Inherited));
}
fn refresh(
    v: &mut Visual,
    layers: &Layers,
    skin_path: &str,
    female: bool,
    textures: &BTreeMap<String, Handle<Image>>,
    images: &mut Assets<Image>,
) -> bool {
    if !v.textures.iter().all(|handle| images.contains(handle.id())) {
        return false;
    }
    let Some(inner) = compose(layers, skin_path, false, textures, images) else {
        return false;
    };
    let Some(outer) = compose(layers, skin_path, true, textures, images) else {
        return false;
    };
    for (handle, image) in v.textures.iter().zip([inner, outer]) {
        if let Some(mut target) = images.get_mut(handle) {
            *target = image;
        }
    }
    v.layers = layers.clone();
    v.skin = skin_path.into();
    v.female = female;
    true
}
fn spawn_portrait_camera(
    commands: &mut Commands,
    g: &Geometry,
    target: Handle<Image>,
    order: isize,
    offset_x: f32,
    active: bool,
) -> Entity {
    let offset = Vec3::X * offset_x;
    commands
        .spawn((
            Camera3d::default(),
            bevy::render::view::NoIndirectDrawing,
            Msaa::Off,
            AmbientLight {
                color: Color::WHITE,
                brightness: 800.,
                ..default()
            },
            Camera {
                order,
                is_active: active,
                clear_color: Color::NONE.into(),
                output_mode: bevy::camera::CameraOutputMode::Write {
                    blend_state: Some(bevy::render::render_resource::BlendState::REPLACE),
                    clear_color: Color::NONE.into(),
                },
                ..default()
            },
            RenderTarget::Image(target.into()),
            Projection::Perspective(PerspectiveProjection {
                fov: g.camera_fov,
                near: 0.1,
                far: 100.,
                ..default()
            }),
            Transform::from_translation(Vec3::from_array(g.camera_position) + offset)
                .looking_at(Vec3::from_array(g.camera_target) + offset, Vec3::Y),
            Tonemapping::None,
            DebandDither::Disabled,
            RenderLayers::layer(2),
        ))
        .id()
}

fn model_scale(female: bool) -> Vec3 {
    if female {
        Vec3::new(0.92, 0.96, 0.92)
    } else {
        Vec3::ONE
    }
}

#[derive(bevy::ecs::system::SystemParam)]
pub struct View<'w, 's> {
    sun: Query<'w, 's, &'static DirectionalLight, With<sc_client::Sun>>,
    game: Res<'w, Session>,
    time: Res<'w, Time>,
    portrait: Option<Res<'w, sc_client::bridge::PortraitPreview>>,
    client: Res<'w, Client>,
    catalog: Res<'w, sc_world::catalog::Catalog>,
    assets: Res<'w, AssetServer>,
    terrain: Res<'w, sc_world::terrain::Terrain>,
    display: ResMut<'w, Presentation>,
}
#[expect(
    clippy::too_many_arguments,
    reason = "world avatar clothing, lighting, and held-item visuals"
)]
pub fn update(
    mut commands: Commands,
    view: View,
    mut images: ResMut<Assets<Image>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<ClothingMaterial>>,
    mut fog_materials: ResMut<Assets<crate::air_fog_view::FogMaterial>>,
    mut roots: Query<(Entity, &PlayerAvatar, &AvatarPose, &mut Transform)>,
    mut cameras: Query<&mut Camera>,
) {
    let View {
        sun,
        game,
        time,
        portrait,
        client,
        catalog,
        assets,
        terrain,
        mut display,
    } = view;
    let Ok(geometry) = geometry() else {
        return;
    };
    let setup_preview = game.page == sc_client::Page::PlayerSetup;
    let open = game.clothing_open || setup_preview;
    if display.was_open != open {
        display.audit_frames = 0;
        display.was_open = open;
    }
    if display.rig.is_empty() {
        display.rig = avatar_rig(geometry, &mut meshes);
        for skin in sc_world::player_profile::SKINS {
            let path = sc_world::player_profile::texture_path(skin.id, skin.female);
            display
                .textures
                .entry(path.clone())
                .or_insert_with(|| assets.load(format!("imported/{path}")));
        }
        for path in clothing::garments().iter().map(|g| g.texture.as_str()) {
            display
                .textures
                .entry(path.into())
                .or_insert_with(|| assets.load(format!("imported/{path}")));
        }
    }
    if open && display.target.is_none() {
        let mut target_image = Image::new_target_texture(
            PORTRAIT_SIZE.x,
            PORTRAIT_SIZE.y,
            TextureFormat::Rgba8UnormSrgb,
            None,
        );
        target_image.texture_descriptor.usage |=
            bevy::render::render_resource::TextureUsages::COPY_SRC;
        let target = images.add(target_image);
        let camera = spawn_portrait_camera(&mut commands, geometry, target.clone(), -2, 0., open);
        display.camera = Some(camera);
        // Portrait preview lights its model independently of world time.
        // Keep its fixed incoming light direction with the approved PBR renderer.
        commands.spawn((
            DirectionalLight {
                illuminance: 2000.,
                shadow_maps_enabled: false,
                ..default()
            },
            Transform::from_xyz(-1., -1., -1.).looking_at(Vec3::ZERO, Vec3::Y),
            RenderLayers::layer(2),
        ));
        if display.audit {
            commands
                .entity(camera)
                .insert(bevy::render::gpu_readback::Readback::texture(
                    target.clone(),
                ))
                .observe(capture);
        }
        display.target = Some(target);
    }
    if let Some(camera) = display.camera
        && let Ok(mut c) = cameras.get_mut(camera)
    {
        c.is_active = open;
    }
    let portrait_layers: Layers = if setup_preview {
        Default::default()
    } else {
        game.clothes.layers.clone()
    };
    let portrait_skin =
        sc_world::player_profile::texture_path(&game.player_skin, game.player_female);
    let portrait_female = game.player_female;
    let portrait_scale = model_scale(portrait_female);
    if open
        && display.portraits.as_ref().is_none_or(|(_, v)| {
            v.layers != portrait_layers
                || v.skin != portrait_skin
                || v.female != portrait_female
        })
    {
        if let Some((root, mut v)) = display.portraits.take() {
            refresh(
                &mut v,
                &portrait_layers,
                &portrait_skin,
                portrait_female,
                &display.textures,
                &mut images,
            );
            commands.entity(root).insert(Transform::from_scale(portrait_scale));
            display.portraits = Some((root, v));
        } else if let Some(v) = visual(
            &portrait_layers,
            &portrait_skin,
            portrait_female,
            &display.textures,
            &mut images,
            &mut materials,
            None,
        ) {
            let root = commands
                .spawn((Transform::from_scale(portrait_scale), Visibility::Inherited))
                .id();
            spawn_rig(
                &mut commands,
                root,
                &display.rig,
                &v.materials,
                RenderLayers::layer(2),
            );
            display.portraits = Some((root, v));
        }
        display.audit_frames = 0;
    }
    let skin_open = setup_preview && portrait.as_ref().is_some_and(|p| p.skin_open);
    if skin_open {
        let skins: Vec<_> = sc_world::player_profile::SKINS
            .iter()
            .filter(|s| s.female == portrait_female)
            .collect();
        if display.skin_previews.is_empty() {
            for (slot, skin) in skins.iter().enumerate() {
                let path = sc_world::player_profile::texture_path(skin.id, skin.female);
                let Some(texture) = display.textures.get(&path) else {
                    continue;
                };
                let target = images.add(Image::new_target_texture(
                    SKIN_PREVIEW_SIZE.x,
                    SKIN_PREVIEW_SIZE.y,
                    TextureFormat::Rgba8UnormSrgb,
                    None,
                ));
                let offset_x = SKIN_PREVIEW_SPACING * (slot + 1) as f32;
                let camera = spawn_portrait_camera(
                    &mut commands,
                    geometry,
                    target.clone(),
                    -3 - slot as isize,
                    offset_x,
                    true,
                );
                let material = materials.add(clothing_material(texture.clone(), None));
                let entity = commands
                    .spawn((
                        Transform::from_translation(Vec3::X * offset_x).with_scale(portrait_scale),
                        Visibility::Inherited,
                    ))
                    .id();
                spawn_rig(
                    &mut commands,
                    entity,
                    &display.rig,
                    std::slice::from_ref(&material),
                    RenderLayers::layer(2),
                );
                display.skin_previews.push(SkinPreview {
                    target,
                    camera,
                    entity,
                    material,
                    skin: path,
                    female: portrait_female,
                });
            }
        } else {
            let display = &mut *display;
            for (slot, (preview, skin)) in
                display.skin_previews.iter_mut().zip(skins.iter()).enumerate()
            {
                if let Ok(mut c) = cameras.get_mut(preview.camera) {
                    c.is_active = true;
                }
                let path = sc_world::player_profile::texture_path(skin.id, skin.female);
                if preview.skin != path || preview.female != portrait_female {
                    if let Some(texture) = display.textures.get(&path)
                        && let Some(mut mat) = materials.get_mut(&preview.material)
                    {
                        mat.base.base_color_texture = Some(texture.clone());
                    }
                    let offset_x = SKIN_PREVIEW_SPACING * (slot + 1) as f32;
                    commands.entity(preview.entity).insert(
                        Transform::from_translation(Vec3::X * offset_x)
                            .with_scale(portrait_scale),
                    );
                    preview.skin = path;
                    preview.female = portrait_female;
                }
            }
        }
    } else {
        for preview in &display.skin_previews {
            if let Ok(mut c) = cameras.get_mut(preview.camera) {
                c.is_active = false;
            }
        }
    }
    let removed: Vec<_> = display
        .avatars
        .iter()
        .filter(|(_, visual)| !roots.contains(visual.root))
        .map(|(&id, _)| id)
        .collect();
    for id in removed {
        if let Some(v) = display.avatars.remove(&id) {
            release(v, &mut images, &mut materials, &mut fog_materials);
        }
    }
    let now = time.elapsed_secs_f64();
    let display = &mut *display;
    for (root, avatar, pose, mut transform) in &mut roots {
        let Some(layers) = client.avatar_layers(&game, avatar.0) else {
            continue;
        };
        let Some((avatar_female, avatar_skin)) = client.avatar_profile(&game, avatar.0) else {
            continue;
        };
        transform.scale = model_scale(avatar_female);
        let point = pose.light_probe(&transform);
        let world = match display.avatars.entry(avatar.0) {
            std::collections::btree_map::Entry::Vacant(entry) => {
                let light = ModelLight::new(&terrain, point, now);
                let Some(v) = visual(
                    layers,
                    &avatar_skin,
                    avatar_female,
                    &display.textures,
                    &mut images,
                    &mut materials,
                    Some(light.tint.into()),
                ) else {
                    continue;
                };
                let grip = commands
                    .spawn((
                        Bone::Grip,
                        Transform::IDENTITY,
                        Visibility::Inherited,
                        ChildOf(root),
                    ))
                    .id();
                let held = commands
                    .spawn((AvatarHeldItem, Visibility::Hidden, ChildOf(grip)))
                    .id();
                spawn_rig(
                    &mut commands,
                    root,
                    &display.rig,
                    &v.materials,
                    RenderLayers::default(),
                );
                entry.insert(WorldVisual {
                    root,
                    visual: v,
                    shadow: None,
                    held: HeldVisual {
                        entity: held,
                        cache: None,
                        texture: String::new(),
                        material: None,
                    },
                    light,
                })
            }
            std::collections::btree_map::Entry::Occupied(entry) => entry.into_mut(),
        };
        if avatar.0 == client.id {
            if sun.iter().any(|light| light.shadow_maps_enabled) {
                if let Some(shadow) = world.shadow.take() {
                    commands.entity(shadow.entity).despawn();
                }
            } else {
                let shadow = world.shadow.get_or_insert_with(|| {
                    shadow::Contact::spawn(
                        root, &mut commands, &assets, &mut meshes, &mut fog_materials,
                    )
                });
                shadow.update(&terrain, &transform, &mut meshes);
            }
        }
        let v = &mut world.visual;
        if world.light.update(&terrain, point, now) {
            let tint = Color::from(world.light.tint);
            for handle in &v.materials {
                if materials.get(handle).is_some_and(|m| m.base.base_color != tint)
                    && let Some(mut material) = materials.get_mut(handle)
                {
                    material.base.base_color = tint;
                }
            }
        }
        if &v.layers != layers || v.skin != avatar_skin || v.female != avatar_female {
            refresh(v, layers, &avatar_skin, avatar_female, &display.textures, &mut images);
        }
        sync_held_item(
            &mut commands,
            &mut world.held,
            pose,
            world.light.level.round() as u8,
            &catalog,
            &assets,
            &mut meshes,
            &mut fog_materials,
        );
    }
}
// Meshes stay in bind space. Both clothing layers use the same absolute joint transform.
fn joint(pivot: Vec3, target: Vec3, rotation: Quat, scale: Vec3) -> Transform {
    Transform {
        translation: target - rotation * (pivot * scale),
        rotation,
        scale,
    }
}

fn leg_pose(
    a: &AvatarAngles,
    hip: Vec3,
    side: f32,
    fold: f32,
    reach: f32,
    lift: f32,
    gait: Gait,
) -> [Transform; 2] {
    let origin = PELVIS + Vec3::X * (side * LEG_X);
    let air = a.vertical.abs();
    let knee = origin.with_y(KNEE);
    let (wave, beat) = a.phase.sin_cos();
    let recovery = (side * (a.phase + 0.4).cos()).max(0.);
    let support = (-side * beat).max(0.);
    // Release knee compression before toe-off so sole correction doesn't pull
    // the hips down a second time as the leg extends.
    let compression = support.powi(4) * (1. - 0.84 * side * wave);
    let flex = a.stride
        * (gait.sample([0.40, 0.44, 0.67, 0.83]) * recovery
            + gait.sample([0.073, 0.12, 0.36, 0.42]) * compression);
    let flex = flex
        .lerp(0.35, air)
        .lerp(0.15 + 0.055 * side * beat, a.flight)
        * (1. - a.seated)
        * (1. - fold);

    // While planted, the sole must travel backwards by the distance covered by the hips.
    let contact = gait.contact(support) * a.stride * (1. - air);
    let reach_z = side * wave.asin() * gait.length() / std::f32::consts::TAU;
    let planted = (reach_z / (PELVIS.y * flex.cos())).clamp(-1., 1.).asin();
    let swing = (side * wave * gait.swing()).lerp(planted, contact)
        * a.stride
        * (1. - a.seated)
        * (1. - air);
    let pitch = -swing * a.travel.y + 0.75 * a.seated + side * 0.38 * a.vertical;
    let spread = swing * a.travel.x + side * 0.5 * a.seated - hip.x * contact / PELVIS.y;
    let standing = Quat::from_rotation_x(pitch.lerp(0.14 * side + 0.04 * wave - 0.09, a.flight))
        * Quat::from_rotation_z(spread.lerp(side * 0.09, a.flight));
    let swing = standing.slerp(Quat::IDENTITY, fold);
    let upper_swing = swing * Quat::from_rotation_x(flex);
    let lower_swing = swing * Quat::from_rotation_x(-flex);
    if fold == 0. {
        let top = joint(origin, hip + origin - PELVIS, upper_swing, Vec3::ONE);
        let bottom = joint(knee, top.transform_point(knee), lower_swing, Vec3::ONE);
        return [top, bottom];
    }

    // Solve in the forward plane after projecting the splayed knee and boot onto it.
    let open = side * 21f32.to_radians() * fold;
    let spread = Quat::from_rotation_z(open);
    let thigh = spread * (knee - origin);
    let toe = spread.inverse() * Vec3::new(side * 0.09247, -KNEE - 0.00042, -0.08983);
    let drop = hip.y - 0.053 * lift;
    let forward = fold * (0.18 + Gait::CROUCH_LENGTH * 0.25 * reach);
    let d = drop.hypot(forward);
    let pitch = forward.atan2(drop);
    let angle = |x: f32, y: f32| {
        ((x * x + d * d - y * y) / (2. * x * d))
            .clamp(-1., 1.)
            .acos()
    };
    let upper = -thigh.y;
    let lower = toe.y.hypot(toe.z * fold);
    let bend = Quat::from_rotation_x(pitch + angle(upper, lower));
    let ankle = Quat::from_rotation_x(pitch - angle(lower, upper) - (-toe.z * fold).atan2(-toe.y));
    let scale = Vec3::splat(drop / -(bend * thigh + ankle * toe).y);
    let start = hip + Vec3::X * (side * (LEG_X + 0.014 * fold));
    let top = joint(origin, start, upper_swing * bend * spread, scale);
    let bottom = joint(
        knee,
        top.transform_point(knee),
        lower_swing * ankle * spread.inverse(),
        scale,
    );
    [top, bottom]
}

// Bend toward the outside of the torso, keeping the hand on its stock anchor.
fn stock_arm(body: Transform, side: f32, palm: Vec3) -> [Transform; 2] {
    let elbow = mirrored(ELBOW, side);
    let shoulder = elbow.with_y(SHOULDER.y);
    let start = body.transform_point(shoulder);
    let reach = palm - start;
    let direction = reach.normalize_or_zero();
    let pole = body.rotation * Vec3::new(0.55 * side, -1., 0.35);
    let bend = (pole - direction * pole.dot(direction)).normalize_or_zero();
    let height = (WRIST * WRIST - reach.length_squared()).max(0.).sqrt() * 0.5;
    let mid = start + reach * 0.5 + bend * height;
    let segment = |pivot, origin, delta: Vec3, length| {
        let rotation = Quat::from_rotation_arc(Vec3::NEG_Y, delta.normalize());
        joint(
            pivot,
            origin,
            rotation,
            Vec3::new(1., delta.length() / length, 1.),
        )
    };
    let upper = SHOULDER.y - ELBOW.y;
    [
        segment(shoulder, start, mid - start, upper),
        segment(elbow, mid, palm - mid, WRIST - upper),
    ]
}

fn rig_pose(a: &AvatarAngles, stock: Option<Transform>) -> impl Fn(Bone) -> Transform {
    use std::f32::consts::{PI, TAU};
    let fold = sc_world::locomotion::crouch_weight(a.crouch);
    let motion = a.stride * fold;
    let gait = Gait::at(a.speed);
    let (wave, beat) = a.phase.sin_cos();
    let shift = beat * a.stride;
    let bounce = shift * shift;
    let ground = a.stride * (1. - fold);
    let lift = (gait.sample([0.008, -0.004, 0.024, 0.032]) * wave * wave
        - gait.sample([0.004, 0.009, 0.015, 0.027]))
        * ground;
    let hip =
        sc_world::slash::hip(fold) + Vec3::new((-0.018f32).lerp(0.028, fold) * shift, lift, 0.);
    let slash = a.slash;
    let work = a.dig * (1. - slash.weight);
    let flight = a.flight * (1. - a.aim_weight) * (1. - slash.weight);
    let fly = |hover: f32, cruise: f32, glide: f32| {
        let t = (a.speed / 8.).min(2.);
        hover.lerp(cruise, t.min(1.)).lerp(glide, (t - 1.).max(0.))
    };
    let tilt = flight * (fly(0.06, 0.54, 1.14) + 0.025 * beat);
    let lean =
        gait.sample([0.028, 0.052, 0.14, 0.30]) * ground * a.travel.y - 0.18 * work * (1. - fold);
    let cycle = gait.swing() * wave * a.stride * a.travel.y * (1. - a.vertical.abs());
    let aim = if stock.is_some() { a.aim_weight } else { 0. };
    let turn = gait.sample([0.17, 0.25, 0.17, 0.25]) * cycle + 0.032 * flight * wave;
    let twist = Quat::from_rotation_y((turn + 0.24 * work).lerp(-0.82, aim))
        .slerp(Quat::from_rotation_y(slash.turn), slash.weight);
    let body = joint(
        PELVIS,
        hip,
        twist * Quat::from_rotation_x(-60f32.to_radians() * fold + lean * (1. - slash.weight)),
        Vec3::new(1., 1. - 0.14 * fold, 1.),
    );
    let neck = Vec3::new(0., 1.381, 0.0235);
    let nod = 1.5f32.to_radians();
    let head = joint(
        neck,
        body.transform_point(neck),
        Quat::from_rotation_y(a.head.x + nod * shift)
            * Quat::from_rotation_x(a.head.y + nod * bounce + 0.68 * tilt),
        Vec3::ONE,
    );
    let wrist = Vec3::NEG_Y * WRIST;
    let gun = stock.map(|local| {
        let low = body.transform_point(SHOULDER.with_x(0.)) + twist * Vec3::new(0.08, -0.25, -0.20);
        let carry = twist * Quat::from_euler(EulerRot::YXZ, 0.98, 0.25, 0.);
        // Seat the butt against the shoulder as the barrel rises. Slide the support hand back.
        let butt = local.transform_point(Vec3::new(0., -0.15, 1.325));
        let raised = body.transform_point(SHOULDER) - twist * Vec3::Z * 0.10;
        let grip = joint(
            wrist.lerp(butt, aim),
            low.lerp(raised, aim),
            carry.slerp(Quat::from_rotation_x(a.hand2.x), aim),
            Vec3::ONE,
        );
        (grip, grip * local)
    });
    let limbs =
        [(-1., a.hand1, a.arm_swing.x), (1., a.hand2, a.arm_swing.y)].map(|(side, hand, free)| {
            let offset = if side < 0. { 0.25 } else { 0.75 };
            let step = 2. * (a.phase / TAU + offset).fract() - 1.;
            let lift = (PI * step.max(0.)).sin().powi(2) * motion;
            let reach = if step < 0. {
                -1. - 2. * step
            } else {
                2. * step * step * (3. - 2. * step) - 1.
            } * a.stride;
            let legs = leg_pose(a, hip, side, fold, reach, lift, gait);
            if let Some((_, weapon)) = gun {
                let anchor = if side < 0. {
                    Vec3::new(0., -0.09, (-0.44f32).lerp(-0.15, aim))
                } else {
                    Vec3::new(0., -0.11, 0.22)
                };
                return (stock_arm(body, side, weapon.transform_point(anchor)), legs);
            }
            let shoulder = mirrored(SHOULDER, side);
            let target = body.transform_point(shoulder) + Vec3::X * (side * fold * 0.024);
            let target = if side > 0. && slash.weight > 0. {
                target.lerp(sc_world::slash::shoulder(slash.turn, fold), slash.weight)
            } else {
                target
            };
            let swing = free * (1. - work);
            let pump = side * cycle;
            let bend = swing * ground * (1. - a.vertical.abs());
            let pitch = hand.x - 13f32.to_radians() * reach * fold
                + gait.sample([0.75, 0.97, 0.75, 1.05]) * swing * pump * (1. - fold)
                - gait.sample([0.077, 0.105, 0.38, 0.43]) * bend
                + (fly(-0.06, -0.50, -0.27) + 0.05 * side * wave) * flight * swing;
            let yaw = hand.y + side * 0.16 * bend;
            let roll = hand.z + side * (fly(0.23, 0.32, 1.12) + 0.05 * beat) * flight * swing;
            let rotation = twist * Quat::from_euler(EulerRot::YXZ, yaw, pitch, roll);
            let strike = if side > 0. {
                Quat::from_rotation_y(slash.yaw) * Quat::from_rotation_x(PI * 0.5 + slash.pitch)
            } else {
                twist * Quat::from_euler(EulerRot::YXZ, -0.32, 0.83, -0.44)
            };
            let rotation = rotation.slerp(strike, slash.weight);
            let arm = joint(
                shoulder,
                target,
                rotation,
                Vec3::new(1., arm_scale(fold), 1.),
            );
            let elbow = mirrored(ELBOW, side);
            let flex = (bend
                * (gait.sample([0.233, 0.32, 1.15, 1.29])
                    + gait.sample([0.07, 0.07, 0.35, 0.35]) * pump)
                + flight * swing * (0.29 + 0.07 * beat))
                * (1. - slash.weight);
            let forearm = joint(
                elbow,
                arm.transform_point(elbow),
                rotation * Quat::from_rotation_x(flex),
                arm.scale,
            );
            ([arm, forearm], legs)
        });
    let grip = if let Some((grip, _)) = gun {
        grip
    } else {
        let arm = limbs[1].0[1];
        joint(
            wrist,
            arm.transform_point(SHOULDER + wrist),
            arm.rotation * Quat::from_rotation_x(-PI * 0.5 * slash.weight),
            Vec3::ONE,
        )
    };
    // Compensate the height of the planted boot without moving the player or camera.
    let shin = limbs[usize::from(beat < 0.)].1[1];
    let boot = Vec3::new(LEG_X * -beat.signum(), 0., PELVIS.z);
    let sole_y = shin.transform_point(boot).y - 0.09 * (shin.rotation * Vec3::Z).y.abs();
    let plant = gait.contact(beat.abs()) * ground * (1. - a.vertical.abs()) * (1. - a.seated);
    let offset = Vec3::new(0., 0.045 * flight * wave - sole_y * plant, 0.2 * tilt.sin());
    let root = joint(
        PELVIS,
        PELVIS + offset,
        Quat::from_euler(EulerRot::XYZ, -tilt, 0., 0.035 * flight * wave),
        Vec3::ONE,
    );
    move |bone| {
        root * match bone {
            Bone::Body => body,
            Bone::Head => head,
            Bone::Arm(i) => limbs[i].0[0],
            Bone::Forearm(i) => limbs[i].0[1],
            Bone::Thigh(i) => limbs[i].1[0],
            Bone::Shin(i) => limbs[i].1[1],
            Bone::Grip => grip,
        }
    }
}

pub fn animate(
    time: Res<Time<Real>>,
    display: Res<Presentation>,
    catalog: Res<sc_world::catalog::Catalog>,
    poses: Query<(&Children, &AvatarPose)>,
    children: Query<&Children>,
    cameras: Query<&Camera>,
    mut bones: Query<(&Bone, &mut Transform)>,
) {
    let mut apply = |parts: &Children, angles: &AvatarAngles, stock| {
        let pose = rig_pose(angles, stock);
        for child in parts.iter() {
            if let Ok((bone, mut transform)) = bones.get_mut(child) {
                *transform = pose(*bone);
            }
        }
    };
    for (parts, pose) in &poses {
        let stock = (pose.held() & 1023 == 212 && pose.angles.seated < 0.5).then(|| {
            third_person_held_transform(
                catalog.blocks[&212].in_hand,
                pose.hand_offset(),
                pose.hand_rotation(),
            )
        });
        apply(parts, &pose.angles, stock);
    }
    let mut preview = |root, seed| {
        if let Ok(parts) = children.get(root) {
            apply(
                parts,
                &AvatarAngles::preview(time.elapsed_secs_f64(), seed),
                None,
            );
        }
    };
    if display.was_open
        && let Some((root, _)) = &display.portraits
    {
        preview(*root, 1.);
    }
    for (slot, skin) in display.skin_previews.iter().enumerate() {
        if cameras.get(skin.camera).is_ok_and(|c| c.is_active) {
            preview(skin.entity, slot as f64 + 2.);
        }
    }
}
fn capture(
    event: On<bevy::render::gpu_readback::ReadbackComplete>,
    mut display: ResMut<Presentation>,
    game: Res<Session>,
) {
    if !game.clothing_open || display.portraits.is_none() {
        return;
    }
    if !event.data.chunks_exact(4).any(|p| p[3] > 0) {
        return;
    }
    display.audit_frames += 1;
    if display.audit_frames != 30 {
        return;
    }
    let Some(image) = portrait_image(&event.data) else {
        return;
    };
    let mut counts: BTreeMap<[u8; 4], usize> = BTreeMap::new();
    for &p in image.data.as_deref().unwrap_or_default().as_chunks::<4>().0 {
        *counts.entry(p).or_default() += 1;
    }
    if let Ok(image) = image.try_into_dynamic() {
        let _ = image.save("validation/clothing-preview-debug.png");
    }
    let mut counts: Vec<_> = counts.into_iter().collect();
    counts.sort_by_key(|(_, n)| std::cmp::Reverse(*n));
    let report = serde_json::json!({
        "colors": counts.into_iter().take(12).collect::<Vec<_>>(),
        "layers": game.clothes.layers,
    });
    if let Err(error) = serde_json::to_vec_pretty(&report)
        .map_err(|error| error.to_string())
        .and_then(|data| {
            std::fs::write(sc_core::test_fixtures::workspace_path("validation/clothing-preview-debug.json"), data)
                .map_err(|error| error.to_string())
        })
    {
        warn!("Cannot write clothing portrait debug report: {error}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sc_world::catalog::InHand;

    #[test]
    fn running_hips_stay_level_through_support_and_toe_off() {
        use std::f32::consts::TAU;
        for speed in [3.1, 3.9, 4.6] {
            let heights = (0..360).map(|frame| {
                let angles = AvatarAngles {
                    speed,
                    stride: 1.,
                    phase: frame as f32 * TAU / 360.,
                    travel: Vec2::NEG_Y,
                    ..default()
                };
                rig_pose(&angles, None)(Bone::Body)
                    .transform_point(PELVIS)
                    .y
            });
            let low = heights.clone().fold(f32::INFINITY, f32::min);
            let high = heights.fold(f32::NEG_INFINITY, f32::max);
            assert!(high - low < 0.045, "speed {speed}: {low}..{high}");
        }
    }

    #[test]
    fn planted_boot_counters_forward_motion_through_all_four_gaits() {
        use std::f32::consts::{PI, TAU};
        for speed in [0.8, 1.7, 2.45, 3.1, 4.6, 20.] {
            let gait = Gait::at(speed);
            for i in 0..2 {
                let side = if i == 0 { -1. } else { 1. };
                let boot = Vec3::new(side * LEG_X, 0., PELVIS.z);
                for frame in -30..=30 {
                    let t = frame as f32 * 0.04;
                    if gait.contact(t.cos()) < 1. {
                        continue;
                    }
                    let angles = AvatarAngles {
                        speed,
                        stride: 1.,
                        phase: t + PI * i as f32,
                        travel: Vec2::NEG_Y,
                        ..default()
                    };
                    let pose = rig_pose(&angles, None);
                    let shin = pose(Bone::Shin(i));
                    let center = shin.transform_point(boot) - Vec3::Z * t * gait.length() / TAU;
                    let bottom = center.y - 0.09 * (shin.rotation * Vec3::Z).y.abs();
                    assert!(bottom.abs() < 0.001, "speed {speed}, height {bottom}");
                    assert!(
                        center.xz().distance(boot.xz()) < 0.006,
                        "speed {speed}, {center:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn avatar_flight_blends_hover_cruise_and_glide() {
        for (speed, tilt) in [(0., 0.06), (4., 0.30), (8., 0.54), (16., 1.14), (20., 1.14)] {
            let a = AvatarAngles {
                speed,
                flight: 1.,
                phase: std::f32::consts::FRAC_PI_2,
                arm_swing: Vec2::ONE,
                ..default()
            };
            let pose = rig_pose(&a, None);
            let spine = pose(Bone::Body).rotation * Vec3::Y;
            assert!(((-spine.z).atan2(spine.y) - tilt).abs() < 1e-4);
        }
    }

    #[test]
    fn running_keeps_elbows_connected_and_swings_opposite_the_legs() {
        for side in [-1., 1.] {
            let angles = AvatarAngles {
                phase: side * std::f32::consts::FRAC_PI_2,
                speed: 3.1,
                stride: 1.,
                arm_swing: Vec2::ONE,
                travel: Vec2::NEG_Y,
                ..default()
            };
            let pose = rig_pose(&angles, None);
            let arm = pose(Bone::Arm(1));
            let forearm = pose(Bone::Forearm(1));
            let elbow = arm.transform_point(ELBOW);
            assert!(elbow.abs_diff_eq(forearm.transform_point(ELBOW), 1e-5));
            assert!(arm.rotation.angle_between(forearm.rotation) > 0.8);
            let wrist = Vec3::NEG_Y * WRIST;
            let hand = forearm.transform_point(SHOULDER + wrist);
            assert!(hand.abs_diff_eq(pose(Bone::Grip).transform_point(wrist), 1e-5));
            let foot = |i| pose(Bone::Shin(i)).transform_point(Vec3::ZERO).z;
            let palm = |i, x| {
                pose(Bone::Forearm(i))
                    .transform_point(mirrored(SHOULDER, x) + wrist)
                    .z
            };
            assert!((palm(1, 1.) - palm(0, -1.)) * (foot(1) - foot(0)) < 0.);
        }
    }

    #[test]
    fn musket_carry_places_support_hand_along_barrel() {
        for crouch in [0., 1.] {
            for aim in [0., 1.] {
                let local = third_person_held_transform(
                    InHand {
                        scale: 0.4,
                        offset: [0., 0.05, 0.],
                        rotation: [90., 0., 0.],
                    },
                    Vec3::new(-0.08, -0.08, 0.07) * aim,
                    Vec3::new(-1.7, 0., 0.) * aim,
                );
                let angles = AvatarAngles {
                    aim_weight: aim,
                    hand2: Vec3::X * (0.3 + 1.4 * aim),
                    crouch,
                    ..default()
                };
                let pose = rig_pose(&angles, Some(local));
                let gun = pose(Bone::Grip) * local;
                let palm = pose(Bone::Forearm(0))
                    .transform_point(mirrored(ELBOW, -1.).with_y(SHOULDER.y - WRIST));
                let offset = gun.compute_affine().inverse().transform_point3(palm);
                assert!(offset.z < -0.1 && offset.xy().length() < 0.12, "{offset:?}");
                assert!(pose(Bone::Forearm(0)).scale.y < 1.08);
                if aim == 1. {
                    let butt = gun.transform_point(Vec3::new(0., -0.15, 1.325));
                    let shoulder = pose(Bone::Body).transform_point(SHOULDER);
                    assert!(butt.z < shoulder.z && butt.distance(shoulder) < 0.12);
                }
            }
        }
    }

    #[test]
    fn third_person_held_transform_matches_block_spear_and_three_axis_order() {
        let dirt = third_person_held_transform(
            InHand {
                scale: 0.3,
                offset: [0., 0.12, 0.],
                rotation: [0., 0., 45.],
            },
            Vec3::ZERO,
            Vec3::ZERO,
        );
        assert!((dirt.translation - Vec3::new(0.05, -0.56, -0.17)).length() < 1e-5);
        assert_eq!(dirt.scale, Vec3::splat(0.3));
        assert!((dirt.rotation * Vec3::Z - Vec3::Y).length() < 1e-5);
        let expected_x = Quat::from_rotation_y(std::f32::consts::FRAC_PI_4) * Vec3::X;
        assert!((dirt.rotation * Vec3::X - expected_x).length() < 1e-5);

        let spear = third_person_held_transform(
            InHand {
                scale: 0.4,
                offset: [0., 0.2, 0.],
                rotation: [0., 0., 0.],
            },
            Vec3::ZERO,
            Vec3::ZERO,
        );
        assert!((spear.translation - Vec3::new(0.05, -0.56, -0.25)).length() < 1e-5);
        assert_eq!(spear.scale, Vec3::splat(0.4));
        assert!((spear.rotation * Vec3::Y - Vec3::NEG_Z).length() < 1e-5);

        let three_axis = third_person_held_transform(
            InHand {
                scale: 0.35,
                offset: [0.02, 0.1, -0.04],
                rotation: [30., 45., 60.],
            },
            Vec3::new(-0.01, 0.03, 0.02),
            Vec3::new(0.2, -0.3, 0.4),
        );
        // Independently evaluate row-vector chain: (p * scale) * Ry * Rz * Rx * T_item * T_hand * M_bone.
        let p = Vec3::new(0.3, -0.7, 0.5);
        let row_mul = |v: Vec4, m: Mat4| {
            Vec4::new(
                v.dot(m.col(0)),
                v.dot(m.col(1)),
                v.dot(m.col(2)),
                v.dot(m.col(3)),
            )
        };
        let row_rot_x = |a: f32| {
            let (s, c) = a.sin_cos();
            Mat4::from_cols_array(&[1., 0., 0., 0., 0., c, -s, 0., 0., s, c, 0., 0., 0., 0., 1.])
        };
        let row_rot_y = |a: f32| {
            let (s, c) = a.sin_cos();
            Mat4::from_cols_array(&[c, 0., s, 0., 0., 1., 0., 0., -s, 0., c, 0., 0., 0., 0., 1.])
        };
        let row_rot_z = |a: f32| {
            let (s, c) = a.sin_cos();
            Mat4::from_cols_array(&[c, -s, 0., 0., s, c, 0., 0., 0., 0., 1., 0., 0., 0., 0., 1.])
        };
        let row_trans = |t: Vec3| Mat4::from_translation(t).transpose();
        let mut expected = (p * 0.35).extend(1.);
        for m in [
            row_rot_y(45f32.to_radians() - 0.3),
            row_rot_z(60f32.to_radians() + 0.4),
            row_rot_x(30f32.to_radians() + 0.2),
            row_trans(Vec3::new(0.01, 0.13, -0.02)),
            row_trans(Vec3::new(0.05, 0.05, -0.56)),
            row_rot_x(-std::f32::consts::FRAC_PI_2),
        ] {
            expected = row_mul(expected, m);
        }
        assert!((three_axis.transform_point(p) - expected.truncate()).length() < 1e-5);
    }

    #[test]
    fn third_person_musket_aim_combines_parent_arm_and_item_pose() {
        let local = third_person_held_transform(
            InHand {
                scale: 0.4,
                offset: [0., 0.05, 0.],
                rotation: [90., 0., 0.],
            },
            Vec3::new(-0.08, -0.08, 0.07),
            Vec3::new(-1.7, 0., 0.),
        );
        let arm = Transform::from_translation(Vec3::new(0.181, 1.242, -0.003))
            .with_rotation(Quat::from_rotation_x(1.4));
        let model_space = arm * local;
        assert_eq!(model_space.scale, Vec3::splat(0.4));
        let forward = model_space.rotation * Vec3::NEG_Z;
        assert!(forward.z < -0.9, "expected aimed musket to point forward: {forward:?}");
        assert!(model_space.translation.z < -0.4);
    }
}
