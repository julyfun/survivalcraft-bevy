//! Original eight-metre spatial areas, with stable registration order inside each area.
use crate::locomotion::BodyId;
use bevy::math::{IVec2, Vec3};
use serde::{Deserialize, Serialize};
#[derive(Default, Clone, Serialize, Deserialize)]
pub struct BodySpace {
    areas: Vec<Area>,
}
#[derive(Clone, Serialize, Deserialize)]
struct Area {
    key: [i32; 2],
    members: Vec<BodyId>,
}
fn key(position: Vec3) -> [i32; 2] {
    [
        (position.x / 8.).floor() as i32,
        (position.z / 8.).floor() as i32,
    ]
}
impl BodySpace {
    pub fn valid(&self) -> bool {
        let mut seen = std::collections::BTreeSet::new();
        self.areas.windows(2).all(|w| w[0].key < w[1].key)
            && self
                .areas
                .iter()
                .all(|a| !a.members.is_empty() && a.members.iter().all(|id| seen.insert(*id)))
    }
    pub fn update(&mut self, id: BodyId, position: Vec3) {
        let next = key(position);
        if self
            .areas
            .iter()
            .any(|a| a.key == next && a.members.contains(&id))
        {
            return;
        }
        self.remove(id);
        if let Some(area) = self.areas.iter_mut().find(|a| a.key == next) {
            area.members.push(id);
        } else {
            self.areas.push(Area {
                key: next,
                members: vec![id],
            });
            self.areas.sort_by_key(|a| a.key);
        }
    }
    pub fn remove(&mut self, id: BodyId) {
        for area in &mut self.areas {
            area.members.retain(|v| *v != id);
        }
        self.areas.retain(|a| !a.members.is_empty());
    }
    pub fn retain(&mut self, mut keep: impl FnMut(BodyId) -> bool) {
        for area in &mut self.areas {
            area.members.retain(|v| keep(*v));
        }
        self.areas.retain(|a| !a.members.is_empty());
    }
    pub fn all_ids(&self) -> Vec<BodyId> {
        self.areas
            .iter()
            .flat_map(|a| a.members.iter().copied())
            .collect()
    }
    pub fn nearby(&self, position: Vec3) -> Vec<BodyId> {
        self.around(position, 4.)
    }
    pub fn around(&self, position: Vec3, range: f32) -> Vec<BodyId> {
        let lo = IVec2::from_array(key(position - Vec3::splat(range)));
        let hi = IVec2::from_array(key(position + Vec3::splat(range)));
        self.areas
            .iter()
            .filter(|a| {
                let k = IVec2::from_array(a.key);
                k.cmpge(lo).all() && k.cmple(hi).all()
            })
            .flat_map(|a| a.members.iter().copied())
            .collect()
    }
}
