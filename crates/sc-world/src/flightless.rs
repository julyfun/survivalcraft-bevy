//! Original flightless-bird model evaluated on the authority.
//! Uses shared model-state storage and the existing bone-view/save envelope.
use sc_core::builtin::Json;
use crate::quadruped::{Context, State, radians};
use serde::Deserialize;
use std::collections::BTreeMap;
#[derive(Clone, Deserialize)]
pub struct Profile {
    pub model: String,
    pub height: f32,
    pub neck: Option<bool>,
    pub walk: f32,
    pub angle: f32,
    pub bob: f32,
    pub custom: BTreeMap<String, String>,
}
#[derive(Clone, Deserialize)]
pub struct Data {
    pub profiles: BTreeMap<String, Profile>,
}
static DATA: Json<Data> = Json::new(
    "flightless bird metadata",
    include_bytes!("../../../data/flightless24.json"),
)
.checked(|data: &Data| {
    if data.profiles.values().any(|profile| {
        !profile.height.is_finite()
            || profile.height <= 0.
            || profile.model.is_empty() && profile.neck.is_some()
    }) {
        return Err("Invalid flightless bird dimensions or model");
    }
    Ok(())
});

pub fn validate_metadata() -> Result<(), &'static str> {
    DATA.validate()
}

pub fn data() -> &'static Data {
    static EMPTY: Data = Data {
        profiles: BTreeMap::new(),
    };
    DATA.get().unwrap_or(&EMPTY)
}
fn sin(x: f32) -> f32 {
    f64::from(x).sin() as f32
}
fn sigmoid(x: f32) -> f32 {
    if x <= 0. {
        return 0.;
    }
    if x >= 1. {
        return 1.;
    }
    let a = 5_f64.exp() as f32;
    let b = f64::from(2. * 5. * x).exp() as f32;
    a * (b - 1.) / ((a - 1.) * (b + a))
}
fn feed_noise(x: f32) -> f32 {
    let (mut sum, mut total, mut amplitude, mut frequency) = (0., 0., 1., 3.);
    for _ in 0..2 {
        sum += amplitude * sc_core::noise::noise1(x * frequency);
        total += amplitude;
        frequency *= 2.;
        amplitude *= 0.75;
    }
    sum / total
}
pub fn update(s: &mut State, p: &Profile, c: &Context, age: f64, clock_dt: f32) -> bool {
    let before = s.footsteps;
    let speed = c.slip.unwrap_or(c.speed);
    s.view.gait = 0;
    if speed.abs() > 0.2 {
        s.view.phase += speed * c.dt * p.walk;
        s.footsteps += 1.25 * p.walk * speed * c.dt;
    } else {
        s.view.phase = 0.;
        s.footsteps = 0.;
    }
    let wave = sin(std::f32::consts::PI * 2. * s.view.phase);
    let target = (0. - p.bob) * (wave * wave);
    let blend = (12. * clock_dt).min(1.);
    s.view.bob += blend * (target - s.view.bob);
    let footstep = s.footsteps > s.footsteps.floor() && before <= s.footsteps.floor();
    s.feed = if c.feed {
        (s.feed + 2. * c.dt).min(1.)
    } else {
        (s.feed - 2. * c.dt).max(0.)
    };
    // These transient shared fields represent the flightless kick factor and phase.
    s.hit = false;
    if c.attack {
        s.butt = (s.butt + 6. * c.dt).min(1.);
        let old = s.butt_phase;
        s.butt_phase = (s.butt_phase + c.dt * 2.) % 1.;
        s.hit = old < 0.5 && s.butt_phase >= 0.5;
    } else {
        s.butt = (s.butt - 6. * c.dt).max(0.);
        if s.butt_phase > 0.5 {
            s.butt_phase = (s.butt_phase + c.dt * 2.).min(1.) % 1.;
        } else if s.butt_phase > 0. {
            s.butt_phase = (s.butt_phase - c.dt * 2.).max(0.);
        }
    }
    if c.health == 0. {
        s.view.death = (s.view.death + 3. * c.dt).min(1.);
    }
    if c.change < 0. {
        s.view.injury = 1.;
    }
    s.view.injury = (s.view.injury - 3. * c.dt).clamp(0., 1.);
    if c.health > 0. {
        let (mut leg1, mut leg2, mut head) = (0., 0., 0.);
        if s.view.phase != 0. && (c.standing || c.immersion > 0.) {
            let angle = if c.speed > 0.75 * c.walk_speed {
                1.5 * p.angle
            } else {
                p.angle
            };
            leg1 = angle * sin(std::f32::consts::PI * 2. * (s.view.phase + 0.)) + s.butt_phase;
            leg2 = angle * sin(std::f32::consts::PI * 2. * (s.view.phase + 0.5));
            head = radians(5.) * sin(std::f32::consts::PI * 4. * s.view.phase);
        }
        if s.butt != 0. {
            let target = radians(60.) * sin(std::f32::consts::PI * sigmoid(s.butt_phase));
            leg1 += (target - leg1) * s.butt;
        }
        s.legs[0] += blend * (leg1 - s.legs[0]);
        s.legs[1] += blend * (leg2 - s.legs[1]);
        s.head_angle += blend * (head - s.head_angle);
        let mut look = [c.look[0], c.look[1] + s.head_angle];
        if s.feed > 0. {
            let pitch = -radians(35. + 55. * feed_noise(c.time as f32));
            look = [
                look[0] + (0. - look[0]) * s.feed,
                look[1] + (pitch - look[1]) * s.feed,
            ];
        }
        look[0] = look[0].clamp(-radians(90.), radians(90.));
        look[1] = look[1].clamp(-radians(90.), radians(50.));
        s.view.neck = [0.; 2];
        if p.neck == Some(true) {
            s.view.neck = look.map(|v| 0.4 * v);
            look = look.map(|v| 0.6 * v);
        }
        s.view.head = look;
        s.view.legs = s.legs;
    } else {
        s.view.head = [0.; 2];
        s.view.neck = [0.; 2];
        s.view.legs = s.legs.map(|v| v * (1. - s.view.death));
    }
    s.refresh_opacity(age, c.despawn);
    footstep
}
#[cfg(test)]
#[path = "flightless_tests.rs"]
mod tests;
