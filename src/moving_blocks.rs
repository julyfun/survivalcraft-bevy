//! Kinematic block sets, independent of the policy that decides what starts moving.
//! Only LooseColumn is enabled. Future structure support belongs in another policy.
use bevy::math::{IVec3, Vec3};
use serde::{Deserialize, Serialize};
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Kind {
    LooseColumn,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Block {
    pub offset: [i32; 3],
    pub value: u32,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Set {
    pub id: u64,
    pub kind: Kind,
    pub position: [f32; 3],
    pub start: [f32; 3],
    pub target: [f32; 3],
    pub speed: f32,
    pub acceleration: f32,
    pub drag: f32,
    pub velocity: [f32; 3],
    pub blocks: Vec<Block>,
}
fn length(v: Vec3) -> f32 {
    f64::from(v.x * v.x + v.y * v.y + v.z * v.z).sqrt() as f32
}
impl Set {
    pub fn advance(&mut self, dt: f32) -> bool {
        self.speed += self.acceleration * dt;
        if self.drag != 0. {
            self.speed *= f64::from(1. - self.drag).powf(f64::from(dt)) as f32;
        }
        let delta = Vec3::from_array(self.target) - Vec3::from_array(self.position);
        let distance = length(delta);
        let maximum = if dt > 0. { 0.95 / dt } else { 0. };
        let speed = self.speed.min(maximum);
        if speed * dt >= distance {
            self.position = self.target;
            self.velocity = [0.; 3];
            true
        } else {
            let velocity = (speed / distance) * delta;
            self.velocity = velocity.to_array();
            self.position = (Vec3::from_array(self.position) + velocity * dt).to_array();
            false
        }
    }
    pub fn bounds(&self, fill_cells: bool) -> (Vec3, Vec3) {
        let mut lo = IVec3::splat(i32::MAX);
        let mut hi = IVec3::splat(i32::MIN);
        for block in &self.blocks {
            let p = IVec3::from_array(block.offset);
            lo = lo.min(p);
            hi = hi.max(p + IVec3::ONE);
        }
        let p = Vec3::from_array(self.position);
        let (a, b) = (p + lo.as_vec3(), p + hi.as_vec3());
        if fill_cells {
            (a.floor(), b.ceil())
        } else {
            (a, b)
        }
    }
    pub fn anchor(&self) -> IVec3 {
        IVec3::from_array(std::array::from_fn(|i| {
            if self.velocity[i] > 0. {
                self.position[i].floor() as i32
            } else {
                self.position[i].ceil() as i32
            }
        }))
    }
    pub fn snap_stop(&mut self) {
        for i in 0..3 {
            let direction = self.target[i] - self.position[i];
            if direction < 0. {
                self.position[i] = self.position[i].ceil();
            } else if direction > 0. {
                self.position[i] = self.position[i].floor();
            }
        }
        self.velocity = [0.; 3];
    }
    pub fn valid(&self) -> bool {
        self.id > 0
            && self.blocks.len() <= 256
            && !self.blocks.is_empty()
            && self
                .position
                .iter()
                .chain(self.start.iter())
                .chain(self.target.iter())
                .all(|v| v.is_finite() && v.abs() < 8_000_000.)
            && self.speed.is_finite()
            && self.speed >= 0.
            && self.acceleration == 10.
            && self.drag == 0.7
            && self.velocity.iter().all(|v| v.is_finite())
            && self.start[0] == self.position[0]
            && self.start[2] == self.position[2]
            && self.target[0] == self.start[0]
            && self.target[2] == self.start[2]
            && self.start.iter().all(|v| v.fract() == 0.)
            && self.start[1] > 0.
            && self.start[1] + self.blocks.len() as f32 <= 256.
            && self.position[1] <= self.start[1]
            && self.position[1] >= self.target[1]
            && self.target[1] == -(self.blocks.len() as f32) - 1.
            && self.blocks.iter().enumerate().all(|(i, b)| {
                b.offset == [0, i as i32, 0]
                    && matches!(b.value & 1023, 6 | 7)
                    && b.value & 0x3c00 == 0
            })
    }
}
pub fn intersects(a: (Vec3, Vec3), b: (Vec3, Vec3)) -> bool {
    a.1.cmpgt(b.0).all() && a.0.cmplt(b.1).all()
}
#[derive(Clone, Debug)]
pub struct Collider {
    pub min: Vec3,
    pub max: Vec3,
    pub velocity: Vec3,
    pub value: u32,
}
#[derive(Default)]
pub struct Space {
    chunks: std::collections::HashMap<bevy::math::IVec2, Vec<Collider>>,
}
impl Space {
    pub fn in_box(&self, min: Vec3, max: Vec3) -> impl Iterator<Item = &Collider> {
        let lo = crate::terrain::key(min.floor().as_ivec3());
        let hi = crate::terrain::key(max.floor().as_ivec3());
        (lo.x..=hi.x).flat_map(move |x| {
            (lo.y..=hi.y).flat_map(move |z| {
                self.chunks
                    .get(&bevy::math::IVec2::new(x, z))
                    .into_iter()
                    .flatten()
            })
        })
    }
}
pub fn colliders(sets: &[Set]) -> Space {
    colliders_from(sets)
}
pub fn colliders_from<'a>(sets: impl IntoIterator<Item = &'a Set>) -> Space {
    let mut space = Space::default();
    for c in sets.into_iter().flat_map(|s| {
        s.blocks.iter().map(|b| {
            let p = Vec3::from_array(s.position) + IVec3::from_array(b.offset).as_vec3();
            Collider {
                min: p,
                max: p + Vec3::ONE,
                velocity: Vec3::from_array(s.velocity),
                value: b.value,
            }
        })
    }) {
        let lo = crate::terrain::key(c.min.floor().as_ivec3());
        let hi = crate::terrain::key((c.max - Vec3::splat(0.0001)).floor().as_ivec3());
        for x in lo.x..=hi.x {
            for z in lo.y..=hi.y {
                space
                    .chunks
                    .entry(bevy::math::IVec2::new(x, z))
                    .or_default()
                    .push(c.clone());
            }
        }
    }
    space
}
#[derive(Default, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct State {
    pub next: u64,
    pub sets: Vec<Set>,
    pub pending: std::collections::BTreeSet<[i32; 3]>,
    #[serde(skip)]
    pub revision: u64,
    #[serde(skip)]
    pub retired: Vec<(u64, Set)>,
}
impl State {
    pub fn populated(&self) -> bool {
        self.next != 0 || !self.pending.is_empty()
    }
    pub fn valid(&self) -> bool {
        let mut seen = std::collections::BTreeSet::new();
        self.next < u64::MAX
            && self
                .sets
                .iter()
                .all(|s| s.valid() && s.id <= self.next && seen.insert(s.id))
            && self.pending.iter().all(|p| (1..256).contains(&p[1]))
    }
}
