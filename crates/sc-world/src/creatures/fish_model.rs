//! Fish model state and rig transforms; evaluated only by the authority.
use bevy::math::{Mat4, Vec3};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Profile {
    pub model: String,
    pub vertical: bool,
    pub swim_speed: f32,
    pub turn_speed: f32,
    pub size: [f32; 3],
}

#[derive(Clone, Debug, Default, Deserialize)]
pub struct Context {
    pub dt: f32,
    pub swim: Option<[f32; 3]>,
    pub turn: f32,
    pub bend: Option<f32>,
    pub dig: f32,
    pub attack: bool,
    pub feed: bool,
    pub health: f32,
    pub change: f32,
    pub ice: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Pose {
    pub offset: f32,
    pub roll: f32,
    /// X then Z angles; the original row-vector product is Z * X.
    pub tails: [[f32; 2]; 2],
    pub jaw: f32,
}
impl Pose {
    pub fn delta(&self, bone: &str) -> Mat4 {
        match bone {
            "Body" => {
                Mat4::from_translation(Vec3::Y * self.offset) * Mat4::from_rotation_z(self.roll)
            }
            "Tail1" | "Tail2" => {
                let [x, z] = self.tails[usize::from(bone == "Tail2")];
                Mat4::from_rotation_x(x) * Mat4::from_rotation_z(z)
            }
            "Jaw" => Mat4::from_rotation_x(self.jaw),
            _ => Mat4::IDENTITY,
        }
    }
}

#[derive(Clone, Debug, Default, Deserialize)]
pub struct State {
    pub phase: f32,
    pub bite: f32,
    pub wag: f32,
    pub turn: [f32; 2],
    pub depth: f32,
    pub dig_phase: f32,
    pub hit: bool,
    pub death: f32,
    pub injury: f32,
    #[serde(default)]
    pub pose: Pose,
}
fn sin(value: f32) -> f32 {
    f64::from(value).sin() as f32
}
fn radians(value: f32) -> f32 {
    value / 180. * std::f32::consts::PI
}
impl State {
    /// Update runs even when frozen or dead; Animate alone retains frozen bones.
    pub fn update(&mut self, profile: &Profile, c: &Context, height: f32) {
        let rate = match c.swim.filter(|v| *v != [0.; 3]) {
            Some([x, y, z]) if x * x + y * y + z * z > 0.99 => 1.75,
            Some(_) => 1.,
            None => 0.15,
        };
        self.phase = (self.phase + rate * profile.swim_speed * c.dt) % 1000.;
        if let Some(bend) = c.bend {
            self.turn = if profile.vertical {
                [0., bend]
            } else {
                [bend, 0.]
            };
        } else {
            self.turn[0] +=
                (2. * profile.turn_speed * c.dt).clamp(0., 1.) * (-c.turn - self.turn[0]);
        }
        if c.dig > self.depth {
            let change = (c.dig - self.depth) * (1.5 * c.dt).min(1.);
            self.depth += change;
            self.dig_phase += 20. * change;
        } else if c.dig < self.depth {
            self.depth += (c.dig - self.depth) * (5. * c.dt).min(1.);
        }
        let wag_rate = 0.33 * profile.turn_speed;
        let bite_rate = profile.turn_speed;
        self.hit = false;
        if c.attack || c.feed {
            if c.attack {
                self.wag = (self.wag + wag_rate * c.dt) % 1.;
            }
            let before = self.bite;
            self.bite = (self.bite + bite_rate * c.dt) % 1.;
            self.hit = c.attack && before < 0.5 && self.bite >= 0.5;
        } else {
            if self.wag != 0. {
                self.wag = (self.wag + wag_rate * c.dt).min(1.) % 1.;
            }
            if self.bite != 0. {
                self.bite = (self.bite + bite_rate * c.dt).min(1.) % 1.;
            }
        }
        if c.health == 0. {
            self.death = (self.death + 3. * c.dt).min(1.);
        }
        if c.change < 0. {
            self.injury = 1.;
        }
        self.injury = (self.injury - 3. * c.dt).clamp(0., 1.);
        self.animate(profile, c, height);
    }
    fn animate(&mut self, profile: &Profile, c: &Context, height: f32) {
        if c.health == 0. {
            self.pose = Pose {
                offset: height * self.death,
                roll: std::f32::consts::PI * self.death,
                ..Pose::default()
            };
            return;
        }
        self.pose.offset = -self.depth;
        self.pose.roll = 0.;
        if c.ice {
            return;
        }
        let s = self.dig_phase + self.wag;
        let z_phase = if profile.vertical { s } else { self.phase + s };
        let z1 = radians(25.)
            * (0.5 * sin(std::f32::consts::TAU * z_phase) - self.turn[0]).clamp(-1., 1.);
        let z2 = radians(30.)
            * (0.5 * sin(2. * (std::f32::consts::PI * (z_phase - 0.25).max(0.))) - self.turn[0])
                .clamp(-1., 1.);
        let (x1, x2) = if profile.vertical {
            (
                radians(25.)
                    * (0.5 * sin(std::f32::consts::TAU * self.phase) - self.turn[1]).clamp(-1., 1.),
                radians(30.)
                    * (0.5 * sin(std::f32::consts::TAU * (self.phase - 0.25).max(0.))
                        - self.turn[1])
                        .clamp(-1., 1.),
            )
        } else {
            (
                radians(25.) * (-self.turn[1]).clamp(-1., 1.),
                radians(30.) * (-self.turn[1]).clamp(-1., 1.),
            )
        };
        self.pose.tails = [[x1, z1], [x2, z2]];
        self.pose.jaw = if self.bite > 0. {
            -radians(30.) * sin(std::f32::consts::PI * self.bite)
        } else {
            0.
        };
    }
}

pub fn eye(position: Vec3, up: Vec3, forward: Vec3, size: [f32; 3]) -> Vec3 {
    position + up * size[1] + forward * 0.45 * size[2]
}
