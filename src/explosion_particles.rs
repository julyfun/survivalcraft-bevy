//! Original 2000-slot ExplosionParticleSystem, including point aliases after pool replacement.
use crate::noise::Random;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
#[derive(Clone, Default, Debug, Serialize, Deserialize)]
pub struct Particle {
    pub active: bool,
    pub position: [f32; 3],
    pub size: f32,
    pub strength: f32,
    pub slot: u8,
}
pub struct Pool {
    pub particles: Vec<Particle>,
    pub random: Random,
    by_point: BTreeMap<[i32; 3], usize>,
    pub inactive: Vec<usize>,
    empty: bool,
}
impl Pool {
    pub fn new(seed: u32) -> Self {
        Self {
            particles: vec![Particle::default(); 2000],
            random: Random::new(seed),
            by_point: BTreeMap::new(),
            inactive: (0..2000).collect(),
            empty: false,
        }
    }
    pub fn set(&mut self, point: [i32; 3], strength: f32) {
        let index = if let Some(&i) = self.by_point.get(&point) {
            Some(i)
        } else {
            let mut index = self.inactive.pop();
            if index.is_none() {
                for _ in 0..5 {
                    let i = self.random.range(0, 1999) as usize;
                    if strength > self.particles[i].strength {
                        index = Some(i);
                    }
                }
            }
            if let Some(i) = index {
                self.by_point.insert(point, i);
            }
            index
        };
        if let Some(i) = index {
            let p = &mut self.particles[i];
            p.active = true;
            for (axis, &v) in point.iter().enumerate() {
                p.position[axis] = v as f32 + 0.5 + 0.2 * (-1. + 2. * self.random.unit());
            }
            p.size = 0.6 + 0.29999995 * self.random.unit();
            p.strength = strength;
            self.empty = false;
        }
    }
    pub fn simulate(&mut self, dt: f32) {
        if !self.empty {
            self.empty = true;
            for (i, p) in self.particles.iter_mut().enumerate() {
                if p.active {
                    self.empty = false;
                    p.strength -= dt / 2.5;
                    if p.strength > 0. {
                        p.slot = (9. * (1. - p.strength) * 0.6).min(8.) as u8;
                        p.position[1] += 2. * (1. - p.strength - 0.25).max(0.) * dt;
                    } else {
                        p.active = false;
                        self.inactive.push(i);
                    }
                }
            }
        }
    }
}
#[derive(Deserialize)]
#[cfg(test)]
struct Reference {
    groups: Vec<Group>,
}
#[derive(Deserialize)]
#[cfg(test)]
struct Group {
    name: String,
    sets: Vec<[f32; 4]>,
    ticks: usize,
    dt: f32,
    active: Vec<Expected>,
    inactive: Vec<usize>,
    map: Vec<[i32; 4]>,
    random: u64,
    empty: bool,
}
#[derive(Deserialize)]
#[cfg(test)]
struct Expected {
    index: usize,
    position: [f32; 3],
    size: f32,
    strength: f32,
    slot: u8,
}
#[derive(Default, Serialize)]
#[cfg(test)]
pub struct Report {
    pub groups: usize,
    pub sets: usize,
    pub active_states: usize,
    pub differences: Vec<String>,
}
#[cfg(test)]
pub fn verify() -> Result<Report, String> {
    let data: Reference = serde_json::from_reader(flate2::read::GzDecoder::new(
        &include_bytes!("../tests/fixtures/explosion24/particles.json.gz")[..],
    ))
    .map_err(|e| e.to_string())?;
    let mut pool = Pool::new(42);
    let mut report = Report::default();
    for g in data.groups {
        report.groups += 1;
        report.sets += g.sets.len();
        for [x, y, z, strength] in g.sets {
            pool.set([x as i32, y as i32, z as i32], strength);
        }
        for _ in 0..g.ticks {
            pool.simulate(g.dt);
        }
        let active = pool.particles.iter().filter(|p| p.active).count();
        let expected_map: BTreeMap<_, _> = g
            .map
            .into_iter()
            .map(|[x, y, z, i]| ([x, y, z], i as usize))
            .collect();
        if active != g.active.len()
            || pool.inactive != g.inactive
            || pool.by_point != expected_map
            || pool.empty != g.empty
            || pool.random.state() != g.random
        {
            report
                .differences
                .push(format!("{}: pool/RNG/alias state", g.name));
        }
        for p in g.active {
            report.active_states += 1;
            let actual = &pool.particles[p.index];
            if (!actual.active
                || actual.position != p.position
                || actual.size != p.size
                || actual.strength != p.strength
                || actual.slot != p.slot)
                && report.differences.len() < 10
            {
                report
                    .differences
                    .push(format!("{} index {}: {:?}", g.name, p.index, actual));
            }
        }
    }
    Ok(report)
}
#[cfg(test)]
mod tests {
    #[test]
    fn original_explosion_particle_pool_replacement_and_animation() {
        let r = super::verify().unwrap();
        std::fs::write(
            "validation/explosion24-particles-report.json",
            serde_json::to_vec_pretty(&r).unwrap(),
        )
        .unwrap();
        assert!(r.differences.is_empty(), "{:?}", r.differences);
    }
}
