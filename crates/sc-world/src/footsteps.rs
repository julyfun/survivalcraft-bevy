//! Original human footstep phase and material resolution; the authority owns both.
use crate::material_audio;
use bevy::math::Vec3;
#[derive(Clone, Default)]
pub struct Phase {
    pub phase: f32,
    pub movement: f32,
}
pub struct Motion {
    pub velocity: Vec3,
    pub standing_velocity: Vec3,
    pub ladder: bool,
    pub flying: bool,
    pub slip: Option<f32>,
    pub speed: f32,
    pub dt: f32,
}
impl Motion {
    pub fn from_body(body: &crate::locomotion::Body, flying: bool, speed: f32, dt: f32) -> Self {
        Self {
            velocity: Vec3::from_array(body.velocity),
            standing_velocity: Vec3::from_array(body.standing_velocity),
            ladder: body.motion.ladder.is_some(),
            flying,
            slip: body.motion.slip,
            speed,
            dt,
        }
    }

    /// Advance the human walk cycle and return the speed driving ground footsteps.
    pub fn advance_walk(&self, movement: &mut f32) -> f32 {
        if !self.ladder && !self.flying {
            let v = self.velocity - self.standing_velocity;
            let speed = self
                .slip
                .unwrap_or_else(|| f64::from(v.x * v.x + v.z * v.z).sqrt() as f32);
            if speed > 0.5 {
                *movement += speed * self.dt * self.speed;
                return speed;
            }
        }
        let floor = 0.5 * (2. * *movement).floor();
        *movement = if *movement - floor > 0.25 {
            (*movement + 2. * self.dt).min(floor + 0.5)
        } else {
            (*movement - 2. * self.dt).max(floor)
        };
        0.
    }
}
impl Phase {
    /// Return the original crossing predicate; failed sound resolution resets phase.
    pub fn advance(&mut self, input: Motion) -> bool {
        let before = self.phase;
        let speed = input.advance_walk(&mut self.movement);
        if input.ladder {
            let v = input.velocity;
            let length = f64::from(v.x * v.x + v.y * v.y + v.z * v.z).sqrt() as f32;
            self.phase += 1.5 * input.speed * length * input.dt;
        } else if speed > 0. {
            self.phase += input.speed * speed * input.dt;
        } else {
            self.phase = 0.;
        }
        let floor = self.phase.floor();
        self.phase > floor && before <= floor
    }
    pub fn completed(&mut self, played: bool) {
        if !played {
            self.phase = 0.;
        }
    }
}
pub fn material(
    cell: u32,
    standing: Option<u32>,
    immersion_depth: f32,
    water: bool,
    ladder: Option<u32>,
) -> &'static str {
    if immersion_depth > 0.2 && water {
        return "Water";
    }
    if let Some(ladder) = ladder {
        return if ladder & 1023 == 59 {
            "WoodenLadder"
        } else {
            "MetalLadder"
        };
    }
    let name = material_audio::material(cell);
    if name.is_empty() {
        standing.map(material_audio::material).unwrap_or("")
    } else {
        name
    }
}
