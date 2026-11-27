//! Shared source fog parameters for world surfaces, models and particles.
use crate::{
    Player, Session,
    air_fog::{self, Fog, Input},
    terrain::{Terrain, key},
};
use bevy::{
    pbr::{ExtendedMaterial, MaterialExtension},
    prelude::*,
    render::render_resource::{AsBindGroup, ShaderType},
    shader::ShaderRef,
};
pub type FogMaterial = ExtendedMaterial<StandardMaterial, FogExtension>;
#[derive(Clone, Copy, Debug, Default, Reflect, ShaderType)]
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
}
#[derive(Asset, AsBindGroup, Reflect, Clone, Debug, Default)]
pub struct FogExtension {
    #[uniform(101)]
    pub fog: Uniform,
    /// Native material probes carry fixed source parameters.
    pub fixed: bool,
    pub model: bool,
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
    pub input: Option<Input>,
    pub fog: Option<Fog>,
    pub terrain_materials: usize,
    pub height_enabled: bool,
    pub active: Option<Fog>,
}
#[derive(Resource)]
struct ShaderLibrary {
    _handle: Handle<Shader>,
}
pub fn setup(mut commands: Commands, assets: Res<AssetServer>) {
    commands.insert_resource(ShaderLibrary {
        _handle: assets.load("shaders/world_fog.wesl"),
    });
}
#[derive(bevy::ecs::system::SystemParam)]
pub struct Materials<'w> {
    pub surfaces: ResMut<'w, Assets<FogMaterial>>,
    pub particles: ResMut<'w, Assets<crate::weather_splash_view::SplashMaterial>>,
    pub clothes: ResMut<'w, Assets<crate::clothing_view::ClothingMaterial>>,
}
pub fn sample(world: &Terrain, game: &Session, eye: Vec3, direction: Vec3) -> Input {
    let p = eye.floor().as_ivec3();
    let temperature = world.chunks.get(&key(p)).map_or(0, |c| {
        i32::from(c.climate[((p.x & 15) + 16 * (p.z & 15)) as usize].0)
    });
    Input {
        flash: game.lightning.as_ref().map_or(0., |v| v.brightness),
        year: game.environment.year,
        time: game.environment.time_of_day,
        starts: game.environment.starts,
        // Terrain presentation retains a four-chunk radius (64m).
        visibility: 64.,
        temperature: (temperature + game.environment.season_temperature).max(0),
        seed: game.weather.fog_seed,
        rain: game.weather.precipitation,
        intensity: game.weather.fog_intensity,
        progress: game.weather.fog_progress,
        eye: eye.to_array(),
        direction: direction.to_array(),
    }
}
pub fn update(
    world: Res<Terrain>,
    game: Res<Session>,
    mut liquid: ResMut<crate::liquid_fog_ui::Presentation>,
    mut camera: Single<(&Transform, &mut DistanceFog), With<Player>>,
    mut materials: Materials,
    mut state: ResMut<Presentation>,
    mut clear: ResMut<ClearColor>,
) {
    let input = sample(&world, &game, camera.0.translation, *camera.0.forward());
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
    state.active = Some(active);
    state.terrain_materials = 0;
    for (_, m) in materials.surfaces.iter_mut() {
        if !m.extension.fixed {
            m.extension.fog = uniform;
            m.extension.fog.color.w = m.base.base_color.to_linear().alpha;
            m.extension.fog.layer.w = if m.extension.model { 1. } else { 0. };
            state.terrain_materials += 1;
        }
    }
    for (_, m) in materials.particles.iter_mut() {
        if !m.extension.fixed {
            m.extension.fog = uniform;
            m.extension.fog.color.w = m.base.base_color.to_linear().alpha;
        }
    }
    for (_, m) in materials.clothes.iter_mut() {
        if !m.extension.fixed {
            m.extension.fog = uniform;
            m.extension.fog.layer.w = 1.;
        }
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
