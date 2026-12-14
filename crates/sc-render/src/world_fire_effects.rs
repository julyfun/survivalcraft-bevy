//! Source world flame lifecycle: campfires drain old pools, furnaces remove immediately.
use crate::campfire_particles::Pool;
use bevy::math::{IVec3, Vec3};
use sc_world::protocol::TrailView;
use std::collections::BTreeMap;
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    Campfire(u32),
    Furnace,
    Torch(u32),
    JackOLantern,
    WickerLamp,
    Fuse(u32),
    Trail(u64),
}
pub struct Emitter {
    pub point: [i32; 3],
    pub kind: Kind,
    pub serial: u64,
    pub pool: Pool,
    pub drawable: bool,
}
#[derive(Default)]
pub struct Emitters {
    pub items: Vec<Emitter>,
    next: u64,
}
fn fuse_offset(value: u32) -> Vec3 {
    sc_world::shapes::boxes(value)
        .first()
        .map_or(Vec3::splat(0.5), |b| {
            Vec3::new((b[0] + b[3]) * 0.5, b[4], (b[2] + b[5]) * 0.5)
        })
}
fn trail_size(size: f32) -> f32 {
    (size * 0.45).clamp(0.1, 0.22)
}
impl Emitters {
    pub fn clear(&mut self) {
        self.items.clear();
    }
    pub fn sync(&mut self, cells: &BTreeMap<[i32; 3], Kind>) {
        self.items.retain_mut(|e| {
            if matches!(e.kind, Kind::Trail(_)) {
                return true;
            }
            if cells.get(&e.point) != Some(&e.kind) {
                if !matches!(e.kind, Kind::Campfire(_)) {
                    return false;
                }
                e.pool.stopped = true;
            }
            true
        });
        let active: std::collections::BTreeSet<_> = self
            .items
            .iter()
            .filter(|e| !e.pool.stopped && !matches!(e.kind, Kind::Trail(_)))
            .map(|e| e.point)
            .collect();
        for (&point, &kind) in cells {
            if active.contains(&point) {
                continue;
            }
            let (offset, size, distance) = match kind {
                Kind::Campfire(data) => (
                    Vec3::new(0.5, 0.15, 0.5),
                    0.2 + (0.5 - 0.2) * (data as f32 / 15.),
                    256.,
                ),
                Kind::Furnace => (Vec3::new(0.5, 0.2, 0.5), 0.15, 16.),
                Kind::Torch(data) => (
                    match data {
                        0 => Vec3::new(0.5, 0.58, 0.27),
                        1 => Vec3::new(0.27, 0.58, 0.5),
                        2 => Vec3::new(0.5, 0.58, 0.73),
                        3 => Vec3::new(0.73, 0.58, 0.5),
                        _ => Vec3::new(0.5, 0.53, 0.5),
                    },
                    0.15,
                    32.,
                ),
                Kind::JackOLantern => (Vec3::new(0.5, 0.1, 0.5), 0.1, 32.),
                Kind::WickerLamp => (Vec3::new(0.5, 0.2, 0.5), 0.2, 32.),
                Kind::Fuse(value) => (fuse_offset(value), 0.15, 32.),
                Kind::Trail(_) => continue,
            };
            let serial = self.next;
            self.next += 1;
            let mut pool = Pool::new(
                9217 ^ serial as u32,
                IVec3::from_array(point).as_vec3() + offset,
                size,
            );
            pool.distance = distance;
            self.items.push(Emitter {
                point,
                kind,
                serial,
                pool,
                drawable: false,
            });
        }
    }
    pub fn sync_trails(&mut self, trails: &[TrailView]) {
        let mut remaining: std::collections::HashMap<u64, &TrailView> =
            trails.iter().map(|t| (t.id, t)).collect();
        for e in &mut self.items {
            if let Kind::Trail(id) = e.kind
                && !e.pool.stopped
            {
                if let Some(t) = remaining.remove(&id) {
                    e.pool.position = Vec3::from_array(t.position);
                    e.pool.size = trail_size(t.size);
                } else {
                    e.pool.stopped = true;
                }
            }
        }
        for t in remaining.into_values() {
            let serial = self.next;
            self.next += 1;
            let mut pool = Pool::new(
                9217 ^ serial as u32,
                Vec3::from_array(t.position),
                trail_size(t.size),
            );
            pool.particles.resize_with(32, Default::default);
            pool.distance = 64.;
            pool.rate = 25.;
            self.items.push(Emitter {
                point: [0; 3],
                kind: Kind::Trail(t.id),
                serial,
                pool,
                drawable: false,
            });
        }
    }
}
