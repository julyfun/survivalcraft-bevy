//! Original herd-center query, selection and Herd state machine. No device/transport IO.
use crate::{
    creature_path::DirectPath,
    navigation::{self, Target},
};
use sc_core::noise::Random;
use bevy::math::{Vec2, Vec3};
use serde::{Deserialize, Serialize};

pub fn center<'a>(
    group: &str,
    range: f32,
    position: Vec3,
    bodies: impl Iterator<Item = (Vec3, f32, Option<&'a str>)>,
) -> Option<Vec3> {
    if group.is_empty() {
        return None;
    }
    let mut sum = Vec3::ZERO;
    let mut count = 0;
    for (at, health, herd) in bodies {
        if health > 0.
            && herd == Some(group)
            && navigation::dot(at - position, at - position) < range * range
        {
            sum += at;
            count += 1;
        }
    }
    // 3D vector division multiplies by the single-precision reciprocal.
    (count > 0).then(|| sum * (1. / count as f32))
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Behavior {
    Walk,
    Look,
    Fear,
    Chase,
    Herd,
    Eat,
    RandomFeed,
    LayEgg,
    Fly,
    Swim,
    FlyEscape,
    SwimEscape,
    Mount,
    Mod(u8),
}

pub fn selected<const N: usize>(alive: bool, levels: [f32; N]) -> Option<usize> {
    select(alive, levels.into_iter().enumerate())
}

/// Only positive importance wins. Ties keep the first candidate.
pub fn select<T>(alive: bool, candidates: impl IntoIterator<Item = (T, f32)>) -> Option<T> {
    let mut result = None;
    let mut best = 0.;
    if alive {
        for (candidate, value) in candidates {
            if value > best {
                best = value;
                result = Some(candidate);
            }
        }
    }
    result
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Phase {
    Inactive,
    Herd,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct State {
    pub random: Random,
    #[serde(skip)]
    pub phase: Option<Phase>,
    #[serde(skip)]
    pub importance: f32,
    #[serde(skip)]
    pub look: Vec2,
    #[serde(skip)]
    pub look_order: Option<Vec2>,
}
pub struct Context {
    pub active: bool,
    pub periodic: bool,
    pub dt: f32,
    pub position: Vec3,
    pub look: Vec2,
}
fn float(random: &mut Random, min: f32, max: f32) -> f32 {
    min + random.unit() * (max - min)
}
fn distance(a: Vec3, b: Vec3) -> f32 {
    let d = a - b;
    navigation::sqrt(navigation::dot(d, d))
}
impl State {
    pub fn new(seed: u32) -> Self {
        Self {
            random: Random::new(seed),
            phase: None,
            importance: 0.,
            look: Vec2::ZERO,
            look_order: None,
        }
    }
    fn enter(&mut self, path: &mut DirectPath, position: Vec3, center: Option<Vec3>) {
        self.phase = Some(Phase::Herd);
        if let Some(center) = center.filter(|&p| distance(position, p) > 6.) {
            let speed = if self.importance > 10. {
                float(&mut self.random, 0.9, 1.)
            } else {
                float(&mut self.random, 0.25, 0.35)
            };
            path.set_search(
                Target {
                    point: Some(center),
                    speed,
                    range: 7.,
                    ignore_height: true,
                    ..Default::default()
                },
                if self.importance > 200. { 100 } else { 0 },
                false,
            );
        } else {
            self.importance = 0.;
        }
    }
    /// Query the center lazily: inactive periodic events and Herd entries only.
    /// Returns ordered idle sound requests, including stuck entry.
    pub fn update(
        &mut self,
        path: &mut DirectPath,
        c: &Context,
        mut center: impl FnMut() -> Option<Vec3>,
    ) -> u8 {
        self.look_order = None;
        if self.phase.is_none() || !c.active {
            self.phase = Some(Phase::Inactive);
        }
        let mut idle = 0;
        match self.phase.unwrap_or(Phase::Inactive) {
            Phase::Inactive => {
                if c.periodic
                    && let Some(center) = center()
                {
                    let d = distance(center, c.position);
                    // The original leaves the old importance intact below 10m
                    // or when the center disappears. Do not replace with else-0.
                    for (threshold, level) in [(10., 1.), (12., 3.), (16., 50.), (20., 250.)] {
                        if d > threshold {
                            self.importance = level;
                        }
                    }
                }
                if c.active {
                    self.enter(path, c.position, center());
                }
            }
            Phase::Herd => {
                self.look_order = Some(self.look - c.look);
                if path.stuck {
                    // Stuck.Enter immediately re-enters Herd, then draws Bool.
                    self.enter(path, c.position, center());
                    if self.random.unit() < 0.5 {
                        idle += 1;
                        self.importance = 0.;
                    }
                }
                if path.target.point.is_none() {
                    self.importance = 0.;
                }
                if self.random.unit() < 0.05 * c.dt {
                    idle += 1;
                }
                if self.random.unit() < 1.5 * c.dt {
                    self.look = Vec2::new(
                        (45f32 / 180. * std::f32::consts::PI) * float(&mut self.random, -1., 1.),
                        (10f32 / 180. * std::f32::consts::PI) * float(&mut self.random, -1., 1.),
                    );
                }
            }
        }
        idle
    }
}

#[test]
fn selection_preserves_candidate_order() {
    use Behavior::*;
    let behaviors = [
        Walk, Look, Fear, Chase, Herd, Eat, RandomFeed, LayEgg, Fly, Swim, FlyEscape, SwimEscape,
        Mount,
    ];
    for winner in behaviors {
        let candidates = behaviors.map(|b| (b, if b == winner { 2. } else { 1. }));
        assert_eq!(select(true, candidates), Some(winner));
    }
    assert_eq!(select(true, [(Mount, 1.), (Walk, 1.)]), Some(Mount));
    assert_eq!(select(true, behaviors.map(|b| (b, 0.))), None);
    assert_eq!(select(false, [(Walk, 1.)]), None);
}
