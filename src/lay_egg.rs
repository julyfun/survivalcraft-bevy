//! Original LayEggBehavior state machine. Path/physics/audio are supplied by callers.
use crate::{
    creature_path::DirectPath,
    navigation::{self, Target},
    noise::Random,
};
use bevy::math::{Vec2, Vec3};
use serde::{Deserialize, Serialize};
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Phase {
    Inactive,
    Stuck,
    Move,
    Lay,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct State {
    pub random: Random,
    #[serde(skip)]
    pub phase: Option<Phase>,
    #[serde(skip)]
    pub importance: f32,
    #[serde(skip)]
    pub dt: f32,
    #[serde(skip)]
    pub time: f32,
}
pub struct Context {
    pub position: Vec3,
    pub forward: Vec3,
    pub up: Vec3,
    pub right: Vec3,
    pub min: Vec3,
    pub max: Vec3,
    pub look: Vec2,
    pub clock: f64,
    pub dt: f32,
    pub active: bool,
    pub standing: bool,
}
pub struct Laid {
    pub value: u32,
    pub position: Vec3,
    pub velocity: Vec3,
    pub pitch: f32,
}
#[derive(Default)]
pub struct Actions {
    pub look: Option<Vec2>,
    pub egg: Option<Laid>,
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
            dt: 0.,
            time: 0.,
        }
    }
    fn transition(
        &mut self,
        phase: Phase,
        path: &mut DirectPath,
        c: &Context,
        top: &mut impl FnMut(i32, i32) -> i32,
    ) {
        if self.phase == Some(phase) {
            return;
        }
        self.phase = Some(phase);
        match phase {
            Phase::Inactive => {}
            Phase::Stuck => self.transition(Phase::Move, path, c, top),
            Phase::Move => {
                let mut p = c.position
                    + Vec3::new(
                        5. * float(&mut self.random, -1., 1.),
                        0.,
                        5. * float(&mut self.random, -1., 1.),
                    );
                p.y = (top(p.x.floor() as i32, p.z.floor() as i32) + 1) as f32;
                path.set(Target {
                    point: Some(p),
                    speed: float(&mut self.random, 0.4, 0.6),
                    range: 0.5,
                    ignore_height: true,
                    ..Default::default()
                });
            }
            Phase::Lay => self.time = 0.,
        }
    }
    pub fn update(
        &mut self,
        path: &mut DirectPath,
        c: &Context,
        frequency: f32,
        egg: Option<u32>,
        mut top: impl FnMut(i32, i32) -> i32,
    ) -> Actions {
        let mut out = Actions::default();
        if self.phase.is_none() {
            self.transition(Phase::Move, path, c, &mut top);
        }
        if egg.is_some() && self.random.unit() < frequency * c.dt {
            self.importance = float(&mut self.random, 1., 2.);
        }
        self.dt = c.dt;
        if !c.active {
            self.transition(Phase::Inactive, path, c, &mut top);
            return out;
        }
        match self.phase {
            Some(Phase::Inactive) => self.transition(Phase::Move, path, c, &mut top),
            Some(Phase::Stuck) => {}
            Some(Phase::Move) => {
                if path.target.point.is_none() {
                    self.transition(Phase::Lay, path, c, &mut top);
                } else if path.stuck {
                    if self.random.unit() < 0.5 {
                        self.transition(Phase::Stuck, path, c, &mut top);
                    } else {
                        self.importance = 0.;
                    }
                }
            }
            Some(Phase::Lay) => {
                if let Some(index) = egg {
                    self.time += self.dt;
                    if c.standing {
                        let pitch = 0.25 * ((20. * c.clock).sin() as f32) + self.time / 3.;
                        out.look = Some(Vec2::new(0., pitch) - c.look);
                        if self.time >= 3. {
                            self.importance = 0.;
                            let position = 0.5 * (c.min + c.max);
                            let velocity = 3.
                                * navigation::normalize(
                                    -c.forward
                                        + 0.1 * c.up
                                        + (0.2 * float(&mut self.random, -1., 1.)) * c.right,
                                );
                            let pitch = float(&mut self.random, -0.1, 0.1);
                            out.egg = Some(Laid {
                                value: crate::eggs::laid_value(index),
                                position,
                                velocity,
                                pitch,
                            });
                        }
                    } else if self.time >= 3. {
                        self.importance = 0.;
                    }
                } else {
                    self.importance = 0.;
                }
            }
            None => {}
        }
        out
    }
}

#[cfg(test)]
#[path = "lay_egg_tests.rs"]
mod tests;
