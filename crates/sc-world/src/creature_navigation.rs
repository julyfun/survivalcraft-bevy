//! Authoritative Pilot/AutoJump/Locomotion state. No client intent can write it.
use crate::{
    creature_motion::{Motion, Rotation},
    navigation::{AutoJump, Pilot, Profile},
};
use sc_core::noise::Random;
use serde::{Deserialize, Serialize};
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct State {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fly_escape: Option<crate::creature_escape::Fly>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub swim_escape: Option<crate::creature_escape::Swim>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fly: Option<crate::creature_roaming::State>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub swim: Option<crate::creature_roaming::State>,
    pub pilot_random: Random,
    pub motion_random: Random,
    pub rotation: Rotation,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub behavior: Option<crate::creature_behavior::State>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub voice: Option<crate::creature_behavior::Voice>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fear: Option<crate::creature_fear::State>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub chase: Option<crate::creature_chase::State>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub combat: Option<crate::combat::Miner>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub herd: Option<crate::herding::State>,
    #[serde(skip)]
    pub signal: Option<crate::herding::Signal>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub eating: Option<crate::animal_eating::State>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub random_feed: Option<crate::random_feed::State>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub laying: Option<crate::lay_egg::State>,
    #[serde(skip)]
    pub steed: Option<Box<crate::riding::Steed>>,
    #[serde(skip)]
    pub attack_order: bool,
    #[serde(skip)]
    pub look_at: Option<bevy::math::Vec3>,
    #[serde(skip)]
    pub collision_jump: f32,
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
            fly_escape: None,
            swim_escape: None,
            fly: None,
            swim: None,
            pilot_random: Random::new(pilot_seed),
            motion_random: Random::new(motion_seed),
            rotation: Rotation::yaw(yaw),
            behavior: None,
            voice: None,
            fear: None,
            chase: None,
            combat: None,
            herd: None,
            signal: None,
            eating: None,
            random_feed: None,
            laying: None,
            steed: None,
            attack_order: false,
            look_at: None,
            collision_jump: 0.,
            pilot: Pilot::default(),
            auto: AutoJump::default(),
            motion: Motion::default(),
            initialized: false,
        }
    }
    pub fn steed(&mut self, seed: u32) -> &mut crate::riding::Steed {
        self.steed
            .get_or_insert_with(|| Box::new(crate::riding::Steed::new(seed ^ 0x52494445)))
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
        q.iter().all(|v| v.is_finite())
            && (len - 1.).abs() < 0.001
            && self
                .fly_escape
                .as_ref()
                .is_none_or(|s| s.random.state() != 0)
            && self
                .swim_escape
                .as_ref()
                .is_none_or(|s| s.random.state() != 0)
            && self.fly.as_ref().is_none_or(|s| s.random.state() != 0)
            && self.swim.as_ref().is_none_or(|s| s.random.state() != 0)
    }
}
