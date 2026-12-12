//! HumanModel walking and sleeping offsets for the rendered first-person camera.
use crate::{
    client::AvatarTarget,
    player::Player,
};
use sc_world::{
    footsteps::{Motion, Phase},
    locomotion::{EYE, eye_sigmoid},
};
use bevy::prelude::*;
#[derive(Default)]
pub struct State {
    pub phase: Phase,
    pub height: f32,
    pub offset: f32,
    sleep_progress: f32,
    awake_rotation: Option<Quat>,
}
impl State {
    pub fn advance(&mut self, input: Motion) {
        let dt = input.dt;
        self.phase.advance(input);
        let sine = (std::f32::consts::TAU * self.phase.movement).sin();
        let target = 0.05 * (sine * sine);
        self.height += (12. * dt).min(1.) * (target - self.height);
    }

    fn lie_down(&mut self, camera: &mut Transform, eye_height: f32) {
        // Human view bob uses separate easing curves for eye height and roll.
        let roll = 80_f32.to_radians() * eye_sigmoid((self.sleep_progress - 0.2) / 0.8, 4.);
        self.offset = (0.2 * EYE - eye_height) * eye_sigmoid(self.sleep_progress, 1.);
        self.awake_rotation = Some(camera.rotation);
        camera.rotation *= Quat::from_rotation_z(roll);
        camera.translation.y += self.offset;
    }
}
/// Remove last frame's presentation before snapshots, prediction or ray inputs.
pub fn restore(mut camera: Single<(&mut Transform, &mut Player)>) {
    camera.0.translation.y -= camera.1.bob.offset;
    camera.1.bob.offset = 0.;
    if let Some(rotation) = camera.1.bob.awake_rotation.take() {
        camera.0.rotation = rotation;
    }
}
pub fn apply(
    game: Res<crate::Session>,
    client: Res<crate::client::Client>,
    time: Res<Time>,
    mut camera: Single<(&mut Transform, &mut Player)>,
) {
    if !game.started || !client.connected || game.health <= 0. || game.intro.is_some() {
        camera.1.bob = State::default();
        return;
    }
    let (transform, player) = &mut *camera;
    let bob = &mut player.bob;
    let animate = game.world_view_animating();
    let sleep = game.sleep.as_ref();
    let sleeping = sleep.is_some_and(|s| s.sleeping);
    let dt = time.delta_secs().min(0.1);
    if animate {
        let step = if sleeping { dt } else { -dt };
        bob.sleep_progress = (bob.sleep_progress + step).clamp(0., 1.);
    }
    if bob.sleep_progress > 0. || sleep.is_some_and(sc_world::sleep::View::blocked) {
        bob.phase = Phase::default();
        bob.height = 0.;
        if bob.sleep_progress > 0. {
            bob.lie_down(
                transform,
                client.avatar.map_or(EYE, AvatarTarget::eye_height),
            );
        }
        return;
    }
    let Some(motion) = client.prediction.walk_motion(dt) else {
        return;
    };
    if animate {
        bob.advance(motion);
    }
    bob.offset = 2. * bob.height;
    transform.translation.y += bob.offset;
}
