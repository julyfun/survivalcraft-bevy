use bevy::{prelude::*, render::render_resource::Face};
use sc_client::options::{Choice, GraphicsPage, Options, SHADERPACK, SHADERPACK_LABEL};
use sc_render::camera_effects::{CameraEffect, CameraEffects, ShadowRule};
use sc_render::reflection::{PlanarReflection, ReflectionRule};
use sc_render::render::horizon::{HorizonOverride, HorizonOverrides};
use sc_render::sky_material::{SkyOverride, SkyOverrides};
use sc_render::render::layers::{Geometry, SurfaceLayer, SurfaceLayers, TerrainShaders};

pub const COMPLEX: Choice = Choice { id: "complex", label: "ui-shaderpack-complex" };
const WATER: &str = "complex.water";
const LEAVES: &str = "complex.leaves";
const SKY: &str = "complex.sky";
const GODRAYS: &str = "complex.godrays";
const POST: &str = "complex.post";
const SHADOW: &str = "complex.shadow";
const REFLECTION: &str = "complex.reflection";
const ON: &str = "on";
const SWITCH: [Choice; 2] = [
    Choice { id: ON, label: "ui-sound-on" },
    Choice { id: "off", label: "ui-sound-off" },
];
const REQUIRES: &[(&str, &str)] = &[(SHADERPACK, COMPLEX.id)];
pub const LOCALES: (&str, &str) = (
    include_str!("../locales/en-US.ftl"),
    include_str!("../locales/zh-CN.ftl"),
);

pub fn client(app: &mut App) {
    let mut options = app.world_mut().resource_mut::<Options>();
    let graphics = &mut options.graphics;
    graphics.register(SHADERPACK, SHADERPACK_LABEL, COMPLEX);
    graphics.register_page(GraphicsPage {
        id: "complex", label: "ui-complex-settings", when: (SHADERPACK, COMPLEX.id),
    });
    graphics.register_page_slot("complex", WATER, "ui-complex-water", &SWITCH);
    graphics.register_page_slot("complex", LEAVES, "ui-complex-leaves", &SWITCH);
    graphics.register_page_slot("complex", SKY, "ui-complex-sky", &SWITCH);
    graphics.register_page_slot("complex", GODRAYS, "ui-complex-godrays", &SWITCH);
    graphics.register_page_slot("complex", POST, "ui-complex-post", &SWITCH);
    graphics.set_default(POST, if cfg!(any(target_arch = "wasm32", target_os = "android")) { "off" } else { ON });
    graphics.register_page_slot("complex", SHADOW, "ui-complex-shadow", &SWITCH);
    graphics.set_default(SHADOW, "off");
    graphics.register_page_slot("complex", REFLECTION, "ui-complex-reflection", &SWITCH);
    graphics.set_default(REFLECTION, "off");
    let mut effects = app.world_mut().resource_mut::<CameraEffects>();
    effects.register(CameraEffect {
        option: POST, enabled_value: ON, requires: REQUIRES,
        tonemapping: bevy::core_pipeline::tonemapping::Tonemapping::KhronosPbrNeutral,
        bloom_intensity: 0.08,
    });
    effects.register_shadow(ShadowRule { option: SHADOW, enabled_value: ON, requires: REQUIRES });
    app.world_mut().resource_mut::<PlanarReflection>().register(ReflectionRule {
        option: REFLECTION, enabled_value: ON, requires: &[(SHADERPACK, COMPLEX.id), (WATER, ON)],
    });
    let mut shaders = app.world_mut().resource_mut::<Assets<Shader>>();
    let water = shaders.add(Shader::from_wesl(include_str!("water.wesl"), "shaders/complex_water.wesl"));
    let leaves = shaders.add(Shader::from_wesl(include_str!("leaves.wesl"), "shaders/complex_leaves.wesl"));
    let dome = shaders.add(Shader::from_wesl(include_str!("sky_dome.wesl"), "shaders/complex_sky_dome.wesl"));
    let clouds = shaders.add(Shader::from_wesl(include_str!("sky_clouds.wesl"), "shaders/complex_sky_clouds.wesl"));
    let horizon = shaders.add(Shader::from_wesl(include_str!("horizon.wesl"), "shaders/complex_horizon.wesl"));
    app.world_mut().resource_mut::<HorizonOverrides>().register(HorizonOverride {
        option: WATER, enabled_value: ON, requires: REQUIRES, fragment: horizon,
    });
    let mut sky = app.world_mut().resource_mut::<SkyOverrides>();
    sky.register(SkyOverride { option: SKY, enabled_value: ON, requires: REQUIRES, layer: 0, fragment: dome.clone(), strength: 0. });
    sky.register(SkyOverride { option: SKY, enabled_value: ON, requires: &[(SHADERPACK, COMPLEX.id), (GODRAYS, ON)], layer: 0, fragment: dome, strength: 1. });
    sky.register(SkyOverride { option: SKY, enabled_value: ON, requires: REQUIRES, layer: 1, fragment: clouds, strength: 0. });
    let mut layers = app.world_mut().resource_mut::<SurfaceLayers>();
    layers.register(SurfaceLayer {
        option: WATER, enabled_value: ON, requires: REQUIRES,
        geometry: Geometry::Fluid, matches: sc_world::fluids::is_water,
        shaders: TerrainShaders::Fragment(water), alpha: AlphaMode::Blend, cull: Some(Face::Back),
    });
    layers.register(SurfaceLayer {
        option: LEAVES, enabled_value: ON, requires: REQUIRES,
        geometry: Geometry::Cube, matches: |id| sc_render::leaves::supported(u32::from(id)),
        shaders: TerrainShaders::Vertex(leaves), alpha: AlphaMode::Mask(0.35), cull: None,
    });
}
