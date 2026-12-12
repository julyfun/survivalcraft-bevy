//! Creature loot: sorted tables, timing, probability and single-item drops.
use sc_core::noise::Random;
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    sync::{Arc, OnceLock},
};
#[derive(Debug, Clone, Deserialize)]
pub struct Entry {
    pub value: u32,
    pub min: i32,
    pub max: i32,
    pub probability: f32,
}
#[derive(Debug, Clone, Deserialize)]
pub struct Profile {
    pub normal: Vec<Entry>,
    pub burning: Vec<Entry>,
}
#[derive(bevy::prelude::Resource, Clone)]
pub struct Profiles(Arc<BTreeMap<String, Profile>>);
impl Profiles {
    pub fn load() -> Result<Self, String> {
        static DATA: OnceLock<Result<Profiles, String>> = OnceLock::new();
        DATA.get_or_init(|| Self::from_json(include_str!("../../../data/loot24.json")))
            .clone()
    }
    pub fn from_json(json: &str) -> Result<Self, String> {
        #[derive(Deserialize)]
        struct Data {
            profiles: BTreeMap<String, Profile>,
        }
        let data: Data = serde_json::from_str(json).map_err(|e| format!("Loot profiles: {e}"))?;
        Ok(Self(Arc::new(data.profiles)))
    }
    pub fn get(&self, name: &str) -> Option<&Profile> {
        self.0.get(name)
    }
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct State {
    pub dropped: bool,
    pub random: Random,
}
impl State {
    pub fn new(seed: u32) -> Self {
        Self {
            dropped: false,
            random: Random::new(seed),
        }
    }
    pub fn update(
        &mut self,
        profile: &Profile,
        age: f64,
        death: Option<f64>,
        corpse: f32,
        burning: bool,
    ) -> Vec<u32> {
        if self.dropped || !death.is_some_and(|time| age >= time + f64::from(corpse)) {
            return Vec::new();
        }
        self.dropped = true;
        let mut items = Vec::new();
        for item in if burning {
            &profile.burning
        } else {
            &profile.normal
        } {
            if self.random.unit() < item.probability {
                for _ in 0..self.random.range(item.min, item.max) {
                    items.push(item.value);
                }
            }
        }
        items
    }
}
pub fn verify() -> Result<serde_json::Value, String> {
    use std::io::Read;
    #[derive(Deserialize)]
    struct Source {
        format: String,
        traces: Vec<Trace>,
    }
    #[derive(Deserialize)]
    struct Trace {
        template: String,
        seed: u32,
        burning: bool,
        corpse: f32,
        frames: Vec<Frame>,
        reloaded_dropped: bool,
        extra_after_reload: usize,
    }
    #[derive(Deserialize)]
    struct Frame {
        time: f64,
        death: Option<f64>,
        dropped: bool,
        random: u64,
        items: Vec<Item>,
    }
    #[derive(Deserialize)]
    struct Item {
        value: u32,
        count: u32,
        position: [f32; 3],
        velocity: [f32; 3],
    }
    let profiles = Profiles::load()?;
    let mut raw = Vec::new();
    flate2::read::GzDecoder::new(&sc_core::test_fixtures::include_fixture_bytes!("death24/loot.json.gz")[..])
        .read_to_end(&mut raw)
        .map_err(|e| e.to_string())?;
    let source: Source = serde_json::from_slice(&raw).map_err(|e| e.to_string())?;
    if source.format != "LOOT24/1" {
        return Err("Original Loot identity".into());
    }
    let (mut frames, mut item_count) = (0, 0);
    let mut differences = Vec::new();
    let bodies = crate::body_profile::load(crate::body_profile::reference_xml()?)?;
    let mut maximum_spawn_error = 0_f32;
    for t in &source.traces {
        let mut state = State::new(t.seed);
        let mut items = Vec::new();
        let body = crate::locomotion::Body {
            position: [0.5, 65., 0.5],
            profile: bodies[&t.template],
            ..Default::default()
        };
        let (min, max) = body.bounds();
        let center = ((min + max) / 2.).to_array();
        let mut pickables = crate::pickables::Pickables::new(42);
        let profile = profiles
            .get(&t.template)
            .ok_or("Loot trace template is missing")?;
        for (i, f) in t.frames.iter().enumerate() {
            let new = state.update(profile, f.time, f.death, t.corpse, t.burning);
            item_count += new.len();
            for &value in &new {
                pickables.add(value, 1, center, None, None, f.time);
            }
            items.extend(new);
            for (actual, expected) in pickables.items.iter().zip(&f.items) {
                let error = actual
                    .position
                    .iter()
                    .chain(&actual.velocity)
                    .zip(expected.position.iter().chain(&expected.velocity))
                    .map(|(a, b)| (a - b).abs())
                    .fold(0., f32::max);
                maximum_spawn_error = maximum_spawn_error.max(error);
                if error > 0.000002 && differences.len() < 20 {
                    differences.push(format!("{} pickable spawn {error}", t.template));
                }
            }
            if (state.dropped != f.dropped
                || state.random.state() != f.random
                || items != f.items.iter().map(|d| d.value).collect::<Vec<_>>()
                || f.items.iter().any(|d| {
                    d.count != 1 || d.position.iter().chain(&d.velocity).any(|v| !v.is_finite())
                }))
                && differences.len() < 20
            {
                differences.push(format!(
                    "{} burning {} seed {} frame {}",
                    t.template, t.burning, t.seed, i
                ));
            }
            frames += 1;
        }
        let mut restored: State =
            serde_json::from_value(serde_json::to_value(&state).map_err(|e| e.to_string())?)
                .map_err(|e| e.to_string())?;
        if !restored
            .update(profile, 10000., Some(100.), t.corpse, !t.burning)
            .is_empty()
            || !t.reloaded_dropped
            || t.extra_after_reload != 0
        {
            differences.push(format!("{} dropped save/load", t.template));
        }
    }
    Ok(
        serde_json::json!({"resolved_original_profiles":profiles.0.len(),"cases":source.traces.len(),"frames":frames,"single_item_drops":item_count,"maximum_spawn_error":maximum_spawn_error,"differences":differences}),
    )
}
#[cfg(test)]
mod tests {
    #[test]
    fn reference_loot_inheritance_timing_random_and_save() {
        let r = super::verify().unwrap();
        std::fs::write(
            sc_core::test_fixtures::workspace_path("validation/death-loot-source-report.json"),
            serde_json::to_string_pretty(&r).unwrap(),
        )
        .unwrap();
        assert_eq!(r["differences"], serde_json::json!([]), "{r}");
    }
}
