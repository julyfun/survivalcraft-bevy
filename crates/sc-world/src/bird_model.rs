//! Bird model state and bone overrides, independent of authority and devices.
use bevy::math::{EulerRot, Mat4, Quat, Vec3};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Profile {
    pub model: String,
    pub fly: f32,
    pub walk: f32,
    pub peck: f32,
    pub bob: f32,
    pub fly_speed: f32,
    pub size: [f32; 3],
    pub wings: bool,
}
#[derive(Clone, Debug, Default, Deserialize)]
pub struct Context {
    pub dt: f32,
    pub clock_dt: f32,
    pub speed: f32,
    pub velocity: [f32; 3],
    pub fly: Option<[f32; 3]>,
    pub standing: bool,
    pub immersion: f32,
    pub feed: bool,
    pub health: f32,
    pub change: f32,
    pub look: [f32; 2],
    pub angles: [f32; 3],
    pub height: f32,
}
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Pose {
    pub offset: [f32; 3],
    pub pitch: f32,
    pub head: [f32; 3],
    pub neck: [f32; 2],
    pub wing: f32,
    pub legs: [f32; 2],
}
fn rotation([yaw, pitch, roll]: [f32; 3]) -> Mat4 {
    Mat4::from_quat(Quat::from_euler(EulerRot::YXZ, yaw, pitch, roll))
}
impl Pose {
    pub fn delta(&self, bone: &str) -> Mat4 {
        match bone {
            "Body" => {
                Mat4::from_translation(Vec3::from_array(self.offset))
                    * Mat4::from_rotation_x(self.pitch)
            }
            "Head" => rotation(self.head),
            "Neck" => rotation([self.neck[0], self.neck[1], 0.]),
            "Wing1" => Mat4::from_rotation_y(self.wing),
            "Wing2" => Mat4::from_rotation_y(-self.wing),
            "Leg1" => Mat4::from_rotation_x(self.legs[0]),
            "Leg2" => Mat4::from_rotation_x(self.legs[1]),
            _ => Mat4::IDENTITY,
        }
    }
}
#[derive(Clone, Debug, Default, Deserialize)]
pub struct State {
    pub phase: f32,
    pub fly: f32,
    pub peck: f32,
    pub bob: f32,
    pub death: f32,
    pub injury: f32,
    #[serde(default)]
    pub pose: Pose,
}
fn sin(v: f32) -> f32 {
    f64::from(v).sin() as f32
}
fn cos(v: f32) -> f32 {
    f64::from(v).cos() as f32
}
fn length(v: [f32; 3]) -> f32 {
    f64::from(length_squared(v)).sqrt() as f32
}
fn length_squared([x, y, z]: [f32; 3]) -> f32 {
    x * x + y * y + z * z
}
/// Quaternion to yaw/pitch/roll conversion, preserving single-precision intermediates.
pub fn angles([x, y, z, w]: [f32; 4]) -> [f32; 3] {
    let a = -2. * (y * w + x * z);
    let pitch = 2. * (x * w - y * z);
    let b = 2. * (x * x + y * y) - 1.;
    let c = 2. * (x * y + z * w);
    let d = 1. - 2. * (x * x + z * z);
    [
        f64::from(-a).atan2(f64::from(-b)) as f32,
        f64::from(pitch).asin() as f32,
        f64::from(c).atan2(f64::from(d)) as f32,
    ]
}
impl State {
    pub fn update(&mut self, p: &Profile, c: &Context) {
        if c.speed.abs() > 0.1 {
            self.phase += c.speed * c.dt * p.walk;
        } else {
            let floor = self.phase.floor();
            if self.phase != floor {
                self.phase = if self.phase - floor > 0.5 {
                    (self.phase + 2. * c.dt).min(floor + 1.)
                } else {
                    (self.phase - 2. * c.dt).max(floor)
                };
            }
        }
        let wave = sin(std::f32::consts::TAU * self.phase);
        let target = -p.bob * (wave * wave);
        self.bob += (12. * c.clock_dt).min(1.) * (target - self.bob);
        if p.wings {
            if let Some(fly) = c.fly {
                let rate = if length_squared(fly) > 0.99 { 1.5 } else { 1. };
                self.fly = (self.fly + p.fly * rate * c.dt) % 1.;
                if fly[1] < -0.1 && length(c.velocity) > 4. {
                    self.fly = 0.72;
                }
            } else if self.fly != 1. {
                self.fly = (self.fly + p.fly * c.dt).min(1.);
            }
        }
        if c.feed {
            self.peck += p.peck * c.dt;
            if self.peck > 0.75 {
                self.peck -= 0.5;
            }
        } else if self.peck != 0. {
            self.peck = (self.peck + p.peck * c.dt).min(1.) % 1.;
        }
        if c.health == 0. {
            self.death = (self.death + 3. * c.dt).min(1.);
        }
        if c.change < 0. {
            self.injury = 1.;
        }
        self.injury = (self.injury - 3. * c.dt).clamp(0., 1.);
        let mut wing = 0.;
        if p.wings {
            wing += 1.2 * sin(std::f32::consts::TAU * (self.fly + 0.75));
            if c.standing {
                wing += 0.3 * sin(std::f32::consts::TAU * self.phase);
            }
        }
        let legs = if c.standing || c.immersion > 0. || p.fly_speed == 0. {
            let leg = 0.6 * sin(std::f32::consts::TAU * self.phase);
            [leg, -leg]
        } else {
            [-60_f32 / 180. * std::f32::consts::PI; 2]
        };
        self.pose = if c.health > 0. {
            let neck_pitch = if c.standing || c.immersion > 0. {
                0.5 * sin(std::f32::consts::TAU * self.phase / 2.)
            } else {
                0.
            };
            let cosine = cos(std::f32::consts::TAU * self.peck);
            Pose {
                offset: [0., self.bob, 0.],
                pitch: 0.,
                head: [
                    c.look[0] / 2.,
                    -neck_pitch
                        + c.angles[1]
                            .clamp(-std::f32::consts::FRAC_PI_4, std::f32::consts::FRAC_PI_4),
                    c.angles[2],
                ],
                neck: [
                    c.look[0] / 2.,
                    neck_pitch - 1.25 * (1. - if cosine < 0. { -0.5 * cosine } else { cosine })
                        + c.look[1],
                ],
                wing,
                legs,
            }
        } else {
            Pose {
                offset: [0., 0., -0.5 * c.height],
                pitch: std::f32::consts::FRAC_PI_2 * self.death,
                wing: wing * (1. - self.death),
                legs: legs.map(|leg| leg * (1. - self.death)),
                ..Pose::default()
            }
        };
    }
}
