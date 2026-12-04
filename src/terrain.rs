use crate::noise::Geography;
use bevy::prelude::*;
use std::collections::{HashMap, HashSet};

pub const SEA: i32 = 64;
pub fn solid(id: u16) -> bool {
    id != 0 && id != 18
}
#[derive(Clone, Copy, Debug)]
pub struct RayHit {
    pub box_index: usize,
    pub cell: IVec3,
    pub adjacent: IVec3,
    pub face: usize,
    pub point: Vec3,
    pub distance: f32,
}

#[derive(Clone)]
pub struct Chunk {
    cells: Box<[u16]>,
    variants: HashMap<usize, u32>,
    pub(crate) climate: [(u8, u8); 256],
    /// Decoded, authoritative replica light. Never inferred from daytime.
    pub(crate) light: Option<Box<[u8]>>,
    /// One-hop visual continuity for newly excavated air until matching light arrives.
    pub(crate) light_preview: HashMap<usize, u8>,
}
impl Chunk {
    pub(crate) fn positions_of(&self, contents: u16) -> Vec<IVec3> {
        let mut result = Vec::new();
        // Original TerrainUpdater.NotifyBlockBehaviors enumerates X, then Z, then Y.
        for x in 0..16 {
            for z in 0..16 {
                for y in 0..256 {
                    if self.id(x, y, z) == contents {
                        result.push(IVec3::new(x, y, z));
                    }
                }
            }
        }
        result
    }
    pub(crate) fn empty() -> Self {
        Self {
            variants: HashMap::new(),
            cells: vec![0; 65536].into_boxed_slice(),
            climate: [(12, 12); 256],
            light: None,
            light_preview: HashMap::new(),
        }
    }
    pub(crate) fn from_runs(runs: Vec<(u32, u32)>) -> Self {
        let mut chunk = Self::empty();
        let mut start = 0;
        // The packet decoder has already validated the lengths and total size.
        for (len, value) in runs {
            let end = start + len as usize;
            chunk.cells[start..end].fill((value & 1023) as u16);
            let variant = value >> 14;
            if variant != 0 {
                chunk.variants.extend((start..end).map(|i| (i, variant)));
            }
            start = end;
        }
        chunk
    }
    pub(crate) fn column_at(&self, column: usize) -> &[u16] {
        let start = column * 256;
        &self.cells[start..start + 256]
    }
    pub(crate) fn changed_columns(&self, previous: &Self) -> [bool; 256] {
        let mut changed = std::array::from_fn(|i| {
            self.climate[i] != previous.climate[i] || self.column_at(i) != previous.column_at(i)
        });
        for (new, old) in [
            (&self.variants, &previous.variants),
            (&previous.variants, &self.variants),
        ] {
            for (&index, variant) in new {
                let column = index / 256;
                changed[column] |= old.get(&index) != Some(variant);
            }
        }
        changed
    }
    fn index(x: i32, y: i32, z: i32) -> usize {
        (y + 256 * (x + 16 * z)) as usize
    }
    pub(crate) fn set(&mut self, x: i32, y: i32, z: i32, id: u16) {
        let index = Self::index(x, y, z);
        self.cells[index] = id;
        // Replacing a packed value with a plain contents ID clears its old state.
        if !self.variants.is_empty() {
            self.variants.remove(&index);
        }
    }
    pub fn set_value(&mut self, x: i32, y: i32, z: i32, value: u32) {
        let index = Self::index(x, y, z);
        self.cells[index] = (value & 1023) as u16;
        let data = value >> 14;
        if data == 0 {
            self.variants.remove(&index);
        } else {
            self.variants.insert(index, data);
        }
    }
    pub fn data(&self, x: i32, y: i32, z: i32) -> u32 {
        self.variants
            .get(&Self::index(x, y, z))
            .copied()
            .unwrap_or(0)
    }
    pub fn id(&self, x: i32, y: i32, z: i32) -> u16 {
        if !(0..256).contains(&y) {
            return 0;
        }
        self.cells[Self::index(x, y, z)]
    }
    pub fn tint(&self, x: i32, y: i32, z: i32, id: u16, top: bool) -> [f32; 4] {
        let (t, h) = self.climate[(x + 16 * z) as usize];
        tint_color(id, t, h, y, top)
    }
}
pub fn tint_color(id: u16, t: u8, h: u8, y: i32, top: bool) -> [f32; 4] {
    let colors = match (id, top) {
        (8, true) | (19, _) => [
            [151, 184, 195],
            [210, 201, 93],
            [151, 184, 195],
            [79, 225, 56],
        ],
        (12, _) => [[96, 161, 123], [174, 164, 42], [96, 161, 123], [30, 191, 1]],
        (13, _) => [[76, 181, 96], [174, 109, 42], [66, 215, 116], [77, 235, 96]],
        (14, _) => [[96, 161, 155], [129, 174, 42], [96, 161, 155], [1, 191, 53]],
        (225, _) => [[90, 141, 165], [119, 152, 51], [86, 141, 165], [1, 158, 65]],
        (256, _) => [
            [146, 191, 176],
            [160, 191, 176],
            [146, 191, 166],
            [150, 201, 141],
        ],
        (263, _) => [[76, 181, 96], [174, 109, 42], [56, 205, 106], [67, 215, 86]],
        (197, _) => [
            [106, 161, 143],
            [174, 164, 42],
            [106, 161, 143],
            [30, 191, 1],
        ],
        (18, _) => [[0, 0, 120], [0, 80, 100], [0, 40, 85], [0, 113, 97]],
        (232, _) => [[80, 110, 90], [110, 110, 50], [80, 110, 90], [110, 110, 50]],
        (233, _) => [[50, 120, 110], [80, 120, 70], [50, 120, 110], [80, 120, 70]],
        _ => return [1.; 4],
    };
    let adjustment = (if y > 64 {
        -0.0008 * ((y - 64) * (y - 64)) as f32
    } else {
        0.1 * (64 - y) as f32
    })
    .round_ties_even() as i32;
    let t = ((t as i32 + adjustment) as f32 / 8.).clamp(0., 1.);
    let h = ((h as f32 - 4.) / 10.).clamp(0., 1.);
    let rgb = std::array::from_fn::<_, 3, _>(|i| {
        // Engine.Color.Lerp truncates to byte after each of the three lerps.
        let a = (colors[0][i] as f32 + (colors[1][i] - colors[0][i]) as f32 * t) as u8;
        let b = (colors[2][i] as f32 + (colors[3][i] - colors[2][i]) as f32 * t) as u8;
        let channel = (a as f32 + (b as f32 - a as f32) * h) as u8;
        Color::srgb(channel as f32 / 255., 0., 0.).to_linear().red
    });
    [rgb[0], rgb[1], rgb[2], 1.]
}
pub fn key(p: IVec3) -> IVec2 {
    IVec2::new(p.x >> 4, p.z >> 4)
}

/// Mesh sampling crosses a chunk edge only when the changed column sits on
/// that edge. At a corner, vertex lighting can also reach the diagonal mesh.
pub(crate) fn dirty_mesh_columns(dirty: &mut HashSet<IVec2>, k: IVec2, columns: [bool; 256]) {
    for (i, changed) in columns.into_iter().enumerate() {
        if !changed {
            continue;
        }
        let x = i % 16;
        let z = i / 16;
        for dx in -i32::from(x == 0)..=i32::from(x == 15) {
            for dz in -i32::from(z == 0)..=i32::from(z == 15) {
                dirty.insert(k + IVec2::new(dx, dz));
            }
        }
    }
}

#[derive(Resource)]
pub struct Terrain {
    pub weather: crate::weather::View,
    pub environment: crate::calendar::View,
    geo: Geography,
    pub seed: u32,
    pub flat: bool,
    pub source: Option<crate::regions::SourceWorld>,
    pub collidable: [bool; 1024],
    pub friction: [f32; 1024],
    pub no_smooth_rise: [bool; 1024],
    pub ray_flags: [u8; 1024],
    pub tiles: [u8; 1024],
    pub chunks: HashMap<IVec2, Chunk>,
    pub edits: HashMap<IVec2, HashMap<IVec3, u32>>,
    pub dirty: HashSet<IVec2>,
    pub(crate) meshing: HashSet<IVec2>,
    pub(crate) light_dirty: HashSet<IVec2>,
    pub lights: HashMap<IVec2, crate::lighting_wire::Packet>,
    // Client replicas only receive server chunks; they never generate missing terrain.
    pub replica: bool,
    /// Derived kinematic colliders. Static terrain and saves never contain these.
    pub moving: crate::moving_blocks::Space,
}
impl Terrain {
    pub fn new(seed: u32, flat: bool) -> Self {
        Self {
            geo: Geography::new(seed),
            environment: crate::calendar::View::default(),
            weather: Default::default(),
            seed,
            flat,
            source: None,
            collidable: [true; 1024],
            friction: [1.; 1024],
            no_smooth_rise: [false; 1024],
            ray_flags: {
                let mut flags = [3; 1024];
                for id in [18, 92] {
                    flags[id] = 4;
                }
                flags
            },
            tiles: [0; 1024],
            chunks: default(),
            edits: default(),
            dirty: default(),
            meshing: default(),
            light_dirty: default(),
            lights: default(),
            replica: false,
            moving: Default::default(),
        }
    }
    pub(crate) fn mesh_pending(&self, k: IVec2) -> bool {
        self.dirty.contains(&k) || self.meshing.contains(&k)
    }
    /// Snapshot only the chunks sampled by these mesh jobs, including their halo.
    pub(crate) fn mesh_snapshot(&self, keys: impl IntoIterator<Item = IVec2>) -> Self {
        let mut snapshot = Self::new(self.seed, self.flat);
        snapshot.replica = true;
        snapshot.environment = self.environment.clone();
        snapshot.tiles = self.tiles;
        for k in keys {
            for dx in -1..=1 {
                for dz in -1..=1 {
                    let neighbor = k + IVec2::new(dx, dz);
                    if let Some(chunk) = self.chunks.get(&neighbor) {
                        snapshot
                            .chunks
                            .entry(neighbor)
                            .or_insert_with(|| chunk.clone());
                    }
                }
            }
        }
        snapshot
    }
    pub fn set_environment(&mut self, view: crate::calendar::View) {
        let changed = (
            self.environment.season_temperature,
            self.environment.season_humidity,
        ) != (view.season_temperature, view.season_humidity);
        self.environment = view;
        if changed {
            self.dirty.extend(self.chunks.keys().copied());
        }
    }
    pub fn tint_at(&self, p: IVec3, id: u16, top: bool) -> [f32; 4] {
        let Some(c) = self.chunks.get(&key(p)) else {
            return [1.; 4];
        };
        if self.environment.season_temperature == 0 && self.environment.season_humidity == 0 {
            return c.tint(p.x & 15, p.y, p.z & 15, id, top);
        }
        let (t, h) = c.climate[((p.x & 15) + 16 * (p.z & 15)) as usize];
        let t = (i32::from(t) + self.environment.season_temperature).max(0) as u8;
        let h = (i32::from(h) + self.environment.season_humidity).max(0) as u8;
        tint_color(id, t, h, p.y, top)
    }
    pub fn light_at(&self, p: IVec3) -> u8 {
        if !(0..256).contains(&p.y) {
            return 0;
        }
        self.chunks
            .get(&key(p))
            .and_then(|c| c.light.as_ref())
            .map_or(0, |v| {
                v[(p.y + 256 * ((p.x & 15) + 16 * (p.z & 15))) as usize]
            })
    }
    pub fn display_light_at(&self, p: IVec3) -> u8 {
        self.display_sample(p).1
    }
    /// Fetch both inputs for a vertex sample with one chunk lookup.
    pub fn display_sample(&self, p: IVec3) -> (u32, u8) {
        if !(0..256).contains(&p.y) {
            return (0, 0);
        }
        let Some(c) = self.chunks.get(&key(p)) else {
            return (0, 0);
        };
        let index = Chunk::index(p.x & 15, p.y, p.z & 15);
        let value =
            u32::from(c.cells[index]) | (c.variants.get(&index).copied().unwrap_or(0) << 14);
        let light = c
            .light_preview
            .get(&index)
            .copied()
            .unwrap_or_else(|| c.light.as_ref().map_or(0, |l| l[index]));
        (value, light)
    }
    /// Current loaded shaft, including edits and water; never generated height.
    pub fn top_height(&self, x: i32, z: i32) -> i32 {
        self.chunks
            .get(&key(IVec3::new(x, 0, z)))
            .map_or(0, |chunk| {
                (0..256)
                    .rev()
                    .find(|&y| chunk.id(x & 15, y, z & 15) != 0)
                    .unwrap_or(0)
            })
    }
    /// The same coast boundary used by this terrain generator, independent of rendering.
    pub fn shore_distance(&self, x: i32, z: i32) -> f32 {
        if self.flat {
            (x as f32 + 199.).min(z as f32 + 199.)
        } else {
            Geography::shore(x as f32, z as f32)
        }
    }
    pub fn height(&self, x: i32, z: i32) -> i32 {
        if self.flat {
            return if x >= -199 && z >= -199 { 64 } else { 1 };
        }
        self.geo
            .height(x as f32, z as f32, Geography::shore(x as f32, z as f32))
            .floor() as i32
    }
    pub fn spawn(&mut self) -> Vec3 {
        if let Some(p) = self.source.as_ref().and_then(|s| s.position) {
            return p;
        }
        let (x, z) = if self.flat {
            (-196, -196)
        } else {
            self.geo.spawn()
        };
        let mut best = f32::NEG_INFINITY;
        let mut chosen = Vec3::ZERO;
        for dx in (-30..=30).step_by(2) {
            for dz in (-30..=30).step_by(2) {
                let p = IVec3::new(x + dx, 0, z + dz);
                self.ensure(key(p));
                let column = self.column(key(p), p.x & 15, p.z & 15);
                let h = column.iter().rposition(|&id| id != 0).unwrap_or(0);
                let top = column[h];
                let climate = self.chunks[&key(p)].climate[((p.x & 15) + 16 * (p.z & 15)) as usize];
                let score = -0.01 * ((dx * dx + dz * dz) as f32).sqrt()
                    - if (64..=85).contains(&h) { 0. } else { 5. }
                    - if climate.0 < 8 { 5. } else { 0. }
                    - if !self.collidable[top as usize] || matches!(top, 12 | 18) {
                        5.
                    } else {
                        0.
                    };
                if score > best {
                    best = score;
                    chosen = Vec3::new(
                        p.x as f32 + 0.5,
                        h as f32 + 1. + crate::locomotion::EYE + 0.01,
                        p.z as f32 + 0.5,
                    );
                }
            }
        }
        chosen
    }
    pub fn ensure(&mut self, k: IVec2) {
        if self.chunks.contains_key(&k) {
            return;
        }
        if self.replica {
            return;
        }
        let imported = self
            .source
            .as_ref()
            .and_then(|source| match source.chunk(k) {
                Ok(c) => c,
                Err(e) => {
                    error!("Failed to read original chunk {k:?}: {e}");
                    None
                }
            });
        let mut chunk = imported.unwrap_or_else(|| self.generate(k));
        if let Some(edits) = self.edits.get(&k) {
            for (&p, &id) in edits {
                chunk.set_value(p.x & 15, p.y, p.z & 15, id);
            }
        }
        self.chunks.insert(k, chunk);
        self.light_dirty.insert(k);
    }
    fn generate(&self, k: IVec2) -> Chunk {
        if !self.flat {
            return crate::generation::continent(&self.geo, self.seed, k);
        }
        let mut chunk = Chunk::empty();
        for x in 0..16 {
            for z in 0..16 {
                let land = k.x * 16 + x >= -199 && k.y * 16 + z >= -199;
                for y in 0..=SEA {
                    chunk.set(
                        x,
                        y,
                        z,
                        if y < 2 {
                            1
                        } else if !land {
                            18
                        } else if y == 64 {
                            8
                        } else {
                            2
                        },
                    );
                }
            }
        }
        chunk
    }
    pub fn get(&self, p: IVec3) -> u16 {
        if !(0..256).contains(&p.y) {
            return 0;
        }
        self.chunks
            .get(&key(p))
            .map_or(0, |c| c.cells[Chunk::index(p.x & 15, p.y, p.z & 15)])
    }
    pub fn furnace_cells(&self, k: IVec2) -> Vec<IVec3> {
        self.chunks.get(&k).map_or_else(Vec::new, |c| {
            c.cells
                .iter()
                .enumerate()
                .filter_map(|(i, &id)| {
                    matches!(id, 64 | 65).then_some(IVec3::new(
                        k.x * 16 + ((i >> 8) & 15) as i32,
                        (i & 255) as i32,
                        k.y * 16 + (i >> 12) as i32,
                    ))
                })
                .collect()
        })
    }
    pub fn value(&self, p: IVec3) -> u32 {
        if !(0..256).contains(&p.y) {
            return 0;
        }
        self.chunks.get(&key(p)).map_or(0, |c| {
            u32::from(c.id(p.x & 15, p.y, p.z & 15)) | (c.data(p.x & 15, p.y, p.z & 15) << 14)
        })
    }
    pub fn edit(&mut self, p: IVec3, id: u32) {
        if !(0..256).contains(&p.y) {
            return;
        }
        let k = key(p);
        self.ensure(k);
        // Client replicas cannot create authoritative chunks. Reject an edit
        // of an unloaded replica before recording any overlay or dirty state.
        let Some(chunk) = self.chunks.get_mut(&k) else {
            return;
        };
        chunk.set_value(p.x & 15, p.y, p.z & 15, id);
        self.edits.entry(k).or_default().insert(p, id);
        self.light_dirty.insert(k);
        for x in -1..=1 {
            for z in -1..=1 {
                self.dirty.insert(key(p + IVec3::new(x, 0, z)));
            }
        }
    }
    pub fn column(&self, k: IVec2, x: i32, z: i32) -> &[u16] {
        static EMPTY: [u16; 256] = [0; 256];
        self.chunks.get(&k).map_or(&EMPTY, |chunk| {
            let i = Chunk::index(x, 0, z);
            &chunk.cells[i..i + 256]
        })
    }
    #[cfg(test)]
    pub fn ray_hit(&self, start: Vec3, dir: Vec3) -> Option<RayHit> {
        crate::raycast::cast(self, start, dir, crate::raycast::Mode::Interaction, 6.)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn unloaded_replica_edit_is_rejected_without_generating_or_recording_terrain() {
        let mut world = Terrain::new(1, true);
        world.replica = true;
        let cell = IVec3::new(0, 65, 0);
        world.edit(cell, 3);
        assert!(world.chunks.is_empty());
        assert!(world.edits.is_empty() && world.dirty.is_empty() && world.light_dirty.is_empty());
        world.chunks.insert(IVec2::ZERO, Chunk::empty());
        world.edit(cell, 3);
        assert_eq!(world.value(cell), 3);
        assert_eq!(world.edits[&IVec2::ZERO][&cell], 3);
    }
    #[test]
    fn edited_boundary_survives_eviction_and_raycast_hits_face() {
        let mut world = Terrain::new(1, true);
        let k = IVec2::new(-1, 0);
        let block = IVec3::new(-1, 70, 1);
        world.edit(block, 73);
        assert!(world.dirty.contains(&IVec2::ZERO));
        world.chunks.remove(&k);
        world.ensure(k);
        assert_eq!(
            world
                .ray_hit(Vec3::new(2.3, 70.5, 1.5), Vec3::NEG_X)
                .map(|h| (h.cell, h.adjacent)),
            Some((block, block + IVec3::X))
        );
        assert_eq!(
            world
                .ray_hit(Vec3::new(7.5, 70.5, 1.5), Vec3::NEG_X)
                .map(|h| (h.cell, h.adjacent)),
            None
        );
        assert_eq!(world.get(IVec3::new(-1, 64, 0)), 8);
        assert_eq!(world.get(IVec3::new(-1, 63, 0)), 2);
    }
}
