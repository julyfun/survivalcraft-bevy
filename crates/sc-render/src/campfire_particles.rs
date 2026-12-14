//! Shared flame and fuse particles.
use bevy::math::Vec3;
use sc_core::noise::Random;
use serde::Deserialize;
use serde::Serialize;
#[derive(Clone, Default, Debug, Deserialize, PartialEq)]
pub struct Particle {
    pub active: bool,
    pub position: [f32; 3],
    pub size: f32,
    pub time: f32,
    pub ttl: f32,
    pub speed: f32,
    #[serde(skip)]
    target_speed: f32,
    pub slot: usize,
    pub flip_x: bool,
    pub flip_y: bool,
}
pub struct Pool {
    pub particles: Vec<Particle>,
    pub random: Random,
    pub generate: f32,
    pub visible: bool,
    pub stopped: bool,
    pub position: Vec3,
    pub size: f32,
    pub age: f32,
    pub distance: f32,
    pub rate: f32,
    fuse: bool,
}
impl Pool {
    pub fn new(seed: u32, position: Vec3, size: f32) -> Self {
        Self::build(seed, position, size, false)
    }
    pub(crate) fn fuse(seed: u32, position: Vec3) -> Self {
        Self::build(seed, position, 0.07, true)
    }
    fn build(seed: u32, position: Vec3, size: f32, fuse: bool) -> Self {
        let (count, rate, distance) = if fuse { (15, 15., 48.) } else { (10, 5., 256.) };
        Self {
            particles: vec![Particle::default(); count],
            random: Random::new(seed),
            generate: 0.,
            visible: false,
            stopped: false,
            position,
            size,
            age: 0.,
            distance,
            rate,
            fuse,
        }
    }
    pub fn draw(&mut self, camera: Vec3, forward: Vec3) -> bool {
        let d = self.position - camera;
        let dot = d.x * forward.x + d.y * forward.y + d.z * forward.z;
        let visible = dot > -0.5
            && dot <= self.distance
            && d.length_squared() <= self.distance * self.distance;
        if visible {
            self.visible = true;
        }
        visible
    }
    pub fn simulate(&mut self, dt: f32) -> bool {
        self.age += dt;
        let mut active = false;
        if self.visible || (!self.fuse && self.age < 2.) {
            let period = if self.fuse { 0.75 } else { 1.25 };
            let sample_speed = |rng: &mut Random| 0.45 + (0.55 - 0.45) * rng.unit();
            self.generate += if self.stopped { 0. } else { self.rate * dt };
            for p in &mut self.particles {
                if p.active {
                    active = true;
                    p.time += dt;
                    p.ttl -= dt;
                    if p.ttl > 0. {
                        p.position[1] += p.speed * dt;
                        if self.fuse {
                            p.speed = (p.speed - 1.5 * dt).max(p.target_speed);
                            p.size = self.size * (1. + 2. * p.time);
                        }
                        p.slot = (9. * p.time / period).min(8.) as usize;
                    } else {
                        p.active = false;
                    }
                } else if self.generate >= 1. {
                    p.active = true;
                    p.time = 0.;
                    p.position = self.position.to_array();
                    if self.fuse {
                        p.position[1] += 0.02 * (-1. + 2. * self.random.unit());
                        p.target_speed = sample_speed(&mut self.random) * 0.4;
                        p.speed = sample_speed(&mut self.random) * 2.5;
                        p.size = 0.;
                        p.ttl = 0.3 + 0.7 * self.random.unit();
                    } else {
                        for axis in [0, 2] {
                            p.position[axis] += 0.25 * self.size * (-1. + 2. * self.random.unit());
                        }
                        p.size = self.size;
                        p.speed = sample_speed(&mut self.random) * self.size / 0.15;
                        p.ttl = 0.5 + 1.5 * self.random.unit();
                    }
                    // Int(0, 1) scales the 31-bit integer, unlike Bool()'s low bit.
                    p.flip_x = self.random.integer() < (1 << 30);
                    p.flip_y = self.random.integer() < (1 << 30);
                    self.generate -= 1.;
                }
            }
            self.generate %= 1.;
        }
        self.visible = false;
        self.stopped && !active
    }
}
#[derive(Default, Serialize)]
pub struct Report {
    pub cases: usize,
    pub frames: usize,
    pub particle_states: usize,
    pub differences: Vec<String>,
}
pub fn verify() -> Result<Report, String> {
    #[derive(Deserialize)]
    struct Reference {
        cases: Vec<Case>,
    }
    #[derive(Deserialize)]
    struct Case {
        size: f32,
        position: [f32; 3],
        frames: Vec<Frame>,
    }
    #[derive(Deserialize)]
    struct Frame {
        dt: f32,
        visible: bool,
        stopped: bool,
        finished: bool,
        age: f32,
        generate: f32,
        random: u64,
        particles: Vec<Particle>,
    }
    let r: Reference = serde_json::from_reader(flate2::read::GzDecoder::new(
        sc_core::test_fixtures::include_fixture_bytes!("campfire24/particles.json.gz"),
    ))
    .map_err(|e| e.to_string())?;
    let mut report = Report::default();
    for c in r.cases {
        report.cases += 1;
        let mut p = Pool::new(42, Vec3::from_array(c.position), c.size);
        for (i, f) in c.frames.into_iter().enumerate() {
            p.visible = f.visible;
            p.stopped = f.stopped;
            let finished = p.simulate(f.dt);
            report.frames += 1;
            report.particle_states += 10;
            if (finished != f.finished
                || p.age != f.age
                || p.generate != f.generate
                || p.random.state() != f.random
                || p.particles != f.particles)
                && report.differences.len() < 10
            {
                report.differences.push(format!(
                    "size {} frame {i}: state {:?} expected {:?}; particle {:?} expected {:?}",
                    c.size,
                    (finished, p.age, p.generate, p.random.state()),
                    (f.finished, f.age, f.generate, f.random),
                    p.particles
                        .iter()
                        .zip(&f.particles)
                        .find(|(a, b)| a != b)
                        .map(|p| p.0),
                    p.particles
                        .iter()
                        .zip(&f.particles)
                        .find(|(a, b)| a != b)
                        .map(|p| p.1)
                ));
            }
        }
    }
    Ok(report)
}
#[cfg(test)]
mod tests {
    #[test]
    fn original_fire_particles() {
        let r = super::verify().unwrap();
        assert!(r.differences.is_empty(), "{:?}", r.differences);
    }
}
