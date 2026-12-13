//! Ten-particle campfire particle system, including hidden startup and retained slots.
use sc_core::noise::Random;
use bevy::math::Vec3;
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
}
impl Pool {
    pub fn new(seed: u32, position: Vec3, size: f32) -> Self {
        Self {
            particles: vec![Particle::default(); 10],
            random: Random::new(seed),
            generate: 0.,
            visible: false,
            stopped: false,
            position,
            size,
            age: 0.,
            distance: 256.,
            rate: 5.,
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
        if self.visible || self.age < 2. {
            self.generate += if self.stopped { 0. } else { self.rate * dt };
            for p in &mut self.particles {
                if p.active {
                    active = true;
                    p.time += dt;
                    p.ttl -= dt;
                    if p.ttl > 0. {
                        p.position[1] += p.speed * dt;
                        p.slot = (9. * p.time / 1.25).min(8.) as usize;
                    } else {
                        p.active = false;
                    }
                } else if self.generate >= 1. {
                    p.active = true;
                    let v = Vec3::new(
                        -1. + 2. * self.random.unit(),
                        0.,
                        -1. + 2. * self.random.unit(),
                    );
                    p.position = (self.position + (0.25 * self.size) * v).to_array();
                    p.size = self.size;
                    p.speed = (0.45 + (0.55 - 0.45) * self.random.unit()) * self.size / 0.15;
                    p.time = 0.;
                    p.ttl = 0.5 + 1.5 * self.random.unit();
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
