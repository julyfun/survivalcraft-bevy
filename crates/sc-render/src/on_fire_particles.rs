//! 25-particle on-fire emitter and previous-draw visibility semantics.
use sc_core::noise::Random;
use bevy::math::Vec3;
use serde::{Deserialize, Serialize};
#[derive(Clone, Default, Debug, Serialize, Deserialize, PartialEq)]
pub struct Particle {
    pub active: bool,
    pub position: [f32; 3],
    pub velocity: [f32; 3],
    pub size: f32,
    pub time: f32,
    pub duration: f32,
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
    pub radius: f32,
}
impl Pool {
    pub fn new(seed: u32) -> Self {
        Self {
            particles: vec![Particle::default(); 25],
            random: Random::new(seed),
            generate: 0.,
            visible: false,
            stopped: false,
            position: Vec3::ZERO,
            radius: 0.,
        }
    }
    pub fn draw(&mut self, camera: Vec3, forward: Vec3) -> bool {
        let p = self.position - camera;
        let dot = p.x * forward.x + p.y * forward.y + p.z * forward.z;
        let visible = dot > -5. && dot <= 48.;
        if visible {
            self.visible = true;
        }
        visible
    }
    pub fn simulate(&mut self, dt: f32) -> bool {
        let mut active = false;
        if self.visible {
            self.generate += 20. * dt;
            let damping = f64::from(0.02f32).powf(f64::from(dt)) as f32;
            for p in &mut self.particles {
                if p.active {
                    active = true;
                    p.time += dt;
                    if p.time <= p.duration {
                        for i in 0..3 {
                            p.position[i] += p.velocity[i] * dt;
                            p.velocity[i] *= damping;
                        }
                        p.velocity[1] += 10. * dt;
                        p.slot = (9. * p.time / p.duration * 1.2).min(8.) as usize;
                    } else {
                        p.active = false;
                    }
                } else if !self.stopped {
                    if self.generate >= 1. {
                        p.active = true;
                        let v = Vec3::new(
                            -1. + 2. * self.random.unit(),
                            self.random.unit(),
                            -1. + 2. * self.random.unit(),
                        );
                        p.position = (self.position + (0.75 * self.radius) * v).to_array();
                        p.velocity = (1.5 * v).to_array();
                        p.size = 0.5;
                        p.time = 0.;
                        p.duration = 0.5 + self.random.unit();
                        p.flip_x = self.random.integer() & 1 != 0;
                        p.flip_y = self.random.integer() & 1 != 0;
                        self.generate -= 1.;
                    }
                } else {
                    self.generate = 0.;
                }
            }
            self.generate %= 1.;
            self.visible = false;
        }
        self.stopped && !active
    }
}
#[derive(Serialize)]
pub struct Report {
    pub frames: usize,
    pub particle_states: usize,
    pub differences: Vec<String>,
}
pub fn verify() -> Result<Report, String> {
    use std::io::Read;
    #[derive(Deserialize)]
    struct Reference {
        frames: Vec<Frame>,
    }
    #[derive(Deserialize)]
    struct Frame {
        dt: f32,
        visible: bool,
        stopped: bool,
        position: [f32; 3],
        radius: f32,
        finished: bool,
        generate: f32,
        random: u64,
        particles: Vec<Particle>,
    }
    let mut raw = String::new();
    flate2::read::GzDecoder::new(
        sc_core::test_fixtures::include_fixture_bytes!("onfire24/particles.json.gz"),
    )
    .read_to_string(&mut raw)
    .map_err(|e| e.to_string())?;
    let reference: Reference = serde_json::from_str(&raw).map_err(|e| e.to_string())?;
    let mut pool = Pool::new(42);
    let mut report = Report {
        frames: 0,
        particle_states: 0,
        differences: Vec::new(),
    };
    for f in reference.frames {
        pool.visible = f.visible;
        pool.stopped = f.stopped;
        pool.position = Vec3::from_array(f.position);
        pool.radius = f.radius;
        let finished = pool.simulate(f.dt);
        report.frames += 1;
        report.particle_states += f.particles.len();
        if (finished != f.finished
            || pool.generate != f.generate
            || pool.random.state() != f.random
            || pool.particles != f.particles)
            && report.differences.len() < 10
        {
            report.differences.push(format!("frame {}", report.frames));
        }
    }
    Ok(report)
}
#[cfg(test)]
mod tests {
    #[test]
    fn original_on_fire_particles_visible_hidden_and_stopped() {
        let r = super::verify().unwrap();
        std::fs::write(
            sc_core::test_fixtures::workspace_path("validation/onfire24-particles-report.json"),
            serde_json::to_vec_pretty(&r).unwrap(),
        )
        .unwrap();
        assert!(r.differences.is_empty(), "{:?}", r.differences);
    }
}
