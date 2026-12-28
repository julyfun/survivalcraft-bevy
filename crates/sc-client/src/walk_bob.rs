//! Render the local view after movement and interaction have sampled the eye.
use crate::client::{AvatarPose, AvatarTarget, Client, PlayerAvatar};
use crate::{Player, Session};
use bevy::prelude::*;
use sc_world::{
    footsteps::{Motion, Phase},
    locomotion::{EYE, eye_sigmoid},
    terrain::Terrain,
};
#[derive(Default)]
pub struct State {
    pub phase: Phase,
    pub height: f32,
    pub offset: f32,
    sleep_progress: f32,
    eye: Option<Transform>,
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
        self.eye = Some(*camera);
        camera.rotation *= Quat::from_rotation_z(roll);
        camera.translation.y += self.offset;
    }
}

fn follow(camera: &mut Transform, target: Vec3, world: &Terrain) {
    const BACK: f32 = 2.25;
    const UP: f32 = 1.75;
    const CLEARANCE: f32 = 0.6;
    let pitch = camera.rotation.to_euler(EulerRot::YXZ).1;
    let tilt = UP.atan2(BACK).min(pitch + std::f32::consts::FRAC_PI_2);
    camera.rotation *= Quat::from_rotation_x(-tilt);
    let back = *camera.back();
    let distance = BACK.hypot(UP);
    let end = target + back * (distance + CLEARANCE);
    let hit = sc_world::raycast::segment_matching(world, target, end, |value| {
        (0..6).any(|face| sc_world::shapes::ladders::face_transparent(value, face) == Some(false))
    });
    let length = hit.map_or(distance, |h| {
        (h.distance - CLEARANCE).max(0.2_f32.min(h.distance * 0.5))
    });
    camera.translation = target + back * length;
}

/// Remove last frame's presentation before snapshots, prediction or ray inputs.
pub fn restore(mut camera: Single<(&mut Transform, &mut Player)>) {
    let (transform, player) = &mut *camera;
    if let Some(eye) = player.bob.eye.take() {
        **transform = eye;
    } else {
        transform.translation.y -= player.bob.offset;
    }
    player.bob.offset = 0.;
}
pub fn apply(
    game: Res<Session>,
    client: Res<Client>,
    world: Res<Terrain>,
    avatars: Query<(&PlayerAvatar, &AvatarPose)>,
    time: Res<Time>,
    mut camera: Single<(&mut Transform, &mut Player)>,
) {
    if !game.started || !client.connected || game.health <= 0. || game.intro.is_some() {
        camera.1.bob = State::default();
        return;
    }
    let (transform, player) = &mut *camera;
    let bob = &mut player.bob;
    let scoped = client.active_scope(&game).is_some();
    let external = game.external_camera() && !scoped;
    let animate = game.world_view_animating();
    let sleep = game.sleep.as_ref();
    let sleeping = sleep.is_some_and(|s| s.sleeping);
    let dt = time.delta_secs().min(0.1);
    if external {
        bob.sleep_progress = 0.;
    } else if animate {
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
    if let Some(motion) = client.prediction.walk_motion(dt) {
        if animate {
            bob.advance(motion);
        }
        if !external && !scoped {
            bob.offset = 2. * bob.height;
            transform.translation.y += bob.offset;
        }
    }
    if external && let Some((_, pose)) = avatars.iter().find(|(id, _)| id.0 == client.id) {
        bob.eye = Some(**transform);
        follow(transform, pose.camera_target(), &world);
    }
}
