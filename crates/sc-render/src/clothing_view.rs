//! Original male meshes, texture layering order and default fabric tints.
use sc_client::{
    Session,
    client::{AvatarPose, Client, PlayerAvatar},
};
use crate::air_fog_view::Uniform;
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
    fn enable_shadows() -> bool {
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
#[derive(Deserialize)]
pub struct Model {
    pub vertices: Vec<[f32; 8]>,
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
pub fn geometry() -> Result<&'static Geometry, String> {
    static DATA: OnceLock<Result<Geometry, String>> = OnceLock::new();
    DATA.get_or_init(|| {
        let geometry: Geometry = serde_json::from_reader(flate2::read::GzDecoder::new(
            include_bytes!("../../../data/clothing-geometry24.json.gz").as_slice(),
        ))
        .map_err(|error| format!("Invalid clothing geometry: {error}"))?;
        if geometry.models.len() != 2 {
            return Err("Clothing geometry requires inner and outer models".into());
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
#[derive(Clone, Copy, PartialEq, Eq)]
enum ArmRole {
    None,
    Right,
    Left,
}
struct RigPart {
    mesh: Handle<Mesh>,
    layer: usize,
    pivot: Vec3,
    swing: f32,
    arm: ArmRole,
}

#[derive(Component)]
pub struct AvatarLimb {
    swing: f32,
    arm: ArmRole,
}

#[derive(Component)]
pub struct AvatarHeldItem;

impl AvatarLimb {
    fn rotation(&self, pose: &AvatarPose) -> Quat {
        match self.arm {
            ArmRole::Right => {
                let (aim_x, _) = pose.aim_arm(true);
                Quat::from_rotation_x(pose.swing() * self.swing + pose.striking_arm() + aim_x)
            }
            ArmRole::Left => {
                let (aim_x, aim_y) = pose.aim_arm(false);
                Quat::from_euler(EulerRot::YXZ, aim_y, pose.swing() * self.swing + aim_x, 0.)
            }
            ArmRole::None => Quat::from_rotation_x(pose.swing() * self.swing),
        }
    }
}

fn avatar_rig(geometry: &Geometry, meshes: &mut Assets<Mesh>) -> Vec<RigPart> {
    // The exported bind-pose indices are ordered by original model mesh. Each
    // moving part is recentered on that mesh's bone to keep its texture and pivot.
    let layers: [&[(usize, Vec3, f32)]; 2] = [
        &[
            (60, Vec3::new(0.181, 1.242, -0.003), -0.65), // Hand2
            (96, Vec3::ZERO, 0.),                         // Head
            (72, Vec3::new(0.020, 0.712, -0.008), 0.9),   // Leg2
            (72, Vec3::new(-0.020, 0.712, -0.008), -0.9), // Leg1
            (60, Vec3::new(-0.181, 1.242, -0.003), 0.65), // Hand1
            (192, Vec3::ZERO, 0.),                        // Body
        ],
        &[
            (102, Vec3::new(0.021, 0.717, -0.009), 0.9),   // Leg2
            (90, Vec3::ZERO, 0.),                          // Head
            (102, Vec3::new(-0.021, 0.717, -0.009), -0.9), // Leg1
            (144, Vec3::ZERO, 0.),                         // Body
        ],
    ];
    let mut parts = Vec::new();
    for (layer, (model, ranges)) in geometry.models.iter().zip(layers).enumerate() {
        let mut indices = model.indices.as_slice();
        let mut fixed = Vec::new();
        for (part_index, &(count, pivot, swing)) in ranges.iter().enumerate() {
            let Some((part, remaining)) = indices.split_at_checked(count) else {
                return Vec::new();
            };
            indices = remaining;
            if swing == 0. {
                fixed.extend_from_slice(part);
                continue;
            }
            let (Some(&first), Some(&last)) = (part.iter().min(), part.iter().max()) else {
                continue;
            };
            let Some(range) = model.vertices.get(first as usize..=last as usize) else {
                return Vec::new();
            };
            let vertices = range
                .iter()
                .map(|v| {
                    let [x, y, z] = (Vec3::new(v[0], v[1], v[2]) - pivot).to_array();
                    [x, y, z, v[3], v[4], v[5], v[6], v[7]]
                })
                .collect();
            let indices = part.iter().map(|index| index - first).collect();
            parts.push(RigPart {
                mesh: meshes.add(model_mesh(&Model { vertices, indices })),
                layer,
                pivot,
                swing,
                arm: match (layer, part_index) {
                    (0, 0) => ArmRole::Right, // Hand2
                    (0, 4) => ArmRole::Left,  // Hand1
                    _ => ArmRole::None,
                },
            });
        }
        if !indices.is_empty() {
            return Vec::new();
        }
        let mesh = meshes.add(model_mesh(&Model {
            vertices: model.vertices.clone(),
            indices: fixed,
        }));
        parts.push(RigPart {
            mesh,
            layer,
            pivot: Vec3::ZERO,
            swing: 0.,
            arm: ArmRole::None,
        });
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
    meshes: Vec<Handle<Mesh>>,
    rig: Vec<RigPart>,
    textures: BTreeMap<String, Handle<Image>>,
    portraits: Option<Visual>,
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
#[derive(Default)]
struct HeldVisual {
    entity: Option<Entity>,
    cache: Option<(u32, u8, u32)>,
    texture: String,
    material: Option<Handle<crate::air_fog_view::FogMaterial>>,
}
struct WorldVisual {
    root: Entity,
    visual: Visual,
    level: f32,
    next_sample: f64,
}
struct Visual {
    layers: Layers,
    skin: String,
    female: bool,
    materials: [Handle<ClothingMaterial>; 2],
    textures: [Handle<Image>; 2],
    entities: Vec<Entity>,
    held: HeldVisual,
}
impl Presentation {
    pub fn is_open(&self) -> bool {
        self.was_open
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
            let tint = geometry.fabric[((value >> 26) & 15) as usize];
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
        entities: Vec::new(),
        held: HeldVisual::default(),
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
            alpha_mode: AlphaMode::Premultiplied,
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
    v: Visual,
    commands: &mut Commands,
    images: &mut Assets<Image>,
    materials: &mut Assets<ClothingMaterial>,
    fog_materials: &mut Assets<crate::air_fog_view::FogMaterial>,
) {
    for e in v.entities {
        if let Ok(mut entity) = commands.get_entity(e) {
            entity.despawn();
        }
    }
    for h in v.materials {
        materials.remove(h.id());
    }
    for h in v.textures {
        images.remove(h.id());
    }
    if let Some(h) = v.held.material {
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
    let bone_offset = Vec3::new(0.05, 0.05, -0.56) + Vec3::from_array(in_hand.offset) + hand_offset;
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
    let Some(entity) = held_visual.entity else {
        return;
    };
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
    commands.entity(entity).insert((local, Visibility::Visible));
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

fn model_light(terrain: &sc_world::terrain::Terrain, point: Vec3) -> Option<f32> {
    let p = point - Vec3::splat(0.5);
    let base = p.floor().as_ivec3();
    let mut corners = [[[0.; 2]; 2]; 2];
    for (x, plane) in corners.iter_mut().enumerate() {
        for (y, row) in plane.iter_mut().enumerate() {
            for (z, level) in row.iter_mut().enumerate() {
                let cell = base + IVec3::new(x as i32, y as i32, z as i32);
                *level = f32::from(terrain.try_light_at(cell)?);
            }
        }
    }
    Some(crate::vertex_light::trilinear(corners, p - p.floor()).clamp(0., 15.))
}

fn model_tint(level: f32) -> Color {
    let low = crate::render::light_intensity(level.floor() as u8);
    let high = crate::render::light_intensity(level.ceil() as u8);
    let value = low.lerp(high, level.fract());
    Color::srgb(value, value, value)
}

#[derive(bevy::ecs::system::SystemParam)]
pub struct View<'w> {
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
    let active = open;
    if display.was_open != open {
        display.audit_frames = 0;
        display.was_open = open;
    }
    if display.meshes.is_empty() {
        display.meshes = geometry
            .models
            .iter()
            .map(|m| meshes.add(model_mesh(m)))
            .collect();
        for skin in sc_core::player_profile::SKINS {
            let path = sc_core::player_profile::texture_path(skin.id, skin.female);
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
    if display.target.is_none() {
        let mut target_image = Image::new_target_texture(
            PORTRAIT_SIZE.x,
            PORTRAIT_SIZE.y,
            TextureFormat::Rgba8UnormSrgb,
            None,
        );
        target_image.texture_descriptor.usage |=
            bevy::render::render_resource::TextureUsages::COPY_SRC;
        let target = images.add(target_image);
        let camera = spawn_portrait_camera(&mut commands, geometry, target.clone(), -2, 0., active);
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
        c.is_active = active;
    }
    let portrait_layers: Layers = if setup_preview {
        Default::default()
    } else {
        game.clothes.layers.clone()
    };
    let portrait_skin =
        sc_core::player_profile::texture_path(&game.player_skin, game.player_female);
    let portrait_female = game.player_female;
    let portrait_scale = model_scale(portrait_female);
    if active
        && display.portraits.as_ref().is_none_or(|v| {
            v.layers != portrait_layers
                || v.skin != portrait_skin
                || v.female != portrait_female
        })
    {
        if let Some(mut v) = display.portraits.take() {
            refresh(
                &mut v,
                &portrait_layers,
                &portrait_skin,
                portrait_female,
                &display.textures,
                &mut images,
            );
            for &entity in &v.entities {
                commands
                    .entity(entity)
                    .insert(Transform::from_scale(portrait_scale));
            }
            display.portraits = Some(v);
        } else if let Some(mut v) = visual(
            &portrait_layers,
            &portrait_skin,
            portrait_female,
            &display.textures,
            &mut images,
            &mut materials,
            None,
        ) {
            for index in 0..2 {
                v.entities.push(
                    commands
                        .spawn((
                            Mesh3d(display.meshes[index].clone()),
                            MeshMaterial3d(v.materials[index].clone()),
                            Transform::from_scale(portrait_scale),
                            RenderLayers::layer(2),
                        ))
                        .id(),
                );
            }
            display.portraits = Some(v);
        }
        display.audit_frames = 0;
    }
    let skin_open = setup_preview && portrait.as_ref().is_some_and(|p| p.skin_open);
    if skin_open && !display.meshes.is_empty() {
        let skins: Vec<_> = sc_core::player_profile::SKINS
            .iter()
            .filter(|s| s.female == portrait_female)
            .collect();
        if display.skin_previews.is_empty() {
            for (slot, skin) in skins.iter().enumerate() {
                let path = sc_core::player_profile::texture_path(skin.id, skin.female);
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
                        Mesh3d(display.meshes[0].clone()),
                        MeshMaterial3d(material.clone()),
                        Transform::from_translation(Vec3::X * offset_x)
                            .with_scale(portrait_scale),
                        RenderLayers::layer(2),
                    ))
                    .id();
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
                let path = sc_core::player_profile::texture_path(skin.id, skin.female);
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
            release(v.visual, &mut commands, &mut images, &mut materials, &mut fog_materials);
        }
    }
    if !roots.is_empty() && display.rig.is_empty() {
        display.rig = avatar_rig(geometry, &mut meshes);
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
        let sample = || model_light(&terrain, pose.light_probe(&transform));
        let next_sample = now + 0.1;
        let world = match display.avatars.entry(avatar.0) {
            std::collections::btree_map::Entry::Vacant(entry) => {
                let level = sample().unwrap_or_else(|| {
                    f32::from(sc_world::lighting::sky(game.environment.sky, game.environment.moon))
                });
                let Some(mut v) = visual(
                    layers,
                    &avatar_skin,
                    avatar_female,
                    &display.textures,
                    &mut images,
                    &mut materials,
                    Some(model_tint(level)),
                ) else {
                    continue;
                };
                for part in &display.rig {
                    let limb = AvatarLimb {
                        swing: part.swing,
                        arm: part.arm,
                    };
                    let child = commands
                        .spawn((
                            Mesh3d(part.mesh.clone()),
                            MeshMaterial3d(v.materials[part.layer].clone()),
                            Transform::from_translation(part.pivot)
                                .with_rotation(limb.rotation(pose)),
                            limb,
                            ChildOf(root),
                        ))
                        .id();
                    if part.arm == ArmRole::Right {
                        let held = commands
                            .spawn((AvatarHeldItem, Visibility::Hidden, ChildOf(child)))
                            .id();
                        v.held.entity = Some(held);
                        v.entities.push(held);
                    }
                    v.entities.push(child);
                }
                entry.insert(WorldVisual {
                    root,
                    visual: v,
                    level,
                    next_sample,
                })
            }
            std::collections::btree_map::Entry::Occupied(entry) => entry.into_mut(),
        };
        let v = &mut world.visual;
        if now >= world.next_sample {
            world.next_sample = next_sample;
            world.level = sample().unwrap_or(world.level);
            let tint = model_tint(world.level);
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
            &mut v.held,
            pose,
            world.level.round() as u8,
            &catalog,
            &assets,
            &mut meshes,
            &mut fog_materials,
        );
    }
}
pub fn animate(
    poses: Query<&AvatarPose>,
    mut limbs: Query<(&ChildOf, &AvatarLimb, &mut Transform)>,
) {
    for (parent, limb, mut transform) in &mut limbs {
        if let Ok(pose) = poses.get(parent.parent()) {
            transform.rotation = limb.rotation(pose);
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
    fn model_light_interpolates_cell_centers_and_requires_all_neighbors() {
        let mut terrain = sc_world::terrain::Terrain::new(42, true);
        let mut chunk = sc_world::terrain::Chunk::empty();
        let mut light = sc_world::sections::LightSections::uniform(0);
        light.set_index(0, 12);
        chunk.light = Some(light);
        terrain.chunks.insert(IVec2::ZERO, chunk);
        assert_eq!(model_light(&terrain, Vec3::splat(0.5)), Some(12.));
        assert_eq!(model_light(&terrain, Vec3::ONE), Some(1.5));
        assert_eq!(model_light(&terrain, Vec3::new(0., 1., 1.)), None);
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
