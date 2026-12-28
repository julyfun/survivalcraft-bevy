//! Read-only original floating hit-value particle initial conditions.
use crate::combat;
use bevy::math::Vec3;
use sc_core::noise::Random;
use serde::{Deserialize, Serialize};
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Emission {
    pub position: [f32; 3],
    pub velocity: [f32; 3],
    pub text: String,
    pub at: f64,
}
impl Emission {
    pub fn new(position: Vec3, velocity: Vec3, text: String, at: f64, random: &mut Random) -> Self {
        Self {
            position: position.to_array(),
            velocity: (velocity
                + combat::vector3(random, 0.75) * Vec3::new(1., 0., 1.)
                + 0.5 * Vec3::Y)
                .to_array(),
            text,
            at,
        }
    }
}
