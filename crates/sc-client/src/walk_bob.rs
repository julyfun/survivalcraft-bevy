//! Render the local view after movement and interaction have sampled the eye.
use crate::client::{AvatarTarget, Client, PlayerAvatar};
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
    run: f32,
    sleep_progress: f32,
    eye: Option<Transform>,
    retraction: f32,
}
impl State {
    pub fn running(&self) -> f32 {
        self.run * self.run * (3. - 2. * self.run)
    }

    pub fn external_eye(&self) -> Option<Transform> {
        self.eye.filter(|_| self.sleep_progress == 0.)
    }

    pub fn advance(&mut self, input: Motion) {
        let dt = input.dt;
        // Prediction may cross the entire carry transition in one simulation tick.
        let target = if input.ladder || input.flying {
            0.
        } else {
            crate::bridge::run_weight((input.velocity - input.standing_velocity).xz().length())
        };
        let step = dt / 0.18;
        self.run += (target - self.run).clamp(-step, step);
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

const ARM: Vec3 = Vec3::new(1.26, 0.48, 2.7);
const FOCUS: f32 = 4.;

impl State {
    pub fn view(&mut self, eye: Transform, world: &Terrain) -> Transform {
        let delta = eye.rotation * ARM;
        let clear = sc_world::locomotion::sweep_fraction(world, eye.translation, delta, 0.21);
        self.retraction = self.retraction.max(1. - clear);
        if (1. - self.retraction) * ARM.length() < 0.72 {
            return eye;
        }
        let target = eye.translation + eye.forward() * FOCUS;
        Transform::from_translation(eye.translation + delta * (1. - self.retraction))
            .looking_at(target, Vec3::Y)
    }

    fn follow(&mut self, camera: &mut Transform, world: &Terrain, dt: f32) {
        let view = self.view(*camera, world);
        // Relax once for the next frame, after both picking and presentation.
        self.retraction = (self.retraction - 3. * dt).max(0.);
        if view.translation != camera.translation {
            self.eye = Some(*camera);
            *camera = view;
        }
    }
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
    mut avatars: Query<(&PlayerAvatar, &mut Visibility)>,
    time: Res<Time>,
    mut camera: Single<(&mut Transform, &mut Player)>,
) {
    let mut own = avatars.iter_mut().find(|(id, _)| id.0 == client.id);
    if let Some((_, visibility)) = &mut own {
        visibility.set_if_neq(Visibility::Visible);
    }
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
        bob.run = 0.;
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
            bob.offset = 2f32.lerp(0.8, bob.running()) * bob.height;
            transform.translation.y += bob.offset;
        }
    } else {
        bob.run = 0.;
    }
    if external && let Some((_, mut visibility)) = own {
        bob.follow(transform, &world, dt);
        if bob.eye.is_none() {
            *visibility = Visibility::Hidden;
        }
    } else {
        bob.retraction = 0.;
    }
}

#[test]
fn run_transition_advances_between_velocity_updates() {
    for fps in [30, 60, 120] {
        let mut bob = State::default();
        for speed in [4., 0.] {
            for frame in 1..=fps / 5 {
                let before = bob.running();
                bob.advance(Motion {
                    velocity: Vec3::NEG_Z * speed,
                    standing_velocity: Vec3::ZERO,
                    ladder: false,
                    flying: false,
                    slip: None,
                    speed: 0.48,
                    dt: 1. / fps as f32,
                });
                let change = bob.running() - before;
                assert!(change.abs() <= 1.5 / (fps as f32 * 0.18));
                if frame <= fps / 6 {
                    assert!(if speed > 0. { change > 0. } else { change < 0. });
                }
            }
            assert_eq!(bob.running(), f32::from(speed > 0.));
        }
    }
}

#[test]
fn shoulder_keeps_focus_and_recovers_from_obstructions() {
    let mut world = Terrain::new(0, true);
    let eye = Transform::from_xyz(0.5, 90.5, 0.5);
    let mut bob = State::default();
    let mut camera = eye;
    bob.follow(&mut camera, &world, 0.016);
    let aim = (eye.translation + eye.forward() * FOCUS - camera.translation).normalize();
    assert!(camera.forward().dot(aim) > 0.99999);
    let wall = IVec3::new(0, 90, 1);
    world.edit(wall, 3);
    camera = eye;
    bob.eye = None;
    bob.follow(&mut camera, &world, 0.016);
    assert!(bob.external_eye().is_none());
    assert_eq!(camera, eye);
    world.edit(wall, 0);
    bob.follow(&mut camera, &world, 0.1);
    bob.follow(&mut camera, &world, 0.1);
    assert!(bob.external_eye().is_some());
    assert!(camera.translation.z < 2.);
}
