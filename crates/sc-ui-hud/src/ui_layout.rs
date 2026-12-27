//! Root screen layout and short-inventory bar measurement, client presentation only.
use bevy::{prelude::*, window::PrimaryWindow};
#[derive(Resource)]
pub struct Settings {
    pub scale: f32,
    pending: Option<u8>,
}
impl Settings {
    pub fn new(scale: f32) -> Self {
        Self {
            scale,
            pending: None,
        }
    }
}
pub fn visible(width: f32, creative: bool) -> u8 {
    (((width - 320. - 25.) / 72.) as i32).clamp(7, if creative { 10 } else { 7 }) as u8
}
pub fn root(width: f32, height: f32, ui_scale: f32) -> (f32, Vec2) {
    let target = 850. / ui_scale.clamp(0.5, 1.);
    let mut scale = width / target;
    let mut available = Vec2::new(target, target / width * height);
    let minimum = target * 9. / 16.;
    if height / scale < minimum {
        scale = height / minimum;
        available = Vec2::new(minimum / height * width, minimum);
    }
    let square = scale * scale;
    (
        scale,
        Vec2::new(
            (square * available.x) / (square),
            (square * available.y) / (square),
        ),
    )
}
pub fn update(
    window: Single<&Window, With<PrimaryWindow>>,
    mut settings: ResMut<Settings>,
    scale: ResMut<UiScale>,
    game: Res<sc_client::Session>,
    mut client: ResMut<sc_client::client::Client>,
    mut cameras: Query<&mut Projection, With<sc_client::Player>>,
) {
    let width = window.physical_width();
    let height = window.physical_height();
    if width == 0 || height == 0 {
        return;
    }
    let (physical, available) = root(width as f32, height as f32, settings.scale);
    let base_fov = sc_render::perspective::fov(width as f32 / height as f32, 1.);
    let zoom = client.zoom_factor(&game);
    let fov = if zoom > 1. {
        2. * ((base_fov * 0.5).tan() / zoom).atan()
    } else {
        base_fov
    };
    for mut projection in &mut cameras {
        if let Projection::Perspective(p) = &*projection
            && p.fov != fov
            && let Projection::Perspective(p) = &mut *projection
        {
            p.fov = fov;
        }
    }
    scale
        .map_unchanged(|scale| &mut scale.0)
        .set_if_neq(physical / window.scale_factor());
    let desired = visible(available.x, game.inventory.creative);
    if game.inventory.visible == desired {
        settings.pending = None;
    } else if game.health > 0. && settings.pending != Some(desired) {
        client.queue(sc_world::protocol::Intent::HotbarSize { slots: desired });
        settings.pending = Some(desired);
    }
}
