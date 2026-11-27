//! ComponentLevel factor arithmetic, in original single-precision evaluation order.
//! Vital-stat and disease inputs belong to the server. The current actor model is
//! healthy Male1 with stamina 1; other branches are reference-tested kernels until
//! their respective authoritative state machines are integrated.
#[derive(Clone, Copy, Debug)]
pub struct Inputs {
    pub female: bool,
    pub level: f32,
    pub stamina: f32,
    pub clothing: f32,
    pub sick: bool,
    pub puking: bool,
    pub flu: bool,
    pub coughing: bool,
    pub mode: u8,
}
impl Default for Inputs {
    fn default() -> Self {
        Self {
            female: false,
            level: 1.,
            stamina: 1.,
            clothing: 1.,
            sick: false,
            puking: false,
            flu: false,
            coughing: false,
            mode: 2,
        }
    }
}
#[derive(Clone, Copy, Debug)]
pub struct Factors {
    pub strength: f32,
    pub resilience: f32,
    pub speed: f32,
    pub hunger: f32,
}
pub fn calculate(i: Inputs) -> Factors {
    let level = (i.level.clamp(1., 21.) - 1.).floor();
    // MathUtils.Lerp(a,b,t) is a + (b-a)*t, not fused multiply-add.
    let stamina = (0.5 + (1. - 0.5) * (4. * i.stamina).clamp(0., 1.))
        * (0.9 + (1. - 0.9) * i.stamina.clamp(0., 1.));
    let sick = if i.sick { 0.75 } else { 1. };
    let flu = if i.flu { 0.75 } else { 1. };
    let puking = if i.puking { 0. } else { 1. };
    let coughing = if i.coughing { 0. } else { 1. };
    let mut strength = if i.female { 0.8 } else { 1. };
    strength *= 1. + 0.05 * level;
    strength *= stamina;
    strength *= sick;
    strength *= puking;
    strength *= flu;
    strength *= coughing;
    strength *= if i.mode == 1 { 1.25 } else { 1. };
    let mut speed = if i.female { 1.03 } else { 1. };
    speed *= 1. + 0.02 * level;
    speed *= i.clothing;
    speed *= stamina;
    speed *= sick;
    speed *= puking;
    speed *= flu;
    speed *= coughing;
    let mut resilience = if i.female { 0.8 } else { 1. };
    resilience *= 1. + 0.05 * level;
    resilience *= sick;
    resilience *= flu;
    resilience *= match i.mode {
        0 => f32::INFINITY,
        1 => 1.5,
        2 => 1.25,
        _ => 1.,
    };
    let mut hunger = if i.female { 0.7 } else { 1. };
    hunger *= 1. - 0.01 * level;
    hunger *= match i.mode {
        0 => 0.,
        1 => 0.66,
        2 => 0.75,
        _ => 1.,
    };
    Factors {
        strength,
        resilience,
        speed,
        hunger,
    }
}
