//! Original four-legged model update and pose, evaluated by the shared authority.
use bevy::math::{Mat4, Vec3};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, sync::OnceLock};
#[derive(Clone, Deserialize)]
pub struct Profile {
    pub model: String,
    pub height: f32,
    pub neck: Option<bool>,
    pub walk: f32,
    pub front: f32,
    pub hind: f32,
    pub canter_angle: f32,
    pub bob: f32,
    pub can_canter: bool,
    pub can_trot: bool,
    pub canter_sound: bool,
    pub custom: BTreeMap<String, String>,
}
#[derive(Deserialize)]
pub struct Data {
    pub profiles: BTreeMap<String, Profile>,
    pub canter: Vec<String>,
    pub directories: BTreeMap<String, Vec<String>>,
}
pub fn data() -> &'static Data {
    static DATA: OnceLock<Data> = OnceLock::new();
    DATA.get_or_init(|| serde_json::from_str(include_str!("data/quadruped24.json")).unwrap())
}
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct View {
    pub phase: f32,
    pub gait: u8,
    pub bob: f32,
    pub legs: [f32; 4],
    /// Yaw, pitch after original look clamp, feeding and butting.
    pub head: [f32; 2],
    pub neck: [f32; 2],
    pub death: f32,
    #[serde(default)]
    pub death_side: f32,
    pub injury: f32,
    pub opacity: f32,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct State {
    #[serde(skip)]
    pub view: View,
    #[serde(skip)]
    pub footsteps: f32,
    #[serde(skip)]
    pub feed: f32,
    #[serde(skip)]
    pub butt: f32,
    #[serde(skip)]
    pub butt_phase: f32,
    #[serde(skip)]
    pub hit: bool,
    #[serde(skip)]
    pub legs: [f32; 4],
    #[serde(skip)]
    pub head_angle: f32,
    pub random: crate::noise::Random,
    pub spawn_time: f64,
    #[serde(skip, default = "spawn_duration")]
    pub spawn_duration: f32,
}
#[derive(Clone, Deserialize)]
pub struct Context {
    pub dt: f32,
    pub time: f64,
    pub speed: f32,
    pub walk_speed: f32,
    pub slip: Option<f32>,
    pub standing: bool,
    pub immersion: f32,
    pub feed: bool,
    pub attack: bool,
    pub health: f32,
    pub change: f32,
    pub despawn: Option<f64>,
    pub look: [f32; 2],
}
fn spawn_duration() -> f32 {
    2.
}
fn sin(x: f32) -> f32 {
    f64::from(x).sin() as f32
}
pub(crate) fn radians(degrees: f32) -> f32 {
    // Actual Engine.MathUtils IL divides first, then multiplies by float PI.
    // Multiplying a precomputed factor changes several head angles by one ULP.
    degrees / 180. * std::f32::consts::PI
}
fn oct1(x: f32, mut frequency: f32, octaves: usize, step: f32, persistence: f32) -> f32 {
    let (mut value, mut total, mut amplitude) = (0., 0., 1.);
    for _ in 0..octaves {
        value += amplitude * crate::noise::noise1(x * frequency);
        total += amplitude;
        frequency *= step;
        amplitude *= persistence;
    }
    value / total
}
fn sigmoid(x: f32) -> f32 {
    if x <= 0. {
        return 0.;
    }
    if x >= 1. {
        return 1.;
    }
    let a = 4_f64.exp() as f32;
    let b = f64::from(2. * 4. * x).exp() as f32;
    a * (b - 1.) / ((a - 1.) * (b + a))
}
impl State {
    pub fn new(seed: u32, spawn_time: f64) -> Self {
        Self {
            view: View::default(),
            footsteps: 0.,
            feed: 0.,
            butt: 0.,
            butt_phase: 0.,
            hit: false,
            legs: [0.; 4],
            head_angle: 0.,
            random: crate::noise::Random::new(seed),
            spawn_time,
            spawn_duration: 2.,
        }
    }
    /// Original Spawn timing survives loading; model phases and injury do not.
    pub fn refresh_opacity(&mut self, age: f64, despawn: Option<f64>) {
        self.view.opacity = if self.spawn_duration > 0. {
            ((age - self.spawn_time) / f64::from(self.spawn_duration)).clamp(0., 1.) as f32
        } else {
            1.
        };
        if let Some(time) = despawn {
            self.view.opacity = self
                .view
                .opacity
                .min((1. - (age - time) / 2.).clamp(0., 1.) as f32);
        }
    }
    /// Original Update (including base death/injury), then AnimateCreature.
    /// Returns the original strict footstep crossing; failed sounds do not reset it.
    pub fn update(&mut self, p: &Profile, c: &Context, neck: bool, age: f64) -> bool {
        let old = self.footsteps;
        let speed = c.slip.unwrap_or(c.speed);
        self.view.gait = if p.can_canter && speed > 0.7 * c.walk_speed {
            self.view.phase += speed * c.dt * 0.7 * p.walk;
            self.footsteps += 0.7 * p.walk * speed * c.dt;
            2
        } else if p.can_trot && speed > 0.5 * c.walk_speed {
            self.view.phase += speed * c.dt * p.walk;
            self.footsteps += 1.25 * p.walk * speed * c.dt;
            1
        } else if speed.abs() > 0.2 {
            self.view.phase += speed * c.dt * p.walk;
            self.footsteps += 1.25 * p.walk * speed * c.dt;
            0
        } else {
            self.view.phase = 0.;
            self.footsteps = 0.;
            0
        };
        let wave = sin(std::f32::consts::TAU * self.view.phase);
        let target = match self.view.gait {
            2 => -p.bob * 1.5 * wave,
            1 => p.bob * 1.5 * (wave * wave),
            _ => -p.bob * (wave * wave),
        };
        let blend = (12. * c.dt).min(1.);
        self.view.bob += blend * (target - self.view.bob);
        self.feed = if c.feed {
            (self.feed + 2. * c.dt).min(1.)
        } else {
            (self.feed - 2. * c.dt).max(0.)
        };
        self.hit = false;
        if c.attack {
            self.butt = (self.butt + 4. * c.dt).min(1.);
            let before = self.butt_phase;
            self.butt_phase = (self.butt_phase + c.dt * 2.) % 1.;
            self.hit = before < 0.5 && self.butt_phase >= 0.5;
        } else {
            self.butt = (self.butt - 4. * c.dt).max(0.);
            if self.butt_phase > 0.5 {
                self.butt_phase = (self.butt_phase + c.dt * 2.).min(1.) % 1.;
            } else if self.butt_phase > 0. {
                self.butt_phase = (self.butt_phase - c.dt * 2.).max(0.);
            }
        }
        if c.health == 0. {
            self.view.death = (self.view.death + 3. * c.dt).min(1.);
        }
        if c.change < 0. {
            self.view.injury = 1.;
        }
        self.view.injury = (self.view.injury - 3. * c.dt).clamp(0., 1.);
        if c.health > 0. {
            let mut angles = [0.; 4];
            let mut head = 0.;
            if self.view.phase != 0. && (c.standing || c.immersion > 0.) {
                let offsets = match self.view.gait {
                    2 => [0., 0.25, 0.15, 0.4],
                    1 => [0., 0.5, 0.5, 0.],
                    _ => [0., 0.5, 0.25, 0.75],
                };
                for i in 0..4 {
                    let a = if i < 2 { p.front } else { p.hind };
                    let a = if self.view.gait == 2 {
                        a * p.canter_angle
                    } else {
                        a
                    };
                    angles[i] = a * sin(std::f32::consts::TAU * (self.view.phase + offsets[i]));
                }
                head = if self.view.gait == 2 {
                    radians(8.) * sin(std::f32::consts::TAU * self.view.phase)
                } else {
                    radians(3.) * sin(std::f32::consts::PI * 4. * self.view.phase)
                };
            }
            for (angle, target) in self.legs.iter_mut().zip(angles) {
                *angle += blend * (target - *angle);
            }
            self.head_angle += blend * (head - self.head_angle);
            let mut look = [
                c.look[0].clamp(-radians(65.), radians(65.)),
                (c.look[1] + self.head_angle).clamp(-radians(55.), radians(55.)),
            ];
            self.view.neck = [0.; 2];
            if neck {
                self.view.neck = look.map(|x| 0.6 * x);
                look = look.map(|x| 0.4 * x);
            }
            if self.feed > 0. {
                let pitch = -radians(25. + 45. * oct1(c.time as f32, 3., 2, 2., 0.75));
                look = [
                    look[0] + (0. - look[0]) * self.feed,
                    look[1] + (pitch - look[1]) * self.feed,
                ];
                // Source computes a feeding leg target after smoothing but never
                // stores it; preserve that observable no-op rather than invent it.
            }
            if self.butt != 0. {
                let pitch = -radians(40.) * sin(std::f32::consts::TAU * sigmoid(self.butt_phase));
                look = [
                    look[0] + (0. - look[0]) * self.butt,
                    look[1] + (pitch - look[1]) * self.butt,
                ];
            }
            self.view.head = look;
            self.view.legs = self.legs;
        } else {
            self.view.legs = self.legs.map(|x| x * (1. - self.view.death));
            self.view.head = [0., radians(50.) * self.view.death];
            self.view.neck = [0.; 2];
        }
        self.refresh_opacity(age, c.despawn);
        self.footsteps > self.footsteps.floor() && old <= self.footsteps.floor()
    }
}
impl View {
    pub fn delta(&self, name: &str, height: f32) -> Mat4 {
        match name {
            "Body" if self.death > 0. => crate::corpse_pose::body_delta(
                height,
                self.death,
                if self.death_side > 0. { 1. } else { -1. },
            ),
            "Body" => Mat4::from_translation(Vec3::Y * self.bob),
            "Head" => Mat4::from_rotation_z(-self.head[0]) * Mat4::from_rotation_x(self.head[1]),
            "Neck" => Mat4::from_rotation_z(-self.neck[0]) * Mat4::from_rotation_x(self.neck[1]),
            name if name.starts_with("Leg") => {
                Mat4::from_rotation_x(self.legs[name[3..].parse::<usize>().unwrap() - 1])
            }
            _ => Mat4::IDENTITY,
        }
    }
}
