//! Compare the original dictionary ordering, copied work list and terrain callbacks.
use sc_world::meters;
use sc_world::{
    terrain::{Chunk, Terrain},
    thermal::{self, World},
};
use sc_validation::thermal_parity::Grid;
use bevy::math::{IVec2, IVec3, Vec3};
use serde::{Deserialize, Serialize};
#[derive(Deserialize)]
struct Reference {
    cases: Vec<Case>,
}
#[derive(Deserialize)]
struct Case {
    count: usize,
    dt: f32,
    frames: Vec<Frame>,
}
#[derive(Deserialize, Debug, PartialEq)]
struct Frame {
    tick: usize,
    readings: Vec<[i32; 4]>,
    copy: Vec<[i32; 3]>,
    index: usize,
    meter0: u32,
}
struct Scene {
    grid: Grid,
}
impl World for Scene {
    fn value(&self, p: IVec3) -> u32 {
        self.grid.value(p)
    }
    fn column(&self, x: i32, z: i32) -> Option<thermal::Column> {
        self.grid.column(x, z)
    }
    fn season(&self) -> f32 {
        self.grid.season()
    }
    fn sky(&self) -> f32 {
        self.grid.sky()
    }
    fn rain(&self) -> f32 {
        self.grid.rain()
    }
    fn ray_blocked(&self, a: Vec3, b: Vec3) -> bool {
        self.grid.ray_blocked(a, b)
    }
}
impl SourceWorld for Scene {
    fn destroy(&mut self, p: IVec3) {
        self.grid.terrain.edit(p, 0);
    }
    fn invalidate(&mut self, _p: IVec3) {}
}
fn change(state: &mut Source, world: &mut Scene, p: IVec3, value: u32) {
    world.grid.terrain.edit(p, value);
    state.changed(world, p);
}
#[derive(Default, Serialize)]
pub struct Report {
    pub cases: usize,
    pub ticks: usize,
    pub snapshots: usize,
    pub differences: Vec<String>,
}
pub fn verify() -> Result<Report, String> {
    let data: Reference = serde_json::from_reader(flate2::read::GzDecoder::new(
        include_bytes!("../../tests/fixtures/thermal24/meters.json.gz").as_slice(),
    ))
    .map_err(|e| e.to_string())?;
    let mut report = Report::default();
    for case in data.cases {
        report.cases += 1;
        let mut world = Scene {
            grid: Grid {
                terrain: Terrain::new(42, true),
                top: Some(0),
                ready: true,
                season: 0.,
                rain: 0.,
                sky: 1.,
            },
        };
        for x in -1..=1 {
            for z in -1..=1 {
                let mut chunk = Chunk::empty();
                chunk.climate.fill((12, 12));
                world.grid.terrain.chunks.insert(IVec2::new(x, z), chunk);
            }
        }
        let mut state = Source::default();
        for x in 0..case.count as i32 {
            world.grid.terrain.edit(IVec3::new(x, 65, -1), 3);
            change(&mut state, &mut world, IVec3::new(x, 65, 0), 120);
        }
        world.grid.terrain.edit(IVec3::new(-1, 65, 0), 3);
        state.process_modified(&mut world);
        let mut time = 0.;
        let mut frames = case.frames.into_iter().peekable();
        for tick in 0..=700 {
            report.ticks += 1;
            if tick == 10 {
                world.grid.sky = 0.;
            }
            if tick == 50 && case.count >= 2 {
                change(&mut state, &mut world, IVec3::new(1, 65, 0), 0);
            }
            if tick == 80 && case.count >= 2 {
                change(&mut state, &mut world, IVec3::new(1, 65, 0), 120);
            }
            if tick == 90 && case.count > 0 {
                change(
                    &mut state,
                    &mut world,
                    IVec3::new(0, 65, 0),
                    120 | (1 << 14),
                );
            }
            if tick == 100 && case.count > 0 {
                change(&mut state, &mut world, IVec3::new(-1, 65, 0), 0);
            }
            if tick == 110 {
                state.discard([0, 0]);
            }
            if tick > 0 {
                time += f64::from(case.dt);
                state.update(&mut world, time, case.dt);
            }
            state.process_modified(&mut world);
            if frames.peek().is_some_and(|f| f.tick == tick) {
                let expected = frames.next().unwrap();
                report.snapshots += 1;
                let actual = Frame {
                    tick,
                    readings: state
                        .cells()
                        .map(|m| [m.point[0], m.point[1], m.point[2], m.reading])
                        .collect(),
                    copy: state.copy.clone(),
                    index: state.index,
                    meter0: world.value(IVec3::new(0, 65, 0)),
                };
                if expected != actual && report.differences.len() < 8 {
                    report.differences.push(format!(
                        "count {}: actual {:?}, expected {:?}",
                        case.count, actual, expected
                    ));
                }
                if !state.valid() {
                    return Err(format!(
                        "Invalid meter state count {} tick {tick}",
                        case.count
                    ));
                }
            }
        }
    }
    Ok(report)
}
#[cfg(test)]
mod tests {
    #[test]
    fn original_thermometer_lifecycle() {
        let r = super::verify().unwrap();
        assert!(r.differences.is_empty(), "{:?}", r.differences);
    }
}

// Independent scalar reference for captured-source traces and ECS comparisons.
// Production thermometer behavior is implemented by simulation::gauges systems.
pub(crate) trait SourceWorld: thermal::World {
    fn destroy(&mut self, p: IVec3);
    fn invalidate(&mut self, p: IVec3);
}
#[derive(Default, Serialize)]
#[serde(transparent)]
pub(crate) struct Source(meters::State);
impl std::ops::Deref for Source {
    type Target = meters::State;
    fn deref(&self) -> &Self::Target {
        &self.0
    }
}
impl std::ops::DerefMut for Source {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}
impl Source {
    pub fn remove(&mut self, p: IVec3) {
        if let Some(i) = self
            .slots
            .iter()
            .position(|m| m.as_ref().is_some_and(|m| m.point == p.to_array()))
        {
            self.slots[i] = None;
            self.free.push(i);
        }
    }
    pub fn simulate(&mut self, world: &mut impl SourceWorld, p: IVec3) {
        let Some(meter) = self
            .slots
            .iter_mut()
            .flatten()
            .find(|meter| meter.point == p.to_array())
        else {
            return;
        };
        let result = thermal::calculate(world, p, 0., 0.);
        let reading = result.environment.round_ties_even() as i32;
        if meter.reading != reading {
            meter.reading = reading;
            world.invalidate(p);
        }
    }
    pub fn register(&mut self, world: &mut impl SourceWorld, p: IVec3) {
        if world.value(p) & 1023 == 120 {
            if let Some(meter) = self
                .slots
                .iter_mut()
                .flatten()
                .find(|meter| meter.point == p.to_array())
            {
                meter.reading = 0;
            } else {
                let m = Some(meters::Meter {
                    point: p.to_array(),
                    reading: 0,
                });
                if let Some(i) = self.free.pop() {
                    self.slots[i] = m;
                } else {
                    self.slots.push(m);
                }
            }
            self.simulate(world, p);
        } else {
            self.remove(p);
        }
    }
    pub fn changed(&mut self, world: &mut impl SourceWorld, p: IVec3) {
        self.register(world, p);
        if !self.modified.contains(&p.to_array()) {
            self.modified.push(p.to_array());
        }
    }
    pub fn process_modified(&mut self, world: &mut impl SourceWorld) {
        while !self.modified.is_empty() {
            for p in std::mem::take(&mut self.modified) {
                for d in [
                    IVec3::NEG_X,
                    IVec3::X,
                    IVec3::NEG_Y,
                    IVec3::Y,
                    IVec3::NEG_Z,
                    IVec3::Z,
                ] {
                    let q = IVec3::from_array(p) + d;
                    let value = world.value(q);
                    if !matches!(value & 1023, 120 | 121) {
                        continue;
                    }
                    if let Some(face) = [
                        IVec3::Z,
                        IVec3::X,
                        IVec3::NEG_Z,
                        IVec3::NEG_X,
                        IVec3::Y,
                        IVec3::NEG_Y,
                    ]
                    .get((value >> 14) as usize)
                    .copied()
                        && thermal::properties(world.value(q - face)).transparent
                    {
                        world.destroy(q);
                        self.changed(world, q);
                    }
                }
            }
        }
    }
    pub fn discard(&mut self, chunk: [i32; 2]) {
        let points: Vec<_> = self
            .cells()
            .filter(|m| {
                m.point[0].div_euclid(16) == chunk[0] && m.point[2].div_euclid(16) == chunk[1]
            })
            .map(|m| m.point)
            .collect();
        for p in points {
            self.remove(IVec3::from_array(p));
        }
    }
    pub fn update(&mut self, world: &mut impl SourceWorld, time: f64, dt: f32) {
        if self.index < self.copy.len() {
            let period = ((4 / self.copy.len()) as f64).max(0.5);
            if sc_world::spread::periodic(time, dt, period) {
                let p = IVec3::from_array(self.copy[self.index]);
                self.simulate(world, p);
                self.index += 1;
            }
        } else if self.cells().next().is_some() {
            self.index = 0;
            self.copy = self.cells().map(|m| m.point).collect();
        }
    }
}
