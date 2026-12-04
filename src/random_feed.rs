//! Original RandomFeedBehavior. Ground pecking orders do not consume world items.
use crate::builtin::Json;
use crate::{creature_path::DirectPath, navigation::Target, noise::Random};
use bevy::math::Vec3;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
static DATA: Json<BTreeMap<String, bool>> = Json::new(
    "random-feed metadata",
    include_bytes!("data/random-feed24.json"),
);

pub(crate) fn validate_metadata() -> Result<(), &'static str> {
    DATA.validate()
}

pub fn profiles() -> &'static BTreeMap<String, bool> {
    static EMPTY: BTreeMap<String, bool> = BTreeMap::new();
    DATA.get().unwrap_or(&EMPTY)
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Phase {
    Inactive,
    Move,
    LookAround,
    Feed,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct State {
    pub random: Random,
    #[serde(skip)]
    pub phase: Option<Phase>,
    #[serde(skip)]
    pub importance: f32,
    #[serde(skip)]
    pub feed_time: f32,
    #[serde(skip)]
    pub wait_time: f32,
    #[serde(skip)]
    pub position: Option<Vec3>,
    #[serde(skip)]
    pub pending: Vec<f64>,
    #[serde(skip)]
    pub initialized: bool,
    #[serde(skip)]
    pub feed: bool,
}
pub struct Context {
    pub position: Vec3,
    pub forward: Vec3,
    pub active: bool,
    pub standing: bool,
    pub dt: f32,
    pub auto: bool,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Sound {
    Idle,
    Footstep,
}
#[derive(Default)]
pub struct Actions {
    pub look_random: bool,
    pub sounds: Vec<Sound>,
}
fn float(r: &mut Random, lo: f32, hi: f32) -> f32 {
    lo + r.unit() * (hi - lo)
}
impl State {
    pub fn new(seed: u32) -> Self {
        Self {
            random: Random::new(seed),
            phase: None,
            importance: 0.,
            feed_time: 0.,
            wait_time: 0.,
            position: None,
            pending: Vec::new(),
            initialized: false,
            feed: false,
        }
    }
    pub fn initialize(&mut self) {
        if !self.initialized {
            self.initialized = true;
            self.phase = Some(Phase::Inactive);
            self.importance = float(&mut self.random, 0., 1.);
        }
    }
    pub fn feed_at(&mut self, position: Vec3) {
        self.importance = 5.;
        self.position = Some(position);
    }
    /// SubsystemTime executes registered callbacks at >= their nonnegative due time.
    /// The original closure reads Chase.Target at execution, not at registration.
    pub fn dispatch(&mut self, time: f64, target: Option<Vec3>) -> usize {
        let mut due = 0;
        self.pending.retain(|&t| {
            if t >= 0. && time >= t {
                due += 1;
                false
            } else {
                true
            }
        });
        if let Some(target) = target {
            for _ in 0..due {
                self.feed_at(target);
            }
        }
        due
    }
    fn transition(
        &mut self,
        phase: Option<Phase>,
        path: &mut DirectPath,
        c: &Context,
        top: &mut impl FnMut(i32, i32) -> i32,
    ) {
        if self.phase == phase {
            return;
        }
        if self.phase == Some(Phase::Move) {
            self.position = None;
        }
        self.phase = phase;
        match phase {
            Some(Phase::Inactive) => self.importance = float(&mut self.random, 0., 1.),
            Some(Phase::Move) => {
                let mut p = if let Some(p) = self.position {
                    p
                } else {
                    let d = if self.random.unit() < 0.2 { 5. } else { 1.5 };
                    c.position
                        + d * c.forward
                        + (0.5 * d)
                            * Vec3::new(
                                float(&mut self.random, -1., 1.),
                                0.,
                                float(&mut self.random, -1., 1.),
                            )
                };
                p.y = (top(p.x.floor() as i32, p.z.floor() as i32) + 1) as f32;
                path.set(Target {
                    point: Some(p),
                    speed: float(&mut self.random, 0.25, 0.35),
                    range: 1.,
                    ignore_height: true,
                    ..Default::default()
                });
            }
            Some(Phase::LookAround) => self.wait_time = float(&mut self.random, 1., 2.),
            Some(Phase::Feed) => self.feed_time = float(&mut self.random, 4., 6.),
            None => {}
        }
    }
    pub fn update(
        &mut self,
        path: &mut DirectPath,
        c: &Context,
        mut top: impl FnMut(i32, i32) -> i32,
    ) -> Actions {
        self.initialize();
        self.feed = false;
        let mut out = Actions::default();
        match self.phase {
            Some(Phase::Inactive) => {
                if self.random.unit() < 0.05 * c.dt {
                    self.importance = float(&mut self.random, 1., 3.);
                }
                if c.active {
                    self.transition(Some(Phase::Move), path, c, &mut top);
                }
            }
            Some(Phase::Move) => {
                if path.target.point.is_none() {
                    let r = self.random.unit();
                    self.transition(
                        Some(if r < 0.33 {
                            Phase::Inactive
                        } else if r < 0.66 {
                            Phase::LookAround
                        } else {
                            Phase::Feed
                        }),
                        path,
                        c,
                        &mut top,
                    );
                } else if !c.active || path.stuck {
                    self.transition(Some(Phase::Inactive), path, c, &mut top);
                }
            }
            Some(Phase::LookAround) => {
                out.look_random = true;
                self.wait_time -= c.dt;
                if self.wait_time <= 0. {
                    let r = self.random.unit();
                    if r < 0.25 {
                        self.transition(Some(Phase::Inactive), path, c, &mut top);
                    }
                    if r < 0.5 {
                        self.transition(None, path, c, &mut top);
                        self.transition(Some(Phase::LookAround), path, c, &mut top);
                    } else if r < 0.75 {
                        self.transition(Some(Phase::Move), path, c, &mut top);
                        if self.random.unit() < 0.1 * c.dt {
                            out.sounds.push(Sound::Idle);
                        }
                    } else {
                        self.transition(Some(Phase::Feed), path, c, &mut top);
                    }
                }
                if !c.active {
                    self.transition(Some(Phase::Inactive), path, c, &mut top);
                }
            }
            Some(Phase::Feed) => {
                self.feed_time -= c.dt;
                if c.standing {
                    self.feed = true;
                    if self.random.unit() < 0.1 * c.dt {
                        out.sounds.push(Sound::Idle);
                    }
                    if self.random.unit() < 1.5 * c.dt {
                        out.sounds.push(Sound::Footstep);
                    }
                }
                if self.feed_time <= 0. {
                    if c.auto {
                        let r = self.random.unit();
                        if r < 0.33 {
                            self.transition(Some(Phase::Inactive), path, c, &mut top);
                        }
                        if r < 0.66 {
                            self.transition(Some(Phase::Move), path, c, &mut top);
                        } else {
                            self.transition(Some(Phase::LookAround), path, c, &mut top);
                        }
                    } else {
                        self.importance = 0.;
                    }
                }
                if !c.active {
                    self.transition(Some(Phase::Inactive), path, c, &mut top);
                }
            }
            None => {}
        }
        out
    }
}

#[cfg(test)]
#[path = "random_feed_tests.rs"]
mod tests;
