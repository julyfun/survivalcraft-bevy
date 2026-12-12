use sc_core::noise::Random;
use sc_world::{
    thermal,
    vitals::{self, Effect, State},
};
use sc_validation::thermal_parity::Grid;
use bevy::math::{IVec2, IVec3};
use serde::{Deserialize, Serialize};
#[derive(Deserialize)]
struct Scene {
    boxes: Vec<[i32; 7]>,
    temperature: u8,
    humidity: u8,
    season: f32,
    rain: f32,
    #[serde(default = "day")]
    sky: f32,
}
fn day() -> f32 {
    1.
}
impl Scene {
    fn grid(&self) -> Grid {
        let mut world = Grid {
            terrain: sc_world::terrain::Terrain::new(42, true),
            top: None,
            ready: true,
            season: self.season,
            rain: self.rain,
            sky: self.sky,
        };
        for x in -1..=1 {
            for z in -1..=1 {
                let mut c = sc_world::terrain::Chunk::empty();
                c.climate.fill((self.temperature, self.humidity));
                world.terrain.chunks.insert(IVec2::new(x, z), c);
            }
        }
        for &[x, y, z, xx, yy, zz, value] in &self.boxes {
            for x in x..=xx {
                for y in y..=yy {
                    for z in z..=zz {
                        world
                            .terrain
                            .chunks
                            .get_mut(&sc_world::terrain::key(IVec3::new(x, y, z)))
                            .unwrap()
                            .set_value(x & 15, y, z & 15, value as u32);
                    }
                }
            }
        }
        world
    }
}
#[derive(Deserialize, Debug, PartialEq)]
struct Message {
    text: String,
    blinking: bool,
}
#[derive(Deserialize, Debug, PartialEq)]
struct Snapshot {
    temperature: f32,
    wetness: f32,
    last_temperature: f32,
    last_wetness: f32,
    target: f32,
    flux: f32,
    environment: f32,
    blackout_duration: f32,
    blackout: f32,
    ice: f32,
    health: f32,
    cause: Option<String>,
    bar: i32,
    flash: f32,
    messages: Vec<Message>,
    pending: Vec<f64>,
    moan_time: f64,
    moan_random: u64,
}
struct Events {
    health: f32,
    cause: Option<String>,
    flash: f32,
    messages: Vec<Message>,
    moan_time: f64,
    random: Random,
}
impl Default for Events {
    fn default() -> Self {
        Self {
            health: 1.,
            cause: None,
            flash: 0.,
            messages: Vec::new(),
            moan_time: -1000.,
            random: Random::new(42),
        }
    }
}
impl Events {
    fn apply(&mut self, time: f64, effects: Vec<Effect>) {
        for e in effects {
            match e {
                Effect::Message { text, blinking, .. } => {
                    self.messages.push(Message { text, blinking });
                    let n = self.messages.len();
                    self.messages = self
                        .messages
                        .drain(..)
                        .enumerate()
                        .filter_map(|(i, m)| {
                            ((n - i - 1) < 3 && ((n - i - 1) == 0 || m.blinking)).then_some(m)
                        })
                        .collect();
                }
                Effect::Flash => self.flash = self.flash.max(10.),
                Effect::Injury { amount, cause } => {
                    if self.health > 0. {
                        self.health = (self.health - amount).clamp(0., 1.);
                        if self.health <= 0. {
                            self.cause = Some(cause.into());
                        }
                    }
                }
                Effect::Moan => {
                    if time > self.moan_time + 1. {
                        self.moan_time = time;
                        self.random.unit();
                    }
                }
            }
        }
    }
    fn snapshot(&self, s: &State) -> Snapshot {
        Snapshot {
            temperature: s.temperature,
            wetness: s.wetness,
            last_temperature: s.last_temperature,
            last_wetness: s.last_wetness,
            target: s.target,
            flux: s.flux,
            environment: s.environment,
            blackout_duration: s.blackout_duration,
            blackout: s.blackout,
            ice: s.ice,
            health: self.health,
            cause: self.cause.clone(),
            bar: s.bar,
            flash: self.flash,
            messages: self
                .messages
                .iter()
                .map(|m| Message {
                    text: m.text.clone(),
                    blinking: m.blinking,
                })
                .collect(),
            pending: s.pending.iter().map(|p| p.at).collect(),
            moan_time: self.moan_time,
            moan_random: self.random.state(),
        }
    }
}
#[derive(Deserialize)]
struct Reference {
    wetness: Vec<WetCase>,
    temperature: Vec<TempCase>,
    #[serde(default)]
    fractional: Vec<TempCase>,
}
#[derive(Deserialize)]
struct WetCase {
    name: String,
    mode: String,
    dt: f32,
    ticks: usize,
    initial: f32,
    target: f32,
    scene: Scene,
    frames: Vec<WetFrame>,
}
#[derive(Deserialize)]
struct WetFrame {
    tick: usize,
    precipitation: (u8, f32, i32),
    state: Snapshot,
}
#[derive(Deserialize)]
struct TempCase {
    name: String,
    mode: String,
    wet: f32,
    clothes: Vec<u32>,
    scene: Scene,
    dt: f32,
    initial: Option<TempFrame>,
    frames: Vec<TempFrame>,
}
#[derive(Deserialize)]
struct TempFrame {
    time: f64,
    state: Snapshot,
}
fn mode(s: &str) -> u8 {
    match s {
        "Creative" => 0,
        "Survival" => 2,
        "Challenging" => 3,
        _ => panic!("Unexpected fixture mode"),
    }
}
#[derive(Default, Serialize)]
pub struct Report {
    pub wetness_cases: usize,
    pub wetness_ticks: usize,
    pub wetness_snapshots: usize,
    pub temperature_cases: usize,
    pub temperature_frames: usize,
    pub fractional_cases: usize,
    pub fractional_frames: usize,
    pub differences: Vec<String>,
}
pub fn verify() -> Result<Report, String> {
    let r: Reference = serde_json::from_reader(flate2::read::GzDecoder::new(
        include_bytes!("../../tests/fixtures/vitals24/reference.json.gz").as_slice(),
    ))
    .map_err(|e| e.to_string())?;
    let mut report = Report::default();
    for case in r.wetness {
        let world = case.scene.grid();
        let mut state = State {
            wetness: case.initial,
            last_wetness: case.initial,
            target: case.target,
            ..Default::default()
        };
        let mut events = Events::default();
        let mut frames = case.frames.into_iter().peekable();
        report.wetness_cases += 1;
        for tick in 0..case.ticks {
            let time = tick as f64 * f64::from(case.dt);
            events.messages.clear();
            events.apply(time, state.delayed(time));
            let (immersion, water) = match case.name.as_str() {
                "water_cycle" if tick < 150 => (0.75, true),
                "magma_ignored" => (1., false),
                "threshold_immersion" => (
                    if tick < 300 {
                        0.2
                    } else if tick < 600 {
                        0.20001
                    } else {
                        0.5
                    },
                    true,
                ),
                _ => (0., false),
            };
            let precipitation = vitals::precipitation(&world, IVec3::new(0, 65, 0));
            state.update_wetness(vitals::Wetness {
                time,
                dt: case.dt,
                immersion,
                water,
                rain: if precipitation.0 == 0 {
                    precipitation.1
                } else {
                    0.
                },
                exposed: 65 >= precipitation.2,
                mode: mode(&case.mode),
                mechanics: true,
            });
            report.wetness_ticks += 1;
            if frames.peek().is_some_and(|f| f.tick == tick) {
                let f = frames.next().unwrap();
                report.wetness_snapshots += 1;
                let actual = events.snapshot(&state);
                if (actual != f.state || precipitation != f.precipitation)
                    && report.differences.len() < 6
                {
                    report.differences.push(format!("Wet {} {} frame {tick}: actual {actual:?}, original {:?}; precipitation {precipitation:?}/{:?}",case.name,case.mode,f.state,f.precipitation));
                }
            }
        }
        assert!(frames.next().is_none());
        assert!(state.valid());
    }
    for case in r.temperature.into_iter().chain(r.fractional) {
        let world = case.scene.grid();
        let mut state = State {
            wetness: case.wet,
            last_wetness: case.wet,
            ..Default::default()
        };
        let mut events = Events::default();
        let mut clothes = sc_world::clothing::State::default();
        for part in 0..4 {
            clothes.set(
                part,
                case.clothes
                    .iter()
                    .copied()
                    .filter(|v| sc_world::clothing::garment(*v).unwrap().slot == part)
                    .collect(),
            );
        }
        let clothes = (&clothes).into();
        let mode = mode(&case.mode);
        let query = thermal::calculate(
            &world,
            IVec3::new(0, 65, 0),
            12.,
            state.insulation(&clothes, mode),
        );
        let fractional = case.initial.is_some();
        if let Some(initial) = case.initial {
            report.fractional_cases += 1;
            events.apply(
                0.,
                state.update_temperature(
                    vitals::Temperature {
                        time: 0.,
                        dt: 1.,
                        mode,
                        mechanics: true,
                    },
                    &clothes,
                    Some(&query),
                ),
            );
            let actual = events.snapshot(&state);
            if actual != initial.state && report.differences.len() < 6 {
                report.differences.push(format!(
                    "Fractional warm-up {} {}: actual {actual:?}, original {:?}",
                    case.name, case.mode, initial.state
                ));
            }
        } else {
            report.temperature_cases += 1;
        }
        for f in case.frames {
            events.messages.clear();
            events.apply(f.time, state.delayed(f.time));
            events.apply(
                f.time,
                state.update_temperature(
                    vitals::Temperature {
                        time: f.time,
                        dt: case.dt,
                        mode,
                        mechanics: true,
                    },
                    &clothes,
                    Some(&query),
                ),
            );
            let actual = events.snapshot(&state);
            if fractional {
                report.fractional_frames += 1;
            } else {
                report.temperature_frames += 1;
            }
            if actual != f.state && report.differences.len() < 6 {
                report.differences.push(format!(
                    "Temperature {} {} time {}: actual {actual:?}, original {:?}",
                    case.name, case.mode, f.time, f.state
                ));
            }
        }
        assert!(state.valid());
    }
    Ok(report)
}
#[cfg(test)]
mod tests {
    #[test]
    fn original_body_temperature_and_wetness() {
        let r = super::verify().unwrap();
        assert!(r.differences.is_empty(), "{:?}", r.differences);
    }
}
