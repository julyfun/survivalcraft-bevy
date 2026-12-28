//! Kinematic block sets, independent of the policy that decides what starts moving.
use bevy::math::{IVec3, Vec3};
use sc_electric::piston;
use serde::{Deserialize, Serialize};
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum Kind {
    LooseColumn,
    Piston {
        base: [i32; 3],
        smoothness: [f32; 2],
    },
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
pub fn piston_path(base: IVec3, normal: IVec3, length: i32, target: i32) -> (Vec3, Vec3) {
    let inset = normal.as_vec3() * 0.01;
    let mut start = base.as_vec3();
    let mut end = (base + normal * (target - length)).as_vec3();
    if target > length {
        start += inset;
    }
    if target == 0 {
        end += inset;
    }
    (start, end)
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
        let scale = match self.kind {
            Kind::LooseColumn => 1.,
            Kind::Piston {
                smoothness: [start, stop],
                ..
            } => {
                let ramp = |distance: f32, span: f32| {
                    if span > 0. {
                        ((distance + 0.05) / span).min(1.)
                    } else {
                        1.
                    }
                };
                let traveled = length(Vec3::from(self.position) - Vec3::from(self.start));
                ramp(traveled, start) * ramp(distance, stop)
            }
        };
        let speed = (self.speed * scale).min(maximum);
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
            && self.velocity.iter().all(|v| v.is_finite())
            && match self.kind {
                Kind::LooseColumn => self.valid_column(),
                Kind::Piston { base, smoothness } => self.valid_piston(base, smoothness),
            }
    }
    pub fn update_shaft(&mut self) {
        let Kind::Piston { base, .. } = self.kind else {
            return;
        };
        // Keep the head and payload stable while resizing the trailing shaft.
        let head = &self.blocks[0];
        let face = piston::head_face(head.value);
        let normal = crate::block_updates::NORMALS[face as usize];
        let offset = IVec3::from(head.offset);
        let count = self.shaft_count(base.into(), normal);
        let Some(mode) = piston::head_mode(head.value) else {
            return;
        };
        let shaft = piston::head_value(mode, face, true);
        let first = self.blocks.partition_point(|b| b.value != shaft);
        let size = first + count;
        self.blocks.truncate(size);
        while self.blocks.len() < size {
            let i = (self.blocks.len() - first + 1) as i32;
            self.blocks.push(Block {
                offset: (offset - normal * i).to_array(),
                value: shaft,
            });
        }
    }

    fn shaft_count(&self, base: IVec3, normal: IVec3) -> usize {
        let travel = (Vec3::from(self.position) - base.as_vec3()).dot(normal.as_vec3());
        let length = IVec3::from(self.blocks[0].offset).dot(normal);
        (travel.ceil() as i32 + length - 1).clamp(0, 7) as usize
    }
    fn valid_piston(&self, base: [i32; 3], smoothness: [f32; 2]) -> bool {
        let head = &self.blocks[0];
        let face = piston::head_face(head.value);
        let Some(&normal) = crate::block_updates::NORMALS.get(face as usize) else {
            return false;
        };
        let Some(mode) = piston::head_mode(head.value) else {
            return false;
        };
        let offset = IVec3::from(head.offset);
        let shaft = piston::head_value(mode, face, true);
        let count = self.blocks.partition_point(|b| b.value != shaft);
        let origin = IVec3::from(base).as_vec3();
        let axis = normal.as_vec3();
        let travel = |p: [f32; 3]| (Vec3::from(p) - origin).dot(axis);
        if !(0..=8).any(|i| normal * i == offset) {
            return false;
        }
        let length = offset.as_vec3().dot(axis);
        let target = (length + travel(self.target)).round();
        let current = length + travel(self.position);
        sc_core::is_valid_y(base[1])
            && base.iter().all(|v| v.unsigned_abs() < 8_000_000)
            && self.acceleration == 0.
            && self.drag == 0.
            && (0..4)
                .any(|i| piston::speed_params(i) == (self.speed, (smoothness[0], smoothness[1])))
            && (0. ..=8.).contains(&target)
            && target != length
            && (length.min(target)..=length.max(target)).contains(&current)
            && piston_path(base.into(), normal, length as i32, target as i32)
                == (Vec3::from(self.start), Vec3::from(self.target))
            && head.value == piston::head_value(mode, face, false)
            && (Vec3::from(self.position) - origin).cross(axis) == Vec3::ZERO
            && self.blocks.len() == count + self.shaft_count(base.into(), normal)
            && (1..=9).contains(&count)
            && self.blocks.iter().enumerate().all(|(i, block)| {
                if i < count {
                    block.value & 1023 != 0
                        && block.value & 0x3c00 == 0
                        && (i == 0 || block.value & 1023 != piston::HEAD_BLOCK_ID)
                        && block.offset == (offset + normal * i as i32).to_array()
                } else {
                    block.value == shaft
                        && block.offset == (offset - normal * (i - count + 1) as i32).to_array()
                }
            })
    }
    fn valid_column(&self) -> bool {
        self.acceleration == 10.
            && self.drag == 0.7
            && self.start[0] == self.position[0]
            && self.start[2] == self.position[2]
            && self.target[0] == self.start[0]
            && self.target[2] == self.start[2]
            && self.start.iter().all(|v| v.fract() == 0.)
            && self.start[1] > 0.
            && self.start[1] + self.blocks.len() as f32 <= sc_core::WORLD_HEIGHT as f32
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
        let hi = crate::terrain::key(c.max.ceil().as_ivec3() - IVec3::ONE);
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
    pub fn valid(&self) -> bool {
        let mut seen = std::collections::BTreeSet::new();
        self.next < u64::MAX
            && self
                .sets
                .iter()
                .all(|s| s.valid() && s.id <= self.next && seen.insert(s.id))
            && self
                .pending
                .iter()
                .all(|p| (1..sc_core::WORLD_HEIGHT).contains(&p[1]))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn motion(speed: u8) -> Set {
        let (speed, (start, stop)) = piston::speed_params(speed);
        Set {
            id: 1,
            kind: Kind::Piston {
                base: [0, 70, 0],
                smoothness: [start, stop],
            },
            start: [0.01, 70., 0.],
            position: [0.01, 70., 0.],
            target: [8., 70., 0.],
            speed,
            acceleration: 0.,
            drag: 0.,
            velocity: [0.; 3],
            blocks: vec![Block {
                offset: [0; 3],
                value: piston::head_value(piston::PistonMode::Pushing, 1, false),
            }],
        }
    }

    #[test]
    fn moving_piston_speed_ramps_and_step_limit() {
        let mut last = 0;
        for speed in 0..4 {
            let mut set = motion(speed);
            assert!(set.valid());
            let mut frames = 1;
            set.advance(0.02);
            let initial = set.velocity[0];
            assert!(initial > 0.);
            assert_eq!(initial < set.speed, speed != 0);
            while !set.advance(0.02) {
                frames += 1;
                assert!(frames < 400);
            }
            assert!(frames > last);
            last = frames;
            assert_eq!(set.velocity, [0.; 3]);
            set.position[0] = 7.9;
            set.advance(0.01);
            assert!(set.velocity[0] < set.speed);
            set.position[0] = 3.;
            set.advance(1.);
            assert!((set.position[0] - 3.95).abs() < 1e-5);
        }
    }

    #[test]
    fn moving_piston_rejects_invalid_motion_and_oversized_payloads() {
        let mut set = motion(2);
        for (base, smoothness) in [
            ([0, sc_core::WORLD_HEIGHT, 0], [0.; 2]),
            ([0, 70, 0], [0., -1.]),
            ([0, 70, 0], [f32::NAN, 0.]),
        ] {
            set.kind = Kind::Piston { base, smoothness };
            assert!(!set.valid());
        }
        let mut set = motion(2);
        assert!(
            !Set {
                speed: -1.,
                ..motion(2)
            }
            .valid()
        );
        assert!(
            !Set {
                drag: 0.7,
                ..motion(2)
            }
            .valid()
        );
        assert!(
            !Set {
                acceleration: 10.,
                ..motion(2)
            }
            .valid()
        );
        set.position[0] = 2.;
        assert!(!set.valid());
        set.position[0] = -1.;
        assert!(!set.valid());
        set.position = set.start;
        set.target[0] = 1.5;
        assert!(!set.valid());
        set.target[0] = 8.;
        set.blocks.resize(17, set.blocks[0].clone());
        assert!(!set.valid());
        set.blocks.clear();
        assert!(!set.valid());
    }

    #[test]
    fn moving_space_indexes_negative_and_cross_chunk_offsets() {
        let mut set = motion(0);
        set.position = [16.5, 70., -16.5];
        set.blocks[0].offset = [-1, 2, 0];
        let space = colliders(&[set]);
        for x in [15., 16.] {
            for z in [-17., -16.] {
                let p = Vec3::new(x, 72., z);
                let c = space.in_box(p, p + Vec3::splat(0.9)).next().unwrap();
                assert_eq!(c.min, Vec3::new(15.5, 72., -16.5));
            }
        }
    }
}
