//! Original rain/snow impact pools, retained slots and generic particle quads.
use sc_core::noise::Random;
use crate::precipitation::Vertex;
use bevy::math::{Vec2, Vec3};
use serde::Deserialize;
#[derive(Clone, Default, Debug)]
pub struct Particle {
    pub active: bool,
    pub position: Vec3,
    pub velocity: Vec3,
    pub size: Vec2,
    pub color: [u8; 4],
    pub slot: i32,
    pub flip_x: bool,
    pub flip_y: bool,
    pub billboard: u8,
    pub ttl: f32,
    pub duration: f32,
    pub base_color: [u8; 4],
    pub base_size: [f32; 2],
    pub gravity: f32,
    pub fade: f32,
}
pub struct Pool {
    pub snow: bool,
    pub particles: Vec<Particle>,
    pub random: Random,
    pub active: bool,
}
fn normalize(v: Vec3) -> Vec3 {
    let sum = v.x * v.x + v.y * v.y + v.z * v.z;
    v * (1. / (f64::from(sum).sqrt() as f32))
}
impl Pool {
    pub fn new(snow: bool, seed: u32) -> Self {
        Self {
            snow,
            particles: vec![Particle::default(); if snow { 100 } else { 150 }],
            random: Random::new(seed),
            active: false,
        }
    }
    fn float(random: &mut Random, min: f32, max: f32) -> f32 {
        min + random.unit() * (max - min)
    }
    fn vector(random: &mut Random) -> Vec3 {
        loop {
            let x = 2. * random.unit() - 1.;
            let y = 2. * random.unit() - 1.;
            let length = x * x + y * y;
            if length < 1. {
                let factor = f64::from(1. - length).sqrt() as f32;
                let v = Vec3::new(2. * x * factor, 2. * y * factor, 1. - 2. * length);
                return normalize(v) * Self::float(random, 0., 1.5);
            }
        }
    }
    pub fn add(&mut self, value: u32, position: Vec3, size: Vec2, color: [u8; 4], slot: i32) {
        if let Some(p) = self.particles.iter_mut().find(|p| !p.active) {
            p.active = true;
            p.position = position;
            p.base_color = color;
            let props = sc_world::thermal::properties(value);
            if self.snow {
                p.billboard = 2;
                p.size = size;
                p.slot = slot;
                if props.water {
                    p.ttl = Self::float(&mut self.random, 0.2, 0.3);
                    p.fade = 1.;
                } else if props.collidable || value & 1023 == 61 {
                    p.ttl = Self::float(&mut self.random, 0.8, 1.2);
                    p.fade = 1.;
                }
            } else if props.water {
                p.position.y += 0.05;
                p.base_size = [0.02, 0.09];
                p.duration = Self::float(&mut self.random, 0.3, 0.5);
                p.ttl = p.duration;
                p.velocity = Vec3::ZERO;
                p.gravity = 0.;
                p.billboard = 2;
                p.fade = 1.6;
            } else if props.collidable {
                p.base_size = [0.03, 0.08];
                p.duration = Self::float(&mut self.random, 0.25, 0.3);
                p.ttl = p.duration;
                p.velocity = Self::float(&mut self.random, 0.7, 0.9) * Vec3::Y;
                p.gravity = -10.;
                p.billboard = 0;
                p.fade = 2.8;
            } else if self.random.unit() < 0.33 {
                p.base_size[0] = Self::float(&mut self.random, 0.015, 0.025);
                p.base_size[1] = p.base_size[0];
                p.duration = Self::float(&mut self.random, 0.25, 0.3);
                p.ttl = p.duration;
                p.velocity = Self::vector(&mut self.random) * Vec3::new(1., 0., 1.);
                p.gravity = -10.;
                p.billboard = 0;
                p.fade = 2.8;
            }
        }
        self.active = true;
    }
    pub fn simulate(&mut self, dt: f32) {
        if !self.active {
            return;
        }
        let dt = dt.clamp(0., 0.1);
        let damping = f64::from(0.0005f32).powf(f64::from(dt)) as f32;
        let mut any = false;
        for p in &mut self.particles {
            if p.active {
                if !self.snow {
                    p.position += p.velocity * dt;
                    p.velocity.y += p.gravity * dt;
                    p.velocity *= damping;
                    let factor = (p.duration - p.ttl) / p.duration;
                    p.size =
                        Vec2::splat(p.base_size[0] + (p.base_size[1] - p.base_size[0]) * factor);
                }
                let factor = (p.fade * p.ttl).clamp(0., 1.);
                p.color = p
                    .base_color
                    .map(|c| (f32::from(c) * factor).clamp(0., 255.) as u8);
                p.ttl -= dt;
                if !self.snow {
                    p.flip_x = self.random.integer() & 1 != 0;
                    p.flip_y = self.random.integer() & 1 != 0;
                }
                if p.ttl <= 0. {
                    p.active = false;
                } else {
                    any = true;
                }
            }
        }
        if !any {
            self.active = false;
        }
    }
    pub fn vertices(&self, forward: Vec3) -> Vec<Vertex> {
        let mut out = Vec::new();
        let right = normalize(forward.cross(Vec3::Y));
        let up = normalize(right.cross(forward));
        let slots = if self.snow { 4 } else { 1 };
        let scale = 1. / slots as f32;
        for p in &self.particles {
            if p.active {
                let (dx, dy) = if p.billboard == 2 {
                    (Vec3::X * p.size.x, Vec3::Z * p.size.y)
                } else {
                    (right * p.size.x, up * p.size.y)
                };
                let positions = [
                    p.position + (-dx - dy),
                    p.position + (dx - dy),
                    p.position + (dx + dy),
                    p.position + (-dx + dy),
                ];
                let base = Vec2::new((p.slot % slots) as f32, (p.slot / slots) as f32);
                let x = if p.flip_x { [1., 0.] } else { [0., 1.] };
                let y = if p.flip_y { [0., 1.] } else { [1., 0.] };
                let uv = [
                    Vec2::new(x[0], y[0]),
                    Vec2::new(x[1], y[0]),
                    Vec2::new(x[1], y[1]),
                    Vec2::new(x[0], y[1]),
                ];
                for i in 0..4 {
                    out.push(Vertex {
                        p: positions[i].to_array(),
                        uv: ((base + uv[i]) * scale).to_array(),
                        color: p.color,
                    });
                }
            }
        }
        out
    }
}
pub fn verify() -> Result<serde_json::Value, String> {
    #[derive(Deserialize, PartialEq, Debug)]
    struct Sample {
        index: usize,
        active: bool,
        position: [f32; 3],
        size: [Option<f32>; 2],
        color: [u8; 4],
        slot: i32,
        flip_x: bool,
        flip_y: bool,
        billboard: u8,
        ttl: f32,
        base_color: [u8; 4],
        fade: f32,
        velocity: Option<[f32; 3]>,
        duration: Option<f32>,
        base_size: Option<[f32; 2]>,
        gravity: Option<f32>,
    }
    impl Sample {
        fn of(p: &Particle, index: usize, snow: bool) -> Self {
            Self {
                index,
                active: p.active,
                position: p.position.to_array(),
                size: p.size.to_array().map(|v| v.is_finite().then_some(v)),
                color: p.color,
                slot: p.slot,
                flip_x: p.flip_x,
                flip_y: p.flip_y,
                billboard: p.billboard,
                ttl: p.ttl,
                base_color: p.base_color,
                fade: p.fade,
                velocity: (!snow).then_some(p.velocity.to_array()),
                duration: (!snow).then_some(p.duration),
                base_size: (!snow).then_some(p.base_size),
                gravity: (!snow).then_some(p.gravity),
            }
        }
    }
    #[derive(Deserialize)]
    struct Frame {
        tick: usize,
        dt: f32,
        value: u32,
        count: usize,
        particles: Vec<Sample>,
        system_active: bool,
        random: u64,
        vertices: Vec<Vertex>,
    }
    #[derive(Deserialize)]
    struct Case {
        name: String,
        snow: bool,
        seed: u32,
        capacity: usize,
        frames: Vec<Frame>,
    }
    #[derive(Deserialize)]
    struct Probe {
        snow: bool,
        value: u32,
        before: Sample,
        before_random: u64,
        after: Sample,
        after_random: u64,
    }
    #[derive(Deserialize)]
    struct Reference {
        color: [u8; 4],
        forward: [f32; 3],
        cases: Vec<Case>,
        probes: Vec<Probe>,
    }
    fn add(pool: &mut Pool, value: u32, n: usize, color: [u8; 4]) {
        let x = (0.2 + 0.07 * (n % 5) as f64) as f32;
        let z = (0.1 + 0.09 * (n % 7) as f64) as f32;
        pool.add(
            value,
            Vec3::new(x, 65.03, z),
            Vec2::new(0.07, 0.09),
            color,
            (n % 16) as i32,
        );
    }
    let data: Reference = serde_json::from_reader(flate2::read::GzDecoder::new(
        &sc_core::test_fixtures::include_fixture_bytes!("weathersplash24/reference.json.gz")[..],
    ))
    .map_err(|e| e.to_string())?;
    let mut differences = Vec::new();
    let mut frames = 0;
    let mut vertices = 0;
    let mut states = 0;
    for c in &data.cases {
        let mut pool = Pool::new(c.snow, c.seed);
        if pool.particles.len() != c.capacity {
            return Err("Wrong splash capacity".into());
        }
        for f in &c.frames {
            for n in 0..f.count {
                add(&mut pool, f.value, f.tick + n, data.color);
            }
            pool.simulate(f.dt);
            frames += 1;
            states += f.particles.len();
            let actual = pool.vertices(Vec3::from_array(data.forward));
            vertices += actual.len();
            for p in &f.particles {
                let sample = Sample::of(&pool.particles[p.index], p.index, c.snow);
                if sample != *p && differences.len() < 16 {
                    differences.push(format!(
                        "{} {} slot{}: {sample:?} != {p:?}",
                        c.name, f.tick, p.index
                    ));
                }
            }
            if (pool.active != f.system_active
                || pool.random.state() != f.random
                || actual != f.vertices)
                && differences.len() < 16
            {
                differences.push(format!(
                    "{} {} active/rng/vertices: {}/{}/{}, expected {}/{}/{}",
                    c.name,
                    f.tick,
                    pool.active,
                    pool.random.state(),
                    actual.len(),
                    f.system_active,
                    f.random,
                    f.vertices.len()
                ));
            }
        }
    }
    for p in &data.probes {
        let mut pool = Pool::new(p.snow, 42);
        add(&mut pool, p.value, 0, data.color);
        let before = Sample::of(&pool.particles[0], 0, p.snow);
        let rng = pool.random.state();
        pool.simulate(1. / 30.);
        let after = Sample::of(&pool.particles[0], 0, p.snow);
        if (before != p.before
            || rng != p.before_random
            || after != p.after
            || pool.random.state() != p.after_random)
            && differences.len() < 16
        {
            differences.push(format!(
                "probe {}/{} before {before:?}/{:?}; after {after:?}/{:?}",
                p.snow, p.value, p.before, p.after
            ));
        }
    }
    Ok(
        serde_json::json!({"cases":data.cases.len(),"frames":frames,"particle_states":states,"vertices":vertices,"probes":data.probes.len(),"differences":differences}),
    )
}
#[cfg(test)]
mod tests {
    #[test]
    fn original_rain_snow_impacts_lifetimes_and_quads() {
        let r = super::verify().unwrap();
        assert_eq!(r["differences"], serde_json::json!([]), "{r}");
    }
}
