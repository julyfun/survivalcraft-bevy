//! Authoritative Pilot/AutoJump/Locomotion state. No client intent can write it.
use crate::{
    creature_motion::{Motion, Rotation},
    navigation::{AutoJump, Pilot, Profile},
    noise::Random,
};
use serde::{Deserialize, Serialize};
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct State {
    pub pilot_random: Random,
    pub motion_random: Random,
    pub rotation: Rotation,
    #[serde(skip)]
    pub pilot: Pilot,
    #[serde(skip)]
    pub auto: AutoJump,
    #[serde(skip)]
    pub motion: Motion,
    #[serde(skip)]
    initialized: bool,
}
impl State {
    pub fn new(pilot_seed: u32, motion_seed: u32, yaw: f32) -> Self {
        Self {
            pilot_random: Random::new(pilot_seed),
            motion_random: Random::new(motion_seed),
            rotation: Rotation::yaw(yaw),
            pilot: Pilot::default(),
            auto: AutoJump::default(),
            motion: Motion::default(),
            initialized: false,
        }
    }
    pub fn initialize(&mut self, p: &Profile) {
        if !self.initialized {
            self.motion = Motion {
                rotation: self.rotation,
                speeds: p.loaded_speeds(&mut self.motion_random),
                ..Default::default()
            };
            self.initialized = true;
        }
    }
    pub fn valid(&self) -> bool {
        let q = self.rotation.0;
        let len = q.iter().map(|v| v * v).sum::<f32>();
        q.iter().all(|v| v.is_finite()) && (len - 1.).abs() < 0.001
    }
}
