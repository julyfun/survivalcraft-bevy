//! Terrain sunlight, height shafts and ordered light propagation.
//! Derived simulation state; no renderer, input device, transport or persistence.
use crate::sections::LightSections;
use sc_core::builtin::Json;
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::OnceLock,
};
#[derive(Deserialize)]
pub struct Properties {
    pub id: u16,
    pub transparent: bool,
    pub attenuation: i32,
    pub emission: i32,
    pub kind: String,
}
#[derive(Deserialize)]
pub struct Data {
    pub items: Vec<Properties>,
    pub normal: [u8; 6],
    pub moonless: [u8; 6],
}
pub static DATA: Json<Data> = Json::new(
    "terrain lighting metadata",
    include_bytes!("../../../data/lighting24.json"),
)
.checked(|data: &Data| {
    if data.items.len() != 1024
        || !data.items.iter().enumerate().all(|(i, p)| {
            usize::from(p.id) == i
                && (0..=15).contains(&p.attenuation)
                && (0..=15).contains(&p.emission)
                && matches!(
                    p.kind.as_str(),
                    "Block"
                        | "LightbulbBlock"
                        | "CampfireBlock"
                        | "ChristmasTreeBlock"
                        | "FurnitureBlock"
                )
        })
    {
        return Err("Invalid lighting property table");
    }
    Ok(())
});

fn items() -> &'static [Properties] {
    DATA.get().map(|d| d.items.as_slice()).unwrap_or(&[])
}

pub fn validate_metadata() -> Result<(), &'static str> {
    DATA.validate()
}

pub fn block(value: u32) -> &'static Properties {
    static UNKNOWN: Properties = Properties {
        id: 0,
        transparent: false,
        attenuation: 15,
        emission: 0,
        kind: String::new(),
    };
    DATA.get()
        .ok()
        .and_then(|data| data.items.get((value & 1023) as usize))
        .unwrap_or(&UNKNOWN)
}
pub fn sky(intensity: f32, moon: i32) -> u8 {
    let i = (5. * intensity).round_ties_even() as usize;
    let Ok(data) = DATA.get() else { return 0 };
    if moon == 4 {
        data.moonless.get(i).copied().unwrap_or(0)
    } else {
        data.normal.get(i).copied().unwrap_or(0)
    }
}
pub const DEFAULT_BRIGHTNESS: f32 = 0.5;
/// Lighting brightness curve for a `Dark Areas Brightness` setting in `0..=1`.
pub fn intensity_table(brightness: f32) -> [f32; 16] {
    let min_light = 0.1 * brightness.clamp(0., 1.);
    std::array::from_fn(|i| {
        (min_light + (1. - min_light) * (i as f32 / 15.).powf(1.25)).clamp(0., 1.)
    })
}
pub fn intensity_with(level: u8, brightness: f32) -> f32 {
    let min_light = 0.1 * brightness.clamp(0., 1.);
    (min_light + (1. - min_light) * (f32::from(level.min(15)) / 15.).powf(1.25)).clamp(0., 1.)
}
/// Lighting brightness curve at default brightness .5. Rebuild work uses
/// sixteen cached entries instead of running powf for every terrain vertex.
pub fn intensity(level: u8) -> f32 {
    static TABLE: OnceLock<[f32; 16]> = OnceLock::new();
    TABLE.get_or_init(|| intensity_table(DEFAULT_BRIGHTNESS))[usize::from(level.min(15))]
}
pub fn emitted(value: u32) -> u8 {
    let p = block(value);
    let bits = value >> 14;
    let n = match p.kind.as_str() {
        "Block" => p.emission,
        "LightbulbBlock" => ((bits >> 3) & 15) as i32,
        "CampfireBlock" => {
            let d = bits as i32;
            if d > 0 { (8 + d / 2).min(15) } else { 0 }
        }
        "ChristmasTreeBlock" if bits & 1 != 0 => p.emission,
        "FurnitureBlock" if bits >> 14 & 1 != 0 => 15,
        _ => 0,
    };
    n as u8
}
pub trait World {
    fn value(&self, p: [i32; 3]) -> u32;
    fn id(&self, p: [i32; 3]) -> u16 {
        (self.value(p) & 1023) as u16
    }
    fn top(&self, x: i32, z: i32) -> i32 {
        (0..sc_core::WORLD_HEIGHT)
            .rev()
            .find(|&y| self.id([x, y, z]) != 0)
            .unwrap_or(0)
    }
    fn emissive_sections(&self, _k: [i32; 2]) -> Vec<i32> {
        (0..crate::sections::MAX_SECTIONS as i32).collect()
    }
}
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub struct Shaft {
    pub top: u16,
    pub bottom: u16,
    pub sun: u16,
    pub climate: u8,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Sunlight,
    Propagate,
    Ready,
    Invalid,
}
#[derive(Clone)]
pub struct Chunk {
    pub light: LightSections,
    pub shafts: Box<[Shaft]>,
    pub phase: Phase,
    dirty: std::ops::Range<i32>,
    pub revision: u64,
}
impl Default for Chunk {
    fn default() -> Self {
        Self {
            light: LightSections::uniform(0),
            shafts: vec![Shaft::default(); crate::sections::COLUMN_AREA].into_boxed_slice(),
            phase: Phase::Sunlight,
            dirty: 0..sc_core::WORLD_HEIGHT,
            revision: 0,
        }
    }
}
pub fn index(x: i32, y: i32, z: i32) -> usize {
    crate::sections::cell_index(x, y, z) as usize
}
pub fn point(k: [i32; 2], i: usize) -> [i32; 3] {
    let (x, y, z) = crate::sections::cell_coords(i as u32);
    [k[0] * 16 + x, y, k[1] * 16 + z]
}
pub fn key(p: [i32; 3]) -> [i32; 2] {
    [p[0] >> 4, p[2] >> 4]
}
fn neighbors_3x3(k: [i32; 2]) -> impl Iterator<Item = [i32; 2]> {
    (-1..=1).flat_map(move |dx| (-1..=1).map(move |dz| [k[0] + dx, k[1] + dz]))
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Source {
    pub p: [i32; 3],
    pub light: u8,
}
#[derive(Default, Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Work {
    pub sunlight: u64,
    pub propagated: u64,
    pub processed: u64,
    pub changes: u64,
}
#[derive(Default)]
pub struct State {
    pub chunks: BTreeMap<[i32; 2], Chunk>,
    pub sources: Vec<Source>,
    pub work: Work,
    pub pending: BTreeSet<[i32; 2]>,
    pub changed: BTreeSet<[i32; 2]>,
    pub serial: u64,
    pub last_sky: Option<u8>,
    pub error: Option<&'static str>,
}
impl State {
    pub fn ensure(&mut self, k: [i32; 2]) -> &mut Chunk {
        match self.chunks.entry(k) {
            std::collections::btree_map::Entry::Occupied(entry) => entry.into_mut(),
            std::collections::btree_map::Entry::Vacant(entry) => {
                self.pending.insert(k);
                entry.insert(Chunk::default())
            }
        }
    }
    pub fn error(&self) -> Option<&'static str> {
        self.error
    }
    pub fn remove(&mut self, k: [i32; 2]) {
        self.chunks.remove(&k);
        self.pending.remove(&k);
        self.changed.remove(&k);
    }
    fn invalidate_region(
        &mut self,
        k: [i32; 2],
        keep_propagate_neighbors: bool,
        range: std::ops::Range<i32>,
    ) {
        for n in neighbors_3x3(k) {
            if let Some(c) = self.chunks.get_mut(&n)
                && (!keep_propagate_neighbors || n == k || c.phase == Phase::Ready)
            {
                c.dirty = if c.phase == Phase::Ready {
                    range.clone()
                } else {
                    c.dirty.start.min(range.start)..c.dirty.end.max(range.end)
                };
                c.phase = Phase::Sunlight;
                self.pending.insert(n);
            }
        }
    }
    pub fn invalidate(&mut self, k: [i32; 2]) {
        self.invalidate_range(k, 0..sc_core::WORLD_HEIGHT);
    }
    pub fn invalidate_range(&mut self, k: [i32; 2], range: std::ops::Range<i32>) {
        self.invalidate_region(k, false, range);
    }
    /// Invalidate neighbors for a newly resident chunk without resetting
    /// unpropagated `Phase::Propagate` neighbors whose own sunlight is still valid.
    pub fn invalidate_added(&mut self, k: [i32; 2]) {
        self.invalidate_region(k, true, 0..sc_core::WORLD_HEIGHT);
    }
    pub fn invalidate_all(&mut self) {
        for (&k, c) in &mut self.chunks {
            c.dirty = 0..sc_core::WORLD_HEIGHT;
            c.phase = Phase::Sunlight;
            self.pending.insert(k);
        }
    }
    pub fn level(&self, p: [i32; 3]) -> u8 {
        if !sc_core::is_valid_y(p[1]) {
            return 0;
        }
        self.chunks.get(&key(p)).map_or(0, |c| {
            c.light
                .get((p[0] & 15) as usize, p[1], (p[2] & 15) as usize)
        })
    }
    pub fn ready(&self, k: [i32; 2]) -> bool {
        self.error.is_none()
            && self.chunks.get(&k).is_some_and(|c| c.phase == Phase::Ready)
            && neighbors_3x3(k).all(|n| {
                n == k
                    || self
                        .chunks
                        .get(&n)
                        .is_none_or(|c| !matches!(c.phase, Phase::Sunlight | Phase::Propagate))
            })
    }
    fn write_light(
        chunk: &mut Chunk,
        changed: &mut BTreeSet<[i32; 2]>,
        work: &mut Work,
        k: [i32; 2],
        i: usize,
        level: u8,
    ) {
        if chunk.light.set_index(i, level) {
            changed.insert(k);
            work.changes += 1;
        }
    }
    fn commit_sources(&mut self, k: [i32; 2], pending: &mut Vec<([i32; 3], u8)>) {
        if pending.is_empty() {
            return;
        }
        let Some(c) = self.chunks.get_mut(&k) else {
            pending.clear();
            return;
        };
        for (p, light) in pending.drain(..) {
            Self::write_light(
                c,
                &mut self.changed,
                &mut self.work,
                k,
                index(p[0] & 15, p[1], p[2] & 15),
                light,
            );
            if light > 1 {
                self.sources.push(Source { p, light });
            }
        }
    }
    pub fn set(&mut self, p: [i32; 3], level: u8) {
        let k = key(p);
        let Some(c) = self.chunks.get_mut(&k) else {
            return;
        };
        Self::write_light(
            c,
            &mut self.changed,
            &mut self.work,
            k,
            index(p[0] & 15, p[1], p[2] & 15),
            level,
        );
    }
    fn shaft(&self, x: i32, z: i32) -> Shaft {
        self.chunks[&[x >> 4, z >> 4]].shafts[((x & 15) + 16 * (z & 15)) as usize]
    }
    pub fn sunlight(&mut self, w: &impl World, k: [i32; 2], sky: u8) -> Result<(), &'static str> {
        assert!(sky <= 15);
        let items = items();
        let c = self.chunks.get_mut(&k).ok_or("Missing light chunk")?;
        let range = c.dirty.clone();
        c.light.reset(sky, range.clone());
        for x in 0..16 {
            for z in 0..16 {
                let px = k[0] * 16 + x;
                let pz = k[1] * 16 + z;
                let top = w.top(px, pz);
                let old = c.shafts[(x + 16 * z) as usize];
                let bottom = if i32::from(old.bottom) < range.start {
                    i32::from(old.bottom)
                } else {
                    (range.start..=top)
                        .find(|&y| {
                            items
                                .get(usize::from(w.id([px, y, pz])))
                                .is_some_and(|p| p.transparent)
                        })
                        .unwrap_or(top + 1)
                };
                let mut level = i32::from(sky);
                let mut sun = top + 1;
                let shaded = i32::from(old.sun) > range.end;
                if shaded {
                    level = 0;
                    sun = i32::from(old.sun);
                }
                let upper = if shaded { range.end - 1 } else { top };
                for y in (range.start..=upper).rev() {
                    if level > 0 && y >= bottom {
                        let id = w.id([px, y, pz]);
                        if id != 0 {
                            level = items
                                .get(usize::from(id))
                                .filter(|p| p.transparent)
                                .map_or(0, |p| (level - p.attenuation).max(0));
                        }
                        if level > 0 {
                            sun = y;
                        }
                    } else {
                        level = 0;
                    }
                    if y < range.end && level != i32::from(sky) {
                        c.light.set_index(index(x, y, z), level as u8);
                    }
                }
                if level > 0 && range.start > 0 {
                    sun = i32::from(old.sun);
                }
                let shaft = &mut c.shafts[(x + 16 * z) as usize];
                shaft.top = top as u16;
                shaft.bottom = bottom as u16;
                shaft.sun = sun as u16;
            }
        }
        c.light.compact();
        c.phase = Phase::Propagate;
        self.changed.insert(k);
        self.work.sunlight += 1;
        Ok(())
    }
    pub fn generate_sources(&mut self, w: &impl World, k: [i32; 2]) {
        let items = items();
        let range = self.chunks[&k].dirty.clone();
        let emissive = w.emissive_sections(k);
        let mut pending = Vec::new();
        for x in 0..16 {
            for z in 0..16 {
                let col_idx = (x + 16 * z) as usize;
                let shaft = self.chunks[&k].shafts[col_idx];
                let top = i32::from(shaft.top).min(range.end - 1);
                let bottom = i32::from(shaft.bottom).max(range.start);
                let px = k[0] * 16 + x;
                let pz = k[1] * 16 + z;
                for (from, to) in [(range.start - 1, range.start), (range.end, range.end - 1)] {
                    if sc_core::is_valid_y(from) {
                        let level = self.level([px, from, pz]);
                        if level > 1 {
                            self.propagate_one(w, items, [px, to, pz], level);
                        }
                    }
                }
                let neighbors = [[px - 1, pz], [px + 1, pz], [px, pz - 1], [px, pz + 1]];
                let has_neighbors = neighbors
                    .iter()
                    .all(|n| self.chunks.contains_key(&[n[0] >> 4, n[1] >> 4]));
                let min = if has_neighbors {
                    neighbors
                        .iter()
                        .map(|p| i32::from(self.shaft(p[0], p[1]).sun))
                        .fold(i32::MAX, i32::min)
                } else {
                    i32::MAX
                };
                for &sy in &emissive {
                    for y in bottom.max(sy * 16)..=top.min(sy * 16 + 15) {
                        let id = usize::from(w.id([px, y, pz]));
                        if items.get(id).is_some_and(|p| p.emission > 0) {
                            let p = [px, y, pz];
                            let light = emitted(w.value(p));
                            if light > self.level(p) {
                                self.set(p, light);
                                if light > 1 {
                                    self.sources.push(Source { p, light });
                                }
                            }
                        }
                    }
                }
                if min > top {
                    continue;
                }
                {
                    let cur = &self.chunks[&k].light;
                    let n_chunks = neighbors.map(|[nx, nz]| {
                        (
                            &self.chunks[&[nx >> 4, nz >> 4]].light,
                            (nx & 15) as usize,
                            (nz & 15) as usize,
                        )
                    });
                    for y in min.max(range.start)..=top {
                        let id = usize::from(w.id([px, y, pz]));
                        let Some(prop) = items.get(id) else {
                            continue;
                        };
                        if prop.transparent {
                            let max_n = n_chunks
                                .iter()
                                .map(|(nl, nx, nz)| nl.get(*nx, y, *nz))
                                .fold(0, u8::max);
                            let light = i32::from(max_n) - 1 - prop.attenuation;
                            if light > i32::from(cur.get(x as usize, y, z as usize)) {
                                pending.push(([px, y, pz], light as u8));
                            }
                        }
                    }
                }
                self.commit_sources(k, &mut pending);
            }
        }
    }
    pub fn generate_edge(&mut self, w: &impl World, k: [i32; 2], face: u8) {
        let items = items();
        let n = match face {
            0 => [k[0], k[1] + 1],
            1 => [k[0] + 1, k[1]],
            2 => [k[0], k[1] - 1],
            _ => [k[0] - 1, k[1]],
        };
        if !self
            .chunks
            .get(&n)
            .is_some_and(|c| matches!(c.phase, Phase::Propagate | Phase::Ready))
        {
            return;
        }
        let mut pending = Vec::new();
        for t in 0..16 {
            let (x, z, nx, nz) = match face {
                0 => (t, 15, t, 0),
                1 => (15, t, 0, t),
                2 => (t, 0, t, 15),
                _ => (0, t, 15, t),
            };
            let shaft = self.chunks[&k].shafts[(x + 16 * z) as usize];
            let bottom = i32::from(shaft.bottom);

            let cur = &self.chunks[&k].light;
            let n_light = &self.chunks[&n].light;
            let range = &self.chunks[&k].dirty;
            for y in
                bottom.max(range.start)..cur.active_end().max(n_light.active_end()).min(range.end)
            {
                let id = usize::from(w.id([k[0] * 16 + x, y, k[1] * 16 + z]));
                if !items.get(id).is_some_and(|p| p.transparent) {
                    continue;
                }
                let level = i32::from(n_light.get(nx as usize, y, nz as usize)) - 1;
                if level > i32::from(cur.get(x as usize, y, z as usize)) {
                    pending.push(([k[0] * 16 + x, y, k[1] * 16 + z], level as u8));
                }
            }
        }
        self.commit_sources(k, &mut pending);
    }
    fn propagate_one(&mut self, w: &impl World, items: &[Properties], p: [i32; 3], light: u8) {
        let k = key(p);
        let Some(c) = self.chunks.get_mut(&k) else {
            return;
        };
        let Some(prop) = items.get(usize::from(w.id(p) & 1023)) else {
            return;
        };
        if !prop.transparent {
            return;
        }
        let next = i32::from(light) - prop.attenuation - 1;
        let i = index(p[0] & 15, p[1], p[2] & 15);
        if next > i32::from(c.light.get_index(i)) {
            let level = next as u8;
            if next > 1 {
                self.sources.push(Source { p, light: level });
            }
            Self::write_light(c, &mut self.changed, &mut self.work, k, i, level);
        }
    }
    pub fn propagate(&mut self, w: &impl World) -> usize {
        let items = items();
        let mut i = 0;
        while i < self.sources.len() && i < 120000 {
            let Source {
                p: [x, y, z],
                light,
            } = self.sources[i];
            for p in [[x - 1, y, z], [x + 1, y, z], [x, y, z - 1], [x, y, z + 1]] {
                self.propagate_one(w, items, p, light);
            }
            if y > 0 {
                self.propagate_one(w, items, [x, y - 1, z], light);
            }
            if y + 1 < sc_core::WORLD_HEIGHT {
                self.propagate_one(w, items, [x, y + 1, z], light);
            }
            i += 1;
        }
        self.work.processed += i as u64;
        i
    }
    pub fn propagate_chunk(&mut self, w: &impl World, k: [i32; 2]) -> (usize, usize) {
        if !self.chunks.contains_key(&k) {
            self.pending.remove(&k);
            return (0, 0);
        }
        self.sources.clear();
        self.generate_sources(w, k);
        for face in 0..4 {
            self.generate_edge(w, k, face);
        }
        let initial = self.sources.len();
        self.propagate(w);
        if let Some(chunk) = self.chunks.get_mut(&k) {
            chunk.light.compact();
            chunk.phase = Phase::Ready;
        }
        self.changed.insert(k);
        self.pending.remove(&k);
        self.work.propagated += 1;
        (initial, self.sources.len())
    }
    fn has_all_neighbors(&self, k: [i32; 2]) -> bool {
        neighbors_3x3(k).all(|n| self.chunks.contains_key(&n))
    }
    /// Bound work each tick and prioritize chunks in the players' views.
    /// A chunk's sunlight dependencies retain the same neighborhood traversal.
    pub fn step(&mut self, w: &impl World, sky: u8, budget: usize, centers: &[[i32; 2]]) {
        self.step_with(w, sky, budget, centers, false);
    }
    pub fn step_with(
        &mut self,
        w: &impl World,
        sky: u8,
        budget: usize,
        centers: &[[i32; 2]],
        defer_incomplete: bool,
    ) {
        if self.error.is_some() {
            return;
        }
        for _ in 0..budget {
            let eligible = |p: &[i32; 2]| {
                !defer_incomplete
                    || self
                        .chunks
                        .get(p)
                        .is_none_or(|c| c.phase != Phase::Propagate)
                    || self.has_all_neighbors(*p)
            };
            let root = if centers.is_empty() {
                self.pending.iter().find(|p| eligible(p))
            } else {
                self.pending
                    .iter()
                    .filter(|p| eligible(p))
                    .min_by_key(|&&[x, z]| {
                        let (outside_entry, d2) = centers
                            .iter()
                            .map(|&[cx, cz]| {
                                let dx = u64::from(x.abs_diff(cx));
                                let dz = u64::from(z.abs_diff(cz));
                                (dx.max(dz) > 3, dx * dx + dz * dz)
                            })
                            .min()
                            .unwrap_or((true, u64::MAX));
                        (outside_entry, d2, x, z)
                    })
            };
            let Some(&root) = root else {
                break;
            };
            let mut k = root;
            let Some(root_phase) = self.chunks.get(&root).map(|chunk| chunk.phase) else {
                self.pending.remove(&root);
                continue;
            };
            if root_phase == Phase::Propagate
                && let Some(n) = neighbors_3x3(root).find(|p| {
                    self.chunks
                        .get(p)
                        .is_some_and(|c| c.phase == Phase::Sunlight)
                })
            {
                k = n;
            }
            let Some(phase) = self.chunks.get(&k).map(|chunk| chunk.phase) else {
                self.pending.remove(&k);
                continue;
            };
            match phase {
                Phase::Sunlight => {
                    if self.sunlight(w, k, sky).is_err() {
                        if let Some(chunk) = self.chunks.get_mut(&k) {
                            chunk.phase = Phase::Invalid;
                        }
                        self.pending.remove(&k);
                    }
                }
                Phase::Propagate => {
                    self.propagate_chunk(w, k);
                }
                Phase::Ready | Phase::Invalid => {
                    self.pending.remove(&k);
                }
            }
        }
        // Reserve all revisions before publishing any of this batch. A wrapped
        // or partially published batch could make clients accept stale colors.
        if u64::try_from(self.changed.len())
            .ok()
            .and_then(|count| self.serial.checked_add(count))
            .is_none()
        {
            self.error = Some("Logical light revision counter exhausted");
            return;
        }
        for k in std::mem::take(&mut self.changed) {
            self.serial += 1;
            if let Some(c) = self.chunks.get_mut(&k) {
                c.revision = self.serial;
            }
        }
    }
    pub fn settled(&self) -> bool {
        self.error.is_none() && self.pending.is_empty()
    }
}

impl World for crate::terrain::Terrain {
    fn value(&self, p: [i32; 3]) -> u32 {
        self.value(bevy::math::IVec3::from_array(p))
    }
    fn id(&self, p: [i32; 3]) -> u16 {
        self.get(bevy::math::IVec3::from_array(p))
    }
    fn top(&self, x: i32, z: i32) -> i32 {
        self.top_height(x, z)
    }
    fn emissive_sections(&self, k: [i32; 2]) -> Vec<i32> {
        let items = items();
        self.chunks
            .get(&bevy::math::IVec2::from_array(k))
            .into_iter()
            .flat_map(|c| {
                c.matching_sections(|id| items.get(usize::from(id)).is_some_and(|p| p.emission > 0))
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::math::{IVec2, IVec3};

    struct SlowWorld<'a>(&'a crate::terrain::Terrain);
    impl World for SlowWorld<'_> {
        fn value(&self, p: [i32; 3]) -> u32 {
            self.0.value(IVec3::from_array(p))
        }
    }

    #[test]
    fn terrain_fast_world_matches_default_value_world() {
        let mut terrain = crate::terrain::Terrain::new(42, false);
        let keys: Vec<_> = (-1..=1)
            .flat_map(|x| (-1..=1).map(move |z| IVec2::new(x, z)))
            .collect();
        for &k in &keys {
            terrain.ensure(k);
        }
        // Place torch, dynamic lightbulb (brightness=11), and campfire (data=8).
        terrain.edit(IVec3::new(4, 70, 4), 31);
        terrain.edit(IVec3::new(8, 72, 8), 139 | ((11 << 3) << 14));
        terrain.edit(IVec3::new(12, 70, 12), 209 | (8 << 14));
        for sky in [0, 7, 15] {
            let mut fast = State::default();
            let mut slow = State::default();
            for &k in &keys {
                fast.ensure(k.to_array());
                slow.ensure(k.to_array());
            }
            for &k in &keys {
                assert_eq!(
                    fast.sunlight(&terrain, k.to_array(), sky),
                    slow.sunlight(&SlowWorld(&terrain), k.to_array(), sky)
                );
            }
            for &k in &keys {
                assert_eq!(
                    fast.propagate_chunk(&terrain, k.to_array()),
                    slow.propagate_chunk(&SlowWorld(&terrain), k.to_array())
                );
            }
            assert_eq!(fast.work, slow.work);
            for &k in &keys {
                let fc = &fast.chunks[&k.to_array()];
                let sc = &slow.chunks[&k.to_array()];
                assert_eq!(fc.shafts, sc.shafts);
                assert_eq!(fc.light, sc.light);
            }
        }
    }

    #[test]
    fn high_section_relight_preserves_distant_sources_and_crosses_boundaries() {
        let mut world = crate::terrain::Terrain::new(42, true);
        let k = IVec2::ZERO;
        world.edit(IVec3::new(8, 80, 8), 31);
        let mut state = State::default();
        state.ensure(k.to_array());
        state.step(&world, 0, 8, &[]);
        world.light_dirty.clear();
        for id in [31, 0] {
            world.edit(IVec3::new(8, 8000, 8), id);
            let range = world.light_dirty.remove(&k).unwrap();
            assert!(range.start > 80 && range.contains(&7999));
            state.invalidate_range(k.to_array(), range);
            state.step(&world, 0, 8, &[]);
            assert_eq!(state.level([8, 7999, 8]) > 0, id == 31);
            assert_eq!(state.level([8, 80, 8]), emitted(31));
        }
    }

    #[test]
    fn invalidate_removes_ghost_light_from_propagate_neighbor() {
        let mut terrain = crate::terrain::Terrain::new(42, true);
        let keys: Vec<_> = (-1..=1)
            .flat_map(|x| (-1..=1).map(move |z| IVec2::new(x, z)))
            .collect();
        for &k in &keys {
            terrain.ensure(k);
        }
        let torch = IVec3::new(15, 70, 8);
        terrain.edit(torch, 31);
        let mut state = State::default();
        for &k in &keys {
            state.ensure(k.to_array());
        }
        // Let center chunk propagate its torch into neighbor [1, 0] while [1, 0] is still Propagate.
        for _ in 0..5 {
            state.step(&terrain, 0, 2, &[[0, 0]]);
        }
        assert_eq!(state.chunks[&[0, 0]].phase, Phase::Ready);
        assert_eq!(state.chunks[&[1, 0]].phase, Phase::Propagate);
        assert!(state.level([16, 70, 8]) > 0);
        // Removing the torch must clear leaked light from the Propagate neighbor too.
        terrain.edit(torch, 0);
        state.invalidate([0, 0]);
        for _ in 0..50 {
            state.step(&terrain, 0, 2, &[[0, 0]]);
            if state.settled() {
                break;
            }
        }
        assert!(state.settled());
        assert_eq!(state.level([15, 70, 8]), 0);
        assert_eq!(state.level([16, 70, 8]), 0);
    }

    #[test]
    fn frontier_defer_avoids_rework_and_settles_after_expansion() {
        let mut terrain = crate::terrain::Terrain::new(42, true);
        let mut state = State::default();
        // Expand ring 0 then ring 1 across ticks with defer_incomplete=true.
        for ring in 0..=1i32 {
            for x in -ring..=ring {
                for z in -ring..=ring {
                    let k = IVec2::new(x, z);
                    if !terrain.chunks.contains_key(&k) {
                        terrain.ensure(k);
                        state.ensure(k.to_array());
                        state.invalidate_added(k.to_array());
                    }
                }
            }
            state.step_with(&terrain, 15, 8, &[[0, 0]], true);
        }
        // Center chunk has all 3x3 neighbors after ring 1, so it settles without sunlight rework.
        for _ in 0..4 {
            state.step_with(&terrain, 15, 8, &[[0, 0]], true);
        }
        assert_eq!(state.chunks[&[0, 0]].phase, Phase::Ready);
        assert!(!state.ready([0, 0]));
        assert_eq!(state.work.sunlight, 9);
        assert_eq!(state.work.propagated, 1);
        // Once expansion stops (defer_incomplete=false), outer ring settles completely.
        for _ in 0..10 {
            state.step_with(&terrain, 15, 8, &[[0, 0]], false);
            if state.settled() {
                break;
            }
        }
        assert!(state.settled());
        assert!(state.ready([0, 0]));
        assert_eq!(state.work.sunlight, 9);
        assert_eq!(state.work.propagated, 9);
    }

    #[test]
    fn night_edit_never_reports_ready_before_neighbor_light_propagates() {
        let mut terrain = crate::terrain::Terrain::new(42, true);
        let mut state = State::default();
        for k in neighbors_3x3([0, 0]) {
            terrain.ensure(IVec2::from_array(k));
            state.ensure(k);
        }
        // Torch in [1, 1] (last to propagate around [0, 0] with budget=8) lights its neighbors.
        terrain.edit(IVec3::new(16, 65, 16), 31);
        while !state.settled() {
            state.step(&terrain, 0, 8, &[[0, 0]]);
        }
        let expected = [
            ([0, 0], [15, 65, 15]),
            ([1, 0], [16, 65, 15]),
            ([0, 1], [15, 65, 16]),
        ]
        .map(|(k, p)| {
            let level = state.level(p);
            assert!(level > 0, "probe {p:?} in {k:?} must be lit before edit");
            (k, p, level)
        });

        terrain.edit(IVec3::new(8, 65, 8), 3);
        state.invalidate([0, 0]);
        let mut saw_unpropagated_neighbor = false;
        while !state.settled() {
            state.step(&terrain, 0, 8, &[[0, 0]]);
            saw_unpropagated_neighbor |= state.chunks[&[0, 0]].phase == Phase::Ready
                && state.chunks[&[1, 1]].phase == Phase::Propagate;
            for (k, p, level) in expected {
                if state.ready(k) {
                    assert_eq!(state.level(p), level);
                }
            }
        }
        assert!(saw_unpropagated_neighbor);
        for (k, p, level) in expected {
            assert!(state.ready(k));
            assert_eq!(state.level(p), level);
        }
    }

    #[test]
    fn ready_allows_missing_and_invalid_neighbors_but_waits_for_active_ones() {
        let mut state = State::default();
        state.ensure([0, 0]).phase = Phase::Ready;
        assert!(state.ready([0, 0]));

        state.ensure([1, 0]).phase = Phase::Sunlight;
        assert!(!state.ready([0, 0]));

        state.chunks.get_mut(&[1, 0]).unwrap().phase = Phase::Propagate;
        assert!(!state.ready([0, 0]));

        state.chunks.get_mut(&[1, 0]).unwrap().phase = Phase::Invalid;
        assert!(state.ready([0, 0]));

        state.chunks.get_mut(&[1, 0]).unwrap().phase = Phase::Ready;
        assert!(state.ready([0, 0]));
    }

    #[test]
    fn dark_area_brightness_table_matches_source_curve() {
        let dark = intensity_table(0.0);
        let default = intensity_table(0.5);
        let bright = intensity_table(1.0);
        assert_eq!(dark[0], 0.0);
        assert!((default[0] - 0.05).abs() < 1e-6);
        assert!((bright[0] - 0.10).abs() < 1e-6);
        assert!((dark[15] - 1.0).abs() < 1e-6);
        assert!((bright[15] - 1.0).abs() < 1e-6);
        for level in 0..=15u8 {
            assert!((default[usize::from(level)] - intensity(level)).abs() < 1e-6);
            assert!((bright[usize::from(level)] - intensity_with(level, 2.0)).abs() < 1e-6);
        }
    }
}
