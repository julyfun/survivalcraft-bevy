//! Sleep and fatigue scalar rules. Clocks, terrain queries, logical wake
//! input, statistics and the shared VitalStats random stream are explicit inputs.
//! Runtime adapters own protocol, storage and presentation; this model owns no devices.
use sc_core::noise::Random;
use crate::vitals::periodic;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Notice {
    DryLand,
    Uncomfortable,
    NotTired,
    TooWet,
    Shelter,
    Faint,
    Falling,
    VeryTired,
    Tired,
    Exhausted,
    WetWake,
    EarlyWake,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Message {
    Sleep,
    Faint,
    Wake,
    Unconscious,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Effect {
    Notice { reason: Notice, notify: bool },
    Moan,
}
fn notice(reason: Notice, notify: bool) -> Effect {
    Effect::Notice { reason, notify }
}
#[derive(Clone, Default, Debug, PartialEq)]
pub struct Overlay {
    pub blackout: f32,
    pub floating: Option<Message>,
    pub floating_factor: f32,
    pub message: Option<Message>,
    pub message_factor: f32,
}
impl Overlay {
    pub fn merge(&mut self, next: Self) {
        self.blackout = self.blackout.max(next.blackout);
        if next.floating.is_some() {
            self.floating = next.floating;
            self.floating_factor = next.floating_factor;
        }
        if next.message.is_some() {
            self.message = next.message;
            self.message_factor = next.message_factor;
        }
    }
}
#[derive(Clone, Default, Debug, PartialEq, Serialize, Deserialize)]
pub struct Statistics {
    pub went: u64,
    pub slept: f64,
}
#[derive(Clone, Default, Debug, PartialEq, Serialize, Deserialize)]
pub struct View {
    pub rest: f32,
    pub sleeping: bool,
    pub factor: f32,
    pub blackout: f32,
    pub floating: Option<Message>,
    pub floating_factor: f32,
    pub message: Option<Message>,
    pub message_factor: f32,
    pub manual_wake: bool,
    pub statistics: Statistics,
}
impl View {
    pub fn blocked(&self) -> bool {
        self.sleeping || self.factor > 0.
    }
}
#[derive(Clone, Debug)]
pub struct Pending {
    pub at: f64,
    pub reason: Notice,
}
#[derive(Clone, Default, Debug, Serialize, Deserialize)]
pub struct State {
    pub start: Option<f64>,
    pub manual: bool,
    #[serde(skip)]
    pub factor: f32,
    #[serde(skip)]
    pub min_wetness: f32,
    #[serde(skip)]
    pub message_factor: f32,
    #[serde(skip)]
    pub pending: Vec<Pending>,
}
pub struct Context {
    pub time: f64,
    pub age: f64,
    pub age_delta: f32,
    pub frame: f32,
    pub health: f32,
    pub health_change: f32,
    pub rest: f32,
    pub wetness: f32,
    pub creative: bool,
    pub day: f32,
    pub day_start: f32,
    pub dusk_start: f32,
    pub input: bool,
    pub dialog: bool,
    pub position: [f32; 3],
}
impl State {
    pub fn valid(&self, age: f64) -> bool {
        self.start.is_none_or(|t| t.is_finite() && t <= age)
    }
    pub fn sleeping(&self) -> bool {
        self.start.is_some()
    }
    pub fn restore(&mut self) {
        if self.start == Some(0.) {
            self.start = None;
        }
        self.factor = if self.sleeping() { 1. } else { 0. };
        self.min_wetness = if self.sleeping() { f32::MAX } else { 0. };
        self.message_factor = 0.;
        self.pending.clear();
    }
    pub fn sleep(&mut self, age: f64, manual: bool, stats: &mut Statistics) {
        if !self.sleeping() {
            self.start = Some(age);
            self.manual = manual;
            self.min_wetness = f32::MAX;
            self.message_factor = 0.;
            stats.went += 1;
        }
    }
    pub fn wake(&mut self, position: [f32; 3], spawn: &mut [f32; 3]) {
        if self.start.take().is_some() {
            *spawn = [position[0], position[1] + 0.1, position[2]];
        }
    }
    pub fn attacked(&mut self, rest: f32, position: [f32; 3], spawn: &mut [f32; 3]) {
        if self.sleeping() && rest > 0.25 {
            self.wake(position, spawn);
        }
    }
    pub fn delayed(&mut self, time: f64) -> Vec<Effect> {
        let mut effects = Vec::new();
        self.pending.retain(|p| {
            if time >= p.at {
                effects.push(notice(p.reason, p.reason == Notice::WetWake));
                false
            } else {
                true
            }
        });
        effects
    }
    pub fn update(
        &mut self,
        c: &Context,
        stats: &mut Statistics,
        spawn: &mut [f32; 3],
    ) -> (Overlay, bool) {
        let mut overlay = Overlay::default();
        let mut clear_input = false;
        if self.sleeping() && c.health > 0. {
            self.factor = (self.factor + 0.33 * c.frame).min(1.);
            self.min_wetness = self.min_wetness.min(c.wetness);
            stats.slept += f64::from(c.age_delta);
            let norm = |v: f32| v - v.floor();
            if (c.rest >= 1. || c.creative)
                && norm(c.day - c.day_start) < norm(norm(c.dusk_start + -0.1) - c.day_start)
                && self.start.is_some_and(|t| c.age > t + 180.)
            {
                self.wake(c.position, spawn);
            }
            if c.health_change < 0. && (c.health < 0.5 || c.rest > 0.5) {
                self.wake(c.position, spawn);
            }
            if c.wetness > self.min_wetness + 0.05 && c.rest > 0.2 {
                self.wake(c.position, spawn);
                self.pending.push(Pending {
                    at: c.time + 1.,
                    reason: Notice::WetWake,
                });
            }
            if let Some(start) = self.start {
                let seconds = (c.age - start) as f32;
                if self.manual && seconds > 10. {
                    if c.input && !c.dialog {
                        clear_input = true;
                        self.wake(c.position, spawn);
                        self.pending.push(Pending {
                            at: c.time + 2.,
                            reason: Notice::EarlyWake,
                        });
                    }
                    self.message_factor = (self.message_factor + 0.5 * c.frame).min(1.);
                    overlay.message = Some(Message::Wake);
                    overlay.message_factor = self.message_factor;
                }
                if !self.manual && seconds > 5. {
                    self.message_factor = (self.message_factor + 1. * c.frame).min(1.);
                    overlay.message = Some(Message::Unconscious);
                    overlay.message_factor = self.message_factor;
                }
            }
        } else {
            self.factor = (self.factor - 1. * c.frame).max(0.);
        }
        overlay.blackout = self.factor;
        if self.factor > 0.01 {
            overlay.floating = Some(Message::Sleep);
            overlay.floating_factor = (10. * (self.factor - 0.9)).clamp(0., 1.);
        }
        (overlay, clear_input)
    }
}
pub fn can_sleep(
    suitability: Option<f32>,
    depth: f32,
    rest: f32,
    wetness: f32,
    mut covered: impl FnMut(i32, i32) -> bool,
) -> Result<(), Notice> {
    if suitability.is_none() || depth > 0. {
        return Err(Notice::DryLand);
    }
    if suitability == Some(0.) {
        return Err(Notice::Uncomfortable);
    }
    if rest > 0.99 {
        return Err(Notice::NotTired);
    }
    if wetness > 0.95 {
        return Err(Notice::TooWet);
    }
    for x in -1..=1 {
        for z in -1..=1 {
            if !covered(x, z) {
                return Err(Notice::Shelter);
            }
        }
    }
    Ok(())
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Fatigue {
    pub rest: f32,
    #[serde(skip)]
    pub last: f32,
    #[serde(skip)]
    pub last_attack: Option<f64>,
    #[serde(skip)]
    pub blackout_duration: f32,
    #[serde(skip)]
    pub blackout: f32,
}
pub struct FatigueContext {
    pub time: f64,
    pub dt: f32,
    pub age: f64,
    pub creative: bool,
    pub mechanics: bool,
    pub immersion: f32,
}
impl Fatigue {
    pub fn valid(&self) -> bool {
        self.rest.is_finite() && (0. ..=1.).contains(&self.rest)
    }
    pub fn restore(&mut self) {
        *self = Self::new(self.rest);
    }
    pub fn new(rest: f32) -> Self {
        Self {
            rest,
            last: rest,
            last_attack: None,
            blackout_duration: 0.,
            blackout: 0.,
        }
    }
    pub fn update(
        &mut self,
        state: &mut State,
        random: &mut Random,
        stats: &mut Statistics,
        c: &FatigueContext,
    ) -> (Overlay, Vec<Effect>) {
        let mut effects = Vec::new();
        let reminder = periodic(c.time, c.dt, 240., 9.);
        if !c.creative && c.mechanics {
            if state.factor == 1. {
                self.rest = (self.rest + 0.05 * c.dt).clamp(0., 1.);
            } else if c.immersion <= 0.05 && self.last_attack.is_none_or(|t| c.time - t > 10.) {
                self.rest = (self.rest - c.dt / 1800.).clamp(0., 1.);
                let reason = if self.rest < 0.075 && (self.last >= 0.075 || reminder) {
                    Some((Notice::Faint, true))
                } else if self.rest < 0.2 && (self.last >= 0.2 || reminder) {
                    Some((Notice::Falling, true))
                } else if self.rest < 0.33 && (self.last >= 0.33 || reminder) {
                    Some((Notice::VeryTired, false))
                } else if self.rest < 0.5 && (self.last >= 0.5 || reminder) {
                    Some((Notice::Tired, false))
                } else {
                    None
                };
                if let Some((reason, moan)) = reason {
                    effects.push(notice(reason, moan));
                    if moan {
                        effects.push(Effect::Moan);
                    }
                }
                if self.rest < 0.075 {
                    let probability = 0.05 + (0.2 - 0.05) * ((0.075 - self.rest) / 0.075);
                    let duration = if self.rest < 0.0375 {
                        3. + (6. - 3.) * random.unit()
                    } else {
                        2. + (4. - 2.) * random.unit()
                    };
                    if random.unit() < probability * c.dt {
                        self.blackout_duration = self.blackout_duration.max(duration);
                        effects.push(Effect::Moan);
                    }
                }
                if self.rest <= 0. && !state.sleeping() {
                    state.sleep(c.age, false, stats);
                    effects.extend([notice(Notice::Exhausted, true), Effect::Moan]);
                }
            }
        } else {
            self.rest = 0.9;
        }
        self.last = self.rest;
        self.blackout_duration -= c.dt;
        let target = (0.5 * self.blackout_duration).clamp(0., 1.);
        self.blackout = (self.blackout + 2. * c.dt * (target - self.blackout)).clamp(0., 1.);
        let mut overlay = Overlay::default();
        if !state.sleeping() {
            overlay.blackout = self.blackout;
            if f64::from(self.blackout) > 0.01 {
                overlay.floating = Some(Message::Faint);
                overlay.floating_factor = (10. * (self.blackout - 0.9)).clamp(0., 1.);
            }
        }
        (overlay, effects)
    }
}

/// Original next-frame policy, including the one-update delay before a policy
/// change affects dt. A server scheduler must adapt this explicitly.
#[derive(Debug)]
pub struct TimePolicy {
    pub time: f64,
    pub delta: f32,
    pub previous: f32,
    pub fixed: Option<f32>,
    pub factor: f32,
    pub updates: u32,
}
impl Default for TimePolicy {
    fn default() -> Self {
        Self {
            time: 0.,
            delta: 0.,
            previous: 0.,
            fixed: None,
            factor: 1.,
            updates: 1,
        }
    }
}
impl TimePolicy {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn next(&mut self, frame: f32, players: &[(f32, f32, bool)]) {
        self.previous = self.delta;
        self.delta = (self.fixed.unwrap_or(frame) * self.factor).min(if self.factor > 1. {
            10.
        } else {
            0.1
        });
        self.time += f64::from(self.delta);
        let dead = players.iter().filter(|p| p.0 == 0.).count();
        let sleeping = players.iter().filter(|p| p.0 != 0. && p.1 == 1.).count();
        if dead + sleeping == players.len() && sleeping >= 1 {
            self.fixed = Some(0.05);
            self.updates = 20;
        } else {
            self.fixed = None;
            self.updates = 1;
        }
        if players.iter().all(|p| p.2) {
            self.factor = 0.;
        } else if self.factor == 0. {
            self.factor = 1.;
        }
    }
}
