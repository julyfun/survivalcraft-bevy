//! Original fifteen-particle burnt debris constructor, collision, byte-color fade and lifetime.
use crate::noise::Random;
use bevy::math::Vec3;
use serde::Deserialize;
#[cfg(test)]
use serde::Serialize;
#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct Particle {
    pub active: bool,
    pub position: [f32; 3],
    pub velocity: [f32; 3],
    pub ttl: f32,
    pub size: f32,
    pub color: [u8; 4],
    pub slot: usize,
}
pub struct Pool {
    pub particles: Vec<Particle>,
    #[cfg(test)]
    pub random: Random,
}
impl Pool {
    pub fn new(seed: u32, position: Vec3, color: [u8; 4]) -> Self {
        let mut random = Random::new(seed);
        let mut particles = Vec::with_capacity(15);
        for _ in 0..15 {
            let offset = Vec3::new(
                -1. + 2. * random.unit(),
                -1. + 2. * random.unit(),
                -1. + 2. * random.unit(),
            );
            let pos = position + 0.5 * offset;
            let ttl = 0.75 + (2. - 0.75) * random.unit();
            let velocity = Vec3::new(
                3. * (-1. + 2. * random.unit()),
                2. * (-1. + 2. * random.unit()),
                3. * (-1. + 2. * random.unit()),
            );
            particles.push(Particle {
                active: true,
                position: pos.to_array(),
                velocity: velocity.to_array(),
                ttl,
                size: 0.5,
                color,
                slot: 8,
            });
        }
        Self {
            particles,
            #[cfg(test)]
            random,
        }
    }
    pub fn simulate(&mut self, dt: f32, mut ray: impl FnMut(Vec3, Vec3) -> Option<usize>) -> bool {
        let dt = dt.clamp(0., 0.1);
        let damping = f64::from(0.04f32).powf(f64::from(dt)) as f32;
        let mut active = false;
        for p in &mut self.particles {
            if !p.active {
                continue;
            }
            active = true;
            p.ttl -= dt;
            if p.ttl > 0. {
                let pos = Vec3::from_array(p.position);
                let mut next = Vec3::new(
                    pos.x + p.velocity[0] * dt,
                    pos.y + p.velocity[1] * dt,
                    pos.z + p.velocity[2] * dt,
                );
                if let Some(face) = ray(pos, next) {
                    next = pos;
                    let axis = [2, 0, 2, 0, 1, 1][face];
                    for i in 0..3 {
                        p.velocity[i] *= if i == axis { -0.1 } else { 0.1 };
                    }
                }
                p.position = next.to_array();
                p.velocity[1] += -10. * dt;
                for v in &mut p.velocity {
                    *v *= damping;
                }
                for c in &mut p.color {
                    *c = (f32::from(*c) * p.ttl.clamp(0., 1.)).clamp(0., 255.) as u8;
                }
                p.slot = (8.99 * (2. - p.ttl).clamp(0., 1.)) as usize;
            } else {
                p.active = false;
            }
        }
        !active
    }
}
/// The original 15-system cap belongs to each view's five-second burn-away batch.
#[derive(Default)]
pub struct Budget {
    batch: Option<u64>,
    count: usize,
}
impl Budget {
    pub fn accept(&mut self, batch: u64, point: Vec3, camera: Vec3) -> bool {
        if self.batch != Some(batch) {
            self.batch = Some(batch);
            self.count = 0;
        }
        if self.count < 15 && crate::explosions::length(point - camera) < 24. {
            self.count += 1;
            true
        } else {
            false
        }
    }
}
#[derive(Default, Serialize)]
#[cfg(test)]
pub struct Report {
    pub cases: usize,
    pub frames: usize,
    pub particle_states: usize,
    pub budget_batches: usize,
    pub differences: Vec<String>,
}
#[cfg(test)]
pub fn verify() -> Result<Report, String> {
    #[derive(Deserialize)]
    struct Ref {
        cases: Vec<Case>,
    }
    #[derive(Deserialize)]
    struct Case {
        name: String,
        position: [f32; 3],
        initial_color: [u8; 4],
        boxes: Vec<[i32; 7]>,
        initial: Vec<Particle>,
        random: u64,
        frames: Vec<Frame>,
    }
    #[derive(Deserialize)]
    struct Frame {
        tick: usize,
        dt: f32,
        finished: bool,
        particles: Vec<Particle>,
    }
    let r: Ref = serde_json::from_reader(flate2::read::GzDecoder::new(
        include_bytes!("../tests/fixtures/worldfire24/debris.json.gz").as_slice(),
    ))
    .map_err(|e| e.to_string())?;
    let mut report = Report::default();
    for c in r.cases {
        report.cases += 1;
        let mut p = Pool::new(42, Vec3::from_array(c.position), c.initial_color);
        if p.random.state() != c.random || p.particles != c.initial {
            report.differences.push(format!("{} constructor", c.name));
        }
        let mut terrain = crate::terrain::Terrain::new(42, true);
        for x in -2..=1 {
            for z in -2..=1 {
                terrain
                    .chunks
                    .insert(bevy::math::IVec2::new(x, z), crate::terrain::Chunk::empty());
            }
        }
        let catalog = crate::catalog::Catalog::load(std::path::Path::new("assets"))
            .map_err(|e| e.to_string())?;
        for (&id, b) in &catalog.blocks {
            terrain.collidable[id as usize] = b.collidable;
        }
        for [x, y, z, xx, yy, zz, v] in c.boxes {
            for x in x..=xx {
                for y in y..=yy {
                    for z in z..=zz {
                        terrain
                            .chunks
                            .get_mut(&crate::terrain::key(bevy::math::IVec3::new(x, y, z)))
                            .unwrap()
                            .set_value(x & 15, y, z & 15, v as u32);
                    }
                }
            }
        }
        for f in c.frames {
            let finished = p.simulate(f.dt, |a, b| {
                crate::raycast::segment(&terrain, a, b).map(|hit| hit.face)
            });
            report.frames += 1;
            report.particle_states += 15;
            if (finished != f.finished || p.particles != f.particles)
                && report.differences.len() < 10
            {
                report.differences.push(format!(
                    "{} frame {}: {:?}",
                    c.name,
                    f.tick,
                    p.particles.iter().zip(&f.particles).find(|(a, b)| a != b)
                ));
            }
        }
    }
    #[derive(Deserialize)]
    struct BudgetRef {
        cases: Vec<BudgetCase>,
    }
    #[derive(Deserialize)]
    struct BudgetCase {
        camera: [f32; 3],
        points: Vec<[i32; 3]>,
        frames: Vec<BudgetFrame>,
    }
    #[derive(Deserialize)]
    struct BudgetFrame {
        batch: u64,
        count: usize,
        sounds: usize,
    }
    let r: BudgetRef =
        serde_json::from_str(include_str!("../tests/fixtures/worldfire24/budget.json"))
            .map_err(|e| e.to_string())?;
    for c in r.cases {
        let mut budget = Budget::default();
        for f in c.frames {
            let count = c
                .points
                .iter()
                .filter(|p| {
                    budget.accept(
                        f.batch,
                        bevy::math::IVec3::from_array(**p).as_vec3(),
                        Vec3::from_array(c.camera),
                    )
                })
                .count();
            let sounds = c
                .points
                .iter()
                .filter(|p| {
                    crate::explosions::length(
                        bevy::math::IVec3::from_array(**p).as_vec3() - Vec3::from_array(c.camera),
                    ) < 16.
                })
                .take(4)
                .count();
            report.budget_batches += 1;
            if count != f.count || sounds != f.sounds {
                report
                    .differences
                    .push(format!("budget {:?} batch {}", c.camera, f.batch));
            }
        }
    }
    Ok(report)
}
#[cfg(test)]
mod tests {
    #[test]
    #[ignore = "requires original imported block metadata"]
    fn original_burnt_debris() {
        let r = super::verify().unwrap();
        assert!(r.differences.is_empty(), "{:?}", r.differences);
    }
}
