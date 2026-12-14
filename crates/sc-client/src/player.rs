//! Local player camera component and audio helpers.
//! Input handling lives in `sc-ui-hud::player_input`.
use crate::{Session, client::Client};
use bevy::prelude::*;

#[derive(Component)]
pub struct Player {
    pub yaw: f32,
    pub pitch: f32,
    pub motion: crate::camera_motion::Motion,
    pub bob: crate::walk_bob::State,
}

impl Default for Player {
    fn default() -> Self {
        Self {
            yaw: -1.8,
            pitch: -0.12,
            motion: Default::default(),
            bob: Default::default(),
        }
    }
}

pub fn smooth_camera(
    game: Res<Session>,
    client: Res<Client>,
    seats: crate::camera_motion::Seats,
    mut camera: Single<(&mut Transform, &Player)>,
) {
    if client.prediction.ready()
        && game.playing
        && !game.sleep.as_ref().is_some_and(sc_world::sleep::View::blocked)
    {
        return;
    }
    if game.intro.is_none()
        && game.health > 0.
        && let Some(position) = client
            .avatar
            .and_then(|target| target.seated_eye(&seats))
            .or_else(|| camera.1.motion.sample(bevy::platform::time::Instant::now()))
    {
        camera.0.translation = position;
    }
}

pub fn sound(commands: &mut Commands, assets: &AssetServer, path: &'static str) {
    sound_with_gain(commands, assets, path, 1.);
}

pub fn sound_with_gain(
    commands: &mut Commands,
    assets: &AssetServer,
    path: &'static str,
    gain: f32,
) {
    commands.spawn((
        AudioPlayer::new(assets.load(path)),
        PlaybackSettings::DESPAWN.with_volume(bevy::audio::Volume::Linear(
            sc_audio::sound_settings::device_volume(gain),
        )),
    ));
}
