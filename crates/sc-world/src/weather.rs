//! Original precipitation/fog scheduling and column classification.
use sc_core::noise::Random;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub enum Effect {
    Precipitation,
    Fog,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct View {
    pub enabled: bool,
    pub precipitation_started: bool,
    pub fog_started: bool,
    pub precipitation: f32,
    pub lightning: f32,
    pub fog_intensity: f32,
    pub fog_progress: f32,
    pub fog_seed: i32,
}
impl Default for View {
    fn default() -> Self {
        State::new(0).view(0.)
    }
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct State {
    pub enabled: bool,
    pub hard: bool,
    pub random: Random,
    pub precipitation_start: f64,
    /// None is the original manual-control positive infinity.
    pub precipitation_end: Option<f64>,
    pub precipitation_ramp: f32,
    pub precipitation: f32,
    pub lightning: f32,
    pub fog_start: f64,
    pub fog_end: Option<f64>,
    pub fog_ramp: f32,
    pub fog_intensity: f32,
    pub fog_progress: f32,
    #[serde(skip)]
    pub fog_seed: i32,
}
impl State {
    pub fn new(seed: u32) -> Self {
        Self {
            enabled: true,
            hard: false,
            random: Random::new(seed),
            precipitation_start: 0.,
            precipitation_end: Some(0.),
            precipitation_ramp: 25.,
            precipitation: 0.,
            lightning: 0.,
            fog_start: 0.,
            fog_end: Some(0.),
            fog_ramp: 25.,
            fog_intensity: 0.,
            fog_progress: 0.,
            fog_seed: 0,
        }
    }
    pub fn valid(&self) -> bool {
        self.precipitation_start.is_finite()
            && self.fog_start.is_finite()
            && self.precipitation_end.is_none_or(f64::is_finite)
            && self.fog_end.is_none_or(f64::is_finite)
            && self.precipitation_ramp.is_finite()
            && self.precipitation_ramp > 0.
            && self.fog_ramp.is_finite()
            && self.fog_ramp > 0.
            && [self.precipitation, self.fog_intensity]
                .iter()
                .all(|v| v.is_finite() && (0. ..=1.).contains(v))
            && self.lightning.is_finite()
            && (0. ..=2.).contains(&self.lightning)
            && self.fog_progress.is_finite()
            && self.fog_progress >= 0.
    }
    /// Original Save writes WeatherIntensity while Load reads PrecipitationIntensity.
    pub fn reload(&mut self) {
        self.precipitation = 0.;
        self.fog_seed = 0;
    }
    fn float(&mut self, min: f32, max: f32) -> f32 {
        min + self.random.unit() * (max - min)
    }
    pub fn precipitation_started(&self, time: f64) -> bool {
        time >= self.precipitation_start
            && time + f64::from(self.precipitation_ramp)
                < self.precipitation_end.unwrap_or(f64::INFINITY)
    }
    pub fn fog_started(&self, time: f64) -> bool {
        time >= self.fog_start
            && time + f64::from(self.fog_ramp) < self.fog_end.unwrap_or(f64::INFINITY)
    }
    pub fn manual_precipitation_start(&mut self, time: f64) {
        self.precipitation_start = time;
        self.precipitation_end = None;
        self.precipitation_ramp = 1.;
    }
    pub fn manual_precipitation_end(&mut self, time: f64) {
        self.precipitation_ramp = 1.;
        self.precipitation_end = Some(time + 1.);
    }
    pub fn manual_fog_start(&mut self, time: f64) {
        self.fog_start = time;
        self.fog_end = None;
        self.fog_ramp = 3.;
    }
    pub fn manual_fog_end(&mut self, time: f64) {
        self.fog_ramp = 3.;
        self.fog_end = Some(time + 3.);
    }
    pub fn toggle(&mut self, effect: Effect, time: f64) {
        match effect {
            Effect::Precipitation if self.precipitation_started(time) => {
                self.manual_precipitation_end(time)
            }
            Effect::Precipitation => self.manual_precipitation_start(time),
            Effect::Fog if self.fog_started(time) => self.manual_fog_end(time),
            Effect::Fog => self.manual_fog_start(time),
        }
    }
    pub fn update(&mut self, time: f64, dt: f32, season: u8) {
        self.update_precipitation(time, dt, season);
        self.update_fog(time, dt, season);
    }
    pub fn update_precipitation(&mut self, time: f64, dt: f32, season: u8) {
        if time > self.precipitation_end.unwrap_or(f64::INFINITY) {
            let (frequency, strength, probability) = match season {
                0 => (1., 1., 0.5),
                1 => (1.5, 1., 0.5),
                2 => (1., 0., 0.),
                _ => (1.5, 2., 1.),
            };
            if self.precipitation_end == Some(0.) {
                if self.hard {
                    self.precipitation_start = time + f64::from(60. * self.float(0., 2.));
                    self.lightning = self.float(0.66, 1.) * strength;
                } else {
                    self.precipitation_start = time + f64::from(60. * self.float(3., 6.));
                    self.lightning = self.float(0.33, 0.66) * strength;
                }
            } else {
                self.precipitation_start = time + f64::from(60. * self.float(5., 45.) / frequency);
                self.lightning = if self.random.unit() < probability {
                    (self.float(0.33, 1.) * strength).clamp(0., 1.)
                } else {
                    0.
                };
            }
            self.precipitation_end =
                Some(self.precipitation_start + f64::from(60. * self.float(3., 6.)));
            self.precipitation_ramp = self.float(10., 30.);
        }
        self.precipitation = if !self.enabled {
            0.
        } else {
            (self.precipitation
                + if self.precipitation_started(time) {
                    dt / self.precipitation_ramp
                } else {
                    -dt / self.precipitation_ramp
                })
            .clamp(0., 1.)
        };
    }
    pub fn update_fog(&mut self, time: f64, dt: f32, season: u8) {
        if time > self.fog_end.unwrap_or(f64::INFINITY) {
            let frequency = if matches!(season, 1 | 2) { 1.75 } else { 1. };
            self.fog_start = time
                + f64::from(
                    60. * if self.fog_end == Some(0.) && self.hard {
                        self.float(1., 10.)
                    } else {
                        self.float(10., 40.)
                    } / frequency,
                );
            self.fog_end = Some(self.fog_start + f64::from(60. * self.float(4., 7.) * frequency));
            self.fog_ramp = self.float(20., 40.);
            self.fog_progress = 0.;
        }
        self.fog_seed =
            sc_core::noise::hash(self.fog_start.rem_euclid(1_000_000.) as i32 as u32) as i32;
        if !self.enabled {
            self.fog_intensity = 0.;
        } else if self.fog_started(time) {
            self.fog_intensity = (self.fog_intensity + dt / self.fog_ramp).clamp(0., 1.);
            self.fog_progress +=
                dt / (self.fog_end.unwrap_or(f64::INFINITY) - self.fog_start) as f32;
        } else {
            self.fog_intensity = (self.fog_intensity - dt / self.fog_ramp).clamp(0., 1.);
        }
    }
    pub fn view(&self, time: f64) -> View {
        View {
            enabled: self.enabled,
            precipitation_started: self.enabled && self.precipitation_started(time),
            fog_started: self.enabled && self.fog_started(time),
            precipitation: self.precipitation,
            lightning: self.lightning,
            fog_intensity: self.fog_intensity,
            fog_progress: self.fog_progress,
            fog_seed: self.fog_seed,
        }
    }
}
#[derive(Debug, PartialEq, Serialize, Deserialize)]
pub struct Shaft {
    pub kind: u8,
    pub intensity: f32,
    pub y_limit: i32,
}
pub fn shaft(
    temperature: i32,
    humidity: i32,
    seasonal_temperature: i32,
    seasonal_humidity: i32,
    height: i32,
    intensity: f32,
) -> Shaft {
    let temperature = (temperature + seasonal_temperature).max(0);
    let humidity = (humidity + seasonal_humidity).max(0);
    let snow = temperature + crate::thermal::height_adjustment(height) <= 0;
    Shaft {
        kind: u8::from(snow),
        intensity: if snow || temperature <= 8 || humidity >= 8 {
            intensity
        } else {
            0.
        },
        y_limit: height + 1,
    }
}
pub fn column(world: &crate::terrain::Terrain, x: i32, z: i32) -> Shaft {
    use bevy::math::IVec3;
    let key = crate::terrain::key(IVec3::new(x, 0, z));
    let Some(chunk) = world.chunks.get(&key) else {
        return Shaft {
            kind: 0,
            intensity: 0.,
            y_limit: 1,
        };
    };
    let (t, h) = chunk.climate[((x & 15) + 16 * (z & 15)) as usize];
    let height = world.top_height(x, z);
    shaft(
        i32::from(t),
        i32::from(h),
        world.environment.season_temperature,
        world.environment.season_humidity,
        height,
        world.weather.precipitation,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn verify() -> Result<serde_json::Value, String> {
        #[derive(Deserialize, Serialize, PartialEq, Debug)]
        struct Snapshot {
            precipitation_start: f64,
            precipitation_end: Option<f64>,
            precipitation_ramp: f32,
            precipitation: f32,
            lightning: f32,
            fog_start: f64,
            fog_end: Option<f64>,
            fog_ramp: f32,
            fog_intensity: f32,
            fog_progress: f32,
            fog_seed: i32,
            precipitation_started: bool,
            fog_started: bool,
            random: u64,
        }
        impl Snapshot {
            fn sample(s: &State, time: f64) -> Self {
                Self {
                    precipitation_start: s.precipitation_start,
                    precipitation_end: s.precipitation_end,
                    precipitation_ramp: s.precipitation_ramp,
                    precipitation: s.precipitation,
                    lightning: s.lightning,
                    fog_start: s.fog_start,
                    fog_end: s.fog_end,
                    fog_ramp: s.fog_ramp,
                    fog_intensity: s.fog_intensity,
                    fog_progress: s.fog_progress,
                    fog_seed: s.fog_seed,
                    precipitation_started: s.precipitation_started(time),
                    fog_started: s.fog_started(time),
                    random: s.random.state(),
                }
            }
            fn apply(&self, s: &mut State) {
                s.precipitation_start = self.precipitation_start;
                s.precipitation_end = self.precipitation_end;
                s.precipitation_ramp = self.precipitation_ramp;
                s.precipitation = self.precipitation;
                s.lightning = self.lightning;
                s.fog_start = self.fog_start;
                s.fog_end = self.fog_end;
                s.fog_ramp = self.fog_ramp;
                s.fog_intensity = self.fog_intensity;
                s.fog_progress = self.fog_progress;
                s.fog_seed = self.fog_seed;
            }
        }
        #[derive(Deserialize)]
        struct Frame {
            elapsed: f64,
            enabled: Option<bool>,
            state: Snapshot,
        }
        #[derive(Deserialize)]
        struct Case {
            name: String,
            seed: u32,
            season: u8,
            hard: bool,
            dt: f32,
            enabled: bool,
            initial: Option<Snapshot>,
            frames: Vec<Frame>,
        }
        #[derive(Deserialize)]
        struct Query {
            temperature: i32,
            humidity: i32,
            season_temperature: i32,
            height: i32,
            global_intensity: f32,
            kind: u8,
            intensity: f32,
            y_limit: i32,
        }
        #[derive(Deserialize)]
        struct Reference {
            cases: Vec<Case>,
            manual: Vec<Frame>,
            manual_dt: f32,
            manual_seed: u32,
            queries: Vec<Query>,
            loads: Vec<Load>,
        }
        #[derive(Deserialize)]
        struct Load {
            saved_precipitation: f32,
            saved_fog_intensity: f32,
            saved_fog_progress: f32,
            loaded_precipitation: f32,
            loaded_fog_intensity: f32,
            loaded_fog_progress: f32,
        }
        let data: Reference = serde_json::from_reader(flate2::read::GzDecoder::new(
            sc_core::test_fixtures::include_fixture_bytes!("weather24/reference.json.gz"),
        ))
        .map_err(|e| e.to_string())?;
        let mut differences = Vec::new();
        let mut frames = 0;
        for case in &data.cases {
            let mut state = State::new(case.seed);
            state.hard = case.hard;
            state.enabled = case.enabled;
            if let Some(initial) = &case.initial {
                initial.apply(&mut state);
            }
            for (i, frame) in case.frames.iter().enumerate() {
                state.enabled = frame.enabled.unwrap_or(case.enabled);
                state.update(frame.elapsed, case.dt, case.season);
                frames += 1;
                let actual = Snapshot::sample(&state, frame.elapsed);
                if actual != frame.state && differences.len() < 20 {
                    differences.push(format!(
                        "{} {i}: {actual:?} != {:?}",
                        case.name, frame.state
                    ));
                }
            }
        }
        let mut state = State::new(data.manual_seed);
        for (i, frame) in data.manual.iter().enumerate() {
            match i {
                0 | 180 => {
                    state.manual_precipitation_start(frame.elapsed);
                    state.manual_fog_start(frame.elapsed);
                }
                90 => {
                    state.manual_precipitation_end(frame.elapsed);
                    state.manual_fog_end(frame.elapsed);
                }
                _ => {}
            }
            state.update(frame.elapsed, data.manual_dt, 0);
            let actual = Snapshot::sample(&state, frame.elapsed);
            if actual != frame.state && differences.len() < 20 {
                differences.push(format!("manual {i}: {actual:?} != {:?}", frame.state));
            }
        }
        for (i, q) in data.queries.iter().enumerate() {
            if shaft(
                q.temperature,
                q.humidity,
                q.season_temperature,
                0,
                q.height,
                q.global_intensity,
            ) != (Shaft {
                kind: q.kind,
                intensity: q.intensity,
                y_limit: q.y_limit,
            }) && differences.len() < 20
            {
                differences.push(format!("shaft {i}"));
            }
        }
        for (i, c) in data.loads.iter().enumerate() {
            let mut state = State::new(42);
            state.precipitation = c.saved_precipitation;
            state.fog_intensity = c.saved_fog_intensity;
            state.fog_progress = c.saved_fog_progress;
            state.reload();
            if state.precipitation != c.loaded_precipitation
                || state.fog_intensity != c.loaded_fog_intensity
                || state.fog_progress != c.loaded_fog_progress
            {
                differences.push(format!("load {i}"));
            }
        }
        Ok(
            serde_json::json!({"cases":data.cases.len(),"frames":frames,"manual_frames":data.manual.len(),"shaft_queries":data.queries.len(),"loads":data.loads.len(),"differences":differences}),
        )
    }

    #[test]
    fn original_weather_schedules_ramps_manual_and_columns() {
        let r = verify().unwrap();
        assert_eq!(r["differences"], serde_json::json!([]), "{r}");
        for season in 0..4 {
            for hard in [false, true] {
                let mut state = State::new(42);
                state.hard = hard;
                state.update(1., crate::protocol::DT, season);
                assert!(
                    state.valid(),
                    "Source first-storm intensity rejected for season {season}, hard {hard}"
                );
                let saved = serde_json::to_vec(&state).unwrap();
                let loaded: State = serde_json::from_slice(&saved).unwrap();
                assert!(loaded.valid());
            }
        }
    }

    #[test]
    fn precipitation_toggle_tracks_schedule_independently_of_intensity() {
        use super::Effect::Precipitation;
        let mut state = State::new(7);
        state.toggle(Precipitation, 0.);
        assert!(state.view(0.).precipitation_started);
        assert_eq!(state.precipitation, 0.);
        state.update_precipitation(0.1, 0.1, 0);
        state.toggle(Precipitation, 0.1);
        assert!(!state.view(0.1).precipitation_started);
        assert_eq!(state.precipitation, 0.1);
        assert_eq!(state.precipitation_end, Some(1.1));
        state.toggle(Precipitation, 0.1);
        assert!(state.view(0.1).precipitation_started);
        state.enabled = false;
        assert!(!state.view(0.1).precipitation_started);
    }

    #[test]
    fn manual_fog_toggle_handles_boundaries_and_view_state() {
        use super::Effect::Fog;
        let mut state = State::new(7);
        assert!(state.view(0.).enabled);
        assert!(!state.view(0.).fog_started);

        // Start, ramp partially, stop mid-fade at power-of-two crossing (62.1), and re-start.
        state.toggle(Fog, 60.1);
        assert!(state.view(60.1).fog_started);
        state.update_fog(62.1, 1.5, 0);
        assert!(state.fog_intensity > 0. && state.fog_intensity < 1.);
        state.toggle(Fog, 62.1);
        assert!(!state.view(62.1).fog_started);
        state.update_fog(63.1, 1.0, 0);
        assert!(state.fog_intensity > 0.);
        state.toggle(Fog, 63.1);
        assert!(state.view(63.1).fog_started);

        // Natural fog window can also be ended manually.
        state.fog_start = 100.;
        state.fog_end = Some(400.);
        state.fog_ramp = 25.;
        assert!(state.view(150.).fog_started);
        state.toggle(Fog, 150.);
        assert!(!state.view(150.).fog_started);

        // Disabled weather always reports enabled=false, fog_started=false in View.
        state.enabled = false;
        assert!(!state.view(150.).enabled);
        assert!(!state.view(150.).fog_started);
    }
}
