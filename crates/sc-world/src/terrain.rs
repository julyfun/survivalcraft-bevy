use crate::sections::{BlockSections, COLUMN_AREA, LightSections, MeshChanges, cell_index};
use bevy::prelude::*;
use crate::geography::{Continent, Geography, HeightProgram, LANDFORM_SEMANTICS_VERSION};
use std::collections::{BTreeSet, HashMap, HashSet};
use std::sync::Arc;

#[cfg(all(target_arch = "wasm32", feature = "web-preview"))]
pub mod mesh_transfer;

#[cfg(any(test, all(target_arch = "wasm32", feature = "web-preview")))]
fn encode_collidable(values: &[bool; 1024]) -> [u8; 1024] {
    values.map(u8::from)
}

#[cfg(any(test, all(target_arch = "wasm32", feature = "web-preview")))]
fn decode_collidable(bytes: &[u8; 1024]) -> [bool; 1024] {
    bytes.map(|value| value != 0)
}

#[cfg(test)]
#[test]
fn mesh_collidable_round_trip_matches_snapshot() {
    let mut world = Terrain::new(0, false);
    world.collidable[17] = false;
    let snapshot = world.mesh_snapshot([]);
    assert_eq!(
        decode_collidable(&encode_collidable(&world.collidable)),
        snapshot.collidable
    );
}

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
    pub(crate) cells: BlockSections,
    pub band: std::ops::Range<u16>,
    pub hidden: Vec<u16>,
    pub climate: [(u8, u8); COLUMN_AREA],
    /// Decoded, authoritative replica light. Never inferred from daytime.
    pub light: Option<LightSections>,
    pub light_revision: u64,
    #[cfg(all(target_arch = "wasm32", feature = "web-preview"))]
    mesh_version: std::sync::Arc<()>,
}
impl Chunk {
    pub fn positions_of(&self, contents: u16) -> Vec<IVec3> {
        self.positions_matching(move |id| id == contents)
            .map(|(point, _)| point)
            .collect()
    }
    pub fn matching_sections<'a>(
        &'a self,
        matches: impl Fn(u16) -> bool + 'a,
    ) -> impl Iterator<Item = i32> + 'a {
        self.cells.matching(matches)
    }
    pub fn positions_matching<'a>(
        &'a self,
        matches: impl Fn(u16) -> bool + Copy + 'a,
    ) -> impl Iterator<Item = (IVec3, u16)> + 'a {
        let sections: Vec<_> = self.matching_sections(matches).collect();
        let count = sections.len();
        (0..COLUMN_AREA * count).flat_map(move |n| {
            let col = n / count;
            let (x, z) = (col / 16, col % 16);
            let base = sections[n % count] * 16;
            (base..base + 16).filter_map(move |y| {
                let id = self.cells.get(x, y, z);
                matches(id).then_some((IVec3::new(x as i32, y, z as i32), id))
            })
        })
    }
    pub fn top_y(&self, x: i32, z: i32) -> Option<i32> {
        self.cells.top_y(x, z, |id| id != 0)
    }
    pub fn section_column(&self, sy: i32, x: i32, z: i32) -> [u16; 16] {
        self.cells.column(sy, x, z)
    }
    pub fn empty() -> Self {
        Self {
            cells: BlockSections::default(),
            band: 0..crate::sections::MAX_SECTIONS as u16,
            hidden: Vec::new(),
            climate: [(12, 12); COLUMN_AREA],
            light: None,
            light_revision: 0,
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
    pub fn complete(&self) -> bool {
        self.band == (0..crate::sections::MAX_SECTIONS as u16) && self.hidden.is_empty()
    }
    pub fn known(&self, y: i32) -> bool {
        self.known_section((y >> 4) as u16)
    }
    pub(crate) fn known_section(&self, sy: u16) -> bool {
        self.band.contains(&sy) && !self.hidden.contains(&sy)
    }
    pub fn mesh_changes(&self, other: &Self) -> MeshChanges {
        if self.climate != other.climate || self.band != other.band || self.hidden != other.hidden {
            MeshChanges::all()
        } else {
            self.cells.changes(&other.cells)
        }
    }
    pub fn set(&mut self, x: i32, y: i32, z: i32, id: u16) {
        self.set_value(x, y, z, u32::from(id));
    }
    pub fn set_value(&mut self, x: i32, y: i32, z: i32, value: u32) {
        if sc_core::is_valid_y(y) {
            self.cells.set_value(cell_index(x, y, z) as usize, value);
        }
    }
    pub fn value(&self, x: i32, y: i32, z: i32) -> u32 {
        if !sc_core::is_valid_y(y) {
            return 0;
        }
        self.cells.value(cell_index(x, y, z) as usize)
    }
    pub fn data(&self, x: i32, y: i32, z: i32) -> u32 {
        self.value(x, y, z) >> 14
    }
    pub fn id(&self, x: i32, y: i32, z: i32) -> u16 {
        self.cells.get(x as usize, y, z as usize)
    }
}
pub(crate) fn pack_climate((t, h): (u8, u8)) -> u8 {
    t << 4 | h
}

pub fn unpack_climate(byte: u8) -> (u8, u8) {
    (byte >> 4, byte & 15)
}

pub fn seasonal_climate((t, h): (u8, u8), season: (i32, i32)) -> (u8, u8) {
    (
        (i32::from(t) + season.0).max(0) as u8,
        (i32::from(h) + season.1).max(0) as u8,
    )
}
pub fn tint_color(id: u16, t: u8, h: u8, y: i32, top: bool) -> [f32; 4] {
    let [r, g, b] = tint_srgb(id, t, h, y, top);
    Color::srgb_u8(r, g, b).to_linear().to_f32_array()
}

pub fn tint_srgb(id: u16, t: u8, h: u8, y: i32, top: bool) -> [u8; 3] {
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
        _ => return [255; 3],
    };
    let adjustment = (if y > 64 {
        -0.0008 * ((y - 64) * (y - 64)) as f32
    } else {
        0.1 * (64 - y) as f32
    })
    .round_ties_even() as i32;
    let t = ((t as i32 + adjustment) as f32 / 8.).clamp(0., 1.);
    let h = ((h as f32 - 4.) / 10.).clamp(0., 1.);
    std::array::from_fn(|i| {
        // Color lerp truncates to byte after each of the three channel interpolations.
        let a = (colors[0][i] as f32 + (colors[1][i] - colors[0][i]) as f32 * t) as u8;
        let b = (colors[2][i] as f32 + (colors[3][i] - colors[2][i]) as f32 * t) as u8;
        (a as f32 + (b as f32 - a as f32) * h) as u8
    })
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

pub fn landform_hash(program: &HeightProgram) -> [u8; 32] {
    let bytes = serde_json::to_vec(&(LANDFORM_SEMANTICS_VERSION, program))
        .unwrap_or_else(|e| unreachable!("landform serialization: {e}"));
    *blake3::hash(&bytes).as_bytes()
}

impl Terrain {
    pub fn geography(&self) -> &Geography {
        &self.geo
    }

    pub fn landform(&self) -> Option<&Arc<HeightProgram>> {
        self.geo.landform()
    }

    pub fn landform_hash(&self) -> [u8; 32] {
        self.landform_hash
    }

    /// At a corner, vertex lighting also reaches the diagonal mesh.
    pub fn dirty_mesh(&mut self, k: IVec2, MeshChanges { columns, sections }: MeshChanges) {
        let mut affected = [false; 9];
        for (i, changed) in columns.into_iter().enumerate() {
            if !changed {
                continue;
            }
            let x = i % 16;
            let z = i / 16;
            for dx in -i32::from(x == 0)..=i32::from(x == 15) {
                for dz in -i32::from(z == 0)..=i32::from(z == 15) {
                    affected[(4 + dx + 3 * dz) as usize] = true;
                }
            }
        }
        for (i, _) in affected.iter().enumerate().filter(|(_, b)| **b) {
            let n = k + IVec2::new(i as i32 % 3 - 1, i as i32 / 3 - 1);
            let fresh = self.dirty.insert(n);
            if sections.is_empty() {
                self.partial.remove(&n);
            } else if fresh || self.partial.contains_key(&n) {
                self.partial.entry(n).or_default().extend(&sections);
            }
        }
    }
}
pub const VISIBLE_SIGNS: usize = 12;
#[derive(Resource)]
pub struct Terrain {
    pub weather: crate::weather::View,
    pub environment: crate::calendar::View,
    geo: Geography,
    landform_hash: [u8; 32],
    pub seed: u32,
    pub flat: bool,
    pub source: Option<crate::regions::SourceWorld>,
    pub collidable: [bool; 1024],
    pub friction: [f32; 1024],
    pub no_smooth_rise: [bool; 1024],
    pub ray_flags: [u8; 1024],
    pub tiles: [u8; 1024],
    pub chunks: HashMap<IVec2, Chunk>,
    /// Player-placed magnets must remain discoverable after chunk eviction.
    pub magnets: BTreeSet<[i32; 3]>,
    pub signs: std::collections::BTreeMap<[i32; 3], crate::sign::SignData>,
    pub storage: std::sync::Mutex<crate::region_store::Store>,
    pub storage_error: Option<String>,
    pub dirty: HashSet<IVec2>,
    pub partial: HashMap<IVec2, std::collections::BTreeSet<i32>>,
    pub meshing: HashSet<IVec2>,
    pub light_dirty: HashMap<IVec2, std::ops::Range<i32>>,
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
        Self::with_landform(seed, flat, continent, None)
    }

    pub fn with_landform(
        seed: u32,
        flat: bool,
        continent: Continent,
        program: Option<Arc<HeightProgram>>,
    ) -> Self {
        let hash = program.as_deref().map_or([0; 32], landform_hash);
        Self::from_geography(
            seed,
            flat,
            Geography::with_landform(seed, continent, program),
            hash,
        )
    }

    fn from_geography(seed: u32, flat: bool, geo: Geography, landform_hash: [u8; 32]) -> Self {
        Self {
            geo,
            landform_hash,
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
            magnets: default(),
            signs: default(),
            storage: default(),
            storage_error: None,
            dirty: default(),
            partial: default(),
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
        let mut snapshot =
            Self::from_geography(self.seed, self.flat, self.geo.clone(), self.landform_hash);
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
    pub fn season(&self) -> (i32, i32) {
        (
            self.environment.season_temperature,
            self.environment.season_humidity,
        )
    }
    pub fn set_environment(&mut self, view: crate::calendar::View) {
        let changed = self.season() != (view.season_temperature, view.season_humidity);
        self.environment = view;
        if changed {
            self.partial.clear();
            self.dirty.extend(self.chunks.keys().copied());
        }
    }
    pub fn climate_at(&self, p: IVec3) -> Option<(u8, u8)> {
        let c = self.chunks.get(&key(p))?;
        let climate = c.climate[((p.x & 15) + 16 * (p.z & 15)) as usize];
        Some(seasonal_climate(climate, self.season()))
    }
    pub fn tint_at(&self, p: IVec3, id: u16, top: bool) -> [f32; 4] {
        let Some((t, h)) = self.climate_at(p) else {
            return [1.; 4];
        };
        tint_color(id, t, h, p.y, top)
    }
    pub fn light_at(&self, p: IVec3) -> u8 {
        self.try_light_at(p).unwrap_or(0)
    }
    pub fn try_light_at(&self, p: IVec3) -> Option<u8> {
        if !sc_core::is_valid_y(p.y) {
            return None;
        }
        self.chunks
            .get(&key(p))
            .filter(|c| c.known(p.y))
            .and_then(|c| c.light.as_ref())
            .map(|v| v.get((p.x & 15) as usize, p.y, (p.z & 15) as usize))
    }
    pub fn display_light_at(&self, p: IVec3) -> u8 {
        self.display_sample(p).1
    }
    /// Fetch both inputs for a vertex sample with one chunk lookup.
    pub fn display_sample(&self, p: IVec3) -> (u32, u8) {
        if !sc_core::is_valid_y(p.y) {
            return (0, 0);
        }
        let Some(c) = self.chunks.get(&key(p)) else {
            return (0, 0);
        };
        let index = cell_index(p.x, p.y, p.z) as usize;
        let value = c.cells.value(index);
        let light = c.light.as_ref().map_or(0, |l| l.get_index(index));
        (value, light)
    }
    /// Current loaded shaft, including edits and water; never generated height.
    pub fn top_height(&self, x: i32, z: i32) -> i32 {
        self.chunks
            .get(&key(IVec3::new(x, 0, z)))
            .and_then(|chunk| chunk.top_y(x, z))
            .unwrap_or(0)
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
    pub fn safe_spawn_column(&self, x: i32, z: i32) -> Option<i32> {
        let top = self.top_height(x, z);
        for y in (self.continent().ocean_level() + 1..=top).rev() {
            let value = self.value(IVec3::new(x, y, z));
            let id = (value & 1023) as u16;
            if matches!(id, 12 | 86 | 127)
                || crate::fluids::max_level(id).is_some()
                || crate::block_properties::is_leaf(value)
            {
                return None;
            }
            // Everything above the first support was checked on the way down.
            if id != 0 && self.collidable[id as usize] {
                return sc_core::is_valid_y(y + 2).then_some(y);
            }
        }
        None
    }

    pub fn try_spawn(&mut self) -> Result<Vec3, String> {
        if let Some(p) = self.source.as_ref().and_then(|s| s.position) {
            return Ok(p);
        }
        let (x, z) = if self.flat {
            self.geo.flat_spawn()
        } else {
            self.geo.spawn()
        };
        self.spawn_near(x, z, 30).or_else(|| {
            [(-96, 0), (96, 0), (0, -96), (0, 96)]
                .into_iter()
                .find_map(|(dx, dz)| self.spawn_near(x + dx, z + dz, 8))
        }).ok_or_else(|| "No safe land spawn found for custom terrain".into())
    }

    fn spawn_near(&mut self, x: i32, z: i32, radius: i32) -> Option<Vec3> {
        let mut best = f32::NEG_INFINITY;
        let mut chosen = None;
        for dx in (-radius..=radius).step_by(2) {
            for dz in (-radius..=radius).step_by(2) {
                let p = IVec3::new(x + dx, 0, z + dz);
                self.ensure(key(p));
                let h = if self.landform().is_some() {
                    let Some(y) = self.safe_spawn_column(p.x, p.z) else { continue };
                    y
                } else {
                    self.top_height(p.x, p.z)
                };
                let top = self.get(p.with_y(h));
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
                    chosen = Some(Vec3::new(
                        p.x as f32 + 0.5,
                        h as f32 + 1. + crate::locomotion::EYE + 0.01,
                        p.z as f32 + 0.5,
                    ));
                }
            }
        }
        chosen
    }
    pub fn ensure(&mut self, k: IVec2) {
        if self.replica || self.chunks.contains_key(&k) {
            return;
        }
        let storage = self
            .storage
            .get_mut()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let (chunk, error) = build_chunk(
            &self.geo,
            self.seed,
            self.flat,
            self.source.as_ref(),
            storage,
            k,
        );
        if let Some(error) = error {
            self.storage_error.get_or_insert(error);
        }
        self.chunks.insert(k, chunk);
        self.light_dirty.insert(k, 0..sc_core::WORLD_HEIGHT);
    }

    pub fn ensure_many(&mut self, keys: &[IVec2]) {
        if self.replica {
            return;
        }
        let mut seen = HashSet::new();
        let missing: Vec<_> = keys
            .iter()
            .copied()
            .filter(|&k| !self.chunks.contains_key(&k) && seen.insert(k))
            .collect();
        if missing.is_empty() {
            return;
        }
        let (geo, seed, flat, source) = (&self.geo, self.seed, self.flat, self.source.as_ref());
        let storage: &crate::region_store::Store = self
            .storage
            .get_mut()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let workers = if source.is_none() {
            #[cfg(not(target_arch = "wasm32"))]
            {
                std::thread::available_parallelism()
                    .map_or(1, usize::from)
                    .min(missing.len())
            }
            #[cfg(target_arch = "wasm32")]
            {
                1
            }
        } else {
            1
        };
        let built: Vec<_> = if workers > 1 {
            let chunk_size = missing.len().div_ceil(workers);
            std::thread::scope(|scope| {
                let mut handles = Vec::with_capacity(workers);
                for slice in missing.chunks(chunk_size) {
                    handles.push(scope.spawn(move || {
                        slice
                            .iter()
                            .map(|&k| (k, build_chunk(geo, seed, flat, None, storage, k)))
                            .collect::<Vec<_>>()
                    }));
                }
                handles
                    .into_iter()
                    .flat_map(|h| h.join().unwrap_or_else(|e| std::panic::resume_unwind(e)))
                    .collect()
            })
        } else {
            missing
                .iter()
                .map(|&k| (k, build_chunk(geo, seed, flat, source, storage, k)))
                .collect()
        };
        self.chunks.reserve(built.len());
        self.light_dirty.reserve(built.len());
        for (k, (chunk, error)) in built {
            if let Some(error) = error {
                self.storage_error.get_or_insert(error);
            }
            self.chunks.insert(k, chunk);
            self.light_dirty.insert(k, 0..sc_core::WORLD_HEIGHT);
        }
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
    pub fn get(&self, p: IVec3) -> u16 {
        if !sc_core::is_valid_y(p.y) {
            return 0;
        }
        self.chunks.get(&key(p)).map_or(0, |c| {
            c.cells.get((p.x & 15) as usize, p.y, (p.z & 15) as usize)
        })
    }
    pub fn furnace_cells(&self, k: IVec2) -> Vec<IVec3> {
        let Some(c) = self.chunks.get(&k) else {
            return Vec::new();
        };
        let origin = IVec3::new(k.x * 16, 0, k.y * 16);
        c.positions_matching(|id| matches!(id, 64 | 65))
            .map(|(p, _)| origin + p)
            .collect()
    }
    pub fn subscription(&self, k: IVec2, band: std::ops::Range<u16>, near: bool) -> Chunk {
        let source = &self.chunks[&k];
        let mut chunk = Chunk::empty();
        chunk.climate = source.climate;
        chunk.band = band.clone();
        // A sparse snapshot can certify empty space above the requested band.
        if band.start == 0 && source.complete() && !source.cells.has_from(band.end) {
            chunk.band = source.band.clone();
        }
        chunk.cells = source.cells.slice(band, |sy| {
            let hidden = !near && self.sealed(k, sy);
            if hidden {
                chunk.hidden.push(sy);
            }
            !hidden
        });
        chunk
    }
    /// Every exterior face must be covered by a known, opaque neighbor.
    pub fn sealed(&self, k: IVec2, sy: u16) -> bool {
        let origin = IVec3::new(k.x * 16, i32::from(sy) * 16, k.y * 16);
        let axes = [IVec3::Z, IVec3::X, IVec3::Y];
        for (axis, n) in axes.into_iter().enumerate() {
            let u = axes[(axis + 1) % 3];
            let v = axes[(axis + 2) % 3];
            for (offset, face) in [(-1, [0, 1, 4][axis]), (16, [2, 3, 5][axis])] {
                let start = origin + n * offset;
                let Some(c) = self.chunks.get(&key(start)) else {
                    return false;
                };
                if !c.known(start.y) {
                    return false;
                }
                for a in 0..16 {
                    for b in 0..16 {
                        let p = start + u * a + v * b;
                        let value = c.value(p.x, p.y, p.z);
                        if value == 0
                            || crate::shapes::ladders::face_transparent(value, face) != Some(false)
                            || crate::lighting::block(value).transparent
                        {
                            return false;
                        }
                    }
                }
            }
        }
        true
    }
    pub fn loaded_value(&self, p: IVec3) -> Option<u32> {
        if !sc_core::is_valid_y(p.y) {
            return None;
        }
        self.chunks
            .get(&key(p))
            .filter(|c| c.known(p.y))
            .map(|c| c.value(p.x, p.y, p.z))
    }
    pub fn value(&self, p: IVec3) -> u32 {
        self.loaded_value(p).unwrap_or(0)
    }
    pub fn nearby_signs(&self, eye: Vec3) -> Vec<([i32; 3], crate::sign::SignData)> {
        let x = eye.x.floor() as i32;
        let mut nearby = self.signs.range([x.saturating_sub(7), i32::MIN, i32::MIN]
            ..=[x.saturating_add(7), i32::MAX, i32::MAX])
            .filter_map(|(&cell, text)| {
                let d = (IVec3::from_array(cell).as_vec3() + Vec3::splat(0.5)).distance_squared(eye);
                (d <= 49.).then_some((d, cell, text))
            }).collect::<Vec<_>>();
        nearby.sort_by(|a,b| a.0.total_cmp(&b.0));
        nearby.into_iter().take(VISIBLE_SIGNS).map(|(_, cell, text)| (cell, text.clone())).collect()
    }
    pub fn compass_target(&self, eye: Vec3, spawn: [f32; 3]) -> [f32; 2] {
        self.magnets
            .iter()
            .map(|&p| IVec3::from_array(p).as_vec3() + Vec3::splat(0.5))
            .min_by(|a, b| a.distance_squared(eye).total_cmp(&b.distance_squared(eye)))
            .unwrap_or_else(|| Vec3::from_array(spawn))
            .xz()
            .to_array()
    }
    pub fn edit(&mut self, p: IVec3, id: u32) {
        if !sc_core::is_valid_y(p.y) {
            return;
        }
        let k = key(p);
        self.ensure(k);
        // Client replicas cannot create authoritative chunks. Reject an edit
        // of an unloaded replica before recording any overlay or dirty state.
        let Some(chunk) = self.chunks.get_mut(&k).filter(|c| c.known(p.y)) else {
            return;
        };
        let old = chunk.value(p.x, p.y, p.z);
        if crate::electric_parameter::sign(old) && old & 1023 != id & 1023 {
            self.signs.remove(&p.to_array());
        }
        if id & 1023 == 167 {
            self.magnets.insert(p.to_array());
        } else if old & 1023 == 167 {
            self.magnets.remove(&p.to_array());
        }
        let before = crate::lighting::block(old);
        let after = crate::lighting::block(id);
        chunk.set_value(p.x & 15, p.y, p.z & 15, id);
        // Direct sunlight can change down to the next opaque cell. Propagated
        // light loses at least one level per cell, so one section covers it.
        let mut base = p.y;
        if (before.transparent, before.attenuation) != (after.transparent, after.attenuation) {
            base = chunk
                .cells
                .matching(|_| true)
                .rev()
                .filter(|sy| sy * 16 < p.y)
                .flat_map(|sy| (sy * 16..(sy * 16 + 16).min(p.y)).rev())
                .find(|&y| !crate::lighting::block(u32::from(chunk.id(p.x, y, p.z))).transparent)
                .unwrap_or(0);
        }
        let start = (base / 16 - 1).max(0) * 16;
        let end = ((p.y / 16 + 2) * 16).min(sc_core::WORLD_HEIGHT);
        self.light_dirty
            .entry(k)
            .and_modify(|r| {
                r.start = r.start.min(start);
                r.end = r.end.max(end);
            })
            .or_insert(start..end);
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
        for x in -1..=1 {
            for z in -1..=1 {
                let n = key(p + IVec3::new(x, 0, z));
                if (self.dirty.insert(n) || self.partial.contains_key(&n)) && self.replica {
                    self.partial
                        .entry(n)
                        .or_default()
                        .extend(((p.y - 1) >> 4)..=((p.y + 1) >> 4));
                }
            }
        }
    }
    pub fn ray_hit(&self, start: Vec3, dir: Vec3) -> Option<RayHit> {
        crate::raycast::cast(self, start, dir, crate::raycast::Mode::Interaction, 6.)
    }
}
fn build_chunk(
    geo: &Geography,
    seed: u32,
    flat: bool,
    source: Option<&crate::regions::SourceWorld>,
    storage: &crate::region_store::Store,
    k: IVec2,
) -> (Chunk, Option<String>) {
    let imported = source.and_then(|source| match source.chunk(k) {
        Ok(c) => c,
        Err(e) => {
            error!("Failed to read original chunk {k:?}: {e}");
            None
        }
    });
    let mut chunk =
        imported.unwrap_or_else(|| crate::generation::generate_chunk(geo, seed, flat, k));
    let error = storage
        .visit_edits(k, |x, y, z, v| chunk.set_value(x, y, z, v))
        .err()
        .map(|error| format!("Cannot load terrain chunk {k}: {error}"));
    chunk.compact();
    (chunk, error)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn canyon_generation_matches_parallel_mesh_and_horizon_across_origin() {
        let p: HeightProgram = serde_json::from_str(include_str!(
            "../../../examples/canyon_mod/package/terrain.json"
        ))
        .unwrap();
        let canyon = || Terrain::with_landform(42, false, default(), Some(Arc::new(p.clone())));
        let mut world = canyon();
        let mut parallel = canyon();
        let mut vanilla = Terrain::new(42, false);
        let mut keys = [
            IVec2::NEG_ONE,
            IVec2::NEG_X,
            IVec2::NEG_Y,
            IVec2::ZERO,
            IVec2::new(17, 31),
            IVec2::new(64, 64),
        ];
        for &k in &keys {
            world.ensure(k);
            vanilla.ensure(k);
        }
        keys.reverse();
        parallel.ensure_many(&keys);
        let mesh = world.mesh_snapshot(keys);
        assert_eq!(mesh.landform_hash(), world.landform_hash());
        assert!(Arc::ptr_eq(
            mesh.landform().unwrap(),
            world.landform().unwrap()
        ));
        let mut changed = 0;
        let mut error = 0;
        for k in keys {
            let chunk = &world.chunks[&k];
            let other = &parallel.chunks[&k];
            assert_eq!(chunk.climate, other.climate);
            for x in 0..16 {
                for z in 0..16 {
                    for y in 0..crate::generation::GENERATION_HEIGHT {
                        assert_eq!(chunk.value(x, y, z), other.value(x, y, z));
                        changed +=
                            i32::from(chunk.value(x, y, z) != vanilla.chunks[&k].value(x, y, z));
                    }
                    let pos = k * 16 + IVec2::new(x, z);
                    let prediction = crate::horizon::sample_with_footprint(
                        mesh.geography(),
                        false,
                        pos,
                        Some(4),
                    );
                    error += (world.top_height(pos.x, pos.y) - i32::from(prediction.height)).abs();
                }
            }
        }
        assert!(changed > 10_000, "{changed} differing cells");
        assert!(
            error < keys.len() as i32 * 256 * 5,
            "total height error {error}"
        );
        for i in -16..16 {
            assert!((world.height(-1, i) - world.height(0, i)).abs() <= 16);
            assert!((world.height(i, -1) - world.height(i, 0)).abs() <= 16);
        }
        let pos = world.try_spawn().unwrap().floor().as_ivec3();
        let top = world.top_height(pos.x, pos.z);
        assert!(top > world.continent().ocean_level());
        assert!(!matches!(world.get(pos.with_y(top)), 0 | 18 | 92));
    }

    #[test]
    fn subscription_skips_only_sealed_distant_sections() {
        let mut world = Terrain::new(42, true);
        for k in Terrain::mesh_halo(IVec2::ZERO) {
            world.ensure(k);
        }
        let k = IVec2::ZERO;
        let p = IVec3::new(1, 35, 1);
        world.edit(p, 16);
        assert!(world.subscription(k, 0..16, true).complete());
        assert!(!world.subscription(k, 1..16, true).complete());
        assert!(!world.subscription(k, 0..16, false).complete());
        world.edit(IVec3::new(1, 8000, 1), 3);
        assert!(!world.subscription(k, 0..16, true).complete());
        let far = world.subscription(k, 0..16, false);
        assert!(!far.known(p.y));
        assert!(!far.known(8000));
        assert!(far.known(96));
        assert_eq!(world.subscription(k, 0..16, true).value(1, 35, 1), 16);
        world.edit(IVec3::new(-1, 35, 1), 0);
        assert_eq!(world.subscription(k, 0..16, false).value(1, 35, 1), 16);
        let mut replica = Terrain::new(42, true);
        replica.replica = true;
        replica.chunks.insert(k, far);
        replica.edit(p, 3);
        assert_eq!(replica.loaded_value(p), None);
        assert_eq!(replica.loaded_value(IVec3::Y * 96), Some(0));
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
    fn compass_tracks_magnets_across_chunk_eviction_and_removal() {
        let mut world = Terrain::new(1, true);
        let a = IVec3::new(-15, 65, 1);
        let b = IVec3::new(31, 65, 3);
        let spawn = [10., 65., 10.];
        let eye = Vec3::new(1., 67., 1.);
        world.edit(a, 167 | 1 << 14);
        world.edit(b, 167);
        world.chunks.clear();
        assert_eq!(world.compass_target(eye, spawn), [-14.5, 1.5]);
        assert_eq!(world.compass_target(b.as_vec3(), spawn), [31.5, 3.5]);
        world.edit(a, 3);
        assert_eq!(world.compass_target(eye, spawn), [31.5, 3.5]);
        world.edit(b, 0);
        assert_eq!(world.compass_target(eye, spawn), [10., 10.]);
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

    #[test]
    fn ensure_many_matches_sequential_ensure() {
        let mut seq = Terrain::new(12145, false);
        let mut par = Terrain::new(12145, false);
        let keys = [
            IVec2::new(-2, 1),
            IVec2::new(0, 0),
            IVec2::new(-2, 1),
            IVec2::new(3, -1),
            IVec2::new(1, 2),
        ];
        seq.edit(IVec3::new(0, 70, 0), 42);
        par.edit(IVec3::new(0, 70, 0), 42);
        seq.chunks.clear();
        par.chunks.clear();
        seq.light_dirty.clear();
        par.light_dirty.clear();
        for &k in &keys {
            seq.ensure(k);
        }
        par.ensure_many(&keys);
        assert_eq!(par.chunks.len(), seq.chunks.len());
        assert_eq!(par.light_dirty, seq.light_dirty);
        for (&k, expected) in &seq.chunks {
            let actual = &par.chunks[&k];
            assert_eq!(actual.climate, expected.climate);
            assert!((0..65536).all(|i| actual.cells.value(i) == expected.cells.value(i)));
        }
    }
}
