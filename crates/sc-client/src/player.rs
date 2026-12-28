//! Local player camera component and audio helpers.
//! Input handling lives in `sc-ui-hud::player_input`.
use crate::{Session, camera_motion::Eye, client::Client};
use bevy::{platform::time::Instant, prelude::*};
use sc_world::{creatures::roaming::normalize_angle, protocol::PlayerMotion, riding::RidingView};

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
    pub(crate) fn snapshot(
        &mut self,
        camera: &Transform,
        you: &PlayerMotion,
        previous: Option<RidingView>,
        tick: u64,
        reset: bool,
    ) {
        let now = Instant::now();
        let transition =
            |ride: RidingView| ride.seated().is_none().then_some((ride.mount, ride.phase));
        let from = previous.and_then(transition);
        let to = you.riding.and_then(transition);
        let mut yaw = self.motion.heading();
        if reset {
            self.last_mount = None;
            yaw = you.yaw;
        } else if from.is_some() || to.is_some() {
            if to.is_some() && from != to {
                // Start where walking prediction or the rendered seat left the camera.
                yaw = camera.rotation.to_euler(EulerRot::YXZ).0;
                self.yaw = yaw;
                self.motion.push(
                    Eye {
                        position: camera.translation,
                        yaw,
                        seated: 0.,
                    },
                    tick,
                    now,
                    true,
                );
            }
            // Only the body's turn is authoritative. Preserve local look input.
            self.yaw =
                (self.yaw + normalize_angle(you.yaw - yaw)).rem_euclid(std::f32::consts::TAU);
            yaw = you.yaw;
        }
        self.motion.push(
            Eye {
                position: you.position.into(),
                yaw,
                seated: f32::from(you.riding.and_then(RidingView::seated).is_some()),
            },
            tick,
            now,
            reset,
        );
    }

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
        let sample = self.motion.sample(Instant::now());
        let turn = sample.map_or(0., |eye| normalize_angle(eye.yaw - self.motion.heading()));
        let mount = client
            .riding
            .and_then(RidingView::seated)
            .and_then(|id| client.creatures.iter().find(|c| c.id == id));
        let previous = std::mem::replace(&mut self.last_mount, mount.map(|c| (c.id, c.yaw)));
        if let Some(mount) = mount {
            let previous = previous
                .filter(|&(id, _)| id == mount.id)
                .map_or(mount.yaw, |(_, yaw)| yaw);
            (self.yaw, self.pitch) =
                sc_world::riding::riding_look(self.yaw, self.pitch, previous, mount.yaw);
            if let Some((eye, yaw)) = client.avatar.and_then(|a| a.seated_eye(seats)) {
                let seated = sample.map_or(1., |s| s.seated);
                camera.translation = sample.map_or(eye, |s| s.position.lerp(eye, seated));
                let heading = self.yaw + turn + normalize_angle(yaw - mount.yaw) * seated;
                camera.rotation = Quat::from_euler(EulerRot::YXZ, heading, self.pitch, 0.);
                return;
            }
        }
        if control || client.riding.is_some() || turn != 0. {
            camera.rotation = Quat::from_euler(EulerRot::YXZ, self.yaw + turn, self.pitch, 0.);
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
        if let Some(eye) = sample {
            camera.translation = eye.position;
        }
    }
}

pub fn sound(commands: &mut Commands, assets: &AssetServer, path: &'static str) {
    play_sound(commands, assets, path, sc_audio::sound_settings::DEFAULT_VOLUME, 1.);
}

pub(crate) fn play_sound(
    commands: &mut Commands,
    assets: &AssetServer,
    path: &'static str,
    volume: f32,
    speed: f32,
) {
    commands.spawn((
        AudioPlayer::new(assets.load(path)),
        PlaybackSettings::DESPAWN
            .with_volume(bevy::audio::Volume::Linear(volume))
            .with_speed(speed),
    ));
}
