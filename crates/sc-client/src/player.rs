//! Local player camera component and audio helpers.
//! Input handling lives in `sc-ui-hud::player_input`.
use crate::{Session, client::Client};
use bevy::prelude::*;

#[derive(Component)]
pub struct Player {
    pub yaw: f32,
    pub pitch: f32,
    pub last_mount: Option<(u64, f32)>,
    pub motion: crate::camera_motion::Motion,
    pub bob: crate::walk_bob::State,
}

impl Default for Player {
    fn default() -> Self {
        Self {
            yaw: -1.8,
            pitch: -0.12,
            last_mount: None,
            motion: Default::default(),
            bob: Default::default(),
        }
    }
}

impl Player {
    pub fn update_camera(
        &mut self,
        camera: &mut Transform,
        game: &Session,
        client: &Client,
        seats: &crate::camera_motion::Seats,
        control: bool,
    ) {
        if game.intro.is_some() || game.health <= 0. {
            self.last_mount = None;
            return;
        }
        let mount = client
            .riding
            .and_then(sc_world::riding::RidingView::seated)
            .and_then(|id| client.creatures.iter().find(|c| c.id == id));
        let previous = std::mem::replace(&mut self.last_mount, mount.map(|c| (c.id, c.yaw)));
        if let Some(mount) = mount {
            let previous = previous
                .filter(|&(id, _)| id == mount.id)
                .map_or(mount.yaw, |(_, yaw)| yaw);
            (self.yaw, self.pitch) =
                sc_world::riding::riding_look(self.yaw, self.pitch, previous, mount.yaw);
            if let Some((eye, yaw)) = client.avatar.and_then(|a| a.seated_eye(seats)) {
                let relative = sc_world::creature_roaming::normalize_angle(self.yaw - mount.yaw);
                camera.translation = eye;
                camera.rotation = Quat::from_euler(EulerRot::YXZ, yaw + relative, self.pitch, 0.);
                return;
            }
        }
        if control || mount.is_some() {
            camera.rotation = Quat::from_euler(EulerRot::YXZ, self.yaw, self.pitch, 0.);
        }
        if client.prediction.ready()
            && game.playing
            && !game
                .sleep
                .as_ref()
                .is_some_and(sc_world::sleep::View::blocked)
        {
            return;
        }
        if let Some(position) = self.motion.sample(bevy::platform::time::Instant::now()) {
            camera.translation = position;
        }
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
