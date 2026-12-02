//! Original neighbor-triggered sand/gravel column policy. Never scans idle terrain.
use crate::{
    authority::Core,
    moving_blocks::{Block, Kind, Set, intersects},
};
use bevy::math::{IVec3, Vec3};
pub fn loose(value: u32) -> bool {
    matches!(value & 1023, 6 | 7)
}
pub fn support(value: u32) -> bool {
    let id = value & 1023;
    if id == 0 {
        return false;
    }
    // Original upside-down closed trapdoors, the explicit 238 exception and Soil.
    if matches!(id, 83 | 84) {
        let data = value >> 14;
        return data & 8 != 0 && data & 4 == 0;
    }
    id == 238 || id == 168 || !crate::ladders::face_transparent(value, 4).unwrap_or(true)
}
pub fn destructible(value: u32) -> bool {
    let id = value & 1023;
    if matches!(id, 83 | 84) {
        let data = value >> 14;
        if data & 8 != 0 && data & 4 != 0 {
            return false;
        }
    }
    crate::fluids::max_level(id as u16).is_none()
}
impl Core {
    fn loose_enabled(&self) -> bool {
        self.world_settings
            .as_ref()
            .is_none_or(|s| s.environment == 0)
    }
    pub(crate) fn notify_loose(&mut self, p: IVec3) {
        if !self.loose_enabled() {
            return;
        }
        for d in [
            IVec3::X,
            IVec3::NEG_X,
            IVec3::Y,
            IVec3::NEG_Y,
            IVec3::Z,
            IVec3::NEG_Z,
        ] {
            let q = p + d;
            if q.y > 0 && q.y < 256 && loose(self.world.value(q)) {
                self.moving.pending.insert(q.to_array());
            }
        }
    }
    pub(crate) fn update_moving_blocks(&mut self) {
        // Bounded event processing; supported or untouched columns have no tick work.
        for _ in 0..256 {
            let Some(point) = self.moving.pending.pop_first() else {
                break;
            };
            let p = IVec3::from_array(point);
            if !self.loose_enabled()
                || !loose(self.world.value(p))
                || support(self.world.value(p - IVec3::Y))
            {
                continue;
            }
            let mut blocks = Vec::new();
            for y in p.y..256 {
                let value = self.world.value(IVec3::new(p.x, y, p.z));
                if !loose(value) {
                    break;
                }
                blocks.push(Block {
                    offset: [0, y - p.y, 0],
                    value,
                });
            }
            let set = Set {
                id: self.moving.next + 1,
                kind: Kind::LooseColumn,
                position: p.as_vec3().to_array(),
                start: p.as_vec3().to_array(),
                target: [p.x as f32, -(blocks.len() as f32) - 1., p.z as f32],
                speed: 0.,
                acceleration: 10.,
                drag: 0.7,
                velocity: [0.; 3],
                blocks,
            };
            if self
                .moving
                .sets
                .iter()
                .any(|other| intersects(set.bounds(true), other.bounds(true)))
            {
                continue;
            }
            self.moving.next = set.id;
            self.moving.revision += 1;
            let points: Vec<_> = set
                .blocks
                .iter()
                .map(|b| p + IVec3::from_array(b.offset))
                .collect();
            self.moving.sets.push(set);
            for p in points {
                self.edit(p, 0);
            }
        }
        let mut sets = std::mem::take(&mut self.moving.sets);
        let mut stopped = std::collections::BTreeSet::new();
        for index in 0..sets.len() {
            let (lo, _) = sets[index].bounds(false);
            if !self
                .world
                .chunks
                .contains_key(&crate::terrain::key(lo.floor().as_ivec3()))
            {
                continue;
            }
            let reached = sets[index].advance(self.sim_dt);
            let mut stop = sets.iter().enumerate().any(|(other, s)| {
                index != other && intersects(sets[index].bounds(true), s.bounds(true))
            });
            let (lo, hi) = sets[index].bounds(false);
            let (lo, hi) = (lo.floor().as_ivec3(), hi.ceil().as_ivec3());
            for x in lo.x..hi.x {
                for z in lo.z..hi.z {
                    for y in lo.y..hi.y {
                        let p = IVec3::new(x, y, z);
                        let value = self.world.value(p);
                        if value & 1023 == 0 {
                            continue;
                        }
                        if support(value) {
                            stop = true;
                        } else if destructible(value) {
                            self.destroy(p, 0);
                        }
                    }
                }
            }
            if stop {
                sets[index].snap_stop();
            }
            if stop || reached {
                let set = &sets[index];
                let p = Vec3::from_array(set.position).round().as_ivec3();
                for b in &set.blocks {
                    self.destroy(p + IVec3::from_array(b.offset), b.value);
                }
                self.falling_impact_sound(set.blocks[0].value, Vec3::from_array(set.position));
                self.moving.retired.push((self.tick, set.clone()));
                stopped.insert(set.id);
                self.save_requested = true;
            }
        }
        if !sets.is_empty() {
            self.moving.revision += 1;
        }
        self.moving.sets = sets
            .into_iter()
            .filter(|s| !stopped.contains(&s.id))
            .collect();
        self.moving
            .retired
            .retain(|(tick, _)| self.tick.saturating_sub(*tick) < 120);
        self.world.moving = crate::moving_blocks::colliders(&self.moving.sets);
    }
}
