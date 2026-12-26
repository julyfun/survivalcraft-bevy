//! Natural creature spawn and population scheduling.
//! World ownership and entity allocation remain behind the authority interface.
use crate::{
    natural_groups::{self, World as GroupWorld},
    natural_spawn as rules,
};
use sc_core::noise::Random;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
#[derive(Clone, Debug, PartialEq)]
pub struct Descriptor {
    pub template: String,
    pub position: [f32; 3],
    pub constant: bool,
}
#[derive(Clone, Debug)]
pub struct Spawn {
    pub id: u64,
    pub descriptor: Descriptor,
}
pub trait World: GroupWorld {
    fn age(&self) -> f64;
    fn cameras(&self) -> Vec<[f32; 3]>;
    fn players(&self) -> Vec<[f32; 3]>;
    fn count(&self, constant: bool, area: Option<([f32; 2], [f32; 2])>) -> usize;
    /// Only AutoDespawn entities which are not already despawning.
    fn spawns(&self) -> Vec<Spawn>;
    fn despawn(&mut self, id: u64);
}
#[derive(Default, Clone, Debug)]
pub struct Chunk {
    pub spawned: bool,
    pub visited: Option<f64>,
    pub stored: Vec<Descriptor>,
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SavedChunk {
    pub key: [i32; 2],
    pub spawned: bool,
    pub visited: f64,
    pub data: String,
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Saved {
    pub random: Random,
    pub respawn_random: Random,
    pub chunks: Vec<SavedChunk>,
}
pub struct State {
    pub random: Random,
    pub respawn_random: Random,
    pub continue_on_dense: bool,
    pub chunks: BTreeMap<[i32; 2], Chunk>,
    pub next: [f64; 4],
    pub new_chunks: Vec<[i32; 2]>,
    pub spawn_chunks: Vec<[i32; 2]>,
}
fn key(p: [f32; 3]) -> [i32; 2] {
    [(p[0].floor() as i32) >> 4, (p[2].floor() as i32) >> 4]
}
fn inside(p: [f32; 3], a: [f32; 2], b: [f32; 2]) -> bool {
    p[0] >= a[0] && p[0] <= b[0] && p[2] >= a[1] && p[2] <= b[1]
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Work {
    None,
    Manage,
    Lighting,
}
#[derive(Debug, PartialEq)]
enum Candidate {
    Original(usize),
    Extra(usize),
}

impl Candidate {
    fn spawn(self, w: &mut impl World, random: &mut Random, p: [i32; 3]) -> usize {
        match self {
            Self::Original(i) => natural_groups::spawn_kind(w, random, i, p),
            Self::Extra(i) => {
                let entry = w.extra_spawns()[i].clone();
                natural_groups::spawn_extra(w, random, &entry, p)
            }
        }
    }
}

impl State {
    pub fn new(seed: u32) -> Self {
        Self {
            random: Random::new(seed ^ 0x4353504e),
            respawn_random: Random::new(seed ^ 0x53504157),
            continue_on_dense: false,
            chunks: BTreeMap::new(),
            next: [1.; 4],
            new_chunks: Vec::new(),
            spawn_chunks: Vec::new(),
        }
    }
    pub fn load(saved: Saved) -> Result<Self, String> {
        if saved.random.state() == 0 || saved.respawn_random.state() == 0 {
            return Err("Invalid saved natural random state".into());
        }
        let mut s = Self::new(0);
        s.random = saved.random;
        s.respawn_random = saved.respawn_random;
        for c in saved.chunks {
            if !c.visited.is_finite() {
                return Err("Invalid saved natural visit time".into());
            }
            let chunk = Chunk {
                spawned: c.spawned,
                visited: Some(c.visited),
                stored: decode(&c.data)?,
            };
            if s.chunks.insert(c.key, chunk).is_some() {
                return Err("Duplicate saved natural chunk".into());
            }
        }
        Ok(s)
    }
    pub fn save(&self) -> Saved {
        Saved {
            random: self.random.clone(),
            respawn_random: self.respawn_random.clone(),
            chunks: self
                .chunks
                .iter()
                .filter_map(|(&key, c)| {
                    c.visited.map(|visited| SavedChunk {
                        key,
                        spawned: c.spawned,
                        visited,
                        data: encode(&c.stored),
                    })
                })
                .collect(),
        }
    }
    pub fn manager(&mut self, w: &mut impl World, time: f64) {
        let age = w.age();
        if time >= self.next[0] {
            self.next[0] = time + 60.;
            self.chunks
                .retain(|_, c| c.visited.is_some_and(|t| age - t <= 76800.));
        }
        if time >= self.next[1] {
            self.next[1] = time + 5.;
            for p in w.players() {
                let lo = key([p[0] - 8., 0., p[2] - 8.]);
                let hi = key([p[0] + 8., 0., p[2] + 8.]);
                for x in lo[0]..=hi[0] {
                    for z in lo[1]..=hi[1] {
                        if let Some(c) = self.chunks.get_mut(&[x, z]) {
                            c.visited = Some(age);
                        }
                    }
                }
            }
        }
        if time >= self.next[2] {
            self.next[2] = time + 4.;
            for p in w.cameras() {
                let lo = key([p[0] - 48., 0., p[2] - 48.]);
                let hi = key([p[0] + 48., 0., p[2] + 48.]);
                for x in lo[0]..=hi[0] {
                    for z in lo[1]..=hi[1] {
                        let dx = (x as f32 + 0.5) * 16. - p[0];
                        let dz = (z as f32 + 0.5) * 16. - p[2];
                        if dx * dx + dz * dz >= 2304. || !w.ready([x, z]) {
                            continue;
                        }
                        let c = self.chunks.entry([x, z]).or_default();
                        let stored = std::mem::take(&mut c.stored);
                        for d in stored {
                            w.create(
                                &d.template,
                                d.position,
                                d.constant,
                                &mut self.respawn_random,
                            );
                        }
                        self.spawn_chunks.push([x, z]);
                        if !c.spawned {
                            self.new_chunks.push([x, z]);
                        }
                        c.spawned = true;
                    }
                }
            }
        }
        if time >= self.next[3] {
            self.next[3] = time + 2.;
            let cameras = w.cameras();
            for spawn in w.spawns() {
                let p = spawn.descriptor.position;
                if cameras.iter().all(|v| {
                    let dx = v[0] - p[0];
                    let dz = v[2] - p[2];
                    dx * dx + dz * dz > 3600.
                }) {
                    self.chunks
                        .entry(key(p))
                        .or_default()
                        .stored
                        .push(spawn.descriptor);
                    w.despawn(spawn.id);
                }
            }
        }
    }
    fn area(&self, w: &impl World, lo: [f32; 2], hi: [f32; 2], constant: bool) -> usize {
        let mut n = w.count(constant, Some((lo, hi)));
        let a = key([lo[0], 0., lo[1]]);
        let b = key([hi[0], 0., hi[1]]);
        for x in a[0]..=b[0] {
            for z in a[1]..=b[1] {
                if let Some(c) = self.chunks.get(&[x, z]) {
                    n += c
                        .stored
                        .iter()
                        .filter(|d| d.constant == constant && inside(d.position, lo, hi))
                        .count();
                }
            }
        }
        n
    }
    fn choice(
        &mut self,
        w: &impl World,
        p: [i32; 3],
        location: u8,
        constant: Option<bool>,
    ) -> Option<Candidate> {
        let metadata = &rules::data().metadata;
        let ids: Vec<_> = metadata
            .iter()
            .enumerate()
            .filter(|(_, k)| {
                k.location == location && constant.map_or(k.random, |c| k.constant == c)
            })
            .map(|(i, _)| i)
            .collect();
        let extras = if location == 0 && constant != Some(true) {
            w.extra_spawns()
        } else {
            &[]
        };
        // Sample shore noise once and preserve the original registration order.
        let h = w.habitat(p);
        let weights: Vec<_> = ids
            .iter()
            .map(|&i| natural_groups::adjusted(w, &metadata[i].name, rules::weight(i, h)))
            .chain(
                extras
                    .iter()
                    .map(|e| natural_groups::adjusted(w, &e.template, e.rule.suitable(h))),
            )
            .collect();
        rules::weighted(&mut self.random, &weights).map(|n| {
            if n < ids.len() {
                Candidate::Original(ids[n])
            } else {
                Candidate::Extra(n - ids.len())
            }
        })
    }
    fn spawn_chunk(
        &mut self,
        w: &mut impl World,
        k: [i32; 2],
        attempts: usize,
        constant: bool,
        mode: u8,
    ) {
        let total_limit = if constant {
            if mode >= 3 { 12 } else { 6 }
        } else {
            26
        };
        let area_limit = if constant { 4 } else { 3 };
        let radius = if constant { 42. } else { 16. };
        let lo = [k[0] as f32 * 16. - radius, k[1] as f32 * 16. - radius];
        let hi = [
            (k[0] + 1) as f32 * 16. + radius,
            (k[1] + 1) as f32 * 16. + radius,
        ];
        let mut total = w.count(constant, None);
        let mut area = self.area(w, lo, hi, constant);
        for _ in 0..attempts {
            if total >= total_limit || area >= area_limit {
                break;
            }
            let location = rules::random_location(&mut self.random);
            if let Some(p) = rules::chunk_point(w, &mut self.random, k, location)
                && let Some(i) = self.choice(w, p, location, Some(constant))
            {
                let n = i.spawn(w, &mut self.random, p);
                total += n;
                area += n;
            }
        }
    }
    fn random_spawn(&mut self, w: &mut impl World) {
        if w.count(false, None) >= 26 {
            return;
        }
        for camera in w.cameras() {
            if self.area(
                w,
                [camera[0] - 68., camera[2] - 68.],
                [camera[0] + 68., camera[2] + 68.],
                false,
            ) >= 52
            {
                if self.continue_on_dense {
                    continue;
                }
                break;
            }
            let location = rules::random_location(&mut self.random);
            if let Some(p) = rules::camera_point(w, &mut self.random, camera, location) {
                if self.area(
                    w,
                    [p[0] as f32 - 16., p[2] as f32 - 16.],
                    [p[0] as f32 + 16., p[2] as f32 + 16.],
                    false,
                ) >= 3
                {
                    if self.continue_on_dense {
                        continue;
                    }
                    break;
                }
                if let Some(i) = self.choice(w, p, location, None) {
                    i.spawn(w, &mut self.random, p);
                }
            }
        }
    }
    fn random_spawn_due(time: f64, dt: f32, season: u8) -> bool {
        crate::vitals::periodic(time, dt, if season == 2 { 120. } else { 60. }, 2.)
    }
    pub fn work(&self, time: f64, dt: f32, season: u8, living: bool) -> Work {
        if time >= self.next[2]
            || (living
                && (!self.new_chunks.is_empty()
                    || !self.spawn_chunks.is_empty()
                    || Self::random_spawn_due(time, dt, season)))
        {
            Work::Lighting
        } else if self.next.iter().any(|&at| time >= at) {
            Work::Manage
        } else {
            Work::None
        }
    }
    pub fn update(
        &mut self,
        w: &mut impl World,
        time: f64,
        dt: f32,
        season: u8,
        mode: u8,
        living: bool,
    ) {
        self.manager(w, time);
        if !living {
            return;
        }
        rules::shuffle(&mut self.random, &mut self.new_chunks);
        for k in std::mem::take(&mut self.new_chunks) {
            self.spawn_chunk(w, k, 10, false, mode);
        }
        rules::shuffle(&mut self.random, &mut self.spawn_chunks);
        for k in std::mem::take(&mut self.spawn_chunks) {
            self.spawn_chunk(w, k, 2, true, mode);
        }
        if Self::random_spawn_due(time, dt, season) {
            self.random_spawn(w);
        }
    }
}
pub fn encode(data: &[Descriptor]) -> String {
    let mut out = String::new();
    for d in data {
        out.push_str(&d.template);
        for p in d.position {
            out.push(',');
            let n = (p * 10.).round_ties_even() / 10.;
            out.push_str(&n.to_string());
        }
        out.push(',');
        out.push_str(if d.constant { "True" } else { "False" });
        out.push(';');
    }
    out
}
pub fn decode(data: &str) -> Result<Vec<Descriptor>, String> {
    data.split(';')
        .filter(|p| !p.is_empty())
        .map(|row| {
            let f: Vec<_> = row.split(',').filter(|v| !v.is_empty()).collect();
            if f.len() < 4 {
                return Err("Invalid original spawn data string".into());
            }
            let mut position = [0.; 3];
            for (p, value) in position.iter_mut().zip(&f[1..4]) {
                *p = value
                    .trim()
                    .parse::<f32>()
                    .map_err(|_| "Invalid spawn coordinate")?;
                if !p.is_finite() {
                    return Err("Non-finite spawn coordinate".into());
                }
            }
            let constant = if let Some(s) = f.get(4) {
                if s.trim().eq_ignore_ascii_case("true") {
                    true
                } else if s.trim().eq_ignore_ascii_case("false") {
                    false
                } else {
                    return Err("Invalid spawn constant flag".into());
                }
            } else {
                false
            };
            Ok(Descriptor {
                template: f[0].into(),
                position,
                constant,
            })
        })
        .collect()
}

pub fn is_false(value: &bool) -> bool {
    !*value
}

#[cfg(test)]
#[path = "natural_population_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "natural_population_loop_tests.rs"]
mod loop_tests;
