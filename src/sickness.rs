//! ComponentSickness gameplay state. Only duration is an entity save field;
//! delayed callbacks, greenout and puke lifetime are rebuilt on load.
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Statistics {
    pub eaten: u64,
    pub sick: u64,
    pub puked: u64,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Notice {
    Food(crate::food::Notice),
    Nausea,
}
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Effect {
    Moan,
    PukeSound,
    Noise,
    Injury(f32),
    Notice,
}
#[derive(Debug, Clone)]
pub struct Pending {
    pub at: f64,
    pub injury: Option<f32>,
}
#[derive(Debug, Clone)]
pub struct Puke {
    pub duration: f32,
    pub stopped: bool,
}
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct State {
    pub duration: f32,
    #[serde(skip)]
    pub last_nausea: Option<f64>,
    #[serde(skip)]
    pub last_puke: Option<f64>,
    #[serde(skip)]
    pub last_message: Option<f64>,
    #[serde(skip)]
    pub greenout_duration: f32,
    #[serde(skip)]
    pub greenout: f32,
    #[serde(skip)]
    pub overlay: f32,
    #[serde(skip)]
    pub puke: Option<Puke>,
    #[serde(skip)]
    pub pending: Vec<Pending>,
    #[serde(skip)]
    pub look_order: Option<f32>,
    #[serde(skip)]
    pub last_puke_sound: Option<f64>,
}
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct View {
    pub duration: f32,
    pub puking: bool,
    pub greenout: f32,
    pub look_order: Option<f32>,
}
pub struct Context {
    pub time: f64,
    pub clock: f64,
    pub dt: f32,
    pub mode: u8,
    pub mechanics: bool,
    pub health: f32,
    pub sleeping: bool,
    pub pitch: f32,
}
impl State {
    pub fn voice_pitch(
        &mut self,
        effect: Effect,
        time: f64,
        voice: &mut (f64, crate::noise::Random),
    ) -> Option<f32> {
        let last = match effect {
            Effect::Moan => &mut voice.0,
            Effect::PukeSound => self.last_puke_sound.get_or_insert(-1000.),
            _ => return None,
        };
        if time > *last + 1. {
            *last = time;
            Some(-0.1 + 0.2 * voice.1.unit())
        } else {
            None
        }
    }
    pub fn valid(&self) -> bool {
        self.duration.is_finite() && self.duration >= 0.
    }
    pub fn sick(&self) -> bool {
        self.duration > 0.
    }
    pub fn view(&self) -> View {
        View {
            duration: self.duration,
            puking: self.puke.is_some(),
            greenout: self.overlay,
            look_order: self.look_order,
        }
    }
    pub fn start(&mut self, stats: &mut Statistics) {
        if self.duration == 0. {
            stats.sick = stats.sick.wrapping_add(1);
        }
        self.duration = 900.;
    }
    pub fn nausea(&mut self, c: &Context, stats: &mut Statistics) -> Vec<Effect> {
        self.last_nausea = Some(c.time);
        let mut effects = vec![Effect::Moan];
        let injury = 0.1f32.min(c.health - 0.075);
        if injury > 0. {
            self.pending.push(Pending {
                at: c.time + 0.75,
                injury: Some(injury),
            });
        }
        if self.puke.is_none() && self.last_puke.is_none_or(|t| c.time - t > 50.) {
            self.last_puke = Some(c.time);
            self.puke = Some(Puke {
                duration: 0.,
                stopped: false,
            });
            effects.extend([Effect::PukeSound, Effect::Noise]);
            self.greenout_duration = 0.8;
            stats.puked = stats.puked.wrapping_add(1);
            return effects;
        }
        self.greenout_duration = 4. + (2. - 4.) * c.health;
        if self.last_message.is_none_or(|t| c.clock - t > 60.) {
            self.last_message = Some(c.clock);
            self.pending.push(Pending {
                at: c.time + 1.5,
                injury: None,
            });
        }
        effects
    }
    pub fn delayed(&mut self, time: f64) -> Vec<Effect> {
        let mut effects = Vec::new();
        self.pending.retain(|p| {
            if time >= p.at {
                effects.push(p.injury.map_or(Effect::Notice, Effect::Injury));
                false
            } else {
                true
            }
        });
        effects
    }
    pub fn update(&mut self, c: &Context, stats: &mut Statistics) -> Vec<Effect> {
        self.look_order = None;
        self.overlay = 0.;
        if c.mode == 0 || !c.mechanics {
            self.duration = 0.;
            return Vec::new();
        }
        let mut effects = Vec::new();
        if self.duration > 0. {
            self.duration = (self.duration - c.dt).max(0.);
            if c.health > 0.
                && !c.sleeping
                && crate::vitals::periodic(c.time, c.dt, 3., f64::from(-0.01f32))
                && self.last_nausea.is_none_or(|t| c.time - t > 15.)
            {
                effects.extend(self.nausea(c, stats));
            }
        }
        if let Some(puke) = &self.puke {
            let remainder = c.time - (c.time / 10000.).floor() * 10000.;
            let t = 2. * remainder as f32;
            let degrees = -35. + (-60. - -35.) * crate::noise::noise1(t);
            let angle = degrees / 180. * std::f32::consts::PI;
            self.look_order = Some((angle - c.pitch).clamp(-2., 2.));
            if puke.stopped {
                self.puke = None;
            }
        }
        if self.greenout_duration > 0. {
            self.greenout_duration = (self.greenout_duration - c.dt).max(0.);
            self.greenout = (self.greenout + 0.5 * c.dt).min(0.95);
        } else if self.greenout > 0. {
            self.greenout = (self.greenout - 0.5 * c.dt).max(0.);
        }
        self.overlay = self.greenout;
        effects
    }
    /// The gameplay-relevant part of the original particle Simulate method.
    /// Rendering/emission noise and its object hash do not decide IsStopped.
    pub fn simulate_puke(&mut self, dt: f32) {
        if let Some(puke) = &mut self.puke {
            puke.duration += dt.clamp(0., 0.1);
            if puke.duration > 3.5 {
                puke.stopped = true;
            }
        }
    }
}
