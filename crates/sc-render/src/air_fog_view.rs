//! Shared source fog parameters for world surfaces, models and particles.
use sc_client::{
    Player,
    Session,
};
use crate::air_fog::{self, Fog, Input};
use sc_world::terrain::{Terrain, key};
use bevy::{
    mesh::{MeshTag, MeshVertexAttribute, MeshVertexBufferLayoutRef, VertexFormat},
    pbr::{ExtendedMaterial, MaterialExtension, MaterialExtensionKey, MaterialExtensionPipeline},
    prelude::*,
    render::{
        render_resource::{
            AsBindGroup, RenderPipelineDescriptor, ShaderType, SpecializedMeshPipelineError,
        },
        storage::ShaderBuffer,
    },
    shader::ShaderRef,
};
pub const ATTRIBUTE_PACKED_COLOR: MeshVertexAttribute =
    MeshVertexAttribute::new("ScbPackedColor", 988_540_917, VertexFormat::Unorm16x4);
pub type FogMaterial = ExtendedMaterial<StandardMaterial, FogExtension>;
#[derive(Clone, Copy, Debug, Default, PartialEq, Reflect, ShaderType)]
pub struct Uniform {
    pub color: Vec4,
    /// start, density, vertical distance multiplier, enabled
    pub haze: Vec4,
    /// bottom, top, density, fragment-alpha policy (otherwise vertex alpha)
    pub layer: Vec4,
}
impl Uniform {
    pub fn from_fog(fog: &Fog) -> Self {
        let c = Color::srgb_u8(fog.color[0], fog.color[1], fog.color[2]).to_linear();
        Self {
            color: Vec4::new(c.red, c.green, c.blue, 1.),
            haze: Vec4::new(fog.start, fog.density, fog.vertical, 1.),
            layer: Vec4::new(fog.bottom, fog.top, fog.fog_density, 0.),
        }
    }
    fn write_to(self, buffer: &mut ShaderBuffer) {
        buffer.clear();
        buffer.extend_from_slice(&[
            self.color.to_array(),
            self.haze.to_array(),
            self.layer.to_array(),
        ]);
    }

    pub fn material(self, fixed: bool, model: bool) -> Self {
        let mut fog = if fixed { self } else { Self::default() };
        // Zero selects the shared buffer. A fixed probe can also disable fog.
        if fixed && fog.haze.w == 0. {
            fog.haze.w = -1.;
        }
        fog.layer.w = if model { 1. } else { 0. };
        fog
    }
}
#[derive(Asset, AsBindGroup, Reflect, Clone, Debug, Default)]
#[uniform(101, Uniform)]
#[bind_group_data(bool)]
pub struct FogExtension {
    pub fog: Uniform,
    #[storage(102, read_only, visibility(fragment))]
    shared_fog: Handle<ShaderBuffer>,
    /// Native material probes carry fixed source parameters.
    pub fixed: bool,
    pub model: bool,
    terrain: bool,
}
impl From<&FogExtension> for Uniform {
    fn from(extension: &FogExtension) -> Self {
        extension.fog.material(extension.fixed, extension.model)
    }
}
impl From<&FogExtension> for bool {
    fn from(extension: &FogExtension) -> Self {
        extension.terrain
    }
}
impl MaterialExtension for FogExtension {
    fn fragment_shader() -> ShaderRef {
        "shaders/air_fog.wesl".into()
    }
    fn specialize(
        _: &MaterialExtensionPipeline,
        descriptor: &mut RenderPipelineDescriptor,
        layout: &MeshVertexBufferLayoutRef,
        key: MaterialExtensionKey<Self>,
    ) -> Result<(), SpecializedMeshPipelineError> {
        if key.bind_group_data
            && let Some(fragment) = &mut descriptor.fragment
        {
            fragment.shader_defs.push("SCB_TERRAIN".into());
            #[cfg(all(target_os = "android", feature = "android-profile"))]
            let unlit = crate::android_profile::unlit_terrain_shader();
            #[cfg(not(all(target_os = "android", feature = "android-profile")))]
            let unlit = true;
            if unlit {
                fragment.shader_defs.push("SCB_UNLIT_TERRAIN".into());
            }
        }
        if layout.0.contains(ATTRIBUTE_PACKED_COLOR)
            && !layout.0.contains(Mesh::ATTRIBUTE_COLOR)
        {
            let prepass = descriptor
                .vertex
                .shader_defs
                .iter()
                .any(|def| *def == "PREPASS_PIPELINE".into());
            let location = if prepass { 7 } else { 5 };
            if let Ok(packed) = layout
                .0
                .get_layout(&[ATTRIBUTE_PACKED_COLOR.at_shader_location(location)])
                && let Some(attr) = packed.attributes.first()
                && let Some(buffer) = descriptor.vertex.buffers.first_mut()
            {
                buffer.attributes.push(*attr);
                descriptor.vertex.shader_defs.push("VERTEX_COLORS".into());
                if let Some(fragment) = &mut descriptor.fragment {
                    fragment.shader_defs.push("VERTEX_COLORS".into());
                }
            }
        }
        Ok(())
    }
}
pub fn material(base: StandardMaterial) -> FogMaterial {
    FogMaterial {
        base,
        extension: default(),
    }
}
pub fn terrain_material(base: StandardMaterial) -> FogMaterial {
    FogMaterial {
        base,
        extension: FogExtension {
            terrain: true,
            ..default()
        },
    }
}
#[derive(Resource, Default)]
pub struct Presentation {
    pub input: Option<Input>,
    pub fog: Option<Fog>,
    pub terrain_materials: usize,
    pub height_enabled: bool,
    pub active: Option<Fog>,
    pub uniform: Uniform,
}
#[derive(Resource)]
struct ShaderLibrary {
    _handle: Handle<Shader>,
}
pub fn setup(
    mut commands: Commands,
    assets: Res<AssetServer>,
    mut buffers: ResMut<Assets<ShaderBuffer>>,
) {
    let mut buffer = ShaderBuffer {
        label: "world fog".into(),
        ..default()
    };
    Uniform::default().write_to(&mut buffer);
    if let Err(error) = buffers.insert(AssetId::<ShaderBuffer>::default(), buffer) {
        error!("Could not initialize the shared fog buffer: {error}");
    }
    commands.insert_resource(ShaderLibrary {
        _handle: assets.load("shaders/world_fog.wesl"),
    });
}
fn sample(world: &Terrain, game: &Session, eye: Vec3, direction: Vec3, visibility: f32) -> Input {
    let p = eye.floor().as_ivec3();
    let temperature = world.chunks.get(&key(p)).map_or(0, |c| {
        i32::from(c.climate[((p.x & 15) + 16 * (p.z & 15)) as usize].0)
    });
    Input {
        flash: game.lightning.as_ref().map_or(0., |v| v.brightness),
        year: game.environment.year,
        time: game.environment.time_of_day,
        starts: game.environment.starts,
        visibility,
        temperature: (temperature + game.environment.season_temperature).max(0),
        seed: game.weather.fog_seed,
        rain: game.weather.precipitation,
        intensity: game.weather.fog_intensity,
        progress: game.weather.fog_progress,
        eye: eye.to_array(),
        direction: direction.to_array(),
    }
}
type FogInput<'w> = (
    Res<'w, Terrain>,
    Res<'w, Session>,
    Res<'w, sc_client::client::Client>,
    Res<'w, sc_client::options::Options>,
);

pub fn update(
    (world, game, client, options): FogInput,
    mut liquid: ResMut<sc_client::bridge::LiquidFogPresentation>,
    mut camera: Single<(&Transform, &mut DistanceFog), With<Player>>,
    surfaces: Res<Assets<FogMaterial>>,
    mut buffers: ResMut<Assets<ShaderBuffer>>,
    mut state: ResMut<Presentation>,
    mut clear: ResMut<ClearColor>,
) {
    if !game.started {
        state.height_enabled = false;
        return;
    }
    let radius = options.mesh_radius(&client);
    let input = sample(
        &world,
        &game,
        camera.0.translation,
        *camera.0.forward(),
        (radius * 16) as f32,
    );
    let fog = air_fog::parameters(&input);
    let enabled = liquid.active.is_none();
    state.height_enabled = enabled;
    let active = liquid.active.as_ref().map_or_else(
        || fog.clone(),
        |f| Fog {
            color: f.color,
            start: f.start,
            density: f.density,
            bottom: f.bottom,
            top: f.top,
            fog_density: f.fog_density,
            vertical: f.vertical,
        },
    );
    let uniform = Uniform::from_fog(&active);
    if state.uniform != uniform
        && let Some(mut buffer) = buffers.get_mut(AssetId::<ShaderBuffer>::default())
    {
        uniform.write_to(&mut buffer);
        state.uniform = uniform;
    }
    state.active = Some(active);
    if surfaces.is_changed() {
        state.terrain_materials = surfaces
            .iter()
            .filter(|(_, m)| m.base.fog_enabled && !m.extension.fixed)
            .count();
    }
    if enabled {
        camera.1.color = Color::srgb_u8(fog.color[0], fog.color[1], fog.color[2]);
        camera.1.falloff = FogFalloff::Linear {
            start: fog.start,
            end: fog.start + 1. / fog.density,
        };
        // Clear uncovered pixels consistently with the directional sky dome.
        let c = air_fog::sky_color(&input, &fog, [input.direction[0], 0., input.direction[2]]);
        clear.0 = Color::srgb_u8(c[0], c[1], c[2]);
    }
    if let FogFalloff::Linear { start, end } = camera.1.falloff {
        liquid.applied_falloff = [start, end];
    }
    let c = camera.1.color.to_srgba();
    liquid.applied_color = [c.red, c.green, c.blue, c.alpha];
    state.input = Some(input);
    state.fog = Some(fog);
}

/// Hidden chunks start at the nearest corner when their center comes into range.
/// A visible mesh with a zero tag uses the full scene haze.
pub fn fade_chunks(
    air: Res<Presentation>,
    time: Res<Time<Real>>,
    mut chunks: Query<(&Transform, &mut MeshTag, &mut Visibility), With<MeshMaterial3d<FogMaterial>>>,
) {
    let Some(input) = air.input else { return };
    let eye = Vec3::from_array(input.eye).xz();
    let half = Vec2::splat(8.);
    let range_squared = input.visibility * input.visibility;
    let step = 32. * time.delta_secs();
    for (transform, mut tag, mut visibility) in &mut chunks {
        let delta = eye - (transform.translation.xz() + half);
        if delta.length_squared() > range_squared {
            visibility.set_if_neq(Visibility::Hidden);
            tag.set_if_neq(MeshTag::default());
            continue;
        }
        let end = if *visibility == Visibility::Hidden {
            *visibility = Visibility::Inherited;
            // The nearest corner lies on the camera's side of each center axis.
            (delta.abs() - half).length().max(0.001)
        } else if tag.value != 0 {
            f32::from_bits(tag.value) + step
        } else {
            continue;
        };
        let haze_end = if end >= input.visibility { 0. } else { end };
        tag.set_if_neq(MeshTag::new(haze_end.to_bits()));
    }
}
