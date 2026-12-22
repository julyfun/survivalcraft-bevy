use bevy::{prelude::*, render::render_resource::Face};
use sc_client::options::{Choice, Options, SHADERPACK, SHADERPACK_LABEL};
use sc_render::render::layers::{Geometry, SurfaceLayer, SurfaceLayers, TerrainShaders};

pub const DAWNLIGHT: Choice = Choice {
    id: "dawnlight",
    label: "ui-water-dawnlight",
};

pub const LOCALES: (&str, &str) = (
    include_str!("../locales/en-US.ftl"),
    include_str!("../locales/zh-CN.ftl"),
);

pub fn client(app: &mut App) {
    app.world_mut()
        .resource_mut::<Options>()
        .graphics
        .register(SHADERPACK, SHADERPACK_LABEL, DAWNLIGHT);
    let shader = app
        .world_mut()
        .resource_mut::<Assets<Shader>>()
        .add(Shader::from_wesl(
            include_str!("water.wesl"),
            "shaders/dawnlight_water.wesl",
        ));
    app.world_mut()
        .resource_mut::<SurfaceLayers>()
        .register(SurfaceLayer {
            option: SHADERPACK,
            enabled_value: DAWNLIGHT.id,
            requires: &[],
            geometry: Geometry::Fluid,
            matches: sc_world::fluids::is_water,
            shaders: TerrainShaders::Fragment(shader),
            alpha: AlphaMode::Blend,
            cull: Some(Face::Back),
        });
}
