//! Original VitalStats food/stamina methods. Clock and random stream are explicit
//! server dependencies; sleep/disease progression and Eat remain separate systems.
use sc_core::{
    level,
    noise::{self, Random},
};
use crate::vitals::periodic;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Breath {
    pub playing: bool,
    pub volume: f32,
    pub speed: f32,
}
impl Default for Breath {
    fn default() -> Self {
        Self {
            playing: false,
            volume: 1.,
            speed: 1.,
        }
    }
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct View {
    pub stamina: f32,
    pub strength: f32,
    pub speed: f32,
    pub hunger: f32,
    pub resilience: Option<f32>,
    pub density: f32,
    pub breath: Breath,
    pub food_flash: u64,
}
#[derive(Clone, Debug, PartialEq, Serialize)]
pub enum Effect {
    Notice { text: &'static str, notify: bool },
    Injury { amount: f32, cause: &'static str },
    FoodFlash,
}
fn notice(text: &'static str, notify: bool) -> Effect {
    Effect::Notice { text, notify }
}
pub fn remainder(x: f64) -> f64 {
    x - (x / 1000.).floor() * 1000.
}
pub fn breath_parameters(
    stamina: f32,
    female: bool,
    volume_noise: f32,
    pitch_noise: f32,
) -> (f32, f32) {
    let pant = (2. * (0.5 - stamina)).clamp(0., 1.);
    let volume = pant * (0.8 + (1. - 0.8) * volume_noise);
    let pitch = (if female { 0.2 } else { 0. })
        + (-0.15 + (0.05 - -0.15) * pant) * (0.8 + (1.2 - 0.8) * pitch_noise);
    (
        volume.clamp(0., 1.),
        crate::material_audio::engine_pitch(crate::material_audio::pitch_multiplier(pitch)),
    )
}
#[derive(Clone, Serialize, Deserialize)]
pub struct State {
    pub stamina: f32,
    pub satiation: BTreeMap<u16, f32>,
    pub random: Random,
    #[serde(skip)]
    pub last_food: f32,
    #[serde(skip)]
    pub last_stamina: f32,
    #[serde(skip)]
    pub last_walk: [f32; 2],
    #[serde(skip)]
    pub last_jump: f32,
    #[serde(skip)]
    pub auto_jump: bool,
    #[serde(skip)]
    pub density: f32,
    #[serde(skip)]
    clothing_density: f32,
    #[serde(skip)]
    pub density_modifier: f32,
    #[serde(skip)]
    pub factors: Option<level::Factors>,
    #[serde(skip)]
    pub breath: Breath,
    #[serde(skip)]
    pub food_flash: u64,
}
pub struct Context {
    pub time: f64,
    pub clock: f64,
    pub dt: f32,
    pub mode: u8,
    pub mechanics: bool,
    pub exertion_multiplier: f32,
    pub eye_height: f32,
    pub immersion_depth: f32,
    pub immersion_factor: f32,
    pub standing: bool,
    pub sleeping: bool,
    pub sick: bool,
    pub flu: bool,
    pub female: bool,
    pub digging: bool,
}
impl Default for Context {
    fn default() -> Self {
        Self {
            time: 0.,
            clock: 0.,
            dt: 1. / 30.,
            mode: 2,
            mechanics: true,
            exertion_multiplier: 1.,
            eye_height: crate::locomotion::EYE,
            immersion_depth: 0.,
            immersion_factor: 0.,
            standing: true,
            sleeping: false,
            sick: false,
            flu: false,
            female: false,
            digging: false,
        }
    }
}
impl State {
    pub fn new(food: f32, seed: u32, density: f32) -> Self {
        let mut s = Self {
            stamina: 1.,
            satiation: BTreeMap::new(),
            random: Random::new(seed),
            last_food: food,
            last_stamina: 1.,
            last_walk: [0.; 2],
            last_jump: 0.,
            auto_jump: false,
            density,
            clothing_density: density,
            density_modifier: 0.,
            factors: None,
            breath: Breath::default(),
            food_flash: 0,
        };
        s.restore(food, density);
        s
    }
    /// Original load resets previous orders, threshold caches and applied density.
    pub fn restore(&mut self, food: f32, density: f32) {
        self.last_food = food;
        self.last_stamina = self.stamina;
        self.last_walk = [0.; 2];
        self.last_jump = 0.;
        self.auto_jump = false;
        self.density = density;
        self.clothing_density = density;
        self.density_modifier = 0.;
        self.factors = None;
        self.breath = Breath::default();
        self.food_flash = 0;
    }
    pub fn valid(&self) -> bool {
        self.stamina.is_finite()
            && (0. ..=1.).contains(&self.stamina)
            && self
                .satiation
                .iter()
                .all(|(k, v)| *k < 1024 && v.is_finite() && *v > 0.)
    }
    pub fn sync_clothing(&mut self, density: f32) {
        self.density += density - self.clothing_density;
        self.clothing_density = density;
    }
    fn apply_density(&mut self, value: f32) {
        let delta = value - self.density_modifier;
        if delta != 0. {
            self.density_modifier = value;
            self.density += delta;
        }
    }
    pub fn view(&self, f: level::Factors) -> View {
        View {
            stamina: self.stamina,
            strength: f.strength,
            speed: f.speed,
            hunger: f.hunger,
            resilience: f.resilience.is_finite().then_some(f.resilience),
            density: self.density,
            breath: self.breath.clone(),
            food_flash: self.food_flash,
        }
    }
    pub fn update(&mut self, food: &mut f32, c: &Context, f: level::Factors) -> Vec<Effect> {
        let walk = f64::from(
            self.last_walk[0] * self.last_walk[0] + self.last_walk[1] * self.last_walk[1],
        )
        .sqrt() as f32;
        let submerged = c.immersion_depth > c.eye_height;
        let swimming = c.immersion_factor > 0.33 && !c.standing;
        let mut effects = Vec::new();
        if c.mode != 0 && c.mechanics {
            *food = (*food - f.hunger * c.dt / 2880.).clamp(0., 1.);
            *food = (*food
                - f.hunger * c.dt * walk / if swimming || submerged { 1440. } else { 2880. })
            .clamp(0., 1.);
            *food = (*food - f.hunger * self.last_jump / 1200.).clamp(0., 1.);
            if c.digging {
                *food = (*food - f.hunger * c.dt / 2880.).clamp(0., 1.);
            }
            if !c.sleeping {
                let reminder = periodic(c.time, c.dt, 240., 13.) && !c.sick;
                if *food <= 0. {
                    if periodic(c.time, c.dt, 50., 0.) {
                        effects.push(Effect::Injury {
                            amount: 0.05,
                            cause: "Starved to death",
                        });
                        effects.push(notice("You are starving, find food!", false));
                        effects.push(Effect::FoodFlash);
                        self.food_flash = self.food_flash.wrapping_add(1);
                    }
                } else if *food < 0.1 && (self.last_food >= 0.1 || reminder) {
                    effects.push(notice("You are close to starvation", true));
                } else if *food < 0.25 && (self.last_food >= 0.25 || reminder) {
                    effects.push(notice("Time to eat something", true));
                } else if *food < 0.5 && (self.last_food >= 0.5 || reminder) {
                    effects.push(notice("You are slightly hungry", false));
                }
            }
        } else {
            *food = 0.9;
        }
        if periodic(c.time, c.dt, 1., -0.01) {
            self.satiation.retain(|_, v| {
                *v = (*v - 0.00041666668).max(0.);
                *v > 0.
            });
        }
        self.last_food = *food;
        self.auto_jump = false;
        if c.mode >= 2 && c.mechanics {
            let mut cost = 1. / f.speed.max(0.75);
            if c.sick || c.flu {
                cost *= 5.;
            }
            cost *= c.exertion_multiplier;
            self.stamina = (self.stamina + c.dt * 0.07).clamp(0., 1.);
            self.stamina = (self.stamina - 0.025 * self.last_jump * cost).clamp(0., 1.);
            self.stamina = (self.stamina
                - if swimming || submerged {
                    c.dt * (0.07 + 0.006 * cost + 0.008 * walk)
                } else {
                    c.dt * (0.07 + 0.006 * cost) * walk
                })
            .clamp(0., 1.);
            if !swimming && !submerged && self.stamina < 0.33 && self.last_stamina >= 0.33 {
                effects.push(notice("You are panting, slow down", false));
            }
            if (swimming || submerged) && self.stamina < 0.4 && self.last_stamina >= 0.4 {
                effects.push(notice("You are panting, get out of the water", true));
            }
            if self.stamina < 0.1 {
                if swimming || submerged {
                    if periodic(c.time, c.dt, 5., 0.) {
                        effects.push(Effect::Injury {
                            amount: 0.05,
                            cause: "Drowned",
                        });
                        effects.push(notice("You are drowning!", false));
                    }
                    if self.random.unit() < c.dt {
                        self.auto_jump = true;
                    }
                } else if periodic(c.time, c.dt, 5., 0.) {
                    effects.push(notice("Rest a while!", true));
                }
            }
            self.last_stamina = self.stamina;
            let pant = (2. * (0.5 - self.stamina)).clamp(0., 1.);
            if !submerged && pant > 0. {
                let (volume, speed) = breath_parameters(
                    self.stamina,
                    c.female,
                    noise::noise1(remainder(3. * c.clock + 100.) as f32),
                    noise::noise1(remainder(3. * c.clock + 200.) as f32),
                );
                self.breath = Breath {
                    playing: true,
                    volume,
                    speed,
                };
            } else {
                self.breath.playing = false;
            }
            let chance = (3. * (0.33 - self.stamina)).clamp(0., 1.);
            self.apply_density(
                if chance > 0. && noise::noise1(remainder(c.clock) as f32) < chance {
                    0.6
                } else {
                    0.
                },
            );
        } else {
            self.stamina = 1.;
            self.apply_density(0.);
        }
        effects
    }
}
