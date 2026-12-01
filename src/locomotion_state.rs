//! Transient original locomotion/body flags, ladder cooldown and movement sounds.
use crate::{
    locomotion::{Body, Control},
    terrain::Terrain,
};
use bevy::math::{Quat, Vec3};
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct Footfall {
    pub loudness: f32,
    pub ladder: Option<u32>,
}
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct State {
    pub ladder: Option<u32>,
    pub activation: f64,
    pub slip: Option<f32>,
    pub collision: [f32; 3],
    pub gravity: bool,
    pub ground_drag: bool,
    pub water_drag: bool,
    pub smooth_rise: bool,
    pub stopped: f32,
    pub footfalls: Vec<Footfall>,
}
impl Default for State {
    fn default() -> Self {
        Self {
            ladder: None,
            activation: 0.,
            slip: None,
            collision: [0.; 3],
            gravity: true,
            ground_drag: true,
            water_drag: true,
            smooth_rise: true,
            stopped: 0.,
            footfalls: Vec::new(),
        }
    }
}
pub fn is_ladder(value: u32) -> bool {
    matches!(value & 1023, 59 | 213)
}
impl Body {
    pub(crate) fn drive_ladder(
        &mut self,
        world: &Terrain,
        input: &Control,
        local: Vec3,
        dt: f32,
        flying: bool,
    ) -> bool {
        let p = Vec3::from_array(self.position);
        let cell = world.value((p + Vec3::Y * 0.2).floor().as_ivec3());
        if self.profile.ladder > 0.
            && self.motion.ladder.is_none()
            && is_ladder(cell)
            && input.game_time >= self.motion.activation
            && !flying
        {
            let delta = self.motion.collision;
            let face = cell >> 14 & 3;
            if (face == 0 && delta[2] > 0.)
                || (face == 1 && delta[0] > 0.)
                || (face == 2 && delta[2] < 0.)
                || (face == 3 && delta[0] < 0.)
                || self.standing.is_none()
            {
                self.motion.ladder = Some(cell);
                self.motion.activation = input.game_time + f64::from(0.2f32);
                self.record_footfall(1.);
            }
        }
        if self.motion.ladder.is_none() {
            return false;
        }
        self.motion.gravity = false;
        let mut velocity = Vec3::from_array(self.velocity);
        if is_ladder(cell) {
            self.motion.ladder = Some(cell);
            if input.walk_order {
                velocity.x = 5. * (p.x.floor() + 0.5 - p.x);
                velocity.z = 5. * (p.z.floor() + 0.5 - p.z);
                velocity.y +=
                    (20. * dt).clamp(0., 1.) * (-self.profile.ladder * local.z - velocity.y);
            }
            if self.standing.is_some() && input.game_time >= self.motion.activation {
                self.motion.ladder = None;
                self.motion.activation = input.game_time + f64::from(0.2f32);
            }
        } else {
            self.motion.ladder = None;
            self.motion.activation = input.game_time + f64::from(0.2f32);
        }
        if input.jump {
            self.record_footfall(2.);
            velocity += self.profile.jump * (Quat::from_rotation_y(input.yaw) * Vec3::NEG_Z);
            self.motion.activation = input.game_time + f64::from(0.33f32);
            self.motion.ladder = None;
        }
        if flying {
            self.record_footfall(1.);
            self.motion.ladder = None;
        }
        self.velocity = velocity.to_array();
        true
    }
    pub(crate) fn record_footfall(&mut self, loudness: f32) {
        self.motion.footfalls.push(Footfall {
            loudness,
            ladder: self.motion.ladder,
        });
    }
}
