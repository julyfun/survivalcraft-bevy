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
pub fn verify() -> Result<serde_json::Value, String> {
    let metadata = Profiles::load()?;
    #[derive(Deserialize)]
    struct Frame {
        tick: u64,
        time: f64,
        dt: f32,
        dig: bool,
        poke: bool,
        restart: bool,
        target: [i32; 3],
        phase: f32,
        last_phase: f32,
        progress: f32,
        raw_progress: f32,
        dig_time: f32,
        start: f64,
        last_frame: u64,
        cell: Option<[i32; 3]>,
        result: bool,
        created_counts: Vec<usize>,
    }
    #[derive(Deserialize)]
    struct Case {
        name: String,
        mode: String,
        touch: bool,
        initial_value: u16,
        initial_tool: u16,
        creative_time: f32,
        strength: f32,
        frames: Vec<Frame>,
    }
    #[derive(Deserialize)]
    struct Reference {
        cases: Vec<Case>,
    }
    let source: Reference = serde_json::from_reader(flate2::read::GzDecoder::new(
        sc_core::test_fixtures::include_fixture_bytes!("miner24/reference.json.gz"),
    ))
    .map_err(|e| e.to_string())?;
    let mut differences = Vec::new();
    let mut frames = 0;
    let mut taps = 0;
    let mut completed = 0;
    for case in &source.cases {
        let mut s = State::default();
        let creative = case.mode == "Creative";
        let block = &metadata.all()[&case.initial_value];
        let tool = &metadata.all()[&case.initial_tool];
        let power = block
            .method
            .checked_sub(1)
            .and_then(|n| tool.power.get(n as usize))
            .copied()
            .unwrap_or(0.);
        let time = dig_time(
            block.resilience.unwrap_or(f32::INFINITY),
            power,
            case.strength,
            creative,
            case.mode == "Adventure",
        );
        for f in &case.frames {
            s.update(f.dt, f.tick, creative, case.creative_time);
            if f.poke {
                s.poke(f.restart)
            }
            let action = if f.dig {
                s.dig(
                    f.target,
                    f.time,
                    f.tick,
                    time,
                    true,
                    creative && !case.touch,
                )
            } else {
                Action::None
            };
            taps += usize::from(action == Action::Tap);
            completed += usize::from(action == Action::Break);
            if s.phase != f.phase
                || s.last_phase != f.last_phase
                || s.visible_progress() != f.progress
                || s.progress != f.raw_progress
                || s.visible_time(f.time) != f.dig_time
                || s.start != f.start
                || s.last_frame != f.last_frame
                || s.cell != f.cell
                || (action == Action::Break) != f.result
                || if action == Action::Tap {
                    f.created_counts != [17]
                } else {
                    !f.created_counts.is_empty()
                }
            {
                differences.push(format!("{} frame {}: {:?}", case.name, f.tick, s));
            }
            frames += 1;
        }
    }
    Ok(
        serde_json::json!({"cases":source.cases.len(),"frames":frames,"taps":taps,"completed":completed,"registered_profiles":metadata.all().len(),"differences":differences}),
    )
}
pub fn verify_dig_time() -> Result<serde_json::Value, String> {
    let metadata = Profiles::load()?;
    #[derive(Deserialize)]
    struct Grid {
        mode: String,
        strength: f32,
        times: Vec<Option<f32>>,
    }
    #[derive(Deserialize)]
    struct Level {
        mode: String,
        mechanics: bool,
        level: f32,
        sufficient: Vec<bool>,
    }
    #[derive(Deserialize)]
    struct Reference {
        ids: Vec<u16>,
        grids: Vec<Grid>,
        levels: Vec<Level>,
    }
    let source: Reference = serde_json::from_reader(flate2::read::GzDecoder::new(
        sc_core::test_fixtures::include_fixture_bytes!("miner24/digtime.json.gz"),
    ))
    .map_err(|e| e.to_string())?;
    let mut differences = Vec::new();
    let mut times = 0;
    let mut levels = 0;
    for grid in &source.grids {
        assert_eq!(grid.times.len(), source.ids.len() * source.ids.len());
        for (a, &target) in source.ids.iter().enumerate() {
            for (b, &tool) in source.ids.iter().enumerate() {
                let p = &metadata.all()[&target];
                let t = &metadata.all()[&tool];
                let power = p
                    .method
                    .checked_sub(1)
                    .and_then(|n| t.power.get(n as usize))
                    .copied()
                    .unwrap_or(0.);
                let actual = dig_time(
                    p.resilience.unwrap_or(f32::INFINITY),
                    power,
                    grid.strength,
                    grid.mode == "Creative",
                    grid.mode == "Adventure",
                );
                let expected = grid.times[a * source.ids.len() + b].unwrap_or(f32::INFINITY);
                if actual != expected {
                    differences.push(format!(
                        "{} strength {} target {target} tool {tool}: {actual} != {expected}",
                        grid.mode, grid.strength
                    ));
                }
                times += 1;
            }
        }
    }
    for sample in &source.levels {
        for (&tool, &expected) in source.ids.iter().zip(&sample.sufficient) {
            if metadata.sufficient(
                tool,
                sample.level,
                sample.mode == "Creative",
                sample.mechanics,
            ) != expected
            {
                differences.push(format!("level {} tool {tool}", sample.level));
            }
            levels += 1;
        }
    }
    Ok(serde_json::json!({"dig_times":times,"level_checks":levels,"differences":differences}))
}
#[cfg(test)]
mod tests {
    #[test]
    fn reference_update_dig_poke_and_fragment_cadence() {
        let r = super::verify().unwrap();
        assert!(r["differences"].as_array().unwrap().is_empty(), "{r}");
    }
    #[test]
    fn reference_all_registered_dig_times_and_tool_levels() {
        let r = super::verify_dig_time().unwrap();
        assert!(r["differences"].as_array().unwrap().is_empty(), "{r}");
    }
}
