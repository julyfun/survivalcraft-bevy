//! Creature pathfinding state machine, with caller-owned search queue.
use crate::{
    navigation::{Pilot, Target},
    pathfinding::{Result, Search},
};
use sc_core::noise::Random;
use bevy::math::Vec3;
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum PathState {
    #[default]
    Stopped,
    MovingDirect,
    SearchingForPath,
    MovingWithPath,
    MovingRandomly,
    Stuck,
}
impl PathState {
    pub fn name(self) -> &'static str {
        match self {
            Self::Stopped => "Stopped",
            Self::MovingDirect => "MovingDirect",
            Self::SearchingForPath => "SearchingForPath",
            Self::MovingWithPath => "MovingWithPath",
            Self::MovingRandomly => "MovingRandomly",
            Self::Stuck => "Stuck",
        }
    }
}
#[derive(Clone, Debug, Default)]
pub struct DirectPath {
    pub state: PathState,
    pub target: Target,
    pub stuck: bool,
    pub next: f64,
    pub changed: bool,
    pub congestion: f32,
    pub max_positions: usize,
    pub random_movements: bool,
    pub result: Result,
    pub last_destination: Option<Vec3>,
    pub last_search: Option<f64>,
    pub random_count: u32,
}
pub struct Context {
    pub time: f64,
    pub position: Vec3,
    pub walk: f32,
    pub size: Vec3,
    pub auto_interact: f32,
    pub climb: bool,
}
fn float(r: &mut Random, min: f32, max: f32) -> f32 {
    min + r.unit() * (max - min)
}
impl DirectPath {
    pub fn set(&mut self, target: Target) {
        self.set_search(target, 0, false);
    }
    pub fn set_search(&mut self, target: Target, max_positions: usize, random_movements: bool) {
        self.target = target;
        self.max_positions = max_positions;
        self.random_movements = random_movements;
        self.changed = true;
        self.next = 0.;
    }
    pub fn stop(&mut self, pilot: &mut Pilot, position: Vec3) {
        self.set(Target::default());
        pilot.stop(position);
        self.stuck = false;
    }
    fn transition(
        &mut self,
        state: PathState,
        pilot: &mut Pilot,
        position: Vec3,
        random: &mut Random,
    ) {
        if self.state == state {
            return;
        }
        self.state = state;
        match state {
            PathState::Stopped => {
                self.stop(pilot, position);
                self.random_count = 0;
            }
            PathState::MovingDirect => {
                self.stuck = false;
                self.changed = true;
            }
            PathState::SearchingForPath => {
                self.result.completed = false;
                self.result.progress = false;
            }
            PathState::MovingWithPath => {
                pilot.stop(position);
                self.random_count = 0;
            }
            PathState::MovingRandomly => {
                let x = 5. * float(random, -1., 1.);
                let z = 5. * float(random, -1., 1.);
                pilot.set(
                    Target {
                        point: Some(position + Vec3::new(x, 0., z)),
                        speed: 1.,
                        range: 1.,
                        ignore_height: true,
                        dont: self.target.dont,
                        ..Default::default()
                    },
                    position,
                );
                self.random_count += 1;
            }
            PathState::Stuck => self.stuck = true,
        }
    }
    /// Existing callers with no search budget retain their original direct path.
    pub fn update(&mut self, random: &mut Random, pilot: &mut Pilot, time: f64, position: Vec3) {
        self.update_with_search(
            random,
            pilot,
            &Context {
                time,
                position,
                walk: 0.,
                size: Vec3::ZERO,
                auto_interact: 0.,
                climb: false,
            },
            |_, _| {},
        );
    }
    pub fn update_with_search(
        &mut self,
        random: &mut Random,
        pilot: &mut Pilot,
        c: &Context,
        mut queue: impl FnMut(Search, &mut Result),
    ) {
        if c.time < self.next {
            return;
        }
        let dt = float(random, 0.08, 0.12);
        self.next = c.time + f64::from(dt);
        self.congestion = (self.congestion - 20. * dt).max(0.);
        match self.state {
            PathState::Stopped => {
                if let Some(dest) = self.target.point {
                    let next = if c.climb
                        && self.max_positions > 0
                        && c.walk > 0.
                        && (dest.y - c.position.y).abs() > 1.5
                    {
                        PathState::SearchingForPath
                    } else {
                        PathState::MovingDirect
                    };
                    self.transition(next, pilot, c.position, random);
                }
            }
            PathState::MovingDirect => {
                if self.target.point.is_none() {
                    self.transition(PathState::Stopped, pilot, c.position, random);
                } else if self.changed {
                    let mut target = self.target.clone();
                    target.risk = target.speed >= 1.;
                    pilot.set(target, c.position);
                    self.changed = false;
                } else if pilot.target.point.is_none() {
                    self.transition(PathState::Stopped, pilot, c.position, random);
                } else if pilot.stuck {
                    let next = if self.max_positions > 0 && c.walk > 0. {
                        PathState::SearchingForPath
                    } else if self.random_movements {
                        PathState::MovingRandomly
                    } else {
                        PathState::Stuck
                    };
                    self.transition(next, pilot, c.position, random);
                }
            }
            PathState::SearchingForPath => {
                match self.target.point {
                    None => self.transition(PathState::Stopped, pilot, c.position, random),
                    Some(destination)
                        if !self.result.progress
                            && self.last_search.is_none_or(|t| c.time - t > 6.)
                            && self.congestion < 500. =>
                    {
                        self.last_destination = Some(destination);
                        self.last_search = Some(c.time);
                        let ignore = c.auto_interact > 0. && random.unit() < 0.5;
                        queue(
                            Search {
                                start: c.position + Vec3::Y * 0.01,
                                end: destination + Vec3::Y * 0.01,
                                size: c.size,
                                range: 1.,
                                budget: self.max_positions,
                                ignore,
                                climb: c.climb,
                            },
                            &mut self.result,
                        );
                    }
                    Some(_) if self.random_movements => {
                        self.transition(PathState::MovingRandomly, pilot, c.position, random);
                    }
                    Some(_) => {}
                }
                if self.result.completed {
                    self.congestion = (self.congestion + self.result.checked as f32).min(1000.);
                    let next = if !self.result.path.is_empty() {
                        PathState::MovingWithPath
                    } else if self.random_movements {
                        PathState::MovingRandomly
                    } else {
                        PathState::Stuck
                    };
                    self.transition(next, pilot, c.position, random);
                }
            }
            PathState::MovingWithPath => {
                if let Some(destination) = self.target.point {
                    if pilot.target.point.is_none() {
                        if let Some(point) = self.result.path.pop() {
                            pilot.set(
                                Target {
                                    point: Some(point),
                                    speed: self.target.speed.min(0.75),
                                    range: 0.75,
                                    risk: self.target.speed >= 1.,
                                    dont: self.target.dont,
                                    ..Default::default()
                                },
                                c.position,
                            );
                        } else {
                            self.transition(PathState::MovingDirect, pilot, c.position, random);
                        }
                    } else if pilot.stuck {
                        self.transition(
                            if self.random_movements {
                                PathState::MovingRandomly
                            } else {
                                PathState::Stuck
                            },
                            pilot,
                            c.position,
                            random,
                        );
                    } else {
                        let length = |p: Vec3| crate::navigation::dot(p, p);
                        if self.last_destination.is_none_or(|last| {
                            length(last - destination) > length(c.position - destination)
                        }) {
                            self.transition(PathState::MovingDirect, pilot, c.position, random);
                        }
                    }
                } else {
                    self.transition(PathState::Stopped, pilot, c.position, random);
                }
            }
            PathState::MovingRandomly => {
                if self.target.point.is_none() {
                    self.transition(PathState::Stopped, pilot, c.position, random);
                } else if self.random_count > 3 {
                    self.transition(PathState::Stuck, pilot, c.position, random);
                } else if pilot.stuck || pilot.target.point.is_none() {
                    self.transition(PathState::MovingDirect, pilot, c.position, random);
                }
            }
            PathState::Stuck => {
                if self.target.point.is_none() {
                    self.transition(PathState::Stopped, pilot, c.position, random);
                } else if self.changed {
                    self.changed = false;
                    self.transition(PathState::MovingDirect, pilot, c.position, random);
                }
            }
        }
    }
}
