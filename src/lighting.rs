//! Original TerrainUpdater sunlight, height shafts and ordered light propagation.
//! Derived simulation state; no renderer, input device, transport or persistence.
use crate::builtin::Json;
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
static DATA: Json<Data> = Json::new(
    "terrain lighting metadata",
    include_bytes!("data/lighting24.json"),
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

pub(crate) fn validate_metadata() -> Result<(), &'static str> {
    DATA.validate()
}

pub(crate) fn block(value: u32) -> &'static Properties {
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
/// Original LightingManager curve at default brightness .5. Rebuild work uses
/// sixteen cached entries instead of running powf for every terrain vertex.
pub fn intensity(level: u8) -> f32 {
    static TABLE: OnceLock<[f32; 16]> = OnceLock::new();
    TABLE.get_or_init(|| std::array::from_fn(|i| 0.05 + 0.95 * (i as f32 / 15.).powf(1.25)))
        [usize::from(level.min(15))]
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
    pub light: Box<[u8]>,
    pub shafts: Box<[u32]>,
    pub phase: Phase,
    pub revision: u64,
}
impl Default for Chunk {
    fn default() -> Self {
        Self {
            light: vec![0; 65536].into_boxed_slice(),
            shafts: vec![0; 256].into_boxed_slice(),
            phase: Phase::Sunlight,
            revision: 0,
        }
    }
}
fn index(x: i32, y: i32, z: i32) -> usize {
    (y + 256 * (x + 16 * z)) as usize
}
fn point(k: [i32; 2], i: usize) -> [i32; 3] {
    [
        k[0] * 16 + ((i >> 8) & 15) as i32,
        (i & 255) as i32,
        k[1] * 16 + (i >> 12) as i32,
    ]
}
fn key(p: [i32; 3]) -> [i32; 2] {
    [p[0] >> 4, p[2] >> 4]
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
    pending: BTreeSet<[i32; 2]>,
    changed: BTreeSet<[i32; 2]>,
    pub serial: u64,
    pub(crate) last_sky: Option<u8>,
    error: Option<&'static str>,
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
    pub fn invalidate(&mut self, k: [i32; 2]) {
        for x in -1..=1 {
            for z in -1..=1 {
                let n = [k[0] + x, k[1] + z];
                if let Some(c) = self.chunks.get_mut(&n) {
                    c.phase = Phase::Sunlight;
                    self.pending.insert(n);
                }
            }
        }
    }
    pub fn invalidate_all(&mut self) {
        for (&k, c) in &mut self.chunks {
            c.phase = Phase::Sunlight;
            self.pending.insert(k);
        }
    }
    pub fn level(&self, p: [i32; 3]) -> u8 {
        if !(0..256).contains(&p[1]) {
            return 0;
        }
        self.chunks
            .get(&key(p))
            .map_or(0, |c| c.light[index(p[0] & 15, p[1], p[2] & 15)])
    }
    pub fn ready(&self, k: [i32; 2]) -> bool {
        self.error.is_none() && self.chunks.get(&k).is_some_and(|c| c.phase == Phase::Ready)
    }
    fn set(&mut self, p: [i32; 3], level: u8) {
        let k = key(p);
        let Some(c) = self.chunks.get_mut(&k) else {
            return;
        };
        let i = index(p[0] & 15, p[1], p[2] & 15);
        if c.light[i] != level {
            c.light[i] = level;
            self.changed.insert(k);
            self.work.changes += 1;
        }
    }
    fn shaft(&self, x: i32, z: i32) -> u32 {
        self.chunks[&[x >> 4, z >> 4]].shafts[((x & 15) + 16 * (z & 15)) as usize]
    }
    pub fn sunlight(&mut self, w: &impl World, k: [i32; 2], sky: u8) -> Result<(), &'static str> {
        assert!(sky <= 15);
        let c = self.chunks.get_mut(&k).ok_or("Missing light chunk")?;
        let read = |i: usize| {
            if i < 65536 {
                Ok(w.value(point(k, i)))
            } else {
                Err("Original sunlight cell index out of range")
            }
        };
        for x in 0..16 {
            for z in 0..16 {
                let mut top = 0i32;
                let mut y = 255i32;
                let mut i = index(x, 255, z) as i32;
                while y >= 0 {
                    let v = read(i as usize)?;
                    if v & 1023 != 0 {
                        top = y;
                        break;
                    }
                    c.light[i as usize] = sky;
                    y -= 1;
                    i -= 1;
                }
                let mut bottom = 255i32;
                y = 0;
                i = index(x, 0, z) as i32;
                while y <= top + 1 {
                    let v = read(i as usize)?;
                    if block(v).transparent {
                        bottom = y;
                        break;
                    }
                    c.light[i as usize] = 0;
                    y += 1;
                    i += 1;
                }
                let mut level = i32::from(sky);
                y = top;
                i = index(x, top, z) as i32;
                if level > 0 {
                    while y >= bottom {
                        let v = read(i as usize)?;
                        if v & 1023 != 0 {
                            let p = block(v);
                            if !p.transparent || p.attenuation >= level {
                                break;
                            }
                            level -= p.attenuation;
                        }
                        c.light[i as usize] = level as u8;
                        y -= 1;
                        i -= 1;
                    }
                }
                let sun = y + 1;
                while y >= bottom {
                    read(i as usize)?;
                    c.light[i as usize] = 0;
                    y -= 1;
                    i -= 1;
                }
                let shaft = &mut c.shafts[(x + 16 * z) as usize];
                *shaft = (*shaft & !255) | (top as u32);
                *shaft = (*shaft & !0xff0000) | ((bottom as u32) << 16);
                *shaft = (*shaft & 0xffffff) | ((sun as u32) << 24);
            }
        }
        c.phase = Phase::Propagate;
        self.changed.insert(k);
        self.work.sunlight += 1;
        Ok(())
    }
    pub fn generate_sources(&mut self, w: &impl World, k: [i32; 2]) {
        for x in 0..16 {
            for z in 0..16 {
                let shaft = self.chunks[&k].shafts[(x + 16 * z) as usize];
                let top = (shaft & 255) as i32;
                let bottom = ((shaft >> 16) & 255) as i32;
                let px = k[0] * 16 + x;
                let pz = k[1] * 16 + z;
                for y in bottom..=top {
                    let p = [px, y, pz];
                    let value = w.value(p);
                    if block(value).emission > 0 {
                        let light = emitted(value);
                        if light > self.level(p) {
                            self.set(p, light);
                            if light > 1 {
                                self.sources.push(Source { p, light });
                            }
                        }
                    }
                }
                let neighbors = [[px - 1, pz], [px + 1, pz], [px, pz - 1], [px, pz + 1]];
                if neighbors
                    .iter()
                    .any(|n| !self.chunks.contains_key(&[n[0] >> 4, n[1] >> 4]))
                {
                    continue;
                }
                let min = neighbors
                    .iter()
                    .map(|p| self.shaft(p[0], p[1]) >> 24)
                    .fold(u32::MAX, u32::min) as i32;
                for y in min..=top {
                    let p = [px, y, pz];
                    let value = w.value(p);
                    let prop = block(value);
                    if prop.transparent {
                        let light = i32::from(
                            neighbors
                                .iter()
                                .map(|n| self.level([n[0], y, n[1]]))
                                .fold(0, u8::max),
                        ) - 1
                            - prop.attenuation;
                        if light > i32::from(self.level(p)) {
                            self.set(p, light as u8);
                            if light > 1 {
                                self.sources.push(Source {
                                    p,
                                    light: light as u8,
                                });
                            }
                        }
                    }
                }
            }
        }
    }
    pub fn generate_edge(&mut self, w: &impl World, k: [i32; 2], face: u8) {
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
        for t in 0..16 {
            let (x, z, nx, nz) = match face {
                0 => (t, 15, t, 0),
                1 => (15, t, 0, t),
                2 => (t, 0, t, 15),
                _ => (0, t, 15, t),
            };
            let shaft = self.chunks[&k].shafts[(x + 16 * z) as usize];
            let bottom = ((shaft >> 16) & 255) as i32;
            for y in bottom..256 {
                let p = [k[0] * 16 + x, y, k[1] * 16 + z];
                if !block(w.value(p)).transparent {
                    continue;
                }
                let level = i32::from(self.level([n[0] * 16 + nx, y, n[1] * 16 + nz])) - 1;
                if level > i32::from(self.level(p)) {
                    self.set(p, level as u8);
                    if level > 1 {
                        self.sources.push(Source {
                            p,
                            light: level as u8,
                        });
                    }
                }
            }
        }
    }
    fn propagate_one(&mut self, w: &impl World, p: [i32; 3], light: u8) {
        if !self.chunks.contains_key(&key(p)) {
            return;
        }
        let prop = block(w.value(p));
        if !prop.transparent {
            return;
        }
        let next = i32::from(light) - prop.attenuation - 1;
        if next > i32::from(self.level(p)) {
            if next > 1 {
                self.sources.push(Source {
                    p,
                    light: next as u8,
                });
            }
            self.set(p, next as u8);
        }
    }
    pub fn propagate(&mut self, w: &impl World) -> usize {
        let mut i = 0;
        while i < self.sources.len() && i < 120000 {
            let Source {
                p: [x, y, z],
                light,
            } = self.sources[i];
            for p in [[x - 1, y, z], [x + 1, y, z], [x, y, z - 1], [x, y, z + 1]] {
                self.propagate_one(w, p, light);
            }
            if y > 0 {
                self.propagate_one(w, [x, y - 1, z], light);
            }
            if y < 255 {
                self.propagate_one(w, [x, y + 1, z], light);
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
            chunk.phase = Phase::Ready;
        }
        self.changed.insert(k);
        self.pending.remove(&k);
        self.work.propagated += 1;
        (initial, self.sources.len())
    }
    /// A fixed budget bounds authority work. Each leaf matches one original light
    /// stage; dependencies follow original X then Z neighborhood traversal.
    pub fn step(&mut self, w: &impl World, sky: u8, budget: usize) {
        if self.error.is_some() {
            return;
        }
        for _ in 0..budget {
            let Some(&root) = self.pending.first() else {
                break;
            };
            let mut k = root;
            let Some(root_phase) = self.chunks.get(&root).map(|chunk| chunk.phase) else {
                self.pending.remove(&root);
                continue;
            };
            if root_phase == Phase::Propagate {
                let neighbor = (-1..=1)
                    .flat_map(|x| (-1..=1).map(move |z| [root[0] + x, root[1] + z]))
                    .find(|p| {
                        self.chunks
                            .get(p)
                            .is_some_and(|c| c.phase == Phase::Sunlight)
                    });
                if let Some(n) = neighbor {
                    k = n;
                }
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

#[cfg(test)]
#[path = "lighting_tests.rs"]
mod tests;
