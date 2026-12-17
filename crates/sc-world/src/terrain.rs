use crate::sections::{BlockSections, LightSections};
use sc_core::noise::{Continent, Geography};
use bevy::prelude::*;
use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
};

#[cfg(all(target_arch = "wasm32", feature = "web-preview"))]
pub mod mesh_transfer;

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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LightMeta {
    pub revision: u64,
    pub terrain_revision: u64,
    pub hash: u64,
}

#[derive(Clone, Debug)]
pub struct Chunk {
    cells: BlockSections,
    variants: Arc<HashMap<usize, u32>>,
    pub climate: [(u8, u8); 256],
    /// Decoded, authoritative replica light. Never inferred from daytime.
    pub light: Option<LightSections>,
    pub light_revision: u64,
    /// One-hop visual continuity for newly excavated air until matching light arrives.
    pub light_preview: HashMap<usize, u8>,
    #[cfg(all(target_arch = "wasm32", feature = "web-preview"))]
    mesh_version: std::sync::Arc<()>,
}
impl Chunk {
    pub fn positions_of(&self, contents: u16) -> Vec<IVec3> {
        self.positions_matching(move |id| id == contents)
            .map(|(point, _)| point)
            .collect()
    }
    pub fn section_mask(&self, matches: impl Fn(u16) -> bool) -> u16 {
        self.cells.section_mask(matches)
    }
    pub fn positions_matching<'a>(
        &'a self,
        matches: impl Fn(u16) -> bool + Copy + 'a,
    ) -> impl Iterator<Item = (IVec3, u16)> + 'a {
        let mask = self.cells.section_mask(matches);
        // Block behavior notifications enumerate X, then Z, then Y.
        let x_range = if mask == 0 { 0..0 } else { 0..16 };
        x_range.flat_map(move |x| {
            (0..16).flat_map(move |z| {
                (0..16i32)
                    .filter(move |sec| (mask & (1u16 << sec)) != 0)
                    .flat_map(move |sec| {
                        let base_y = sec * 16;
                        (base_y..base_y + 16).filter_map(move |y| {
                            let id = self.cells.get(x, y, z);
                            matches(id).then_some((IVec3::new(x as i32, y, z as i32), id))
                        })
                    })
            })
        })
    }
    pub fn empty() -> Self {
        Self {
            variants: Arc::new(HashMap::new()),
            cells: BlockSections::empty(),
            climate: [(12, 12); 256],
            light: None,
            light_revision: 0,
            light_preview: HashMap::new(),
            #[cfg(all(target_arch = "wasm32", feature = "web-preview"))]
            mesh_version: std::sync::Arc::default(),
        }
    }
    pub fn compact(&mut self) {
        self.cells.compact();
        if let Some(light) = &mut self.light {
            light.compact();
        }
    }
    #[cfg(all(target_arch = "wasm32", feature = "web-preview"))]
    pub fn mark_mesh_changed(&mut self) {
        self.mesh_version = std::sync::Arc::default();
    }
    pub fn from_runs(runs: Vec<(u32, u32)>) -> Self {
        let mut chunk = Self::empty();
        let mut start = 0;
        let variants = Arc::make_mut(&mut chunk.variants);
        // The packet decoder has already validated the lengths and total size.
        for (len, value) in runs {
            let end = start + len as usize;
            let contents = (value & 1023) as u16;
            if contents != 0 {
                chunk.cells.fill_range(start, end, contents);
            }
            let variant = value >> 14;
            if variant != 0 {
                variants.extend((start..end).map(|i| (i, variant)));
            }
            start = end;
        }
        chunk.cells.compact();
        chunk
    }
    pub fn network_runs(&self) -> Vec<(u32, u32)> {
        fn encode(values: impl Iterator<Item = u32>) -> Vec<(u32, u32)> {
            let mut runs: Vec<(u32, u32)> = Vec::new();
            for value in values {
                if let Some((length, last)) = runs.last_mut()
                    && *last == value
                {
                    *length += 1;
                } else {
                    runs.push((1, value));
                }
            }
            runs
        }

        // Dense block data costs less to look up than to sort.
        if self.variants.len() > 65536 / 8 {
            return encode(self.cells.iter_flat().enumerate().map(|(index, contents)| {
                u32::from(contents) | (self.variants.get(&index).copied().unwrap_or(0) << 14)
            }));
        }
        // Chunk storage and the wire both enumerate Z, then X, then Y.
        // Walk sparse block data in that order instead of hashing every cell.
        let mut variants: Vec<_> = self
            .variants
            .iter()
            .map(|(&index, &data)| (index, data))
            .collect();
        variants.sort_unstable_by_key(|&(index, _)| index);
        let mut variants = variants.into_iter().peekable();
        encode(self.cells.iter_flat().enumerate().map(|(index, contents)| {
            let mut value = u32::from(contents);
            if let Some(&(position, data)) = variants.peek()
                && position == index
            {
                value |= data << 14;
                variants.next();
            }
            value
        }))
    }
    pub fn column_at(&self, column: usize) -> [u16; 256] {
        let mut out = [0u16; 256];
        self.cells.column_into(column, &mut out);
        out
    }
    pub fn changed_columns(&self, previous: &Self) -> [bool; 256] {
        let mut changed = std::array::from_fn(|i| {
            self.climate[i] != previous.climate[i] || !self.cells.column_eq(&previous.cells, i)
        });
        if !Arc::ptr_eq(&self.variants, &previous.variants) {
            for (new, old) in [
                (self.variants.as_ref(), previous.variants.as_ref()),
                (previous.variants.as_ref(), self.variants.as_ref()),
            ] {
                for (&index, variant) in new {
                    let column = index / 256;
                    changed[column] |= old.get(&index) != Some(variant);
                }
            }
        }
        changed
    }
    fn index(x: i32, y: i32, z: i32) -> usize {
        (y + 256 * (x + 16 * z)) as usize
    }
    pub fn set(&mut self, x: i32, y: i32, z: i32, id: u16) {
        let index = Self::index(x, y, z);
        self.cells.set(x as usize, y, z as usize, id);
        // Replacing a packed value with a plain contents ID clears its old state.
        if self.variants.contains_key(&index) {
            Arc::make_mut(&mut self.variants).remove(&index);
        }
    }
    pub fn set_value(&mut self, x: i32, y: i32, z: i32, value: u32) {
        let index = Self::index(x, y, z);
        self.cells
            .set(x as usize, y, z as usize, (value & 1023) as u16);
        let data = value >> 14;
        if data == 0 {
            if self.variants.contains_key(&index) {
                Arc::make_mut(&mut self.variants).remove(&index);
            }
        } else if self.variants.get(&index).copied() != Some(data) {
            Arc::make_mut(&mut self.variants).insert(index, data);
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
        self.cells.get(x as usize, y, z as usize)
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
        // Color lerp truncates to byte after each of the three channel interpolations.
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

/// Circular chunk window for rendering: keeps every chunk whose bounds intersect
/// the Euclidean view distance from any camera position inside `center`.
#[inline]
pub fn in_radial_mesh_range(center: IVec2, key: IVec2, radius: i32) -> bool {
    let offset = (key - center).abs();
    offset.max_element() <= radius
        && (offset - IVec2::ONE).max(IVec2::ZERO).length_squared() <= radius * radius
}

/// Circular chunk window for streaming/retention: adds one chunk of diagonal margin
/// so every meshed chunk's 3×3 halo is guaranteed to stay resident.
#[inline]
pub fn in_radial_stream_range(center: IVec2, key: IVec2, radius: i32) -> bool {
    let offset = (key - center).abs();
    let circle = radius + 1;
    offset.max_element() <= radius
        && (offset - IVec2::ONE).max(IVec2::ZERO).length_squared() <= circle * circle
}

/// Mesh sampling crosses a chunk edge only when the changed column sits on
/// that edge. At a corner, vertex lighting can also reach the diagonal mesh.
pub fn dirty_mesh_columns(dirty: &mut HashSet<IVec2>, k: IVec2, columns: [bool; 256]) {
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
    pub storage: std::sync::Mutex<crate::region_store::Store>,
    pub storage_error: Option<String>,
    pub dirty: HashSet<IVec2>,
    pub meshing: HashSet<IVec2>,
    pub light_dirty: HashSet<IVec2>,
    pub lights: HashMap<IVec2, LightMeta>,
    // Client replicas only receive server chunks; they never generate missing terrain.
    pub replica: bool,
    /// Derived kinematic colliders. Static terrain and saves never contain these.
    pub moving: crate::moving_blocks::Space,
}
impl Terrain {
    pub fn configure_blocks(&mut self, catalog: &crate::catalog::Catalog) {
        for (&id, block) in &catalog.blocks {
            let i = usize::from(id);
            self.tiles[i] = block.tile;
            self.collidable[i] = block.collidable;
            self.friction[i] = block.friction;
            self.no_smooth_rise[i] = block.no_smooth_rise;
            self.ray_flags[i] = block.ray_flags;
        }
    }

    pub fn new(seed: u32, flat: bool) -> Self {
        Self::with_continent(seed, flat, Continent::default())
    }

    pub fn continent(&self) -> Continent {
        *self.geo.continent()
    }

    pub fn with_continent(seed: u32, flat: bool, continent: Continent) -> Self {
        Self {
            geo: Geography::new(seed, continent),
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
            storage: default(),
            storage_error: None,
            dirty: default(),
            meshing: default(),
            light_dirty: default(),
            lights: default(),
            replica: false,
            moving: Default::default(),
        }
    }
    pub fn mesh_pending(&self, k: IVec2) -> bool {
        self.dirty.contains(&k) || self.meshing.contains(&k)
    }
    /// Snapshot only the chunks sampled by these mesh jobs, including their halo.
    pub fn mesh_snapshot(&self, keys: impl IntoIterator<Item = IVec2>) -> Self {
        let mut snapshot = Self::with_continent(self.seed, self.flat, self.continent());
        snapshot.replica = true;
        snapshot.environment = self.environment.clone();
        snapshot.tiles = self.tiles;
        snapshot.collidable = self.collidable;
        for k in keys {
            for neighbor in Self::mesh_halo(k) {
                if let Some(chunk) = self.chunks.get(&neighbor) {
                    snapshot
                        .chunks
                        .entry(neighbor)
                        .or_insert_with(|| chunk.clone());
                }
            }
        }
        snapshot
    }

    pub fn mesh_halo(k: IVec2) -> impl Iterator<Item = IVec2> {
        (-1..=1).flat_map(move |x| (-1..=1).map(move |z| k + IVec2::new(x, z)))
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
        self.try_light_at(p).unwrap_or(0)
    }
    pub fn try_light_at(&self, p: IVec3) -> Option<u8> {
        if !(0..256).contains(&p.y) {
            return None;
        }
        self.chunks
            .get(&key(p))
            .and_then(|c| c.light.as_ref())
            .map(|v| v.get((p.x & 15) as usize, p.y, (p.z & 15) as usize))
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
        let value = u32::from(c.cells.get((p.x & 15) as usize, p.y, (p.z & 15) as usize))
            | (c.variants.get(&index).copied().unwrap_or(0) << 14);
        let light = c
            .light_preview
            .get(&index)
            .copied()
            .unwrap_or_else(|| c.light.as_ref().map_or(0, |l| l.get_index(index)));
        (value, light)
    }
    /// Current loaded shaft, including edits and water; never generated height.
    pub fn top_height(&self, x: i32, z: i32) -> i32 {
        self.chunks
            .get(&key(IVec3::new(x, 0, z)))
            .and_then(|chunk| chunk.cells.top_nonzero_y((x & 15) as usize, (z & 15) as usize))
            .map_or(0, |y| y as i32)
    }
    /// The same coast boundary used by this terrain generator, independent of rendering.
    pub fn shore_distance(&self, x: i32, z: i32) -> f32 {
        self.shore(x as f32, z as f32)
    }
    pub fn shore(&self, x: f32, z: f32) -> f32 {
        if self.flat {
            self.geo.flat_shore(x, z)
        } else {
            self.geo.shore(x, z)
        }
    }
    pub fn height(&self, x: i32, z: i32) -> i32 {
        if self.flat {
            return self.continent().terrain_level;
        }
        self.geo
            .height(x as f32, z as f32, self.shore_distance(x, z))
            .floor() as i32
    }
    pub fn spawn(&mut self) -> Vec3 {
        if let Some(p) = self.source.as_ref().and_then(|s| s.position) {
            return p;
        }
        let (x, z) = if self.flat {
            self.geo.flat_spawn()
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
                    - if !self.collidable[top as usize] || matches!(top, 12 | 18 | 92) {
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
        if let Err(error) = self.storage_mut().apply(k, &mut chunk) {
            self.storage_error
                .get_or_insert_with(|| format!("Cannot load terrain chunk {k}: {error}"));
        }
        chunk.compact();
        self.chunks.insert(k, chunk);
        self.light_dirty.insert(k);
    }
    pub fn storage(&self) -> std::sync::MutexGuard<'_, crate::region_store::Store> {
        self.storage
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }
    pub fn storage_mut(&mut self) -> &mut crate::region_store::Store {
        self.storage
            .get_mut()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }
    fn generate(&self, k: IVec2) -> Chunk {
        if self.flat {
            crate::generation::flat(&self.geo, k)
        } else {
            crate::generation::continent(&self.geo, self.seed, k)
        }
    }
    pub fn get(&self, p: IVec3) -> u16 {
        if !(0..256).contains(&p.y) {
            return 0;
        }
        self.chunks
            .get(&key(p))
            .map_or(0, |c| c.cells.get((p.x & 15) as usize, p.y, (p.z & 15) as usize))
    }
    pub fn furnace_cells(&self, k: IVec2) -> Vec<IVec3> {
        let Some(c) = self.chunks.get(&k) else {
            return Vec::new();
        };
        let mask = c.cells.section_mask(|id| matches!(id, 64 | 65));
        if mask == 0 {
            return Vec::new();
        }
        let mut out = Vec::new();
        for z in 0..16 {
            for x in 0..16 {
                for sec in 0..16 {
                    if (mask & (1u16 << sec)) == 0 {
                        continue;
                    }
                    let base_y = sec * 16;
                    for y in base_y..base_y + 16 {
                        if matches!(c.cells.get(x, y, z), 64 | 65) {
                            out.push(IVec3::new(k.x * 16 + x as i32, y, k.y * 16 + z as i32));
                        }
                    }
                }
            }
        }
        out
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
        #[cfg(all(target_arch = "wasm32", feature = "web-preview"))]
        if self.replica {
            chunk.mark_mesh_changed();
        }
        if !self.replica {
            self.storage_mut()
                .pending
                .entry(k)
                .or_default()
                .insert(p, id);
        }
        self.light_dirty.insert(k);
        for x in -1..=1 {
            for z in -1..=1 {
                self.dirty.insert(key(p + IVec3::new(x, 0, z)));
            }
        }
    }
    pub fn column(&self, k: IVec2, x: i32, z: i32) -> [u16; 256] {
        self.chunks
            .get(&k)
            .map_or([0; 256], |chunk| chunk.column_at((x + 16 * z) as usize))
    }
    pub fn ray_hit(&self, start: Vec3, dir: Vec3) -> Option<RayHit> {
        crate::raycast::cast(self, start, dir, crate::raycast::Mode::Interaction, 6.)
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn network_runs_preserve_variants_and_merge_across_columns() {
        let mut chunk = Chunk::empty();
        let first = 8 | (1 << 14);
        let second = 8 | (2 << 14);
        chunk.set_value(15, 255, 15, second);
        chunk.set_value(1, 1, 0, second);
        chunk.set_value(1, 0, 0, first);
        chunk.set_value(0, 255, 0, first);

        assert_eq!(
            chunk.network_runs(),
            [(255, 0), (2, first), (1, second), (65_277, 0), (1, second)]
        );
        let dense = Chunk::from_runs(vec![(65_536, first)]);
        assert_eq!(dense.network_runs(), [(65_536, first)]);
    }

    #[test]
    fn unloaded_replica_edit_is_rejected_without_generating_or_recording_terrain() {
        let mut world = Terrain::new(1, true);
        world.replica = true;
        let cell = IVec3::new(0, 65, 0);
        world.edit(cell, 3);
        assert!(world.chunks.is_empty());
        assert!(
            world.storage().pending.is_empty()
                && world.dirty.is_empty()
                && world.light_dirty.is_empty()
        );
        world.chunks.insert(IVec2::ZERO, Chunk::empty());
        world.edit(cell, 3);
        assert_eq!(world.value(cell), 3);
        assert!(world.storage().pending.is_empty());
    }
    #[test]
    fn flat_island_has_four_shores_and_a_sealed_floor() {
        let settings = Continent {
            terrain: 3,
            island: [30., 50.],
            shore: 0.,
            terrain_level: 12,
            terrain_block: 7,
            ocean_block: 92,
            temperature: -16.,
            humidity: 4.,
            ..default()
        };
        let mut world = Terrain::with_continent(42, true, settings);
        for (x, z, land) in [
            (-199, -199, true),
            (-169, -149, true),
            (-200, -180, false),
            (-180, -200, false),
            (-168, -180, false),
            (-180, -148, false),
        ] {
            let p = IVec3::new(x, 12, z);
            world.ensure(key(p));
            let chunk = &world.chunks[&key(p)];
            assert_eq!(chunk.climate[0], (0, 15));
            assert_eq!(world.get(IVec3::new(x, 1, z)), 1);
            assert_eq!(world.get(IVec3::new(x, 2, z)), if land { 7 } else { 92 });
            assert_eq!(world.get(p), if land { 7 } else { 92 });
            assert_eq!(world.get(p + IVec3::Y), 0);
            assert_eq!(chunk.data(x & 15, 12, z & 15), if land { 0 } else { 16 });
        }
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
