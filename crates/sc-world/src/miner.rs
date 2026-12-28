//! Original miner timing and phase. Authority supplies validated targets and clocks.
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    sync::{Arc, OnceLock},
};

#[derive(Clone, Deserialize)]
pub struct Profile {
    pub id: u16,
    pub method: u8,
    pub resilience: Option<f32>,
    pub power: [f32; 3],
    pub level: u32,
}
#[derive(bevy::prelude::Resource, Clone)]
pub struct Profiles(Arc<BTreeMap<u16, Profile>>);
impl Profiles {
    fn cached() -> Result<&'static Self, String> {
        static DATA: OnceLock<Result<Profiles, String>> = OnceLock::new();
        DATA.get_or_init(|| Self::from_json(include_str!("../../../data/miner24.json")))
            .as_ref()
            .map_err(Clone::clone)
    }
    pub fn load() -> Result<Self, String> {
        Self::cached().cloned()
    }

    pub fn set_power(&mut self, id: u16, slot: usize, value: f32) {
        if slot < 3
            && let Some(profile) = Arc::make_mut(&mut self.0).get_mut(&id)
        {
            profile.power[slot] = value;
        }
    }
    pub fn from_json(json: &str) -> Result<Self, String> {
        #[derive(Deserialize)]
        struct Data {
            blocks: Vec<Profile>,
        }
        let data: Data =
            serde_json::from_str(json).map_err(|e| format!("Invalid mining catalog: {e}"))?;
        let mut result = BTreeMap::new();
        for profile in data.blocks {
            if profile.id >= 1024
                || profile.method > 3
                || profile.power.iter().any(|v| !v.is_finite() || *v < 0.)
                || profile.resilience.is_some_and(|v| !v.is_finite() || v < 0.)
            {
                return Err(format!("Invalid mining profile {}", profile.id));
            }
            let id = profile.id;
            if result.insert(id, profile).is_some() {
                return Err(format!("Duplicate mining profile {id}"));
            }
        }
        if !result.contains_key(&0) {
            return Err("Mining catalog has no unarmed profile".into());
        }
        Ok(Self(Arc::new(result)))
    }
    pub fn all(&self) -> &BTreeMap<u16, Profile> {
        &self.0
    }
    pub fn sufficient(&self, tool: u16, level: f32, creative: bool, mechanics: bool) -> bool {
        creative || !mechanics || self.0.get(&tool).is_none_or(|p| level >= p.level as f32)
    }
}
#[expect(clippy::unwrap_used, reason = "test helper for embedded validated data")]
pub fn profiles() -> &'static BTreeMap<u16, Profile> {
    Profiles::cached().unwrap().all()
}
pub fn dig_time(
    resilience: f32,
    power: f32,
    strength: f32,
    creative: bool,
    adventure: bool,
) -> f32 {
    if creative {
        return if resilience < f32::INFINITY {
            0.
        } else {
            f32::INFINITY
        };
    }
    let mut power = if adventure && power < 2. { 0. } else { power };
    power *= strength;
    if power > 0. {
        (resilience / power).max(0.)
    } else {
        f32::INFINITY
    }
}
#[derive(Clone, Debug, Default, Serialize, PartialEq)]
pub struct State {
    pub phase: f32,
    pub last_phase: f32,
    pub cell: Option<[i32; 3]>,
    pub start: f64,
    pub progress: f32,
    pub last_frame: u64,
}
#[derive(Debug, PartialEq, Eq)]
pub enum Action {
    None,
    Tap,
    Break,
}
impl State {
    pub fn update(&mut self, dt: f32, frame: u64, creative: bool, creative_time: f32) {
        let speed = if creative { 0.5 / creative_time } else { 4. };
        self.last_phase = self.phase;
        if self.cell.is_some() || self.phase > 0. {
            self.phase += speed * dt;
            if self.phase > 1. {
                self.phase = if self.cell.is_some() {
                    self.phase - self.phase.floor()
                } else {
                    0.
                };
            }
        }
        if self.cell.is_some() && frame.saturating_sub(self.last_frame) > 1 {
            self.cell = None;
        }
    }
    pub fn poke(&mut self, restart: bool) {
        self.phase = if restart {
            0.0001
        } else {
            self.phase.max(0.0001)
        };
    }
    pub fn visible_progress(&self) -> f32 {
        if self.cell.is_some() {
            self.progress
        } else {
            0.
        }
    }
    pub fn visible_time(&self, time: f64) -> f32 {
        if self.cell.is_some() {
            (time - self.start) as f32
        } else {
            0.
        }
    }
    pub fn dig(
        &mut self,
        target: [i32; 3],
        time: f64,
        frame: u64,
        dig_time: f32,
        sufficient: bool,
        creative_mouse: bool,
    ) -> Action {
        self.last_frame = frame;
        if self.cell != Some(target) {
            self.start = time;
            self.cell = Some(target);
        }
        self.progress = if dig_time > 0. {
            (((time - self.start) as f32) / dig_time).clamp(0., 1.)
        } else {
            1.
        };
        if !sufficient {
            self.progress = 0.;
        }
        if creative_mouse || (self.last_phase <= 0.5 && self.phase > 0.5) {
            if self.progress >= 1. {
                self.cell = None;
                if creative_mouse {
                    self.poke(true);
                }
                Action::Break
            } else {
                Action::Tap
            }
        } else {
            Action::None
        }
    }
}
