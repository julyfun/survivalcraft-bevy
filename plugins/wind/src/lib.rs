use bevy::app::App;

pub const ENABLED: sc_world::extensions::WorldOption = sc_world::extensions::WorldOption {
    id: "wind.enabled",
    version: 1,
    default_on: true,
    label: "ui-wind",
    description: "ui-wind-description",
};

#[cfg(feature = "client")]
pub const LOCALES: (&str, &str) = (
    include_str!("../locales/en-US.ftl"),
    include_str!("../locales/zh-CN.ftl"),
);

pub fn authority(_app: &mut App) {}

#[cfg(feature = "client")]
pub fn client(_app: &mut App) {}
