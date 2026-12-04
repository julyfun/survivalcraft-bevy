//! Original male meshes, texture layering order and default fabric tints.
use crate::{
    Session,
    client::{AvatarPose, Client, PlayerAvatar},
    clothing,
};
use bevy::{
    asset::RenderAssetUsages,
    camera::{RenderTarget, visibility::RenderLayers},
    core_pipeline::tonemapping::{DebandDither, Tonemapping},
    mesh::{Indices, PrimitiveTopology},
    pbr::{ExtendedMaterial, MaterialExtension, MaterialExtensionKey, MaterialExtensionPipeline},
    prelude::*,
    render::render_resource::{
        AsBindGroup, Extent3d, RenderPipelineDescriptor, SpecializedMeshPipelineError,
        TextureDimension, TextureFormat,
    },
    shader::{ShaderDefVal, ShaderRef},
};
use serde::Deserialize;
use std::{collections::BTreeMap, sync::OnceLock};
pub type ClothingMaterial = ExtendedMaterial<StandardMaterial, ClothingExtension>;
#[derive(Asset, AsBindGroup, Reflect, Debug, Clone, Default)]
#[bind_group_data(ClothingPipelineKey)]
pub struct ClothingExtension {
    world: bool,
    #[uniform(101)]
    pub fog: crate::air_fog_view::Uniform,
    pub fixed: bool,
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
        // Original ModelWidget uses premultiplied blending with default depth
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
            include_bytes!("data/clothing-geometry24.json.gz").as_slice(),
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
struct RigPart {
    mesh: Handle<Mesh>,
    layer: usize,
    pivot: Vec3,
    swing: f32,
}

#[derive(Component)]
pub(crate) struct AvatarLimb(f32);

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
        for &(count, pivot, swing) in ranges {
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
    avatars: BTreeMap<u64, Visual>,
}
struct Visual {
    root: Option<Entity>,
    layers: Layers,
    materials: [Handle<ClothingMaterial>; 2],
    textures: [Handle<Image>; 2],
    entities: Vec<Entity>,
}
impl Presentation {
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
const SKIN: &str = "Textures/Creatures/HumanMale1.png";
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
fn compose(
    layers: &Layers,
    outer: bool,
    textures: &BTreeMap<String, Handle<Image>>,
    images: &Assets<Image>,
) -> Option<Image> {
    let geometry = geometry().ok()?;
    let skin = images.get(textures.get(SKIN)?)?;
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
fn visual(
    layers: &Layers,
    display: &Presentation,
    images: &mut Assets<Image>,
    materials: &mut Assets<ClothingMaterial>,
    terrain_tint: Option<Color>,
) -> Option<Visual> {
    let inner = compose(layers, false, &display.textures, images)?;
    let outer = compose(layers, true, &display.textures, images)?;
    let textures = [images.add(inner), images.add(outer)];
    let materials = textures.each_ref().map(|texture| {
        materials.add(ClothingMaterial {
            base: StandardMaterial {
                fog_enabled: terrain_tint.is_some(),
                base_color_texture: Some(texture.clone()),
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
        })
    });
    Some(Visual {
        root: None,
        layers: layers.clone(),
        materials,
        textures,
        entities: Vec::new(),
    })
}
fn release(
    v: Visual,
    commands: &mut Commands,
    images: &mut Assets<Image>,
    materials: &mut Assets<ClothingMaterial>,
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
}
fn refresh(
    v: &mut Visual,
    layers: &Layers,
    textures: &BTreeMap<String, Handle<Image>>,
    images: &mut Assets<Image>,
) -> bool {
    if !v.textures.iter().all(|handle| images.contains(handle.id())) {
        return false;
    }
    let Some(inner) = compose(layers, false, textures, images) else {
        return false;
    };
    let Some(outer) = compose(layers, true, textures, images) else {
        return false;
    };
    for (handle, image) in v.textures.iter().zip([inner, outer]) {
        if let Some(mut target) = images.get_mut(handle) {
            *target = image;
        }
    }
    v.layers = layers.clone();
    true
}
#[derive(bevy::ecs::system::SystemParam)]
pub struct View<'w> {
    game: Res<'w, Session>,
    client: Res<'w, Client>,
    assets: Res<'w, AssetServer>,
    terrain: Res<'w, crate::terrain::Terrain>,
    display: ResMut<'w, Presentation>,
}
pub fn update(
    mut commands: Commands,
    view: View,
    mut images: ResMut<Assets<Image>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<ClothingMaterial>>,
    roots: Query<(Entity, &PlayerAvatar, &AvatarPose)>,
    mut cameras: Query<&mut Camera>,
) {
    let View {
        game,
        client,
        assets,
        terrain,
        mut display,
    } = view;
    let Ok(geometry) = geometry() else {
        return;
    };
    let active = game.clothing_open;
    if display.was_open != active {
        display.audit_frames = 0;
        display.was_open = active;
    }
    if display.meshes.is_empty() {
        display.meshes = geometry
            .models
            .iter()
            .map(|m| meshes.add(model_mesh(m)))
            .collect();
        for path in
            std::iter::once(SKIN).chain(clothing::garments().iter().map(|g| g.texture.as_str()))
        {
            display
                .textures
                .entry(path.into())
                .or_insert_with(|| assets.load(format!("imported/{path}")));
        }
    }
    if display.target.is_none() {
        let mut target_image = Image::new_target_texture(
            320,
            576,
            TextureFormat::Rgba8Unorm,
            Some(TextureFormat::Rgba8UnormSrgb),
        );
        target_image.texture_descriptor.usage |=
            bevy::render::render_resource::TextureUsages::COPY_SRC;
        let target = images.add(target_image);
        let g = geometry;
        let camera = commands
            .spawn((
                Camera3d::default(),
                Msaa::Off,
                AmbientLight {
                    color: Color::WHITE,
                    brightness: 800.,
                    ..default()
                },
                Camera {
                    order: -2,
                    is_active: active,
                    clear_color: Color::NONE.into(),
                    output_mode: bevy::camera::CameraOutputMode::Write {
                        blend_state: Some(bevy::render::render_resource::BlendState::REPLACE),
                        clear_color: Color::NONE.into(),
                    },
                    ..default()
                },
                RenderTarget::Image(target.clone().into()),
                Projection::Perspective(PerspectiveProjection {
                    fov: g.camera_fov,
                    near: 0.1,
                    far: 100.,
                    ..default()
                }),
                Transform::from_translation(Vec3::from_array(g.camera_position))
                    .looking_at(Vec3::from_array(g.camera_target), Vec3::Y),
                Tonemapping::None,
                DebandDither::Disabled,
                RenderLayers::layer(2),
            ))
            .id();
        display.camera = Some(camera);
        // Original ModelWidget lights its portrait independently of world time.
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
    if active
        && display
            .portraits
            .as_ref()
            .is_none_or(|v| v.layers != game.clothes.layers)
    {
        if let Some(mut v) = display.portraits.take() {
            refresh(&mut v, &game.clothes.layers, &display.textures, &mut images);
            display.portraits = Some(v);
        } else if let Some(mut v) = visual(
            &game.clothes.layers,
            &display,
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
                            Transform::default(),
                            RenderLayers::layer(2),
                        ))
                        .id(),
                );
            }
            display.portraits = Some(v);
        }
        display.audit_frames = 0;
    }
    let removed: Vec<_> = display
        .avatars
        .iter()
        .filter(|(_, visual)| visual.root.is_none_or(|root| roots.get(root).is_err()))
        .map(|(&id, _)| id)
        .collect();
    for id in removed {
        if let Some(v) = display.avatars.remove(&id) {
            release(v, &mut commands, &mut images, &mut materials);
        }
    }
    if !roots.is_empty() && display.rig.is_empty() {
        display.rig = avatar_rig(geometry, &mut meshes);
    }
    for (root, avatar, pose) in &roots {
        let Some(layers) = client.avatar_layers(&game, avatar.0) else {
            continue;
        };
        let brightness = crate::render::light_intensity(terrain.light_at(pose.light_probe()));
        let tint = Color::linear_rgb(brightness, brightness, brightness);
        if let Some(v) = display.avatars.get(&avatar.0) {
            for handle in &v.materials {
                if materials
                    .get(handle)
                    .is_some_and(|m| m.base.base_color != tint)
                    && let Some(mut material) = materials.get_mut(handle)
                {
                    material.base.base_color = tint;
                }
            }
            if &v.layers == layers {
                continue;
            }
        }
        if let Some(mut v) = display.avatars.remove(&avatar.0) {
            refresh(&mut v, layers, &display.textures, &mut images);
            display.avatars.insert(avatar.0, v);
            continue;
        }
        let Some(mut v) = visual(layers, &display, &mut images, &mut materials, Some(tint)) else {
            continue;
        };
        v.root = Some(root);
        for part in &display.rig {
            let child = commands
                .spawn((
                    Mesh3d(part.mesh.clone()),
                    MeshMaterial3d(v.materials[part.layer].clone()),
                    Transform::from_translation(part.pivot)
                        .with_rotation(Quat::from_rotation_x(pose.swing() * part.swing)),
                    AvatarLimb(part.swing),
                    ChildOf(root),
                ))
                .id();
            v.entities.push(child);
        }
        display.avatars.insert(avatar.0, v);
    }
}
pub fn animate(
    poses: Query<&AvatarPose>,
    mut limbs: Query<(&ChildOf, &AvatarLimb, &mut Transform)>,
) {
    for (parent, limb, mut transform) in &mut limbs {
        if let Ok(pose) = poses.get(parent.parent()) {
            transform.rotation = Quat::from_rotation_x(pose.swing() * limb.0);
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
    if display.audit_frames != 30 || event.data.len() != 320 * 576 * 4 {
        return;
    }
    let image = Image::new(
        Extent3d {
            width: 320,
            height: 576,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        event.data.clone(),
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::default(),
    );
    if let Ok(image) = image.try_into_dynamic() {
        let _ = image.save("validation/clothing-preview-debug.png");
    }
    let mut counts: BTreeMap<[u8; 4], usize> = BTreeMap::new();
    for &p in event.data.as_chunks::<4>().0 {
        *counts.entry(p).or_default() += 1;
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
            std::fs::write("validation/clothing-preview-debug.json", data)
                .map_err(|error| error.to_string())
        })
    {
        warn!("Cannot write clothing portrait debug report: {error}");
    }
}
