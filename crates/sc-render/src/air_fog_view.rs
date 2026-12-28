//! Shared source fog parameters for world surfaces, models and particles.
use crate::{
    air_fog::{self, Fog, Input},
    render::{
        FADE_SECONDS, Landscape, TerrainMaterial, VertexLight,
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
    /// start, density, vertical distance multiplier, 1 + extension (<= 0 = off)
    pub haze: Vec4,
    /// bottom, top, density, fragment-alpha policy (otherwise vertex alpha)
    pub layer: Vec4,
    /// x = mirror water_level, y = planar reflection active (0.0 or 1.0),
    /// z = overcast precipitation (0.0..1.0), w = liquid rain wetness (0.0..1.0, 0 in snow/underwater).
    pub mirror: Vec4,
}
impl Uniform {
    pub fn from_fog(fog: &Fog) -> Self {
        let c = Color::srgb_u8(fog.color[0], fog.color[1], fog.color[2]).to_linear();
        Self {
            color: Vec4::new(c.red, c.green, c.blue, 1.),
            haze: Vec4::new(fog.start, fog.density, fog.vertical, 1. + fog.extension),
            layer: Vec4::new(fog.bottom, fog.top, fog.fog_density, 0.),
            mirror: Vec4::ZERO,
        }
    }
    fn write_to(self, buffer: &mut ShaderBuffer) {
        buffer.clear();
        buffer.extend_from_slice(&[
            self.color.to_array(),
            self.haze.to_array(),
            self.layer.to_array(),
            self.mirror.to_array(),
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
    pub(crate) horizon: air_fog::HorizonRange,
    pub input: Option<Input>,
    pub fog: Option<Fog>,
    pub terrain_materials: usize,
    pub height_enabled: bool,
    pub active: Option<Fog>,
    pub uniform: Uniform,
}
#[derive(Resource)]
struct ShaderLibrary {
    _fog: Handle<Shader>,
    _sun: Handle<Shader>,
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
        _fog: assets.load("shaders/world_fog.wesl"),
        _sun: assets.load("shaders/terrain_sun.wesl"),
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
    Res<'w, crate::reflection::PlanarReflection>,
);

pub fn update(
    (world, game, client, options, reflection): FogInput,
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
    fog.extend_to_horizon(&input, state.horizon);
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
            extension: 0.,
        },
    );
    let mut uniform = Uniform::from_fog(&active);
    let rain = if enabled { input.rain } else { 0. };
    let wet = if enabled {
        let p = camera.0.translation.floor().as_ivec3();
        let shaft = sc_world::weather::column(&world, p.x, p.z);
        if shaft.kind == 0 {
            shaft.intensity
        } else {
            0.
        }
    } else {
        0.
    };
    uniform.mirror = Vec4::new(
        reflection.uniform.params.x,
        reflection.uniform.params.y,
        rain,
        wet,
    );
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

// High bits: positive fog endpoint, negative near weight (1..254), or zero for steady terrain.
// The low byte independently carries the previous light's weight.
fn terrain_tag(fade: f32, weight: u8) -> MeshTag {
    MeshTag::new((fade.to_bits() & !255) | u32::from(weight))
}

fn fog_end(tag: &MeshTag) -> f32 {
    f32::from_bits(tag.value & !255).max(0.)
}

#[test]
fn terrain_tag_channels_are_independent() {
    for end in [-254., -1., 0., 0.001, 31.125, 255.999, 512.] {
        for weight in [0, 1, 128, 255] {
            let tag = terrain_tag(end, weight);
            assert_eq!(tag.value as u8, weight);
            assert!((fog_end(&tag) - end.max(0.)).abs() <= end.abs() / 32768.);
        }
    }
}

/// Resolve visibility and horizon ownership once per column, before render extraction.
pub fn fade_chunks(
    air: Res<Presentation>,
    time: Res<Time<Real>>,
    mut scene: ResMut<Landscape>,
    mut materials: ResMut<Assets<HorizonMaterial>>,
    mut chunks: Query<(&mut MeshTag, &mut Visibility, Option<&mut VertexLight>), With<Mesh3d>>,
) {
    let Some(input) = air.input else { return };
    let eye = Vec3::from_array(input.eye).xz();
    let half = Vec2::splat(8.);
    let origin = (eye / 16.).floor().as_ivec2() - IVec2::splat(32);
    let previous = scene.chunk_mask(&materials);
    let mut mask = ChunkMask::new();
    // Quantize elapsed time, not frame duration, so high frame rates don't stall the fade.
    let ticks = |t: f64| (t * 255. / f64::from(FADE_SECONDS)).floor();
    let now = time.elapsed_secs_f64();
    let advance = (ticks(now) - ticks(now - time.delta_secs_f64())) as u8;

    let scene = &mut *scene;
    let backdrop = air.horizon.distance() > 0. && previous.is_some();
    for (&key, chunk) in &mut scene.meshes {
        let delta = eye - (key.as_vec2() * 16. + half);
        let distance = delta.length();
        let mut visible = distance <= input.visibility;
        if !backdrop && chunk.settled == Some(visible) {
            continue;
        }
        let mut surfaces = chunk.surfaces().peekable();
        let Some(&(first, has_ground)) = surfaces.peek() else {
            continue;
        };
        let Ok((tag, visibility, _)) = chunks.get(first) else {
            continue;
        };
        let hidden = *visibility == Visibility::Hidden;
        let mut fade = fog_end(tag);
        if !visible {
            fade = 0.;
        } else if hidden {
            fade = (delta.abs() - half).length().max(0.001);
        } else if fade > 0. {
            fade += 32. * time.delta_secs();
        }
        if fade >= input.visibility {
            fade = 0.;
        }

        if visible
            && has_ground
            && air.horizon.distance() > 0.
            && let Some((previous, old_origin)) = previous
        {
            // The previous window has its own origin. A visible chunk without an
            // earlier mask entry already owns its pixels when the backdrop arrives.
            let start = match (hidden, previous.weight(key - old_origin)) {
                (true, _) => 0,
                (false, 0) => 255,
                (false, value) => value,
            };
            let limit = ((input.visibility - distance) * (255. / 16.)).round() as u8;
            let mut near = 255;
            if (start < 255 || limit < 255) && scene.horizon.has_backdrop(key) {
                near = start.saturating_add(advance).min(limit);
                visible = near != 0;
                fade = if visible && near < 255 {
                    -f32::from(near)
                } else {
                    0.
                };
            }
            mask.cover(key - origin, near, &chunk.band);
        }
        let target = if visible {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
        let mut settled = fade == 0.;
        for (entity, _) in surfaces {
            let Ok((mut tag, mut visibility, light)) = chunks.get_mut(entity) else {
                continue;
            };
            let weight = light.map_or(0, |mut l| l.weight(time.elapsed_secs()));
            settled &= weight == 0;
            visibility.set_if_neq(target);
            tag.set_if_neq(terrain_tag(fade, weight));
        }
        chunk.settled = settled.then_some(visible);
    }
    scene.set_mask(&mut materials, origin, mask);
}
