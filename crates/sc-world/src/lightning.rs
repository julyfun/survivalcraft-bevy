//! Source lightning admission/outcomes; simulation RNG is separate from drawing.
use bevy::math::Vec3;
use sc_core::noise::Random;
use serde::{Deserialize, Serialize};
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct View {
    pub id: u64,
    pub position: [f32; 3],
    pub brightness: f32,
    pub started: f64,
    pub visual_seed: u32,
    pub pitch: Option<f32>,
}
#[derive(Clone, Serialize, Deserialize)]
pub struct State {
    pub random: Random,
    pub next: u64,
    pub living: bool,
    #[serde(skip)]
    pub active: Option<View>,
    #[serde(skip)]
    pub shown: Option<View>,
    #[serde(skip)]
    pub last: f64,
}
#[derive(Clone, Copy)]
pub struct Body {
    pub id: u64,
    pub position: [f32; 3],
    pub fire: bool,
    pub player: bool,
}
pub struct Context<'a> {
    pub time: f64,
    pub target: [f32; 3],
    pub manual: bool,
    pub listener_distance: f32,
    pub bodies: &'a [Body],
    pub leaves: bool,
    pub value: u32,
}
#[derive(Debug)]
pub struct Outcome {
    pub view: View,
    pub burns: Vec<(u64, f32)>,
    pub stats: Vec<u64>,
    pub pressure: Option<f32>,
    pub debris: bool,
}
fn distance(a: [f32; 3], b: [f32; 3]) -> f32 {
    let x = a[0] - b[0];
    let z = a[2] - b[2];
    f64::from(x * x + z * z).sqrt() as f32
}
pub fn listener_distance(target: [f32; 3], listeners: impl IntoIterator<Item = [f32; 3]>) -> f32 {
    listeners
        .into_iter()
        .map(|p| distance(p, target))
        .fold(f32::MAX, f32::min)
}
pub fn thunder(distance: f32) -> Option<(bool, f32, f32)> {
    if distance < 40. {
        Some((true, 1., (distance / 120.).min(3.)))
    } else if distance < 200. {
        Some((false, 0.8, (distance / 120.).min(3.)))
    } else {
        None
    }
}
impl State {
    pub fn new(seed: u32) -> Self {
        Self {
            random: Random::new(seed),
            next: 1,
            living: true,
            active: None,
            shown: None,
            last: 0.,
        }
    }
    pub fn valid(&self) -> bool {
        self.next > 0
    }
    pub fn synchronize_view(&mut self) {
        self.shown = self.active.clone();
    }
    pub fn make(&mut self, c: Context<'_>) -> Option<Outcome> {
        if self.active.is_some() || c.time - self.last <= 1. {
            return None;
        }
        self.last = c.time;
        let pitch = thunder(c.listener_distance).map(|_| -0.2 + self.random.unit() * 0.4);
        let mut burns = Vec::new();
        let mut stats = Vec::new();
        let mut pressure = None;
        if self.living {
            for b in c.bodies {
                if b.position[1] > c.target[1] - 1.5
                    && distance(b.position, c.target) < 4.
                    && b.fire
                {
                    burns.push((b.id, 12. + self.random.unit() * 3.));
                }
                // Original stats count broad-phase candidates even when the
                // exact height/radius test above does not ignite the body.
                if b.player {
                    stats.push(b.id);
                }
            }
            if c.manual || !c.leaves {
                pressure = Some(if self.random.unit() < 0.2 { 39. } else { 19. });
            }
        }
        let state = self.random.state();
        let view = View {
            id: self.next,
            position: c.target,
            brightness: 1.,
            started: c.time,
            visual_seed: sc_core::noise::hash(
                (state as u32) ^ ((state >> 32) as u32) ^ (self.next as u32),
            ),
            pitch,
        };
        self.next += 1;
        self.active = Some(view.clone());
        self.shown = Some(view.clone());
        Some(Outcome {
            view,
            burns,
            stats,
            pressure,
            debris: self.living && c.value & 1023 != 0,
        })
    }
    /// Lightning post-strike decay, run once per active server tick.
    pub fn finish_frame(&mut self, time: f64, dt: f32) {
        self.shown = self.active.clone();
        if let Some(v) = &mut self.active {
            let period = std::f32::consts::TAU as f64;
            let phase = time - (time / period).floor() * period;
            let t = 0.5 * (phase.sin() as f32) + 0.5;
            let duration = 0.3 + (0.75 - 0.3) * t;
            v.brightness -= dt / duration;
            if v.brightness <= 0. {
                self.active = None;
            }
        }
    }
}
/// Keep the first highest column, including ties on flat ground.
fn highest(
    columns: impl Iterator<Item = (i32, i32)>,
    mut height: impl FnMut(i32, i32) -> i32,
) -> [f32; 3] {
    // Even a column with height zero is eligible.
    let mut best = [0., -1., 0.];
    for (x, z) in columns {
        let y = height(x, z) as f32;
        if y > best[1] {
            best = [x as f32, y, z as f32];
        }
    }
    best
}

pub fn select_manual(
    random: &mut Random,
    eye: Vec3,
    forward: Vec3,
    height: impl FnMut(i32, i32) -> i32,
) -> [f32; 3] {
    let center = (eye + forward * 32.).floor().as_ivec3();
    let samples = (0..300).map(|_| {
        (center.x + random.range(-8, 8), center.z + random.range(-8, 8))
    });
    highest(samples, height)
}

/// One original periodic sampling pass. Chunk order belongs to the server;
/// callers supply ready state and top heights without loading new chunks.
pub fn select(
    random: &mut Random,
    rain: f32,
    intensity: f32,
    time: f64,
    dt: f32,
    chunks: &[([i32; 2], bool)],
    height: impl FnMut(i32, i32) -> i32,
) -> Option<[f32; 3]> {
    if rain != 1. || !sc_core::periodic(time, dt, 1., 0.) {
        return None;
    }
    for _ in 0..chunks.len() {
        let (key, ready) = chunks[random.range(0, chunks.len() as i32 - 1) as usize];
        if !ready || random.unit() >= intensity * 0.0002 {
            continue;
        }
        let x = key[0] * 16 + random.range(0, 15);
        let z = key[1] * 16 + random.range(0, 15);
        let columns = (x - 8..x + 8).flat_map(|a| (z - 8..z + 8).map(move |b| (a, b)));
        return Some(highest(columns, height));
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn verify() -> Result<serde_json::Value, String> {
        #[derive(Deserialize)]
        struct Spec {
            position: [f32; 3],
            fire: bool,
            player: bool,
        }
        #[derive(Deserialize)]
        struct SampleBody {
            input: Spec,
            duration: Option<f32>,
            strikes: Option<u64>,
        }
        #[derive(Deserialize)]
        struct Sound {
            name: String,
            volume: f32,
            pitch: f32,
            time: f64,
        }
        #[derive(Deserialize)]
        struct System {
            particles: usize,
        }
        #[derive(Deserialize)]
        struct Sample {
            name: String,
            seed: i32,
            time: f64,
            last: f64,
            active: bool,
            living: bool,
            manual: bool,
            target: [f32; 3],
            listeners: Vec<[f32; 3]>,
            cells: Vec<[i32; 4]>,
            bodies: Vec<SampleBody>,
            candidate_order: Vec<usize>,
            random_after: u64,
            accepted: bool,
            sounds: Vec<Sound>,
            explosions: Vec<crate::explosions::Request>,
            systems: Vec<System>,
        }
        #[derive(Deserialize)]
        struct Chunk {
            key: [i32; 2],
            ready: bool,
        }
        #[derive(Deserialize)]
        struct Step {
            time: f64,
            random: u64,
            position: Option<[f32; 3]>,
            accepted: bool,
        }
        #[derive(Deserialize)]
        struct Selection {
            name: String,
            seed: i32,
            rain: f32,
            intensity: f32,
            busy: bool,
            dt: f32,
            chunks: Vec<Chunk>,
            trace: Vec<Step>,
        }
        #[derive(Deserialize)]
        struct Reference {
            strikes: Vec<Sample>,
            selections: Vec<Selection>,
        }

        let source: Reference = serde_json::from_reader(flate2::read::GzDecoder::new(
            sc_core::test_fixtures::include_fixture_bytes!("lightning24/reference.json.gz"),
        ))
        .map_err(|e| e.to_string())?;
        let mut differences = Vec::new();
        let mut bodies = 0;
        let mut accepted = 0;
        for s in &source.strikes {
            let mut state = State::new(s.seed as u32);
            state.living = s.living;
            state.last = s.last;
            if s.active {
                state.active = Some(View {
                    id: 1,
                    position: [5., 70., 8.],
                    brightness: 0.3,
                    started: 0.,
                    visual_seed: 0,
                    pitch: None,
                });
            }
            let candidates: Vec<_> = s
                .candidate_order
                .iter()
                .map(|&i| Body {
                    id: i as u64,
                    position: s.bodies[i].input.position,
                    fire: s.bodies[i].input.fire,
                    player: s.bodies[i].input.player,
                })
                .collect();
            let leaves = s.cells.iter().any(|p| {
                (-1..=1).contains(&p[0])
                    && (64..=66).contains(&p[1])
                    && (-1..=1).contains(&p[2])
                    && crate::block_properties::is_leaf(p[3] as u32)
            });
            let distance = listener_distance(s.target, s.listeners.iter().copied());
            let out = state.make(Context {
                time: s.time,
                target: s.target,
                manual: s.manual,
                listener_distance: distance,
                bodies: &candidates,
                leaves,
                value: 3,
            });
            if out.is_some() != s.accepted || state.random.state() != s.random_after {
                differences.push(format!("{} admission/RNG", s.name));
            }
            if let Some(out) = out {
                accepted += 1;
                for (i, b) in s.bodies.iter().enumerate() {
                    bodies += 1;
                    let duration = out
                        .burns
                        .iter()
                        .find(|(id, _)| *id == i as u64)
                        .map_or(0., |(_, v)| *v);
                    if b.duration.is_some_and(|v| v != duration)
                        || b.strikes
                            .is_some_and(|n| n != u64::from(out.stats.contains(&(i as u64))))
                    {
                        differences.push(format!("{} body {i}", s.name));
                    }
                }
                let expected = out.pressure.map(|pressure| crate::explosions::Request {
                    cell: [
                        s.target[0].floor() as i32,
                        s.target[1].floor() as i32 + 1,
                        s.target[2].floor() as i32,
                    ],
                    pressure,
                    incendiary: false,
                    silent: true,
                });
                if s.explosions != expected.into_iter().collect::<Vec<_>>()
                    || s.systems.iter().map(|v| v.particles).sum::<usize>()
                        != if out.debris { 125 } else { 0 }
                {
                    differences.push(format!("{} explosion/debris", s.name));
                }
                if let Some((near, volume, delay)) = thunder(distance) {
                    if s.sounds.len() != 1
                        || s.sounds[0].name
                            != format!("Audio/Thunder{}/Probe", if near { "Near" } else { "Far" })
                        || s.sounds[0].volume != volume
                        || Some(s.sounds[0].pitch) != out.view.pitch
                        || s.sounds[0].time != s.time + f64::from(delay)
                    {
                        differences.push(format!("{} thunder", s.name));
                    }
                } else if !s.sounds.is_empty() {
                    differences.push(format!("{} unwanted thunder", s.name));
                }
            }
        }
        let mut selection_steps = 0;
        let mut selected = 0;
        for s in &source.selections {
            let mut random = Random::new(s.seed as u32);
            let chunks: Vec<_> = s.chunks.iter().map(|c| (c.key, c.ready)).collect();
            for (i, t) in s.trace.iter().enumerate() {
                selection_steps += 1;
                let p = select(
                    &mut random,
                    s.rain,
                    s.intensity,
                    t.time,
                    s.dt,
                    &chunks,
                    |x, z| {
                        if x == 4 && z == 5 {
                            90
                        } else if chunks.iter().any(|(k, _)| *k == [x >> 4, z >> 4]) {
                            64
                        } else {
                            0
                        }
                    },
                );
                selected += usize::from(p.is_some());
                let position = if s.busy { Some([5., 70., 8.]) } else { p };
                if random.state() != t.random
                    || position != t.position
                    || (p.is_some() && !s.busy) != t.accepted
                {
                    differences.push(format!("{} selection {i}", s.name));
                }
            }
        }
        let count = differences.len();
        differences.truncate(20);
        Ok(
            serde_json::json!({"strikes":source.strikes.len(),"accepted":accepted,"body_checks":bodies,"selection_steps":selection_steps,"selected":selected,"difference_count":count,"differences":differences}),
        )
    }

    #[test]
    fn original_lightning_strike_outcomes() {
        let r = verify().unwrap();
        assert_eq!(r["difference_count"], 0, "{r}");
    }
}
