//! HumanModel walking phase/Bob and its 2*Bob eye displacement. Cosmetic only.
use crate::{
    footsteps::{Motion, Phase},
    player::Player,
};
use bevy::prelude::*;
#[derive(Default)]
pub struct State {
    pub phase: Phase,
    pub height: f32,
    pub offset: f32,
}
impl State {
    pub fn advance(&mut self, input: Motion) {
        let dt = input.dt;
        self.phase.advance(input);
        let sine = (std::f32::consts::TAU * self.phase.movement).sin();
        let target = 0.05 * (sine * sine);
        self.height += (12. * dt).min(1.) * (target - self.height);
    }
}
/// Remove last frame's presentation before snapshots, prediction or ray inputs.
pub fn restore(mut camera: Single<(&mut Transform, &mut Player)>) {
    camera.0.translation.y -= camera.1.bob.offset;
    camera.1.bob.offset = 0.;
}
pub fn apply(
    game: Res<crate::Session>,
    client: Res<crate::client::Client>,
    time: Res<Time>,
    mut camera: Single<(&mut Transform, &mut Player)>,
) {
    if !client.connected
        || game.health <= 0.
        || game.intro.is_some()
        || game.sleep.as_ref().is_some_and(super::sleep::View::blocked)
    {
        camera.1.bob = State::default();
        return;
    }
    let Some(motion) = client.prediction.walk_motion(time.delta_secs().min(0.1)) else {
        return;
    };
    if crate::weather_view::animate(&game) {
        camera.1.bob.advance(motion);
    }
    let offset = 2. * camera.1.bob.height;
    camera.1.bob.offset = offset;
    camera.0.translation.y += offset;
}
