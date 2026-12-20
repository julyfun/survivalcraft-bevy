//! Shared source fog parameters for world surfaces, models and particles.
use crate::{
    air_fog::{self, Fog, Input},
    render::{
        Landscape, TerrainMaterial, VertexLight,
        horizon::{ChunkMask, HorizonMaterial},
    },
};
use bevy::{
    mesh::MeshTag,
    pbr::{ExtendedMaterial, MaterialExtension},
    prelude::*,
    render::{
        render_resource::{AsBindGroup, ShaderType},
        storage::ShaderBuffer,
    },
    shader::ShaderRef,
};
use sc_client::{Player, Session};
use sc_world::terrain::{Terrain, key};
pub type FogMaterial = ExtendedMaterial<StandardMaterial, FogExtension>;
#[derive(Clone, Copy, Debug, Default, PartialEq, Reflect, ShaderType)]
pub struct Uniform {
    pub color: Vec4,
    /// start, density, vertical distance multiplier, haze gain (1 = linear, <= 0 = off)
    pub haze: Vec4,
    /// bottom, top, density, fragment-alpha policy (otherwise vertex alpha)
    pub layer: Vec4,
}
impl Uniform {
    pub fn from_fog(fog: &Fog) -> Self {
        let c = Color::srgb_u8(fog.color[0], fog.color[1], fog.color[2]).to_linear();
        Self {
            color: Vec4::new(c.red, c.green, c.blue, 1.),
            haze: Vec4::new(fog.start, fog.density, fog.vertical, fog.haze_gain()),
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
pub struct FogExtension {
    pub fog: Uniform,
    #[storage(102, read_only, visibility(fragment))]
    shared_fog: Handle<ShaderBuffer>,
    /// Native material probes carry fixed source parameters.
    pub fixed: bool,
    pub model: bool,
}
impl From<&FogExtension> for Uniform {
    fn from(extension: &FogExtension) -> Self {
        extension.fog.material(extension.fixed, extension.model)
    }
}
impl MaterialExtension for FogExtension {
    fn fragment_shader() -> ShaderRef {
        "shaders/air_fog.wesl".into()
    }
}
pub fn material(base: StandardMaterial) -> FogMaterial {
    FogMaterial {
        base,
        extension: default(),
    }
}
#[derive(Resource, Default)]
pub struct Presentation {
    pub(crate) horizon_distance: f32,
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
    terrain: Res<Assets<TerrainMaterial>>,
    mut buffers: ResMut<Assets<ShaderBuffer>>,
    mut state: ResMut<Presentation>,
    mut clear: ResMut<ClearColor>,
) {
    state.terrain_materials = terrain.len();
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
    let mut fog = air_fog::parameters(&input);
    if state.horizon_distance > input.visibility {
        fog.extend_to_horizon(input.rain, state.horizon_distance);
    }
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
            extended: false,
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

// Keep the high 24 bits of the positive fog endpoint and reserve the low byte
// for the previous light's weight. Zero disables each channel independently.
fn terrain_tag(end: f32, weight: u8) -> MeshTag {
    MeshTag::new((end.to_bits() & !255) | u32::from(weight))
}

pub(crate) fn fog_end(tag: &MeshTag) -> f32 {
    f32::from_bits(tag.value & !255)
}

#[test]
fn terrain_tag_channels_are_independent() {
    for end in [0., 0.001, 31.125, 255.999, 512.] {
        for weight in [0, 1, 128, 255] {
            let tag = terrain_tag(end, weight);
            assert_eq!(tag.value as u8, weight);
            assert!((fog_end(&tag) - end).abs() <= end / 32768.);
        }
    }
}

type ChunkSurface<'a> = (
    &'a Transform,
    &'a MeshMaterial3d<TerrainMaterial>,
    &'a mut MeshTag,
    &'a mut Visibility,
    Option<&'a mut VertexLight>,
);

/// Resolve visibility and horizon ownership together, before render extraction.
pub fn fade_chunks(
    air: Res<Presentation>,
    time: Res<Time<Real>>,
    world: Res<Terrain>,
    scene: Res<Landscape>,
    mut materials: ResMut<Assets<HorizonMaterial>>,
    mut chunks: Query<ChunkSurface, With<Mesh3d>>,
) {
    let Some(input) = air.input else { return };
    let eye = Vec3::from_array(input.eye).xz();
    let half = Vec2::splat(8.);
    let range_squared = input.visibility * input.visibility;
    let step = 32. * time.delta_secs();
    let mut mask = ChunkMask::new(eye);
    let section = (input.eye[1] as i32).clamp(0, sc_core::WORLD_HEIGHT - 1) as u16 / 16;
    for (transform, material, mut tag, mut visibility, light) in &mut chunks {
        let weight = light.map_or(0, |mut l| l.weight(time.elapsed_secs()));
        let delta = eye - (transform.translation.xz() + half);
        if delta.length_squared() > range_squared {
            visibility.set_if_neq(Visibility::Hidden);
            tag.set_if_neq(MeshTag::default());
            continue;
        }
        let key = (transform.translation.xz() / 16.).as_ivec2();
        let end = fog_end(&tag);
        let hidden = *visibility == Visibility::Hidden;
        if air.horizon_distance > 0.
            && scene.is_ground(material)
            && world.chunks.get(&key).is_some_and(|c| {
                c.light.is_some() && c.band.start == 0 && c.band.contains(&section)
            })
        {
            mask.cover(key);
        }
        let end = if !hidden && end == 0. || air.horizon_distance > 0. && scene.has_backdrop(key) {
            0.
        } else if hidden {
            // The nearest corner lies on the camera's side of each center axis.
            (delta.abs() - half).length().max(0.001)
        } else {
            end + step
        };
        visibility.set_if_neq(Visibility::Inherited);
        let haze_end = if end >= input.visibility { 0. } else { end };
        tag.set_if_neq(terrain_tag(haze_end, weight));
    }
    scene.set_mask(&mut materials, mask);
}
