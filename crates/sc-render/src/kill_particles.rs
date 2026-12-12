//! Original twenty-particle death puff and its four-frame atlas lifecycle.
use sc_core::noise::Random;
use bevy::math::Vec3;
use serde::Deserialize;
#[derive(Debug, Clone, Deserialize, PartialEq)]
pub struct Particle {
    pub active: bool,
    pub position: [f32; 3],
    pub velocity: [f32; 3],
    pub ttl: f32,
    pub size: f32,
    pub color: [u8; 4],
    pub slot: usize,
    pub flip_x: bool,
    pub flip_y: bool,
}
pub struct Pool {
    pub particles: Vec<Particle>,
    pub random: Random,
}
impl Pool {
    pub fn new(seed: u32, point: Vec3, size: f32, color: [u8; 4]) -> Self {
        let mut random = Random::new(seed);
        let mut particles = Vec::with_capacity(20);
        for _ in 0..20 {
            let mut vector = || {
                Vec3::new(
                    -1. + 2. * random.unit(),
                    -1. + 2. * random.unit(),
                    -1. + 2. * random.unit(),
                )
            };
            let position = point + 0.4 * size * vector();
            let ttl = 0.5 + 3. * random.unit();
            let velocity = 1.2
                * size
                * Vec3::new(
                    -1. + 2. * random.unit(),
                    -1. + 2. * random.unit(),
                    -1. + 2. * random.unit(),
                );
            particles.push(Particle {
                active: true,
                position: position.to_array(),
                velocity: velocity.to_array(),
                ttl,
                size: 0.3 * size,
                color,
                slot: 0,
                flip_x: random.integer() & 1 != 0,
                flip_y: random.integer() & 1 != 0,
            });
        }
        Self { particles, random }
    }
    pub fn simulate(&mut self, dt: f32) -> bool {
        let dt = dt.clamp(0., 0.1);
        let drag = sc_world::explosions::pow(0.1, dt);
        let mut active = false;
        for p in &mut self.particles {
            if !p.active {
                continue;
            }
            active = true;
            p.ttl -= dt;
            if p.ttl > 0. {
                p.position =
                    (Vec3::from_array(p.position) + Vec3::from_array(p.velocity) * dt).to_array();
                p.velocity[1] += dt;
                p.velocity = (Vec3::from_array(p.velocity) * drag).to_array();
                p.slot = (3.99 * (2. - p.ttl).clamp(0., 1.)) as usize;
            } else {
                p.active = false;
            }
        }
        !active
    }
}
pub fn uv(slot: usize, flip_x: bool, flip_y: bool) -> [[f32; 2]; 4] {
    let (x, y) = ((slot % 2) as f32, (slot / 2) as f32);
    let (left, right) = if flip_x { (1., 0.) } else { (0., 1.) };
    let (bottom, top) = if flip_y { (0., 1.) } else { (1., 0.) };
    [
        [(x + left) * 0.5, (y + bottom) * 0.5],
        [(x + right) * 0.5, (y + bottom) * 0.5],
        [(x + right) * 0.5, (y + top) * 0.5],
        [(x + left) * 0.5, (y + top) * 0.5],
    ]
}
pub fn verify() -> Result<serde_json::Value, String> {
    use std::io::Read;
    #[derive(Deserialize)]
    struct Source {
        format: String,
        cases: Vec<Case>,
    }
    #[derive(Deserialize)]
    struct Case {
        size: f32,
        position: [f32; 3],
        initial: Vec<Particle>,
        random: u64,
        frames: Vec<Frame>,
        draws: Vec<Draw>,
    }
    #[derive(Deserialize)]
    struct Frame {
        dt: f32,
        done: bool,
        particles: Vec<Particle>,
    }
    #[derive(Deserialize)]
    struct Draw {
        particles: Vec<Particle>,
        vertices: Vec<Vertex>,
    }
    #[derive(Deserialize)]
    struct Vertex {
        p: [f32; 3],
        uv: [f32; 2],
        color: [u8; 4],
    }
    let mut raw = Vec::new();
    flate2::read::GzDecoder::new(&sc_core::test_fixtures::include_fixture_bytes!("death24/kill.json.gz")[..])
        .read_to_end(&mut raw)
        .map_err(|e| e.to_string())?;
    let source: Source = serde_json::from_slice(&raw).map_err(|e| e.to_string())?;
    if source.format != "KILL24/1" {
        return Err("Original kill particle identity".into());
    }
    let (mut frames, mut states, mut vertices) = (0, 0, 0);
    let mut differences = Vec::new();
    let mut max_error = 0_f32;
    for (index, c) in source.cases.iter().enumerate() {
        let mut pool = Pool::new(42, Vec3::from_array(c.position), c.size, c.initial[0].color);
        if pool.particles != c.initial || pool.random.state() != c.random {
            differences.push(format!("constructor {index}"));
        }
        for draw in &c.draws {
            let active: Vec<_> = draw.particles.iter().filter(|p| p.active).collect();
            if draw.vertices.len() != active.len() * 4 {
                differences.push(format!("draw length {index}"));
            }
            for (p, quad) in active.iter().zip(draw.vertices.chunks_exact(4)) {
                let coords = uv(p.slot, p.flip_x, p.flip_y);
                for (k, v) in quad.iter().enumerate() {
                    let corner = [[-1., -1.], [1., -1.], [1., 1.], [-1., 1.]][k];
                    let position = Vec3::from_array(p.position)
                        + Vec3::new(corner[0] * p.size, corner[1] * p.size, 0.);
                    if (position - Vec3::from_array(v.p)).abs().max_element() > 0.000002
                        || coords[k] != v.uv
                        || p.color != v.color
                    {
                        differences.push(format!("draw vertex {index}/{k}"));
                    }
                    vertices += 1;
                }
            }
        }
        for (i, f) in c.frames.iter().enumerate() {
            let done = pool.simulate(f.dt);
            frames += 1;
            for (p, e) in pool.particles.iter().zip(&f.particles) {
                let error = p
                    .position
                    .iter()
                    .chain(&p.velocity)
                    .chain([&p.ttl])
                    .zip(e.position.iter().chain(&e.velocity).chain([&e.ttl]))
                    .map(|(a, b)| (a - b).abs())
                    .fold(0., f32::max);
                max_error = max_error.max(error);
                if (p != e || done != f.done) && differences.len() < 20 {
                    differences.push(format!("case {index} frame {i}: error {error}"));
                }
                states += 1;
            }
        }
    }
    Ok(
        serde_json::json!({"cases":source.cases.len(),"frames":frames,"particle_states":states,"original_draw_vertices":vertices,"maximum_error":max_error,"differences":differences}),
    )
}
#[cfg(test)]
mod tests {
    #[test]
    fn reference_kill_particle_constructor_and_lifetime() {
        let r = super::verify().unwrap();
        std::fs::write(
            sc_core::test_fixtures::workspace_path("validation/death-kill-source-report.json"),
            serde_json::to_string_pretty(&r).unwrap(),
        )
        .unwrap();
        assert_eq!(r["differences"], serde_json::json!([]), "{r}");
    }
}
