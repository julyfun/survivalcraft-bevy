use bevy::prelude::*;
use sc_render::render::WaterSurfaceShader;

pub const LOCALES: (&str, &str) = (
    include_str!("../locales/en-US.ftl"),
    include_str!("../locales/zh-CN.ftl"),
);

pub fn client(app: &mut App) {
    let shader = app
        .world_mut()
        .resource_mut::<Assets<Shader>>()
        .add(Shader::from_wesl(
            include_str!("water.wesl"),
            "shaders/dawnlight_water.wesl",
        ));
    app.insert_resource(WaterSurfaceShader(shader));
}
