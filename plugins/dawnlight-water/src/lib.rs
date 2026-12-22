use bevy::prelude::*;
use sc_client::options::{Choice, ChoiceSpec, Options};
use sc_render::render::WaterSurfaceShader;

pub const WATER: &ChoiceSpec = &ChoiceSpec {
    id: "dawnlight.water",
    label: "ui-setting-water",
    default: "dawnlight",
    choices: &[
        Choice {
            id: "vanilla",
            label: "ui-water-vanilla",
        },
        Choice {
            id: "dawnlight",
            label: "ui-water-dawnlight",
        },
    ],
};

pub const LOCALES: (&str, &str) = (
    include_str!("../locales/en-US.ftl"),
    include_str!("../locales/zh-CN.ftl"),
);

pub fn client(app: &mut App) {
    app.world_mut()
        .resource_mut::<Options>()
        .graphics
        .register(WATER);
    let shader = app
        .world_mut()
        .resource_mut::<Assets<Shader>>()
        .add(Shader::from_wesl(
            include_str!("water.wesl"),
            "shaders/dawnlight_water.wesl",
        ));
    app.insert_resource(WaterSurfaceShader {
        shader,
        option: WATER,
        enabled_value: "dawnlight",
    });
}
