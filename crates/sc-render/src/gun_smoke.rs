//! Fifty-particle gun smoke particle simulation.
use sc_world::{
    combat,
    explosions::pow,
};
use sc_core::noise::Random;
use bevy::math::Vec3;
#[derive(Default, Clone, Debug)]
pub struct Particle {
    pub active: bool,
    pub position: Vec3,
    pub velocity: Vec3,
    pub time: f32,
    pub duration: f32,
    pub size: f32,
    pub slot: usize,
    pub flip_x: bool,
    pub flip_y: bool,
}
pub struct Pool {
    pub particles: Vec<Particle>,
    pub random: Random,
    pub time: f32,
    pub generate: f32,
    position: Vec3,
    direction: Vec3,
}
impl Pool {
    pub fn new(seed: u32, position: Vec3, direction: Vec3) -> Self {
        Self {
            particles: vec![Particle::default(); 50],
            random: Random::new(seed),
            time: 0.,
            generate: 0.,
            position,
            direction: sc_world::navigation::normalize(direction),
        }
    }
    pub fn simulate(&mut self, dt: f32) -> bool {
        self.time += dt;
        let blend = (2. * self.time / 0.5).clamp(0., 1.);
        let rate = 150. + (20. - 150.) * blend;
        let drag = pow(0.01, dt);
        let speed = 20. + (0. - 20.) * blend;
        if self.time < 0.5 {
            self.generate += rate * dt;
        } else {
            self.generate = 0.;
        }
        let mut active = false;
        for p in &mut self.particles {
            if p.active {
                active = true;
                p.time += dt;
                if p.time <= p.duration {
                    p.position += p.velocity * dt;
                    p.velocity *= drag;
                    p.velocity += Vec3::new(2., 2., 1.) * dt;
                    p.slot = (9. * p.time / p.duration).min(8.) as usize;
                    p.size = 0.3;
                } else {
                    p.active = false;
                }
            } else if self.generate >= 1. {
                p.active = true;
                let vector = sc_world::navigation::normalize(combat::direction3(&mut self.random))
                    * self.random.unit();
                p.position = self.position + 0.3 * vector;
                let scatter = sc_world::navigation::normalize(combat::direction3(&mut self.random))
                    * (0.1 * self.random.unit());
                p.velocity = speed * (self.direction + scatter) + 2.5 * vector;
                p.size = 0.;
                p.time = 0.;
                p.duration = 0.5 + 1.5 * self.random.unit();
                p.flip_x = self.random.integer() & 1 != 0;
                p.flip_y = self.random.integer() & 1 != 0;
                self.generate -= 1.;
            }
        }
        self.generate -= self.generate.floor();
        !active && self.time >= 0.5
    }
}
pub fn uv(slot: usize, flip_x: bool, flip_y: bool) -> [[f32; 2]; 4] {
    [[0., 1.], [1., 1.], [1., 0.], [0., 0.]].map(|[u, v]| {
        let u = if flip_x { 1. - u } else { u };
        let v = if flip_y { 1. - v } else { v };
        [((slot % 3) as f32 + u) / 3., ((slot / 3) as f32 + v) / 3.]
    })
}
#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};
    use std::io::Read;
    fn f(v: &Value) -> f32 {
        v.as_f64().unwrap() as f32
    }
    fn vector(v: &Value) -> Vec3 {
        Vec3::new(f(&v[0]), f(&v[1]), f(&v[2]))
    }
    #[test]
    fn reference_gun_smoke_fifty_particles_and_random_stream() {
        let mut raw = Vec::new();
        flate2::read::GzDecoder::new(
            &sc_core::test_fixtures::include_fixture_bytes!("gun-smoke24/reference.json.gz")[..],
        )
        .read_to_end(&mut raw)
        .unwrap();
        let source: Value = serde_json::from_slice(&raw).unwrap();
        let mut frames = 0;
        let mut states = 0;
        for case in source["cases"].as_array().unwrap() {
            let mut pool = Pool::new(
                case["seed"].as_i64().unwrap() as u32,
                vector(&case["position"]),
                vector(&case["direction"]),
            );
            for frame in case["frames"].as_array().unwrap() {
                assert_eq!(frame["particles"].as_array().unwrap().len(), 50);
                assert_eq!(
                    pool.simulate(f(&case["dt"])),
                    frame["done"].as_bool().unwrap()
                );
                assert_eq!(pool.random.state(), frame["random"].as_u64().unwrap());
                assert_eq!(pool.time.to_bits(), f(&frame["time"]).to_bits());
                assert_eq!(pool.generate.to_bits(), f(&frame["generate"]).to_bits());
                for (a, b) in pool
                    .particles
                    .iter()
                    .zip(frame["particles"].as_array().unwrap())
                {
                    assert_eq!(a.active, b["active"].as_bool().unwrap());
                    for (v, key) in [(a.position, "position"), (a.velocity, "velocity")] {
                        assert_eq!(
                            v.to_array().map(f32::to_bits),
                            vector(&b[key]).to_array().map(f32::to_bits),
                            "{case} {frame}"
                        );
                    }
                    for (v, key) in [(a.time, "time"), (a.duration, "duration"), (a.size, "size")] {
                        assert_eq!(v.to_bits(), f(&b[key]).to_bits());
                    }
                    assert_eq!(a.slot, b["slot"].as_u64().unwrap() as usize);
                    assert_eq!(a.flip_x, b["flip_x"].as_bool().unwrap());
                    assert_eq!(a.flip_y, b["flip_y"].as_bool().unwrap());
                    states += 1;
                }
                frames += 1;
            }
        }
        std::fs::write(sc_core::test_fixtures::workspace_path("validation/gun-smoke-source-report.json"),serde_json::to_vec_pretty(&json!({"cases":6,"frames":frames,"particle_states":states,"float_bit_differences":0,"random_differences":0})).unwrap()).unwrap();
    }
}
