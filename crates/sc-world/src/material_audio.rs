//! Original material impact selection, source attenuation and timestamped queue records.
use sc_core::builtin::Json;
use sc_core::noise::Random;
use bevy::math::Vec3;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
#[derive(Deserialize)]
struct Profile {
    id: u16,
    names: Vec<String>,
}
#[derive(Deserialize)]
struct Data {
    blocks: Vec<Profile>,
    impacts: BTreeMap<String, String>,
    footsteps: BTreeMap<String, String>,
    directories: BTreeMap<String, Vec<String>>,
}
static DATA: Json<Data> = Json::new(
    "material sound metadata",
    include_bytes!("../../../data/material-audio24.json"),
)
.checked(|data: &Data| {
    if data.blocks.iter().any(|profile| profile.names.is_empty()) {
        return Err("Missing block material names");
    }
    Ok(())
});

pub fn validate_metadata() -> Result<(), &'static str> {
    DATA.validate()
}

fn data() -> &'static Data {
    static EMPTY: Data = Data {
        blocks: Vec::new(),
        impacts: BTreeMap::new(),
        footsteps: BTreeMap::new(),
        directories: BTreeMap::new(),
    };
    DATA.get().unwrap_or(&EMPTY)
}
pub fn material(value: u32) -> &'static str {
    let Some(p) = data()
        .blocks
        .iter()
        .find(|p| u32::from(p.id) == value & 1023)
    else {
        return "";
    };
    &p.names[((value >> 14) as usize) % p.names.len()]
}
pub fn distance(a: Vec3, b: Vec3) -> f32 {
    let d = a - b;
    f64::from(d.x * d.x + d.y * d.y + d.z * d.z).sqrt() as f32
}
pub fn attenuation(distance: f32, minimum: f32, rolloff: f32) -> f32 {
    if distance > minimum {
        minimum / (minimum + (rolloff * (distance - minimum)).max(0.))
    } else {
        1.
    }
}
pub fn delay(distance: f32) -> f32 {
    (distance / 120.).min(3.)
}
pub fn engine_volume(volume: f32) -> f32 {
    volume.clamp(0., 1.)
}
pub fn engine_pitch(speed: f32) -> f32 {
    speed.clamp(0.5, 2.)
}
pub fn pitch_multiplier(pitch: f32) -> f32 {
    2f64.powf(f64::from(pitch)) as f32
}
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
pub struct Sound {
    pub id: u64,
    pub name: String,
    pub volume: f32,
    pub pitch: f32,
    pub pan: f32,
    pub at: f64,
    pub position: [f32; 3],
    pub minimum: f32,
}
impl Sound {
    pub fn for_listeners(&self, listeners: impl Iterator<Item = Vec3>) -> Self {
        self.for_listeners_with_delay(listeners, true)
    }
    pub fn for_listeners_with_delay(
        &self,
        listeners: impl Iterator<Item = Vec3>,
        auto_delay: bool,
    ) -> Self {
        let p = Vec3::from_array(self.position);
        let squared = listeners
            .map(|q| {
                let d = q - p;
                d.x * d.x + d.y * d.y + d.z * d.z
            })
            .fold(f32::MAX, f32::min);
        let d = f64::from(squared).sqrt() as f32;
        let mut sound = self.clone();
        sound.volume *= attenuation(d, self.minimum, 2.);
        if auto_delay {
            sound.at += f64::from(delay(d));
        }
        sound
    }
}
#[derive(Clone, Deserialize, Serialize)]
pub struct State {
    pub pitch: Random,
    pub clips: Random,
    pub next: u64,
}
pub struct Footstep<'a> {
    pub material: &'a str,
    pub custom: Option<&'a str>,
    pub wetness: Option<f32>,
    pub position: Vec3,
    pub loudness: f32,
    pub clock: f64,
}
impl State {
    pub fn new(pitch: u32, clips: u32) -> Self {
        Self {
            pitch: Random::new(pitch),
            clips: Random::new(clips),
            next: 1,
        }
    }
    pub fn impact(
        &mut self,
        value: u32,
        position: Vec3,
        loudness: f32,
        clock: f64,
    ) -> Option<Sound> {
        let name = material(value);
        let directory = data().impacts.get(name).filter(|s| !s.is_empty())?;
        let pitch = -0.2 + 0.4 * self.pitch.unit();
        self.select(
            directory,
            0.5 * loudness,
            pitch,
            position,
            5. * loudness,
            clock,
        )
    }
    pub fn footstep(&mut self, input: Footstep<'_>) -> (bool, Vec<Sound>) {
        self.footstep_with_extra(input, &BTreeMap::new())
    }
    pub fn footstep_with_extra(
        &mut self,
        input: Footstep<'_>,
        extra: &BTreeMap<String, Vec<String>>,
    ) -> (bool, Vec<Sound>) {
        let Footstep {
            material,
            custom,
            wetness,
            position,
            loudness,
            clock,
        } = input;
        if material.is_empty() {
            return (false, Vec::new());
        }
        let directory = custom
            .filter(|s| !s.is_empty())
            .or_else(|| data().footsteps.get(material).map(String::as_str))
            .filter(|s| !s.is_empty());
        let Some(directory) = directory else {
            return (false, Vec::new());
        };
        let pitch = -0.2 + 0.4 * self.pitch.unit();
        let mut sounds = Vec::new();
        if let Some(sound) = self.select_with_extra(
            directory,
            extra,
            0.75 * loudness,
            pitch,
            position,
            2. * loudness,
            clock,
        ) {
            sounds.push(sound);
        }
        if let Some(wetness) = wetness.filter(|&w| w > 0.)
            && let Some(directory) = data().footsteps.get("Squishy").filter(|s| !s.is_empty())
            && let Some(sound) = self.select_with_extra(
                directory,
                extra,
                0.7 * loudness * (f64::from(wetness).powf(4.) as f32),
                pitch,
                position,
                2. * loudness,
                clock,
            )
        {
            sounds.push(sound);
        }
        (true, sounds)
    }
    pub fn canter(
        &mut self,
        canter: &[String],
        pitch: f32,
        position: Vec3,
        clock: f64,
    ) -> Option<Sound> {
        self.select_paths(canter, 0.75, pitch, position, 3., clock)
    }
    pub fn select(
        &mut self,
        directory: &str,
        volume: f32,
        pitch: f32,
        position: Vec3,
        minimum: f32,
        clock: f64,
    ) -> Option<Sound> {
        self.select_with_extra(directory, &BTreeMap::new(), volume, pitch, position, minimum, clock)
    }
    #[allow(clippy::too_many_arguments)]
    pub fn select_with_extra(
        &mut self,
        directory: &str,
        extra: &BTreeMap<String, Vec<String>>,
        volume: f32,
        pitch: f32,
        position: Vec3,
        minimum: f32,
        clock: f64,
    ) -> Option<Sound> {
        self.select_paths(
            data()
                .directories
                .get(directory)
                .or_else(|| extra.get(directory))?,
            volume,
            pitch,
            position,
            minimum,
            clock,
        )
    }
    pub fn select_paths(
        &mut self,
        paths: &[String],
        volume: f32,
        pitch: f32,
        position: Vec3,
        minimum: f32,
        clock: f64,
    ) -> Option<Sound> {
        if paths.is_empty() {
            return None;
        }
        let name = paths[self.clips.range(0, paths.len() as i32 - 1) as usize].clone();
        Some(self.fixed(name, volume, pitch, position, minimum, clock))
    }
    pub fn fixed(
        &mut self,
        name: String,
        volume: f32,
        pitch: f32,
        position: Vec3,
        minimum: f32,
        clock: f64,
    ) -> Sound {
        let id = self.next;
        self.next += 1;
        Sound {
            id,
            name,
            volume,
            pitch,
            pan: 0.,
            at: clock,
            position: position.to_array(),
            minimum,
        }
    }
}
pub fn verify() -> Result<serde_json::Value, String> {
    #[derive(Deserialize, PartialEq)]
    struct Queued {
        name: String,
        volume: f32,
        pitch: f32,
        pan: f32,
        at: f64,
    }
    #[derive(Deserialize)]
    struct Case {
        value: u32,
        seed: i32,
        loudness: f32,
        position: [f32; 3],
        listener: Option<[f32; 3]>,
        pitch_before: u64,
        clip_before: u64,
        pitch_after: u64,
        clip_after: u64,
        sounds: Vec<Queued>,
    }
    #[derive(Deserialize)]
    struct Reference {
        cases: Vec<Case>,
    }
    let source: Reference = serde_json::from_reader(flate2::read::GzDecoder::new(
        sc_core::test_fixtures::include_fixture_bytes!("materialaudio24/reference.json.gz"),
    ))
    .map_err(|e| e.to_string())?;
    let mut state = State::new(0, 17);
    let mut seed = None;
    let mut differences = Vec::new();
    let mut count = 0;
    let mut queued = 0;
    for c in &source.cases {
        if seed != Some(c.seed) {
            state = State::new(c.seed as u32, (c.seed + 17) as u32);
            seed = Some(c.seed);
        }
        let before = state.pitch.state() == c.pitch_before && state.clips.state() == c.clip_before;
        let sound = state
            .impact(c.value, Vec3::from_array(c.position), c.loudness, 123.25)
            .map(|s| s.for_listeners(c.listener.into_iter().map(Vec3::from_array)));
        let actual: Vec<_> = sound
            .into_iter()
            .map(|s| Queued {
                name: s.name,
                volume: s.volume,
                pitch: s.pitch,
                pan: s.pan,
                at: s.at,
            })
            .collect();
        queued += actual.len();
        if !before
            || state.pitch.state() != c.pitch_after
            || state.clips.state() != c.clip_after
            || actual != c.sounds
        {
            count += 1;
            if differences.len() < 20 {
                differences.push(format!(
                    "seed {} value {} loudness {} listener {:?}",
                    c.seed, c.value, c.loudness, c.listener
                ));
            }
        }
    }
    Ok(
        serde_json::json!({"cases":source.cases.len(),"queued":queued,"registered_profiles":data().blocks.len(),"difference_count":count,"differences":differences}),
    )
}
pub fn verify_pitch() -> Result<serde_json::Value, String> {
    #[derive(Deserialize)]
    struct Sample {
        pitch: f32,
        speed: f32,
    }
    #[derive(Deserialize)]
    struct Reference {
        samples: Vec<Sample>,
    }
    let reference: Reference = serde_json::from_slice(sc_core::test_fixtures::include_json!(
        "materialaudio24/pitch.json"
    ))
    .map_err(|e| e.to_string())?;
    let differences: Vec<_> = reference
        .samples
        .iter()
        .enumerate()
        .filter(|(_, s)| pitch_multiplier(s.pitch) != s.speed)
        .map(|(i, _)| i)
        .collect();
    Ok(serde_json::json!({"samples":reference.samples.len(),"differences":differences}))
}
#[cfg(test)]
mod tests {
    #[test]
    fn reference_pitch_conversion() {
        let r = super::verify_pitch().unwrap();
        assert!(r["differences"].as_array().unwrap().is_empty(), "{r}");
    }
    #[test]
    fn reference_material_impacts_directories_and_random_streams() {
        let r = super::verify().unwrap();
        assert_eq!(r["difference_count"], 0, "{r}");
    }
}
