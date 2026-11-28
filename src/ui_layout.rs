//! Source ScreensManager root layout and ShortInventoryWidget measurement, client presentation only.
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
    mut scale: ResMut<UiScale>,
    game: Res<crate::Session>,
    mut client: ResMut<crate::client::Client>,
    mut cameras: Query<&mut Projection, With<crate::Player>>,
) {
    let width = window.physical_width();
    let height = window.physical_height();
    if width == 0 || height == 0 {
        return;
    }
    let (physical, available) = root(width as f32, height as f32, settings.scale);
    for mut projection in &mut cameras {
        if let Projection::Perspective(ref mut p) = *projection {
            p.fov = crate::perspective::fov(width as f32 / height as f32, 1.);
        }
    }
    scale.0 = physical / window.scale_factor();
    let desired = visible(available.x, game.inventory.creative);
    if game.inventory.visible == desired {
        settings.pending = None;
    } else if game.health > 0. && settings.pending != Some(desired) {
        client.queue(crate::protocol::Intent::HotbarSize { slots: desired });
        settings.pending = Some(desired);
    }
}
