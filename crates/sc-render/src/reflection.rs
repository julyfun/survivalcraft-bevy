//! Optional half-resolution planar reflection at the world's sea level.
use crate::render::{TerrainMaterial, horizon::HorizonMaterial};
use bevy::{
    asset::RenderAssetUsages,
    camera::{
        CameraOutputMode, Hdr, RenderTarget,
        visibility::RenderLayers,
    },
    core_pipeline::tonemapping::{DebandDither, Tonemapping},
    prelude::*,
    render::render_resource::{
        Extent3d, ShaderType, TextureDimension, TextureFormat, TextureUsages,
    },
    render::storage::ShaderBuffer,
    window::PrimaryWindow,
};
use sc_client::{
    Player, Session,
    options::{GraphicsOptions, Options},
};
use sc_world::terrain::Terrain;

/// Render layer isolating blended plugin water from the reflection camera.
pub const WATER_LAYER: usize = 5;

pub struct ReflectionRule {
    pub option: &'static str,
    pub enabled_value: &'static str,
    pub requires: &'static [(&'static str, &'static str)],
}

#[derive(ShaderType, Clone, Copy, Debug, PartialEq, Default)]
pub struct ReflectionUniform {
    pub view_proj: Mat4,
    /// `x = water_level`, `y = active (0.0 or 1.0)`.
    pub params: Vec4,
}

#[derive(Component)]
pub struct ReflectionCamera;

#[derive(Resource, Default)]
pub struct PlanarReflection {
    rules: Vec<ReflectionRule>,
    fallback: Handle<Image>,
    buffer: Handle<ShaderBuffer>,
    shader: Handle<Shader>,
    target: Option<Handle<Image>>,
    camera: Option<Entity>,
    size: UVec2,
    pub uniform: ReflectionUniform,
    pub active: bool,
}

impl PlanarReflection {
    pub fn register(&mut self, rule: ReflectionRule) {
        self.rules.push(rule);
    }

    pub fn fallback(&self) -> Handle<Image> {
        self.fallback.clone()
    }

    pub fn buffer(&self) -> Handle<ShaderBuffer> { self.buffer.clone() }

    pub fn enabled(&self, graphics: &GraphicsOptions) -> bool {
        self.rules.iter().any(|rule| {
            rule.requires
                .iter()
                .all(|(slot, value)| graphics.selected(slot).id == *value)
                && graphics.selected(rule.option).id == rule.enabled_value
        })
    }
}

pub fn setup(mut reflection: ResMut<PlanarReflection>, mut images: ResMut<Assets<Image>>, mut buffers: ResMut<Assets<ShaderBuffer>>, assets: Res<AssetServer>) {
    let image = Image::new_fill(
        Extent3d {
            width: 1,
            height: 1,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        &[0; 8],
        TextureFormat::Rgba16Float,
        RenderAssetUsages::RENDER_WORLD,
    );
    reflection.fallback = images.add(image);
    let mut buffer = ShaderBuffer { label: "planar reflection".into(), ..default() };
    write_uniform(&mut buffer, reflection.uniform);
    reflection.buffer = buffers.add(buffer);
    reflection.shader = assets.load("shaders/reflection.wesl");
}

fn write_uniform(buffer: &mut ShaderBuffer, value: ReflectionUniform) {
    buffer.clear();
    buffer.extend_from_slice(&value.view_proj.to_cols_array_2d());
    buffer.extend_from_slice(&[value.params.to_array()]);
}

fn new_target(width: u32, height: u32) -> Image {
    let mut image = Image::new_uninit(
        Extent3d {
            width: width.max(64),
            height: height.max(64),
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        TextureFormat::Rgba16Float,
        RenderAssetUsages::RENDER_WORLD,
    );
    image.texture_descriptor.usage = TextureUsages::TEXTURE_BINDING
        | TextureUsages::COPY_DST
        | TextureUsages::RENDER_ATTACHMENT;
    image
}

type MainCameraQuery = (
    &'static Transform,
    &'static Projection,
    Option<&'static DistanceFog>,
);
type MirrorCameraQuery = (
    &'static mut Camera,
    &'static mut RenderTarget,
    &'static mut Transform,
    &'static mut Projection,
);
type MainCameraFilter = (
    With<Player>,
    Without<crate::first_person::FirstPersonCamera>,
    Without<ReflectionCamera>,
);

#[expect(
    clippy::too_many_arguments,
    reason = "syncs reflection camera, target texture, and material bindings"
)]
pub fn sync(
    mut commands: Commands,
    game: Res<Session>,
    world: Res<Terrain>,
    options: Res<Options>,
    windows: Query<&Window, With<PrimaryWindow>>,
    main_cameras: Query<MainCameraQuery, MainCameraFilter>,
    mut mirror_cameras: Query<MirrorCameraQuery, With<ReflectionCamera>>,
    mut images: ResMut<Assets<Image>>,
    mut materials: ResMut<Assets<TerrainMaterial>>,
    mut horizon_materials: ResMut<Assets<HorizonMaterial>>,
    mut buffers: ResMut<Assets<ShaderBuffer>>,
    mut reflection: ResMut<PlanarReflection>,
) {
    let continent = world.continent();
    let water_level = continent.ocean_level() as f32 + sc_world::fluids::FULL_SURFACE_HEIGHT;
    let active_inputs = (game.started && reflection.enabled(&options.graphics))
        .then(|| {
            let (tf, proj, _) = main_cameras.iter().next()?;
            let window = windows.single().ok()?;
            (tf.translation.y > water_level + 0.05).then_some((tf, proj, window))
        })
        .flatten();

    let Some((main_tf, main_proj, window)) = active_inputs else {
        if let Some(entity) = reflection.camera.take() {
            commands.entity(entity).despawn();
        }
        reflection.target = None;
        reflection.size = UVec2::ZERO;
        reflection.active = false;
        let uniform = ReflectionUniform {
            view_proj: Mat4::IDENTITY,
            params: Vec4::new(water_level, 0., 0., 0.),
        };
        if reflection.uniform != uniform {
            if let Some(mut buffer) = buffers.get_mut(&reflection.buffer) { write_uniform(&mut buffer, uniform); }
            reflection.uniform = uniform;
        }
        sync_materials(&reflection, &mut materials, &mut horizon_materials);
        return;
    };

    let wanted_size = UVec2::new(
        (window.physical_width() / 2).max(64),
        (window.physical_height() / 2).max(64),
    );
    let target = match reflection.target.clone() {
        Some(handle) if reflection.size == wanted_size => handle,
        _ => {
            let handle = images.add(new_target(wanted_size.x, wanted_size.y));
            reflection.size = wanted_size;
            reflection.target = Some(handle.clone());
            handle
        }
    };

    let pos = main_tf.translation;
    let mirrored_pos = Vec3::new(pos.x, 2. * water_level - pos.y, pos.z);
    let forward = main_tf.forward().as_vec3();
    let mirrored_fwd = Vec3::new(forward.x, -forward.y, forward.z).normalize_or_zero();
    let mirrored_tf = Transform::from_translation(mirrored_pos).looking_to(mirrored_fwd, Vec3::Y);
    let view_proj = main_proj.get_clip_from_view() * mirrored_tf.to_matrix().inverse();

    if let Some(entity) = reflection.camera
        && let Ok((mut camera, mut rt, mut tf, mut proj)) = mirror_cameras.get_mut(entity)
    {
        camera.is_active = true;
        *rt = RenderTarget::Image(target.into());
        *tf = mirrored_tf;
        *proj = main_proj.clone();
    } else {
        let entity = commands
            .spawn((
                ReflectionCamera,
                Camera3d::default(),
                Camera {
                    order: -1,
                    output_mode: CameraOutputMode::default(),
                    ..default()
                },
                Hdr,
                Msaa::Off,
                Tonemapping::None,
                DebandDither::Disabled,
                RenderTarget::Image(target.into()),
                RenderLayers::layer(0),
                main_proj.clone(),
                mirrored_tf,
            ))
            .id();
        reflection.camera = Some(entity);
    }

    reflection.active = true;
    let uniform = ReflectionUniform {
        view_proj,
        params: Vec4::new(water_level, 1., 0., 0.),
    };
    if reflection.uniform != uniform {
        if let Some(mut buffer) = buffers.get_mut(&reflection.buffer) { write_uniform(&mut buffer, uniform); }
        reflection.uniform = uniform;
    }
    sync_materials(&reflection, &mut materials, &mut horizon_materials);
}

fn sync_materials(
    reflection: &PlanarReflection,
    materials: &mut Assets<TerrainMaterial>,
    horizons: &mut Assets<HorizonMaterial>,
) {
    let tex = reflection.target.as_ref().filter(|_| reflection.active).unwrap_or(&reflection.fallback);
    let dirty: Vec<_> = materials.iter().filter_map(|(id, mat)| {
        (mat.shared_reflection != reflection.buffer ||
            (mat.alpha == AlphaMode::Blend && mat.reflection_texture != *tex)).then_some(id)
    }).collect();
    for id in dirty {
        if let Some(mut mat) = materials.get_mut(id) {
            mat.shared_reflection = reflection.buffer.clone();
            if mat.alpha == AlphaMode::Blend { mat.reflection_texture = tex.clone(); }
        }
    }
    let dirty: Vec<_> = horizons.iter().filter_map(|(id, mat)| {
        (mat.shared_reflection != reflection.buffer || mat.reflection_texture != *tex).then_some(id)
    }).collect();
    for id in dirty {
        if let Some(mut mat) = horizons.get_mut(id) {
            mat.shared_reflection = reflection.buffer.clone();
            mat.reflection_texture = tex.clone();
        }
    }
}
