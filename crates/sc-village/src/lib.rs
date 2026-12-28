use bevy::{light::ShadowFilteringMethod, prelude::*};
use sc_client::options::{Choice, Options, SHADERPACK, SHADERPACK_LABEL};
use sc_render::{
    render::layers::{FragmentOverride, HorizonOverrides, SurfaceLayers, TerrainOverrides},
    sky::{ShadowRules, SkyLayer},
    sky_material::{SkyMaterial, SkyOverride, SkyOverrides},
};

const VILLAGE: Choice = Choice {
    id: "village",
    label: "ui-shaderpack-village",
};

pub const LOCALES: (&str, &str) = (
    include_str!("../locales/en-US.ftl"),
    include_str!("../locales/zh-CN.ftl"),
);

pub fn client(app: &mut App) {
    app.add_systems(Update, shadow_filter)
        .add_systems(PostUpdate, cloud_density);
    let world = app.world_mut();
    world
        .resource_mut::<Options>()
        .graphics
        .register(SHADERPACK, SHADERPACK_LABEL, VILLAGE);
    world
        .resource_mut::<ShadowRules>()
        .register(&[(SHADERPACK, VILLAGE.id)]);
    world
        .resource_mut::<SurfaceLayers>()
        .register_natural_tint(SHADERPACK, VILLAGE.id);

    let mut shaders = world.resource_mut::<Assets<Shader>>();
    let air = shaders.add(Shader::from_wesl(
        include_str!("air.wesl"),
        "shaders/village_air.wesl",
    ));
    let sky = shaders.add(Shader::from_wesl(
        include_str!("sky.wesl"),
        "shaders/village_sky.wesl",
    ));
    let mut layer = |src, path: &'static str| {
        let mut shader = Shader::from_wesl(src, path);
        shader.file_dependencies.push(air.clone());
        FragmentOverride {
            option: SHADERPACK,
            enabled_value: VILLAGE.id,
            fragment: shaders.add(shader),
        }
    };
    let terrain = layer(include_str!("terrain.wesl"), "shaders/village_terrain.wesl");
    let horizon = layer(include_str!("horizon.wesl"), "shaders/village_horizon.wesl");
    world.resource_mut::<SkyOverrides>().register(SkyOverride {
        option: SHADERPACK,
        enabled_value: VILLAGE.id,
        layer: 0,
        fragment: sky,
    });
    world.resource_mut::<TerrainOverrides>().0.register(terrain);
    world.resource_mut::<HorizonOverrides>().0.register(horizon);
}

fn shadow_filter(
    options: Res<Options>,
    mut commands: Commands,
    cameras: Query<(Entity, Option<&ShadowFilteringMethod>), With<sc_client::Player>>,
) {
    let sharp = options.graphics.is_selected(SHADERPACK, VILLAGE.id);
    for (entity, current) in &cameras {
        if sharp && current != Some(&ShadowFilteringMethod::Hardware2x2) {
            commands
                .entity(entity)
                .insert(ShadowFilteringMethod::Hardware2x2);
        } else if !sharp && current == Some(&ShadowFilteringMethod::Hardware2x2) {
            commands
                .entity(entity)
                .insert(ShadowFilteringMethod::default());
        }
    }
}

// Keep the game's moving, premultiplied cloud layer for storms.
fn cloud_density(
    options: Res<Options>,
    air: Res<sc_render::air_fog_view::Presentation>,
    layers: Query<(&SkyLayer, &MeshMaterial3d<SkyMaterial>)>,
    mut materials: ResMut<Assets<SkyMaterial>>,
) {
    let Some((_, clouds)) = layers.iter().find(|(layer, _)| layer.0 == 1) else {
        return;
    };
    let mut color = Color::WHITE;
    if options.graphics.is_selected(SHADERPACK, VILLAGE.id)
        && let Some(input) = air.input
    {
        let a = 0.06 + 0.94 * input.rain;
        color = Color::linear_rgba(a, a, a, a);
    }
    if materials
        .get(&clouds.0)
        .is_some_and(|m| m.base.base_color != color)
        && let Some(mut m) = materials.get_mut(&clouds.0)
    {
        m.base.base_color = color;
    }
}
