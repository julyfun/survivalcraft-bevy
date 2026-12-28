//! Original ordinary block-fragment constructor and terrain-colliding visual pool.
use sc_core::noise::Random;
use bevy::math::Vec3;
use serde::{Deserialize, Serialize};
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
pub struct Particle {
    pub active: bool,
    pub position: [f32; 3],
    pub velocity: [f32; 3],
    pub ttl: f32,
    pub size: f32,
    pub color: [u8; 4],
    pub slot: i32,
}
#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq)]
pub struct Spec {
    pub strength: f32,
    pub scale: f32,
    pub color: [u8; 4],
    pub slot: i32,
}
/// A server-authorized visual burst. This cannot be constructed by client intents.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
pub struct Emission {
    pub id: u64,
    pub value: u32,
    pub position: [f32; 3],
    pub at: f64,
    pub seed: u32,
    pub spec: Spec,
}
#[derive(Clone, Debug)]
pub struct Request {
    pub value: u32,
    pub position: [f32; 3],
    pub strength: f32,
}
pub struct Pool {
    pub particles: Vec<Particle>,
    pub random: Random,
}
pub fn light(value: u8, brightness: f32) -> f32 {
    let floor = 0.1 * brightness;
    let amount = f64::from(f32::from(value) / 15.).powf(1.25) as f32;
    (floor + (1. - floor) * amount).clamp(0., 1.)
}
impl Pool {
    pub fn new(seed: u32, position: Vec3, spec: Spec, lighting: f32) -> Self {
        let mut random = Random::new(seed);
        let mut color = spec
            .color
            .map(|c| (f32::from(c) * lighting).clamp(0., 255.) as u8);
        color[3] = 255;
        let root = f64::from(spec.strength).sqrt() as f32;
        let mut particles = Vec::new();
        for _ in 0..(50. * spec.strength) as i32 {
            let vector = Vec3::new(
                -1. + 2. * random.unit(),
                -1. + 2. * random.unit(),
                -1. + 2. * random.unit(),
            );
            let point = position + (spec.strength * 0.45) * vector;
            let shade = 0.7 + (1. - 0.7) * random.unit();
            let mut tint = color;
            for c in &mut tint[..3] {
                *c = (f32::from(*c) * shade).clamp(0., 255.) as u8;
            }
            let size = root * spec.scale * (0.05 + (0.06 - 0.05) * random.unit());
            let ttl = root * (1. + (3. - 1.) * random.unit());
            let velocity = (root * 2.)
                * (vector + Vec3::new(-0.2 + 0.4 * random.unit(), 0.6, -0.2 + 0.4 * random.unit()));
            let slot = spec.slot % 16 * 2
                + random.range(0, 1)
                + 32 * (spec.slot / 16 * 2 + random.range(0, 1));
            particles.push(Particle {
                active: true,
                position: point.to_array(),
                velocity: velocity.to_array(),
                ttl,
                size,
                color: tint,
                slot,
            });
        }
        Self { particles, random }
    }
    pub fn simulate(&mut self, dt: f32, mut ray: impl FnMut(Vec3, Vec3) -> Option<usize>) -> bool {
        let dt = dt.clamp(0., 0.1);
        let damping = f64::from(0.1f32).powf(f64::from(dt)) as f32;
        let mut active = false;
        for p in &mut self.particles {
            if !p.active {
                continue;
            }
            active = true;
            p.ttl -= dt;
            if p.ttl > 0. {
                let position = Vec3::from_array(p.position);
                let mut next = position + Vec3::from_array(p.velocity) * dt;
                if let Some(face) = ray(position, next) {
                    next = position;
                    let axis = [2, 0, 2, 0, 1, 1][face];
                    for (i, v) in p.velocity.iter_mut().enumerate() {
                        *v *= if i == axis { -0.25 } else { 0.25 };
                    }
                }
                p.position = next.to_array();
                p.velocity[1] += -9.81 * dt;
                for v in &mut p.velocity {
                    *v *= damping;
                }
                for c in &mut p.color {
                    *c = (f32::from(*c) * p.ttl.clamp(0., 1.)).clamp(0., 255.) as u8;
                }
            } else {
                p.active = false;
            }
        }
        !active
    }
}
pub fn ray(world: &crate::terrain::Terrain, a: Vec3, b: Vec3) -> Option<usize> {
    crate::raycast::segment_matching(world, a, b, |v| {
        world.collidable[(v & 1023) as usize] && !crate::block_properties::is_leaf(v)
    })
    .map(|h| h.face)
}
