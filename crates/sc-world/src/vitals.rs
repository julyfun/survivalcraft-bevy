//! Original body temperature and wetness update order, thresholds and delayed notices.
use crate::{
    clothing,
    thermal,
};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq)]
pub enum Effect {
    Message {
        text: String,
        blinking: bool,
        notify: bool,
    },
    Injury {
        amount: f32,
        cause: &'static str,
    },
    Flash,
    Moan,
}
fn message(text: impl Into<String>, blinking: bool, notify: bool) -> Effect {
    Effect::Message {
        text: text.into(),
        blinking,
        notify,
    }
}
#[derive(Clone, Serialize, Deserialize)]
pub struct Pending {
    pub at: f64,
    pub kind: u8,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct View {
    pub temperature: f32,
    pub wetness: f32,
    pub target: f32,
    pub environment: f32,
    pub ice: f32,
    pub blackout: f32,
    pub bar: i32,
    pub flash_serial: u64,
}
impl Default for View {
    fn default() -> Self {
        (&State::default()).into()
    }
}
impl From<&State> for View {
    fn from(s: &State) -> Self {
        Self {
            temperature: s.temperature,
            wetness: s.wetness,
            target: s.target,
            environment: s.environment,
            ice: s.ice,
            blackout: s.blackout,
            bar: s.bar,
            flash_serial: s.flash_serial,
        }
    }
}
/// Weather distinguishes snow from rain even though both cool ambient meters.
pub fn precipitation(world: &impl thermal::World, p: bevy::math::IVec3) -> (u8, f32, i32) {
    let Some(c) = world.column(p.x, p.z) else {
        return (0, 0., 1);
    };
    let temperature = (c.temperature + world.season()).clamp(0., 15.);
    if temperature + thermal::height_adjustment(c.top) as f32 <= 0. {
        (1, world.rain(), c.top + 1)
    } else {
        (
            0,
            if temperature <= 8. || c.humidity >= 8. {
                world.rain()
            } else {
                0.
            },
            c.top + 1,
        )
    }
}
#[derive(Clone, Serialize, Deserialize)]
pub struct State {
    #[serde(default)]
    pub flash_serial: u64,
    pub temperature: f32,
    pub wetness: f32,
    pub last_temperature: f32,
    pub last_wetness: f32,
    pub target: f32,
    pub flux: f32,
    pub environment: f32,
    pub blackout_duration: f32,
    pub blackout: f32,
    pub ice: f32,
    pub bar: i32,
    pub pending: Vec<Pending>,
}
impl Default for State {
    fn default() -> Self {
        Self {
            flash_serial: 0,
            temperature: 12.,
            wetness: 0.,
            last_temperature: 12.,
            last_wetness: 0.,
            target: 12.,
            flux: 0.,
            environment: 8.,
            blackout_duration: 0.,
            blackout: 0.,
            ice: 0.,
            bar: -1,
            pending: Vec::new(),
        }
    }
}
pub fn periodic(time: f64, dt: f32, period: f64, offset: f64) -> bool {
    crate::spread::periodic(time - offset, dt, period)
}
impl State {
    pub fn valid(&self) -> bool {
        [
            self.temperature,
            self.wetness,
            self.last_temperature,
            self.last_wetness,
            self.target,
            self.flux,
            self.environment,
            self.blackout_duration,
            self.blackout,
            self.ice,
        ]
        .into_iter()
        .all(f32::is_finite)
            && (0. ..=24.).contains(&self.temperature)
            && (0. ..=1.).contains(&self.wetness)
            && (-1..=6).contains(&self.bar)
            && self.pending.len() <= 1024
            && self.pending.iter().all(|p| p.at.is_finite() && p.kind <= 2)
    }
    pub fn insulation(&self, clothes: &clothing::View, mode: u8) -> f32 {
        let mut result =
            clothes.insulation * (1. + (0.05 - 1.) * (4. * self.wetness).clamp(0., 1.));
        if mode <= 2 {
            result = result * 1.5 + 1.;
        }
        result
    }
    pub fn delayed(&mut self, time: f64) -> Vec<Effect> {
        let mut out = Vec::new();
        let mut i = 0;
        while i < self.pending.len() {
            if self.pending[i].at > time {
                i += 1;
                continue;
            }
            let p = self.pending.remove(i);
            let text = match p.kind {
                0 if self.wetness > 0.8 => Some("You are completely wet"),
                1 if self.wetness > 0.2
                    && self.wetness <= 0.8
                    && self.wetness > self.last_wetness =>
                {
                    Some("You are getting wet")
                }
                2 if self.wetness <= 0. => Some("You are no longer wet"),
                _ => None,
            };
            if let Some(text) = text {
                out.push(message(text, true, true));
            }
        }
        out
    }
    pub fn update_wetness(&mut self, input: Wetness) {
        let Wetness {
            time,
            dt,
            immersion,
            water,
            rain,
            exposed,
            mode,
            mechanics,
        } = input;
        if immersion > 0.2 && water {
            self.wetness = (self.wetness
                + (3. * dt).clamp(0., 1.) * (2. * immersion - self.wetness))
                .clamp(0., 1.);
        }
        if exposed {
            self.wetness = (self.wetness + 0.05 * rain * dt).clamp(0., 1.);
        }
        let duration = if self.target > 24. {
            30.
        } else if self.target > 16. {
            60.
        } else if self.target > 8. {
            120.
        } else {
            180.
        };
        self.wetness = (self.wetness - dt / duration).clamp(0., 1.);
        if mode != 0 && mechanics {
            let kind = if self.wetness > 0.8 && self.last_wetness <= 0.8 {
                Some(0)
            } else if self.wetness > 0.2 && self.last_wetness <= 0.2 {
                Some(1)
            } else if self.wetness <= 0. && self.last_wetness > 0. {
                Some(2)
            } else {
                None
            };
            if let Some(kind) = kind {
                self.pending.push(Pending {
                    at: time + 2.,
                    kind,
                });
            }
        }
        self.last_wetness = self.wetness;
    }
    pub fn update_temperature(
        &mut self,
        input: Temperature,
        clothes: &clothing::View,
        query: Option<&thermal::Result>,
    ) -> Vec<Effect> {
        let Temperature {
            time,
            dt,
            mode,
            mechanics,
        } = input;
        let insulation = self.insulation(clothes, mode);
        let reminder = periodic(time, dt, 300., 17.);
        if let Some(q) = query {
            self.target = q.target;
            self.flux = q.flux;
            self.environment = q.environment;
        }
        if mode != 0 && mechanics {
            self.temperature = (self.temperature
                + (self.flux * dt).clamp(0., 1.) * (self.target - self.temperature))
                .clamp(0., 24.);
        } else {
            self.temperature = 12.;
        }
        let mut out = Vec::new();
        let part = ["head is", "chest is", "legs are", "feet are"][clothes.least];
        if self.temperature <= 0. {
            out.push(Effect::Injury {
                amount: 1.,
                cause: "Froze to death",
            });
        } else if self.temperature < 3. {
            if periodic(time, dt, 10., 0.) {
                out.push(Effect::Injury {
                    amount: 0.05,
                    cause: "Hypothermia",
                });
                let action = if self.wetness > 0. {
                    "dry your clothes!"
                } else if insulation < 1. {
                    "get clothed!"
                } else {
                    "seek shelter!"
                };
                out.push(message(
                    format!("Your {part} freezing, {action}"),
                    true,
                    false,
                ));
                out.push(Effect::Flash);
            }
        } else if self.temperature < 6. && (self.last_temperature >= 6. || reminder) {
            let action = if self.wetness > 0. {
                "dry your clothes"
            } else if insulation < 1. {
                "get clothed"
            } else {
                "seek shelter"
            };
            out.push(message(
                format!("Your {part} getting cold, {action}"),
                true,
                true,
            ));
            out.push(Effect::Flash);
        } else if self.temperature < 8. && (self.last_temperature >= 8. || reminder) {
            out.push(message("You feel a bit chilly", false, false));
            out.push(Effect::Flash);
        }
        if self.temperature >= 24. {
            if periodic(time, dt, 10., 0.) {
                out.push(message("It's too hot, run away!", true, false));
                out.push(Effect::Injury {
                    amount: 0.05,
                    cause: "Overheated",
                });
                out.push(Effect::Flash);
            }
            if periodic(time, dt, 8., 0.) {
                self.blackout_duration = self.blackout_duration.max(6.);
                out.push(Effect::Moan);
            }
        } else if self.temperature > 20. && periodic(time, dt, 10., 0.) {
            out.push(message("You feel hot", true, false));
            self.blackout_duration = self.blackout_duration.max(3.);
            out.push(Effect::Flash);
            out.push(Effect::Moan);
        }
        self.last_temperature = self.temperature;
        self.ice = (1. - self.temperature / 6.).clamp(0., 1.);
        self.blackout_duration -= dt;
        let target = (0.5 * self.blackout_duration).clamp(0., 1.);
        self.blackout = (self.blackout + 2. * dt * (target - self.blackout)).clamp(0., 1.);
        self.bar = if self.target > 22. {
            6
        } else if self.target > 18. {
            5
        } else if self.target > 14. {
            4
        } else if self.target > 10. {
            3
        } else if self.target > 6. {
            2
        } else if self.target > 2. {
            1
        } else {
            0
        };
        out
    }
}
pub struct Temperature {
    pub time: f64,
    pub dt: f32,
    pub mode: u8,
    pub mechanics: bool,
}
pub struct Wetness {
    pub time: f64,
    pub dt: f32,
    pub immersion: f32,
    pub water: bool,
    pub rain: f32,
    pub exposed: bool,
    pub mode: u8,
    pub mechanics: bool,
}
