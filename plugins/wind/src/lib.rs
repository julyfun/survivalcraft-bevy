use bevy::app::App;

mod region;
pub use region::{WindField, WindRegion};

#[cfg(feature = "client")]
mod presentation;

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

pub fn authority(app: &mut App) {
    sc_sim::extensions::register(app, &ENABLED, WindField::default());
}

#[cfg(feature = "client")]
pub fn client(app: &mut App) {
    use sc_client::keybindings::Context;
    use sc_ui_hud::time_controls::{MoreActionSpec, MoreMenu};

    const TRIGGER: &MoreActionSpec = &MoreActionSpec {
        option: &ENABLED,
        action: &Context::Creative.action("wind.trigger", "ui-wind-button", &[]),
        icon,
    };
    MoreMenu::register(app, TRIGGER);
    presentation::install(app);
}

#[cfg(feature = "client")]
fn icon() -> bevy::prelude::Image {
    use bevy::{
        asset::RenderAssetUsages,
        prelude::*,
        render::render_resource::{Extent3d, TextureDimension, TextureFormat},
    };
    let mut rgba = Vec::with_capacity(68 * 64 * 4);
    for y in 0..64 {
        for x in 0..68 {
            let p = Vec2::new(x as f32, y as f32);
            let mut distance = f32::MAX;
            for (start, end, height, radius) in [
                (15., 34., 24., -7.),
                (10., 49., 32., -8.),
                (18., 40., 40., 7.),
            ] {
                let line = Vec2::new(p.x.clamp(start, end), height);
                let d = p - Vec2::new(end, height + radius);
                distance = distance.min(p.distance(line));
                if d.x >= 0. || d.y * radius >= 0. {
                    distance = distance.min((d.length() - radius.abs()).abs());
                }
            }
            let ink = (255. * (2.75 - distance).clamp(0., 1.)) as u8;
            let shadow = (255. * (4.5 - distance).clamp(0., 1.)) as u8;
            rgba.extend([ink, ink, ink, shadow]);
        }
    }
    Image::new(
        Extent3d {
            width: 68,
            height: 64,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        rgba,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::default(),
    )
}
