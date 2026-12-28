//! One snapped grid for streamed and seed-derived terrain.
use super::{CORNERS, FACE_SHADE, Landscape};
use crate::{air_fog::HorizonRange, air_fog_view, world_texture::WorldAtlas};
use bevy::{
    asset::RenderAssetUsages,
    mesh::{Indices, MeshTag, PrimitiveTopology},
    prelude::*,
    pbr::{MaterialPipeline, MaterialPipelineKey},
    mesh::MeshVertexBufferLayoutRef,
    render::{render_resource::{AsBindGroup, RenderPipelineDescriptor, SpecializedMeshPipelineError}, storage::ShaderBuffer},
    shader::ShaderRef,
    tasks::{AsyncComputeTaskPool, Task, futures::check_ready},
};
use sc_client::{
    Player, Session,
    client::Client,
    options::{HorizonOptions, Options},
};
use sc_core::noise::{Continent, Geography};
use sc_world::{
    horizon::{Cover, HorizonQuality, Sample, Samples, Tile, TileKey, sample_with_footprint},
    terrain::Terrain,
};

use std::{
    collections::HashMap,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

pub(crate) fn backdrop(distance: f32) -> f32 {
    (1.1 * distance / crate::air_fog::HORIZON_VERTICAL).max(4096.)
}

pub(crate) fn far(distance: f32) -> f32 {
    1.15 * backdrop(distance)
}

type Tiles = HashMap<TileKey, Arc<Tile>>;
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Source {
    Resident,
    Live,
    Visited,
}
type Inputs<'a> = [&'a Tiles; 3];
type Revisions = HashMap<(Source, TileKey), u64>;

impl Source {
    fn step(self, grid: Grid) -> Option<i32> {
        match self {
            Self::Resident => (grid.step <= 16).then_some(1),
            Self::Live => grid.live.then_some(grid.step),
            Self::Visited => Some(grid.step),
        }
    }
}
const SOURCES: [Source; 3] = [Source::Resident, Source::Live, Source::Visited];

#[derive(Clone, Copy)]
struct Sources {
    options: HorizonOptions,
    live: bool,
}

impl Sources {
    fn distance(self) -> i32 {
        self.options.distance as i32
    }

    fn rings(self, eye: Vec2, near: i32) -> Vec<Ring> {
        let target = self.distance();
        if target == 0 {
            return Vec::new();
        }
        let half = i32::from(self.options.sanitized_half());
        let mut step = i32::from(self.options.sanitized_base_step());
        let max_step = i32::from(self.options.sanitized_max_step());
        let dense_rings = match self.options.quality {
            HorizonQuality::Low | HorizonQuality::Medium => 0,
            HorizonQuality::High => 2,
            HorizonQuality::Ultra => 5,
        };
        while half * step < near {
            step *= 2;
        }
        let mut finer = None;
        let mut plan = Vec::new();
        loop {
            let center = (eye / (2 * step) as f32).round().as_ivec2() * (2 * step);
            let base_factor = if plan.len() < dense_rings { 2 } else { 1 };
            let desired = (step / base_factor).min(max_step).max(1);
            // Bound each ring's cell grid with a power-of-two factor so ilog2 indexing stays exact.
            let max_factor = 1 << (256 / half).max(1).ilog2();
            let factor = (step / desired).clamp(1, max_factor);
            let grid = Grid {
                center,
                step: step / factor,
                seed: self.options.seed_fill,
                live: self.live,
            };
            // Chunk centers are culled at the near distance. Allow for a half
            // chunk and the grid's snap when bounding possible mask edges.
            let reach = near + 8 + step;
            let masked = near > 0 && (finer.is_none() || half * step / 2 <= reach);
            plan.push(Ring {
                half: half * factor,
                mask_radius: if masked { reach } else { 0 },
                grid,
                finer,
            });
            if (half - 1) * step >= target {
                return plan;
            }
            finer = Some(grid);
            step *= 2;
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
struct Grid {
    center: IVec2,
    step: i32,
    seed: bool,
    live: bool,
}

#[derive(Clone, Copy, PartialEq)]
struct Ring {
    mask_radius: i32,
    half: i32,
    grid: Grid,
    finer: Option<Grid>,
}

#[derive(Default)]
struct SeedPlane {
    origin: IVec2,
    side: i32,
    cells: Vec<Option<Sample>>,
}

impl SeedPlane {
    fn shift(&mut self, origin: IVec2, side: i32) {
        let delta = origin - self.origin;
        self.origin = origin;
        if self.side != side || delta.abs().max_element() >= side {
            self.side = side;
            self.cells = Vec::new();
        } else if delta != IVec2::ZERO && !self.cells.is_empty() {
            // One overlapping copy, then clear the exposed rows and wrapped columns.
            let lo = (-delta).max(IVec2::ZERO);
            let hi = IVec2::splat(side) - delta.max(IVec2::ZERO);
            let start = (lo.y * side + lo.x) as usize;
            let end = ((hi.y - 1) * side + hi.x) as usize;
            let src = (lo.y + delta.y) * side + lo.x + delta.x;
            self.cells
                .copy_within(src as usize..src as usize + (end - start), start);
            self.cells[..start].fill(None);
            self.cells[end..].fill(None);
            if delta.x != 0 {
                for z in lo.y..hi.y - 1 {
                    let i = (z * side + hi.x) as usize;
                    self.cells[i..i + delta.x.unsigned_abs() as usize].fill(None);
                }
            }
        }
    }

    // Split cold sampling by row. Shifted windows fill only their missing edges lazily.
    fn fill(&mut self, pool: &AsyncComputeTaskPool, ring: Ring, surface: &Surface) {
        use bevy::tasks::ParallelSliceMut;
        let side = self.side as usize;
        self.cells.resize(side * side, None);
        self.cells.par_chunk_map_mut(pool, side, |z, row| {
            for (x, slot) in row.iter_mut().enumerate() {
                let p = (self.origin + IVec2::new(x as i32, z as i32)) * ring.grid.step;
                if !ring.carved(p) && surface.known(ring.grid, p).is_none() {
                    *slot = Some(surface.predict(ring.grid, p));
                }
            }
        });
    }
}

#[derive(Default)]
struct Seeds(Vec<SeedPlane>);

impl Seeds {
    // One window per power-of-two spacing. At the cap the outer window
    // contains both rings, including the shared edge.
    fn aligned(mut self, plan: &[Ring]) -> Self {
        let mut next = Self::default();
        for ring in plan.iter().rev().filter(|r| r.grid.seed) {
            let step = ring.grid.step;
            let level = step.ilog2() as usize;
            if next.0.len() <= level {
                next.0.resize_with(level + 1, SeedPlane::default);
            }
            let plane = &mut next.0[level];
            if plane.side != 0 {
                continue;
            }
            if let Some(old) = self.0.get_mut(level) {
                *plane = std::mem::take(old);
            }
            let side = 2 * ring.half;
            let origin = ring.grid.center / step - IVec2::splat(ring.half);
            plane.shift(origin, side);
        }
        next
    }

    fn get(&mut self, step: i32, p: IVec2, sample: impl FnOnce() -> Sample) -> Sample {
        let plane = &mut self.0[step.ilog2() as usize];
        let q = p / step - plane.origin;
        debug_assert!(q.min_element() >= 0 && q.max_element() < plane.side);
        let i = (q.x + q.y * plane.side) as usize;
        if plane.cells.is_empty() {
            plane.cells.resize((plane.side * plane.side) as usize, None);
        }
        if let Some(value) = plane.cells[i] {
            return value;
        }
        let value = sample();
        plane.cells[i] = Some(value);
        value
    }
}

struct Palette {
    averages: Arc<[Vec3]>,
    slots: [u8; 1024],
    season: (i32, i32),
    natural_tint: bool,
}

struct Surface<'a> {
    palette: Palette,
    tiles: Inputs<'a>,
    geo: &'a Geography,
    flat: bool,
    settings: HorizonOptions,
}

#[derive(Clone, Copy)]
enum Column<'a> {
    Single(Sample),
    Live(&'a Samples, usize),
}

fn column_top(s: Sample) -> f32 {
    f32::from(s.height)
        + match s.cover {
            Cover::Snow => 1.125,
            Cover::None if (s.block_value >> 14) & 16 != 0 =>
                sc_world::fluids::level_height(s.block_value).unwrap_or(1.),
            Cover::None => 1.,
        }
}
impl Column<'_> {
    // Highest first, with exclusive top edges including any thin snow.
    fn layers(self) -> impl Iterator<Item = (f32, f32, Sample)> {
        let (single, live) = match self {
            Self::Single(s) => (Some((0, s)), None),
            Self::Live(tile, i) => (None, Some(tile.layers(i))),
        };
        single
            .into_iter()
            .chain(live.into_iter().flatten())
            .map(|(low, s)| (f32::from(low), column_top(s), s))
    }
}

#[derive(Clone, Copy, PartialEq)]
struct Face {
    low: f32,
    high: f32,
    dir: usize,
    id: u16,
    slot: u32,
    tint: [u8; 3],
    boundary: bool,
}

impl<'a> Surface<'a> {
    fn predict(&self, grid: Grid, p: IVec2) -> Sample {
        sample_with_footprint(
            self.geo,
            self.flat,
            p,
            self.settings.detailed().then_some(grid.step),
        )
    }

    fn known(&self, grid: Grid, p: IVec2) -> Option<Column<'a>> {
        for source in SOURCES {
            let map = self.tiles[source as usize];
            if map.is_empty() {
                continue;
            }
            let Some(step) = source.step(grid) else {
                continue;
            };
            let key = TileKey::at(p, step as u16);
            let Some(tile) = map.get(&key) else { continue };
            let local = (p - key.origin()) / step;
            let i = (local.x + 16 * local.y) as usize;
            if tile.samples.known(i) {
                return Some(Column::Live(&tile.samples, i));
            }
        }
        None
    }

    fn at(&self, grid: Grid, p: IVec2, seeds: &mut Seeds) -> Option<Column<'a>> {
        self.known(grid, p).or_else(|| {
            grid.seed
                .then(|| Column::Single(seeds.get(grid.step, p, || self.predict(grid, p))))
        })
    }

    fn face(&self, p: IVec2, sample: Sample, dir: usize, low: f32, high: f32) -> Face {
        let value = if dir == 4 {
            sample.top_value()
        } else {
            sample.block_value
        };
        let id = (value & 1023) as u16;
        let cell = IVec3::new(p.x, sample.height as i32, p.y);
        let climate = sc_world::terrain::unpack_climate(sample.climate);
        let (t, h) = sc_world::terrain::seasonal_climate(climate, self.palette.season);
        let (slot, tint) = super::fixed_material(value, cell, self.palette.natural_tint, || Some((t, h)))
            .map(|(slot, [r, g, b, _])| (slot, Color::linear_rgb(r, g, b).to_srgba().to_vec3()))
            .unwrap_or_else(|| {
                let fluid = sc_world::fluids::max_level(id).map(|_| 0);
                super::face_material(&self.palette.slots, value, dir, false, fluid, |id, top| {
                    let srgb = if self.palette.natural_tint {
                        super::natural_tint_srgb(id, t, h, cell.y, top)
                    } else {
                        sc_world::terrain::tint_srgb(id, t, h, cell.y, top)
                    };
                    Vec3::from_array(srgb.map(f32::from)) / 255.
                })
            });
        Face {
            low,
            high,
            dir,
            id,
            slot,
            boundary: false,
            tint: tint.to_array().map(|v| (v * 63.).round() as u8),
        }
    }

    fn caps(&self, p: IVec2, column: Column, faces: &mut Faces) {
        let mut layers = column.layers().peekable();
        let mut ceiling = f32::INFINITY;
        while let Some((low, high, s)) = layers.next() {
            if high < ceiling {
                faces.push(self.face(p, s, 4, high, high));
            }
            if low > 0. && layers.peek().is_none_or(|&(_, top, _)| top < low) {
                faces.push(self.face(p, s, 5, low, low));
            }
            ceiling = low;
        }
    }

    fn walls(
        &self,
        dir: usize,
        a: Option<(IVec2, Column)>,
        b: Option<(IVec2, Column)>,
        boundary: bool,
        faces: &mut Faces,
    ) {
        // A missing tile is unknown. A received column with no layers is air.
        let (Some(a), Some(b)) = (a, b) else { return };
        // Two solid columns have at most one exposed wall.
        if !boundary && let (Column::Single(x), Column::Single(y)) = (a.1, b.1) {
            let (h, k) = (column_top(x), column_top(y));
            if h > k {
                faces.push(self.face(a.0, x, dir, k, h));
            } else if k > h {
                faces.push(self.face(b.0, y, dir + 2, h, k));
            }
            return;
        }
        for ((p, column), neighbor, dir) in [(a, b.1, dir), (b, a.1, dir + 2)] {
            for (low, mut high, s) in column.layers() {
                for (bottom, top, _) in neighbor.layers() {
                    if top <= low {
                        break;
                    }
                    if bottom >= high {
                        continue;
                    }
                    if top < high {
                        faces.push(self.face(p, s, dir, top, high));
                    }
                    // The mask can remove either column after meshing.
                    if boundary {
                        let mut face = self.face(p, s, dir, bottom.max(low), top.min(high));
                        face.boundary = true;
                        faces.push(face);
                    }
                    high = bottom;
                    if high <= low {
                        break;
                    }
                }
                if high > low {
                    faces.push(self.face(p, s, dir, low, high));
                }
            }
        }
    }
}

#[derive(Default)]
struct Scratch<'a> {
    columns: Vec<Option<(IVec2, Column<'a>)>>,
    faces: Faces,
    edges: Vec<i32>,
    cells: Vec<u32>,
}

// A cell can contain several independent faces. Merge by face, not layer index.
#[derive(Default)]
struct Faces {
    items: Vec<Option<Face>>,
    offsets: Vec<usize>,
}

impl Faces {
    fn push(&mut self, face: Face) {
        self.items.push(Some(face));
    }

    fn finish_cell(&mut self) -> bool {
        let occupied = self.offsets.last() != Some(&self.items.len());
        self.offsets.push(self.items.len());
        occupied
    }

    fn merge(&mut self, side: usize, mut emit: impl FnMut(usize, usize, usize, Face)) {
        let cell = |i: usize| self.offsets[i]..self.offsets[i + 1];
        let count = self.offsets.len() - 1;
        for i in 0..count {
            for k in cell(i) {
                let Some(face) = self.items[k].take() else {
                    continue;
                };
                let matches = |j| self.items[cell(j)].contains(&Some(face));
                let width = 1
                    + (i + 1..(i / side + 1) * side)
                        .take_while(|&j| matches(j))
                        .count();
                let height = 1
                    + (i + side..count)
                        .step_by(side)
                        .take_while(|&j| (j..j + width).all(matches))
                        .count();
                emit(i, width, height, face);
                if width == 1 && height == 1 {
                    continue;
                }
                for row in 0..height {
                    let start = i + row * side;
                    for slot in &mut self.items[self.offsets[start]..self.offsets[start + width]] {
                        if *slot == Some(face) {
                            *slot = None;
                        }
                    }
                }
            }
        }
        self.items.clear();
        self.offsets.truncate(1);
    }
}

#[derive(Default)]
struct Quads {
    positions: Vec<[f32; 3]>,
    colors: Vec<[f32; 4]>,
    tiles: Vec<[f32; 2]>,
    indices: Vec<u32>,
}

impl Quads {
    fn push(&mut self, surface: &Surface, p: IVec2, size: IVec2, face: Face) {
        let base = self.positions.len() as u32;
        let origin = Vec3::new(p.x as f32, face.low, p.y as f32);
        let span = Vec3::new(size.x as f32, face.high - face.low, size.y as f32);
        self.positions.extend(
            CORNERS[face.dir].map(|c| (origin + span * IVec3::from_array(c).as_vec3()).to_array()),
        );
        let avg = surface.palette.averages[face.slot as usize];
        let tint = Vec3::from_array(face.tint.map(f32::from)) / 63.;
        let rgb = avg * tint * FACE_SHADE[face.dir];
        let code = 16 * usize::from(face.boundary)
            + 2 * face.dir
            + usize::from(!sc_world::fluids::is_water(face.id));
        self.colors.extend([rgb.extend(code as f32).to_array(); 4]);
        if surface.settings.detailed() {
            self.tiles
                .extend([[face.slot as f32, avg.element_sum() / 3.]; 4]);
        }
        self.indices.extend([0, 1, 2, 0, 2, 3].map(|i| base + i));
    }

    fn mesh(self) -> Option<Mesh> {
        if self.indices.is_empty() {
            return None;
        }
        let mut mesh = Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::RENDER_WORLD,
        )
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, self.positions)
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, self.colors)
        .with_inserted_indices(Indices::U32(self.indices));
        if !self.tiles.is_empty() {
            mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, self.tiles);
        }
        Some(mesh)
    }
}

impl Ring {
    fn radius(self) -> i32 {
        self.half * self.grid.step
    }

    fn window(self) -> (u16, IVec2, IVec2) {
        let step = self.grid.step as u16;
        let extent = IVec2::splat(self.radius());
        (
            step,
            TileKey::at(self.grid.center - extent, step).tile_xz,
            TileKey::at(self.grid.center + extent - IVec2::ONE, step).tile_xz,
        )
    }

    fn requests(plan: &[Self], center: IVec2, limit: u16) -> Vec<TileKey> {
        let mut keys = Vec::new();
        for &ring in plan {
            let (step, lo, hi) = ring.window();
            for z in lo.y..=hi.y {
                for x in lo.x..=hi.x {
                    let key = TileKey {
                        tile_xz: IVec2::new(x, z),
                        step,
                    };
                    if key.allowed(center, limit) && ring.uses(Source::Live, key) {
                        keys.push(key);
                    }
                }
            }
        }
        keys.sort_unstable_by_key(|k| {
            let s = i32::from(k.step);
            let delta = k.tile_xz * s - center;
            (
                (delta * 2 + IVec2::splat(s)).length_squared(),
                s,
                k.tile_xz.x,
                k.tile_xz.y,
            )
        });
        keys.dedup();
        keys
    }

    fn carved(self, p: IVec2) -> bool {
        let Some(finer) = self.finer else {
            return false;
        };
        let local = p - finer.center;
        let radius = self.radius() / 2;
        local.cmpge(IVec2::splat(-radius)).all() && local.cmplt(IVec2::splat(radius)).all()
    }

    // The coarse ring reads only the perimeter of the finer grid inside its hole.
    fn uses(self, source: Source, key: TileKey) -> bool {
        let step = i32::from(key.step);
        let lo = key.origin();
        let hi = lo + IVec2::splat(16 * step - 1);
        let overlaps = |center: IVec2, radius: i32| {
            lo.cmplt(center + radius).all() && hi.cmpge(center - radius).all()
        };
        let radius = self.radius();
        if source.step(self.grid) == Some(step)
            && overlaps(self.grid.center, radius)
            && !(self.carved(lo) && self.carved(hi))
        {
            return true;
        }
        self.finer.is_some_and(|fine| {
            let inner = radius / 2 - fine.step;
            source.step(fine) == Some(step)
                && overlaps(fine.center, radius / 2)
                && !(lo.cmpge(fine.center - inner).all() && hi.cmplt(fine.center + inner).all())
        })
    }

    fn dependencies(self, tiles: Inputs<'_>) -> impl Iterator<Item = ((Source, TileKey), u64)> {
        SOURCES
            .into_iter()
            .zip(tiles)
            .flat_map(move |(source, map)| {
                map.iter().filter_map(move |(&key, t)| {
                    self.uses(source, key)
                        .then_some(((source, key), t.revision))
                })
            })
    }

    fn mesh<'a>(
        self,
        surface: &Surface<'a>,
        seeds: &mut Seeds,
        scratch: &mut Scratch<'a>,
    ) -> (Coverage, Option<Mesh>) {
        let revisions = self.dependencies(surface.tiles).collect();
        if self.grid.seed
            && !surface.flat
            && let Some(pool) = AsyncComputeTaskPool::try_get()
        {
            let plane = &mut seeds.0[self.grid.step.ilog2() as usize];
            if plane.cells.is_empty() && pool.thread_num() > 1 {
                plane.fill(pool, self, surface);
            }
        }
        let (cells, quads) = self.build(surface, scratch, |grid, p| surface.at(grid, p, seeds));
        (
            Coverage {
                ring: self,
                revisions,
                cells,
            },
            quads.mesh(),
        )
    }

    fn build<'a>(
        self,
        surface: &Surface,
        scratch: &mut Scratch<'a>,
        mut sample: impl FnMut(Grid, IVec2) -> Option<Column<'a>>,
    ) -> (Vec<u32>, Quads) {
        let side = (2 * self.half) as usize;
        let Grid { step, center, .. } = self.grid;
        let origin = IVec2::splat(-self.radius());
        let offset = |i: usize| origin + IVec2::new((i % side) as i32, (i / side) as i32) * step;
        let Scratch {
            columns,
            faces,
            edges,
            cells,
        } = scratch;
        cells.clear();
        cells.resize((side * side).div_ceil(32), 0);
        columns.clear();
        columns.reserve(side * side);
        faces.items.reserve(side * side);
        faces.offsets.clear();
        faces.offsets.reserve(side * side + 1);
        faces.offsets.push(0);
        for i in 0..side * side {
            let p = center + offset(i);
            let column = if self.carved(p) {
                None
            } else {
                sample(self.grid, p).map(|c| (p, c))
            };
            columns.push(column);
            if let Some((p, c)) = column {
                surface.caps(p, c, faces);
            }
            if faces.finish_cell() {
                cells[i / 32] |= 1 << (i % 32);
            }
        }

        let mut quads = Quads::default();
        faces.merge(side, |i, w, h, face| {
            quads.push(
                surface,
                offset(i),
                IVec2::new(w as i32, h as i32) * step,
                face,
            )
        });

        // A coarse cell can straddle multiple chunks. At an interior cut
        // both sides refer to the same column, so only mask faces survive.
        let spacing = if self.mask_radius > 0 {
            step.min(16)
        } else {
            step
        };
        edges.clear();
        edges.reserve(side + 1);
        for (dir, across, along, stride) in
            [(1, IVec2::X, IVec2::Y, 1), (0, IVec2::Y, IVec2::X, side)]
        {
            for line in (spacing..side as i32 * step).step_by(spacing as usize) {
                edges.clear();
                edges.push(0);
                let start = origin + across * line;
                let boundary = self.mask_radius > 0 && (center + start).dot(across) % 16 == 0;
                let left = ((line - 1) / step) as usize * stride;
                let right = (line / step) as usize * stride;
                for k in 0..side {
                    let i = k * (side / stride);
                    let (a, b) = (columns[left + i], columns[right + i]);
                    let p = center + start + along * k as i32 * step;
                    let boundary =
                        boundary && (p - center).abs().max_element() <= self.mask_radius + step;
                    // Only the outer ring emits the seam, at the inner ring's spacing.
                    if let Some(fine) = self.finer
                        && a.is_some() != b.is_some()
                        && self.carved(if a.is_none() { p - across * step } else { p })
                    {
                        let first = if a.is_none() {
                            p - across * fine.step
                        } else {
                            p
                        };
                        for j in 0..step / fine.step {
                            let q = first + along * j * fine.step;
                            let c = sample(fine, q).map(|c| (q, c));
                            surface.walls(dir, a.or(c), b.or(c), boundary, faces);
                            faces.finish_cell();
                            edges.push(k as i32 * step + (j + 1) * fine.step);
                        }
                    } else {
                        surface.walls(dir, a, b, boundary, faces);
                        faces.finish_cell();
                        edges.push((k as i32 + 1) * step);
                    }
                }
                faces.merge(edges.len() - 1, |i, w, _, face| {
                    let p = start + along * edges[i];
                    quads.push(surface, p, along * (edges[i + w] - edges[i]), face);
                });
            }
        }
        (std::mem::take(cells), quads)
    }
}

struct Coverage {
    ring: Ring,
    revisions: Revisions,
    cells: Vec<u32>,
}

impl Coverage {
    // New keys at the leading edge do not change the source in the overlap.
    fn shifted_to(&self, next: &Self) -> bool {
        if self.ring == next.ring {
            return false;
        }
        let mut shifted = self.ring;
        shifted.grid.center = next.ring.grid.center;
        if let (Some(a), Some(b)) = (&mut shifted.finer, next.ring.finer) {
            a.center = b.center;
        }
        let retained = |a: &Self, b: &Self| {
            a.revisions
                .keys()
                .all(|&(src, key)| !b.ring.uses(src, key) || b.revisions.contains_key(&(src, key)))
        };
        shifted == next.ring && retained(self, next) && retained(next, self)
    }

    // Power-of-two grids align with chunks. Each hit covers a whole cell or a whole chunk.
    fn covered_area(&self, key: IVec2) -> i32 {
        let ring = self.ring;
        let side = 2 * ring.half;
        let pos = key * 16 - ring.grid.center + IVec2::splat(ring.radius());
        let cell = |p: IVec2| p.div_euclid(IVec2::splat(ring.grid.step));
        let lo = cell(pos).max(IVec2::ZERO);
        let hi = cell(pos + IVec2::splat(15)).min(IVec2::splat(side - 1));
        let mut area = 0;
        for z in lo.y..=hi.y {
            for x in lo.x..=hi.x {
                let i = (z * side + x) as usize;
                if self.cells[i / 32] & (1 << (i % 32)) != 0 {
                    area += ring.grid.step.min(16).pow(2);
                }
            }
        }
        area
    }

    fn current(&self, tiles: Inputs<'_>) -> bool {
        let mut count = 0;
        for (key, rev) in self.ring.dependencies(tiles) {
            if self.revisions.get(&key) != Some(&rev) {
                return false;
            }
            count += 1;
        }
        count == self.revisions.len()
    }

    // Ring equality includes the finer grid at the seam. Its samples also
    // participate in the revision check, including missing tiles.
    fn claim(&self, missing: &mut Vec<Ring>, tiles: Inputs<'_>) -> bool {
        if let Some(i) = missing.iter().position(|&r| r == self.ring)
            && self.current(tiles)
        {
            missing.remove(i);
            return true;
        }
        false
    }
}

// One word per chunk: weight (8), first section (11), exclusive end (11).
#[derive(Clone, PartialEq, bevy::render::render_resource::ShaderType)]
pub(crate) struct ChunkMask {
    rows: [UVec4; 1024],
}

impl ChunkMask {
    pub(crate) fn new() -> Self {
        Self {
            rows: [UVec4::ZERO; 1024],
        }
    }

    fn address(local: IVec2) -> Option<(usize, usize)> {
        let p = local.as_uvec2();
        (p.max_element() < 64).then(|| ((p.y * 16 + p.x / 4) as usize, (p.x % 4) as usize))
    }

    pub(crate) fn weight(&self, local: IVec2) -> u8 {
        Self::address(local).map_or(0, |(row, word)| self.rows[row][word] as u8)
    }

    pub(crate) fn cover(&mut self, local: IVec2, weight: u8, band: &std::ops::Range<u16>) {
        if let Some((row, word)) = Self::address(local) {
            self.rows[row][word] =
                u32::from(weight) | (u32::from(band.start) << 8) | (u32::from(band.end) << 19);
        }
    }
}

pub use super::layers::{FragmentOverride as HorizonOverride, HorizonOverrides};

#[derive(Clone, Default, PartialEq, Eq, Hash)]
pub struct HorizonKey {
    fragment: Option<Handle<Shader>>,
}

#[derive(Asset, TypePath, AsBindGroup, Clone)]
#[bind_group_data(HorizonKey)]
pub struct HorizonMaterial {
    #[uniform(0)]
    mask: ChunkMask,
    key: HorizonKey,
    #[uniform(1)]
    light_blend: Vec2,
    #[uniform(1)]
    origin: IVec2,
    #[texture(2)]
    #[sampler(3)]
    pub(crate) atlas: Handle<Image>,
    from: f32,
    target: f32,
    start: f32,
    #[storage(102, read_only, visibility(fragment))]
    shared_fog: Handle<ShaderBuffer>,
    #[texture(103)]
    #[sampler(104)]
    pub(crate) reflection_texture: Handle<Image>,
    #[storage(105, read_only, visibility(fragment))]
    pub(crate) shared_reflection: Handle<ShaderBuffer>,
}

impl From<&HorizonMaterial> for HorizonKey {
    fn from(material: &HorizonMaterial) -> Self { material.key.clone() }
}

impl Material for HorizonMaterial {
    fn vertex_shader() -> ShaderRef {
        Self::fragment_shader()
    }
    fn fragment_shader() -> ShaderRef {
        "shaders/horizon.wesl".into()
    }
    fn specialize(
        _: &MaterialPipeline,
        descriptor: &mut RenderPipelineDescriptor,
        _: &MeshVertexBufferLayoutRef,
        key: MaterialPipelineKey<Self>,
    ) -> Result<(), SpecializedMeshPipelineError> {
        if let Some(shader) = key.bind_group_data.fragment
            && let Some(fragment) = &mut descriptor.fragment
        {
            fragment.shader = shader;
        }
        Ok(())
    }
    fn enable_prepass() -> bool {
        false
    }
    fn enable_shadows() -> bool {
        false
    }
}

impl Landscape {
    pub(crate) fn chunk_mask<'a>(
        &self,
        materials: &'a Assets<HorizonMaterial>,
    ) -> Option<(&'a ChunkMask, IVec2)> {
        materials
            .get(&self.horizon.material)
            .map(|m| (&m.mask, m.origin))
    }

    pub(crate) fn set_mask(
        &self,
        materials: &mut Assets<HorizonMaterial>,
        origin: IVec2,
        mask: ChunkMask,
    ) {
        if let Some(mut mat) = materials.get_mut(&self.horizon.material) {
            if mat.origin != origin || mat.mask != mask {
                mat.origin = origin;
                mat.mask = mask;
            }
            let blend = self.horizon.fade.as_ref().map_or(1., |f| f.blend);
            if mat.light_blend.y != blend {
                mat.light_blend.y = blend;
            }
        }
    }
}

type Batch = Vec<(Coverage, Option<Mesh>)>;

struct Fade {
    old: Vec<Entity>,
    from: f32,
    blend: f32,
}

struct InFlight {
    abort: Arc<AtomicBool>,
    task: Task<(Batch, Seeds)>,
}

#[derive(Default)]
pub(crate) struct Horizon {
    material: Handle<HorizonMaterial>,
    visible: Vec<(Coverage, Option<Entity>)>,
    fade: Option<Fade>,
    distance: f32,
    limit: u16,
    requested: Vec<Ring>,
    center: IVec2,
    keys: Vec<TileKey>,
    task: Option<InFlight>,
    replan: Arc<AtomicBool>,
    spare_cells: Vec<u32>,
    seeds: Seeds,
    source: ([u8; 16], u32, Continent, bool, [u8; 32]),
    season: (i32, i32),
    natural_tint: bool,
    settings: HorizonOptions,
}

impl Horizon {
    pub(crate) fn has_backdrop(&self, key: IVec2) -> bool {
        self.visible
            .iter()
            .filter(|(_, e)| e.is_some())
            .map(|(c, _)| c.covered_area(key))
            .sum::<i32>()
            >= 16 * 16
    }

    fn drop_visible(&mut self, commands: &mut Commands) {
        self.distance = 0.;
        for (mut coverage, entity) in self.visible.drain(..) {
            if coverage.cells.capacity() > self.spare_cells.capacity() {
                self.spare_cells = std::mem::take(&mut coverage.cells);
            }
            if let Some(e) = entity {
                commands.entity(e).despawn();
            }
        }
        if let Some(fade) = self.fade.take() {
            for e in fade.old {
                commands.entity(e).despawn();
            }
        }
    }

    pub(super) fn clear(&mut self, commands: &mut Commands) {
        self.task = None;
        self.seeds = Seeds::default();
        self.material = Handle::default();
        self.drop_visible(commands);
        self.spare_cells = Vec::new();
    }

    fn take_ready(&mut self) -> Option<Batch> {
        let mut flight = self.task.take()?;
        let Some((batch, seeds)) = check_ready(&mut flight.task) else {
            self.task = Some(flight);
            return None;
        };
        self.seeds = seeds;
        Some(if flight.abort.load(Ordering::Relaxed) {
            Vec::new()
        } else {
            batch
        })
    }

    fn bind_world(&mut self, commands: &mut Commands, id: [u8; 16], world: &Terrain) {
        let source = (
            id,
            world.seed,
            world.continent(),
            world.flat,
            world.landform_hash(),
        );
        if self.source != source {
            self.clear(commands);
            self.source = source;
        }
    }

    fn update_inputs(
        &mut self,
        commands: &mut Commands,
        season: (i32, i32),
        atlas_changed: bool,
        natural_tint: bool,
        settings: HorizonOptions,
    ) {
        let reset = self.settings.quality != settings.quality
            || self.settings.seed_fill != settings.seed_fill;
        if reset {
            self.seeds = Seeds::default();
            self.task = None;
        }
        if reset || atlas_changed || self.season != season || self.natural_tint != natural_tint {
            self.season = season;
            self.natural_tint = natural_tint;
            self.settings = settings;
            if let Some(in_flight) = &self.task {
                in_flight.abort.store(true, Ordering::Relaxed);
            }
            self.drop_visible(commands);
        }
    }

    fn light(
        &mut self,
        world: &Terrain,
        materials: &mut Assets<HorizonMaterial>,
        atlas: &Handle<Image>,
        now: f32,
        reflection: &crate::reflection::PlanarReflection,
    ) {
        let env = &world.environment;
        let light = super::light_intensity(sc_world::lighting::sky(env.sky, env.moon));
        if let Some(mat) = materials.get(&self.material) {
            if mat.atlas == *atlas && mat.target == light && mat.light_blend.x == light {
                return;
            }
            let Some(mut mat) = materials.get_mut(&self.material) else { return };
            if mat.atlas != *atlas {
                mat.atlas = atlas.clone();
            }
            if mat.target != light {
                mat.from = mat.light_blend.x;
                mat.start = now;
                mat.target = light;
            }
            if mat.light_blend.x != light {
                mat.light_blend.x = light.lerp(mat.from, super::relight::remaining(mat.start, now));
            }
        } else {
            self.material = materials.add(HorizonMaterial {
                mask: ChunkMask::new(),
                key: HorizonKey::default(),
                origin: IVec2::ZERO,
                atlas: atlas.clone(),
                light_blend: Vec2::new(light, 1.),
                from: light,
                target: light,
                start: now,
                shared_fog: Handle::default(),
                reflection_texture: reflection.fallback(),
                shared_reflection: reflection.buffer(),
            });
        }
    }

    fn advance(&mut self, commands: &mut Commands, dt: f32, enabled: bool) {
        let Some(fade) = &mut self.fade else { return };
        let step = dt / super::FADE_SECONDS;
        // Retrace the same pixels if the first appearance is interrupted.
        if !enabled && fade.from == 0. && fade.old.is_empty() {
            fade.blend -= step;
            if fade.blend <= 0. {
                self.clear(commands);
            }
            return;
        }
        fade.blend += step;
        if fade.blend < 1. {
            return;
        }
        for e in fade.old.drain(..) {
            commands.entity(e).despawn();
        }
        for e in self.visible.iter().filter_map(|(_, e)| *e) {
            commands.entity(e).insert(MeshTag::default());
        }
        self.fade = None;
    }

    fn replace(&mut self, commands: &mut Commands, plan: &[Ring], blend: bool) {
        let mut old = Vec::new();
        self.visible.retain_mut(|(coverage, entity)| {
            let keep = plan.contains(&coverage.ring);
            if !keep && coverage.cells.capacity() > self.spare_cells.capacity() {
                self.spare_cells = std::mem::take(&mut coverage.cells);
            }
            if !keep && let Some(e) = entity {
                if blend {
                    commands.entity(*e).insert(MeshTag::new(1));
                    old.push(*e);
                } else {
                    commands.entity(*e).despawn();
                }
            }
            keep
        });
        self.fade = blend.then_some(Fade {
            old,
            from: self.distance,
            blend: 0.,
        });
    }

    fn stop(&mut self, commands: &mut Commands) {
        if self.fade.is_none() && self.distance == 0. {
            self.clear(commands);
            return;
        }
        self.task = None;
        self.seeds = Seeds::default();
        if self.fade.is_none() {
            self.replace(commands, &[], true);
            self.distance = 0.;
        }
    }

    fn pending(&self, plan: &[Ring], tiles: Inputs<'_>) -> (Vec<Ring>, Vec<Ring>) {
        let mut missing = plan.to_vec();
        let mut keep = Vec::new();
        for (coverage, _) in &self.visible {
            if coverage.claim(&mut missing, tiles) {
                keep.push(coverage.ring);
            }
        }
        // Repair the published prefix atomically, then extend it one ring at a time.
        missing.truncate((self.visible.len() - keep.len()).max(1));
        (keep, missing)
    }

    fn refresh(
        &mut self,
        commands: &mut Commands,
        meshes: &mut Assets<Mesh>,
        world: &Terrain,
        tiles: Inputs<'_>,
        atlas: &WorldAtlas,
        plan: Vec<Ring>,
    ) {
        let mut batch = if self.task.is_some() {
            let Some(batch) = self.take_ready() else {
                return;
            };
            batch
        } else {
            Vec::new()
        };
        let (keep, mut missing) = self.pending(&plan, tiles);
        let additive = keep.len() == self.visible.len();
        batch.retain_mut(|(c, _)| {
            let valid = c.claim(&mut missing, tiles);
            if !valid && c.cells.capacity() > self.spare_cells.capacity() {
                self.spare_cells = std::mem::take(&mut c.cells);
            }
            valid
        });
        if !additive && missing.is_empty() {
            let shifted = keep.len() + batch.len() == self.visible.len()
                && batch.iter().all(|(next, mesh)| {
                    self.visible.iter().any(|(old, entity)| {
                        entity.is_some() == mesh.is_some() && old.shifted_to(next)
                    })
                });
            let blend = !shifted
                && (batch.iter().any(|(_, m)| m.is_some())
                    || self
                        .visible
                        .iter()
                        .any(|(c, e)| e.is_some() && !keep.contains(&c.ring)));
            self.replace(commands, &keep, blend);
        }
        if missing.is_empty() {
            for (coverage, mesh) in batch {
                let center = coverage.ring.grid.center;
                let entity = mesh.map(|mesh| {
                    commands
                        .spawn((
                            Mesh3d(meshes.add(mesh)),
                            MeshTag::new(if self.fade.is_some() { 2 } else { 0 }),
                            MeshMaterial3d(self.material.clone()),
                            Transform::from_xyz(center.x as f32, 0., center.y as f32),
                            bevy::light::NotShadowCaster,
                        ))
                        .id()
                });
                self.visible.push((coverage, entity));
            }
            return;
        }
        let previous = std::mem::take(&mut self.seeds);
        let cells = std::mem::take(&mut self.spare_cells);
        let replan = self.replan.clone();
        replan.store(false, Ordering::Relaxed);
        let abort = Arc::new(AtomicBool::new(false));
        let task_abort = abort.clone();
        let tiles = SOURCES.map(|source| {
            tiles[source as usize]
                .iter()
                .filter(|(key, _)| missing.iter().any(|r| r.uses(source, **key)))
                .map(|(&k, t)| (k, t.clone()))
                .collect::<Tiles>()
        });
        let geo = world.geography().clone();
        let flat = world.flat;
        let settings = self.settings;
        let palette = Palette {
            averages: atlas.averages.clone(),
            slots: world.tiles,
            season: self.season,
            natural_tint: self.natural_tint,
        };
        let task = AsyncComputeTaskPool::get().spawn(async move {
            let surface = Surface {
                palette,
                tiles: tiles.each_ref(),
                geo: &geo,
                flat,
                settings,
            };
            let mut seeds = previous.aligned(&plan);
            let mut scratch = Scratch { cells, ..default() };
            for (i, ring) in missing.into_iter().enumerate() {
                bevy::tasks::futures_lite::future::yield_now().await;
                if task_abort.load(Ordering::Relaxed) {
                    break;
                }
                // Always finish one ring, even when tiles arrive every frame.
                if i > 0 && replan.load(Ordering::Relaxed) {
                    break;
                }
                batch.push(ring.mesh(&surface, &mut seeds, &mut scratch));
            }
            (batch, seeds)
        });
        self.task = Some(InFlight { abort, task });
    }

    fn ready_distance(&self, eye: Vec2, requested: i32) -> f32 {
        let rings = self
            .visible
            .iter()
            .filter_map(|(c, entity)| entity.map(|_| c.ring));
        let Some(mut ring) = rings.clone().find(|r| r.finer.is_none()) else {
            return 0.;
        };
        // At the step cap several consecutive rings can share the same grid.
        while let Some(next) = rings
            .clone()
            .find(|r| r.finer == Some(ring.grid) && r.radius() == 2 * ring.radius())
        {
            ring = next;
        }
        let offset = (eye - ring.grid.center.as_vec2()).abs().max_element();
        let covered = ring.radius() as f32 - offset.max(ring.grid.step as f32);
        covered.clamp(0., requested as f32)
    }
}

type HorizonInputs<'w> = (
    Res<'w, Terrain>,
    Res<'w, WorldAtlas>,
    Res<'w, Time<Real>>,
    Res<'w, HorizonOverrides>,
    Res<'w, crate::reflection::PlanarReflection>,
    Res<'w, super::SurfaceLayers>,
);

pub fn update(
    mut commands: Commands,
    (mut client, options, game): (ResMut<Client>, Res<Options>, Res<Session>),
    (world, atlas, time, overrides, reflection, layers): HorizonInputs,
    mut scene: ResMut<Landscape>,
    (mut meshes, mut materials): (ResMut<Assets<Mesh>>, ResMut<Assets<HorizonMaterial>>),
    mut air: ResMut<air_fog_view::Presentation>,
    mut camera: Single<(&Transform, &mut Projection), With<Player>>,
) {
    let eye = camera.0.translation.xz();
    let horizon = &mut scene.horizon;
    let mut settings = options.horizon;
    settings.seed_fill &= client.seed_terrain_available;
    let limit = settings.remote_limit(game.rules.live_terrain);
    horizon.bind_world(&mut commands, client.world_id, &world);
    let center = client
        .terrain_center()
        .filter(|_| !atlas.averages.is_empty() && settings.distance as u16 > 0);
    if limit < horizon.limit {
        // No retiring server geometry after consent or range is withdrawn.
        horizon.task = None;
        horizon.visible.retain(|(coverage, entity)| {
            if !coverage.revisions.keys().any(|(s, _)| *s == Source::Live) {
                return true;
            }
            if let Some(e) = entity {
                commands.entity(*e).despawn();
            }
            false
        });
        if let Some(fade) = horizon.fade.take() {
            for e in fade.old {
                commands.entity(e).despawn();
            }
        }
    }
    horizon.advance(&mut commands, time.delta_secs(), center.is_some());
    horizon.update_inputs(
        &mut commands,
        world.season(),
        !atlas.pending_reload && atlas.is_changed(),
        layers.routes.natural_tint,
        settings,
    );
    if let Some(center) = center {
        let sources = Sources {
            options: settings,
            live: limit > 0,
        };
        horizon.light(&world, &mut materials, &atlas.image, time.elapsed_secs(), &reflection);
        let fragment = overrides.0.selected(&options.graphics);
        if materials.get(&horizon.material).is_some_and(|material| material.key.fragment != fragment)
            && let Some(mut material) = materials.get_mut(&horizon.material)
        {
            material.key.fragment = fragment;
        }
        // Coalesce arrivals while the previous pair is on screen. Re-plan from
        // the latest camera and tile revisions before accepting another batch.
        let plan = sources.rings(eye, options.mesh_radius(&client) * 16);
        let warm = client
            .visits
            .update(plan.iter().copied().map(Ring::window).collect(), limit > 0);
        let moved = horizon.requested != plan;
        if limit != horizon.limit || horizon.center != center || moved {
            horizon.limit = limit;
            horizon.center = center;
            horizon.keys = if limit == 0 {
                Vec::new()
            } else {
                Ring::requests(&plan, center, limit)
            };
            horizon.requested.clone_from(&plan);
        }
        client.pull_horizon(&horizon.keys, warm);
        if horizon.fade.is_none() {
            let changed = client.take_horizon_changes();
            if horizon.task.is_some() && (moved || changed) {
                horizon.replan.store(true, Ordering::Relaxed);
            }
            if changed
                || horizon.task.is_some()
                || horizon.visible.len() != plan.len()
                || horizon.visible.iter().any(|(c, _)| !plan.contains(&c.ring))
            {
                horizon.refresh(
                    &mut commands,
                    &mut meshes,
                    &world,
                    [
                        &client.visits.current,
                        client.server_tiles(),
                        &client.visits.visible,
                    ],
                    &atlas,
                    plan,
                );
            }
            horizon.distance = horizon.ready_distance(eye, sources.distance());
        }
    } else {
        client.pull_horizon(&[], false);
        horizon.limit = 0;
        horizon.keys.clear();
        horizon.stop(&mut commands);
    }
    let to = horizon.distance;
    let (from, blend) = horizon
        .fade
        .as_ref()
        .map_or((to, 1.), |f| (f.from, f.blend));
    air.horizon = HorizonRange { from, to, blend };
    let far = far(air.horizon.distance());
    if let Projection::Perspective(p) = camera.1.bypass_change_detection()
        && p.far != far
    {
        p.far = far;
        camera.1.set_changed();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sc_client::options::HorizonDistance;
    use sc_world::horizon::HorizonQuality::*;

    #[test]
    fn displayed_ground_keeps_ownership_while_revealed_sections_await_light() {
        use sc_world::{
            protocol::ChunkData, sections::LightSections, terrain::Chunk, terrain_wire,
        };

        let key = IVec2::ZERO;
        let mut world = Terrain::new(42, true);
        let mut chunk = Chunk::empty();
        chunk.band = 59..80;
        chunk.set(8, 1110, 8, 7);
        chunk.hidden.push(60);
        chunk.light = Some(LightSections::uniform(15));
        world.chunks.insert(key, chunk);

        let mut app = App::new();
        let ground = app
            .world_mut()
            .spawn((Mesh3d::default(), MeshTag::default(), Visibility::Inherited))
            .id();
        let mut scene = Landscape::default();
        let published = scene.meshes.entry(key).or_default();
        published.band = world.chunks[&key].band.clone();
        published
            .layers
            .insert((crate::render::LayerId::Opaque, 69), ground);
        let mut materials = Assets::default();
        scene.horizon.light(&world, &mut materials, &default(), 0., &default());
        app.insert_resource(scene)
            .insert_resource(materials)
            .insert_resource(world)
            .init_resource::<Time<Real>>()
            .insert_resource(air_fog_view::Presentation {
                horizon: HorizonRange {
                    to: 512.,
                    ..default()
                },
                input: Some(crate::air_fog::Input {
                    eye: [40., 1114., 8.],
                    visibility: 64.,
                    direction: [-1., 0., 0.],
                    flash: 0.,
                    year: 0.,
                    time: 0.,
                    starts: [0.; 4],
                    temperature: 0,
                    seed: 0,
                    rain: 0.,
                    intensity: 0.,
                    progress: 0.,
                }),
                ..default()
            })
            .add_systems(Update, air_fog_view::fade_chunks);
        let weight = |app: &App, section: u32| {
            let (mask, origin) = app
                .world()
                .resource::<Landscape>()
                .chunk_mask(app.world().resource())
                .unwrap();
            let (row, word) = ChunkMask::address(key - origin).unwrap();
            let bits = mask.rows[row][word];
            let band = (bits >> 8) & 2047..(bits >> 19) & 2047;
            if band.contains(&section) {
                bits as u8
            } else {
                0
            }
        };
        app.update();
        assert_eq!(weight(&app, 69), 255);

        let mut terrain = app.world_mut().resource_mut::<Terrain>();
        let mut revealed = terrain.chunks[&key].clone();
        revealed.band = 63..84;
        revealed.hidden.clear();
        revealed.set(8, 1300, 8, 3);
        sc_client::client::apply_chunk(
            &mut terrain,
            ChunkData {
                key: key.to_array(),
                revision: 2,
                data: terrain_wire::encode_chunk(&revealed),
            },
        )
        .unwrap();
        assert!(terrain.chunks[&key].light.is_none());
        app.update();
        assert_eq!(
            *app.world().get::<Visibility>(ground).unwrap(),
            Visibility::Inherited
        );
        for (sy, expected) in [(58, 0), (59, 255), (69, 255), (79, 255), (80, 0)] {
            assert_eq!(weight(&app, sy), expected);
        }

        // A settled column must resume fading when the eye crosses the view radius.
        let move_eye = |app: &mut App, x| {
            let mut air = app.world_mut().resource_mut::<air_fog_view::Presentation>();
            air.horizon = default();
            air.input.as_mut().unwrap().eye[0] = x;
            app.update();
        };
        move_eye(&mut app, 40.);
        assert_eq!(app.world().resource::<Landscape>().meshes[&key].settled, Some(true));
        move_eye(&mut app, 80.);
        assert_eq!(app.world().get::<Visibility>(ground), Some(&Visibility::Hidden));
        move_eye(&mut app, 40.);
        assert_eq!(app.world().get::<Visibility>(ground), Some(&Visibility::Inherited));
        assert_eq!(app.world().resource::<Landscape>().meshes[&key].settled, None);
    }

    #[test]
    fn packed_weights_follow_world_keys_across_window_shifts() {
        use bevy::render::render_resource::ShaderType;
        assert_eq!(ChunkMask::min_size().get(), 16384);
        let mut old = ChunkMask::new();
        let mut next = ChunkMask::new();
        let origin = IVec2::splat(-32);
        let shifted = origin + IVec2::new(1, -1);
        for x in -32..32 {
            old.cover(IVec2::new(x, -1) - origin, (x + 33) as u8, &(0..1024));
        }
        assert_eq!(old.rows[31 * 16][0], (1024 << 19) | 1);
        for x in -32..33 {
            let key = IVec2::new(x, -1);
            next.cover(key - shifted, old.weight(key - origin), &(0..1024));
            let expected = if (-31..32).contains(&x) {
                (x + 33) as u8
            } else {
                0
            };
            assert_eq!(next.weight(key - shifted), expected);
        }
    }

    #[test]
    fn seed_rings_cover_each_preset_with_merged_tops() {
        let geo = Geography::new(1, default());
        let eye = Vec2::new(-1031.5, 511.9);
        for quality in HorizonQuality::ALL {
            for distance in HorizonDistance::ALL {
                let mut s = sources(true, false);
                s.options.apply_quality(quality);
                s.options.distance = distance;
                let plan = s.rings(eye, 64);
                if distance == HorizonDistance::Off {
                    assert!(plan.is_empty());
                    continue;
                }
                let outer = plan.last().unwrap();
                let target = distance as i32;
                let radius = (outer.half - 1) * outer.grid.step;
                assert!(radius >= target && radius / 2 < target);
                assert!(far(target as f32) > backdrop(target as f32));
                for pair in plan.windows(2) {
                    assert!(matches!(pair[1].grid.step / pair[0].grid.step, 1 | 2 | 4));
                    assert_eq!(pair[0].grid.center % pair[1].grid.step, IVec2::ZERO);
                    assert!(pair[1].finer == Some(pair[0].grid));
                }
                let mesh = outer
                    .mesh(
                        &surface(&geo, &Tiles::new()),
                        &mut Seeds::default().aligned(&plan),
                        &mut Scratch::default(),
                    )
                    .1
                    .unwrap();
                assert!(mesh.count_vertices() < (2 * outer.half).pow(2) as usize);
                let Some(Indices::U32(indices)) = mesh.indices() else {
                    panic!()
                };
                assert_eq!(
                    indices.iter().max().copied().unwrap() as usize + 1,
                    mesh.count_vertices()
                );
            }
        }
    }

    fn sources(seed: bool, live: bool) -> Sources {
        Sources {
            live,
            options: HorizonOptions {
                seed_fill: seed,
                use_server: live,
                quality: Medium,
                distance: HorizonDistance::M9728,
                ..default()
            },
        }
    }

    fn live_only(tiles: &Tiles) -> Inputs<'_> {
        static EMPTY: std::sync::LazyLock<Tiles> = std::sync::LazyLock::new(Tiles::new);
        [&EMPTY, tiles, &EMPTY]
    }

    fn surface<'a>(geo: &'a Geography, tiles: &'a Tiles) -> Surface<'a> {
        let mut slots = [0; 1024];
        slots[7] = 18;
        Surface {
            palette: Palette {
                averages: vec![Vec3::ONE; 256].into(),
                slots,
                season: (0, 0),
                natural_tint: false,
            },
            geo,
            tiles: live_only(tiles),
            flat: true,
            settings: HorizonOptions::default(),
        }
    }

    fn layer(height: u16, block_value: u32) -> Sample {
        Sample {
            height,
            block_value,
            ..default()
        }
    }

    fn tile(key: TileKey, revision: u64, height: u16) -> Arc<Tile> {
        let mut samples = sc_world::horizon::Samples::default();
        let s = Sample {
            climate: 0xcc,
            ..layer(height, 7)
        };
        for i in 0..256 {
            samples.insert(i, s.climate, &[(0, s)]);
        }
        Arc::new(Tile {
            key,
            revision,
            samples,
        })
    }

    #[test]
    fn snow_and_ground_merge_without_losing_the_cliff_or_chunk_coverage() {
        let geo = Geography::new(1, default());
        let tiles = Tiles::new();
        let mut sampler = surface(&geo, &tiles);
        sampler.settings.quality = High;
        sampler.palette.slots[61] = 42;
        let ring = sources(true, false).rings(Vec2::ZERO, 0)[0];
        let (cells, mesh) = ring.build(&sampler, &mut Scratch::default(), |_, p| {
            Some(Column::Single(if p.x < 0 {
                Sample {
                    cover: Cover::Snow,
                    ..layer(90, 8)
                }
            } else {
                layer(80, 7)
            }))
        });
        assert_eq!(mesh.positions.len(), 12);
        assert_eq!(mesh.indices.len(), 18);
        assert!(mesh.positions[..4].iter().all(|p| p[1] == 91.125));
        assert!(mesh.positions[4..8].iter().all(|p| p[1] == 81.));
        assert_eq!(mesh.tiles[0][0], 42.);
        assert_eq!(mesh.tiles[8][0], super::super::tile(8, 1) as f32);
        assert_eq!(
            mesh.colors[8],
            Vec3::splat(FACE_SHADE[1]).extend(3.).to_array()
        );
        let extent = (ring.half * ring.grid.step) as f32;
        assert_eq!(mesh.positions[8], [0., 81., extent]);
        assert_eq!(mesh.positions[10], [0., 91.125, -extent]);
        let mut coverage = Coverage {
            ring,
            cells,
            revisions: default(),
        };
        assert_eq!(coverage.covered_area(IVec2::splat(-5)), 256);
        assert_eq!(coverage.covered_area(IVec2::new(5, 0)), 8 * 16);
        assert_eq!(coverage.covered_area(IVec2::splat(-6)), 8 * 8);
        coverage.cells[0] &= !1;
        assert_eq!(
            coverage.covered_area(IVec2::splat(-6)),
            8 * 8 - ring.grid.step.pow(2)
        );
    }

    #[test]
    fn adjacent_tree_layers_expose_only_the_gaps_between_bridges() {
        let geo = Geography::new(1, default());
        let tiles = Tiles::new();
        let sampler = surface(&geo, &tiles);
        let mut data = Samples::default();
        data.insert(
            0,
            0,
            &[(15, layer(18, 12)), (10, layer(14, 9)), (0, layer(9, 8))],
        );
        data.insert(
            1,
            0,
            &[(17, layer(19, 4)), (12, layer(12, 4)), (0, layer(9, 8))],
        );
        let at = |i| (IVec2::X * i as i32, Column::Live(&data, i));
        let mut faces = Faces::default();
        sampler.caps(at(0).0, at(0).1, &mut faces);
        sampler.walls(1, Some(at(0)), Some(at(1)), false, &mut faces);
        let spans = faces
            .items
            .iter()
            .flatten()
            .map(|f| (f.dir, f.id, f.low, f.high))
            .collect::<Vec<_>>();
        assert_eq!(
            spans,
            [
                (4, 12, 19., 19.),
                (1, 12, 15., 17.),
                (1, 9, 13., 15.),
                (1, 9, 10., 12.),
                (3, 4, 19., 20.)
            ]
        );
        faces.items.clear();
        sampler.walls(1, Some(at(0)), None, false, &mut faces);
        assert!(faces.items.is_empty());
        sampler.walls(1, Some(at(0)), Some(at(2)), false, &mut faces);
        assert_eq!(faces.items.len(), 3);
    }

    #[test]
    fn bridge_merges_both_caps_and_the_ground_across_layer_indices() {
        let geo = Geography::new(1, default());
        let key = TileKey::at(IVec2::ZERO, 1);
        let mut samples = Samples::default();
        for i in 0..256 {
            let runs = [(20, layer(21, 3)), (0, layer(9, 8))];
            samples.insert(i, 0, &runs[usize::from(i % 16 >= 8)..]);
        }
        let tiles = Tiles::from([(
            key,
            Arc::new(Tile {
                key,
                revision: 1,
                samples,
            }),
        )]);
        let mut sampler = surface(&geo, &tiles);
        sampler.settings.quality = Ultra;
        let mut s = sources(false, true);
        s.options.apply_quality(Ultra);
        let ring = s.rings(Vec2::ZERO, 64)[0];
        let (cells, q) = ring.build(&sampler, &mut Scratch::default(), |grid, p| {
            sampler.at(grid, p, &mut Seeds::default())
        });
        assert_eq!(cells.iter().map(|v| v.count_ones()).sum::<u32>(), 256);
        assert_eq!(q.positions.len(), 16);
        let mut underside = false;
        for (n, quad) in q.positions.chunks_exact(4).enumerate() {
            let [a, b, c, _] = std::array::from_fn(|i| Vec3::from_array(quad[i]));
            let normal = (b - a).cross(c - a);
            if normal.y < 0. {
                underside = true;
                assert_eq!((a.y, normal.y), (20., -128.));
                assert_eq!(q.colors[4 * n], [0.5, 0.5, 0.5, 11.]);
            } else if normal.y == 0. {
                assert_eq!(normal.x, 32.);
            } else if a.y == 10. {
                assert_eq!(normal.y, 256.);
            }
        }
        assert!(underside);
    }

    #[test]
    fn shifted_seams_close_once_per_fine_cell_in_both_directions() {
        let geo = Geography::new(1, default());
        let tiles = Tiles::new();
        let sampler = surface(&geo, &tiles);
        let mut s = sources(true, false);
        s.options.apply_quality(High);
        let eye = Vec2::new(-740.5, 31.8);
        let rings = s.rings(eye, 64);
        s.options.apply_quality(Ultra);
        s.options.distance = HorizonDistance::M19456;
        let ultra = s.rings(eye, 64);
        for ring in [&rings[1], &rings[2], ultra.last().unwrap()] {
            let fine = ring.finer.unwrap();
            let radius = ring.half * ring.grid.step / 2;
            let mut data = Samples::default();
            for i in 0..2 {
                data.insert(
                    i,
                    0,
                    &[(100, layer(102, 3)), (0, layer(79 + i as u16 * 2, 7))],
                );
            }
            let (_, mesh) = ring.build(&sampler, &mut Scratch::default(), |g, p| {
                assert!(ring.uses(Source::Visited, TileKey::at(p, g.step as u16)));
                if g.step <= 16 {
                    assert!(ring.uses(Source::Resident, TileKey::at(p, 1)));
                }
                Some(if g == fine {
                    let q = (p - fine.center) / fine.step;
                    Column::Live(&data, ((q.x + q.y) & 1) as usize)
                } else {
                    Column::Single(layer(80, 7))
                })
            });
            let mut upper = 0;
            let mut sides = [0; 4];
            let mut area = 0;
            for (quad, colors) in mesh
                .positions
                .chunks_exact(4)
                .zip(mesh.colors.chunks_exact(4))
            {
                if colors[0][3] as u32 & 16 != 0 {
                    continue;
                }
                let [a, b, c, _] = std::array::from_fn(|i| Vec3::from_array(quad[i]));
                let n = (b - a).cross(c - a);
                if n.y != 0. {
                    area += n.y as i32;
                } else {
                    let mid = (a + c) * 0.5;
                    let p = ring.grid.center - fine.center + mid.xz().as_ivec2();
                    assert_eq!(p.abs().max_element(), radius);
                    assert_eq!(n.xz().dot(p.as_vec2()) > 0., mid.y > 81.);
                    if mid.y > 100. {
                        assert_eq!(n.length(), (6 * radius) as f32);
                        upper += 1;
                        continue;
                    }
                    assert_eq!(n.length(), fine.step as f32);
                    let axis = if p.x.abs() == radius { 0 } else { 2 };
                    sides[axis + usize::from(p.max_element() == radius)] += 1;
                }
            }
            assert_eq!(upper, 4);
            assert_eq!(area, 12 * radius * radius);
            assert_eq!(sides, [2 * radius / fine.step; 4]);
        }
    }

    #[test]
    fn mask_edges_close_flat_columns_even_inside_coarse_cells() {
        let geo = Geography::new(1, default());
        let tiles = Tiles::new();
        let sampler = surface(&geo, &tiles);
        for (near, id, top) in [(64, 18, 79.875), (448, 7, 80.)] {
            let ring = sources(true, false).rings(Vec2::new(-23., 7.), near)[0];
            let (_, mesh) = ring.build(&sampler, &mut Scratch::default(), |_, _| {
                let mut sample = layer(79, id);
                if id == 18 { sample.block_value |= 16 << 14; }
                Some(Column::Single(sample))
            });
            assert!(mesh.positions[..4].iter().all(|p| p[1] == top));
            let mut directions = 0;
            for (quad, colors) in mesh
                .positions
                .chunks_exact(4)
                .zip(mesh.colors.chunks_exact(4))
                .skip(1)
            {
                let dir = (colors[0][3] as u32 & 15) >> 1;
                let axis = (dir & 1) as usize;
                let mut spans_origin = [false; 2];
                for (i, p) in quad.iter().enumerate() {
                    let code = colors[i][3] as u32;
                    assert_eq!(code, 16 | (dir * 2) | u32::from(id != 18));
                    assert_eq!(p[1], if i < 2 { 0. } else { top });
                    let xz = Vec3::from_array(*p).xz().as_ivec2() + ring.grid.center;
                    if xz[1 - axis] == 16 {
                        spans_origin[0] |= xz[axis] <= 0;
                        spans_origin[1] |= xz[axis] >= 16;
                    }
                }
                if spans_origin == [true; 2] {
                    directions |= 1 << dir;
                }
            }
            assert_eq!(directions, 15);
        }
    }

    #[test]
    fn alternating_ultra_columns_exceed_u16_without_wrapping() {
        let geo = Geography::new(1, default());
        let tiles = Tiles::new();
        let sampler = surface(&geo, &tiles);
        let mut s = sources(true, false);
        s.options.apply_quality(Ultra);
        let ring = s.rings(Vec2::ZERO, 0)[0];
        let (_, mesh) = ring.build(&sampler, &mut Scratch::default(), |_, p| {
            Some(Column::Single(layer(80 + ((p.x + p.y) & 1) as u16, 7)))
        });
        let n = 2 * ring.half as u32;
        let vertices = 4 * (n * n + 2 * n * (n - 1));
        assert!(vertices > u16::MAX.into());
        assert_eq!(mesh.positions.len(), vertices as usize);
        assert_eq!(mesh.indices.iter().max(), Some(&(vertices - 1)));
    }

    #[test]
    fn detail_refines_near_rings_without_changing_live_or_shared_edges() {
        let geo = Geography::new(1, default());
        let tiles = Tiles::new();
        let mut sampler = surface(&geo, &tiles);
        let eye = Vec2::new(-917.5, 31.8);
        let mut s = sources(true, true);
        let low = s.rings(eye, 64);
        let mesh = low[0]
            .mesh(
                &sampler,
                &mut Seeds::default().aligned(&low),
                &mut Scratch::default(),
            )
            .1
            .unwrap();
        assert!(!mesh.contains_attribute(Mesh::ATTRIBUTE_UV_0));
        s.options.apply_quality(High);
        sampler.settings.quality = High;
        sampler.flat = false;
        let high = s.rings(eye, 64);
        assert!(low[3..] == high[3..]);
        for (i, (&a, &b)) in low.iter().zip(&high).enumerate() {
            assert!(a.grid.live == b.grid.live);
            assert_eq!(a.half * a.grid.step, b.half * b.grid.step);
            assert_eq!(
                b.grid.step,
                if i < 2 { a.grid.step / 2 } else { a.grid.step }
            );
        }
        assert_eq!(high[2].grid.step, 4 * high[1].grid.step);
        let mesh = high[1]
            .mesh(
                &sampler,
                &mut Seeds::default().aligned(&high),
                &mut Scratch::default(),
            )
            .1
            .unwrap();
        assert!(mesh.contains_attribute(Mesh::ATTRIBUTE_UV_0));
    }

    #[test]
    fn seed_window_moves_in_place_without_wrapping_rows() {
        let mut plane = SeedPlane::default();
        plane.shift(IVec2::ZERO, 8);
        for delta in [(-1, 2), (3, -2), (0, 7), (-7, -7), (7, 0)] {
            plane.cells = (0..64).map(|i| Some(layer(i, 7))).collect();
            let before = plane.cells.as_ptr();
            let d = IVec2::from(delta);
            plane.shift(plane.origin + d, 8);
            assert_eq!(before, plane.cells.as_ptr());
            for (i, cell) in plane.cells.iter().enumerate() {
                let p = IVec2::new(i as i32 % 8, i as i32 / 8) + d;
                let expected = (p.as_uvec2().max_element() < 8).then_some((p.y * 8 + p.x) as u16);
                assert_eq!(cell.map(|s| s.height), expected);
            }
        }
    }

    #[test]
    fn ultra_windows_reuse_only_overlapping_world_samples() {
        let geo = Geography::new(1, default());
        let mut s = sources(true, false);
        s.options.apply_quality(Ultra);
        s.options.distance = HorizonDistance::M19456;
        let mut seeds = Seeds::default();
        for (eye, expected) in [(Vec2::ZERO, 136000), (Vec2::new(-4., 0.), 1600)] {
            let rings = s.rings(eye, 64);
            assert_eq!(
                rings.iter().map(|r| r.grid.step).collect::<Vec<_>>(),
                [1, 2, 4, 8, 16, 64, 128, 256, 256]
            );
            seeds = seeds.aligned(&rings);
            let mut misses = 0;
            for ring in rings {
                let Grid { center, step, .. } = ring.grid;
                for z in -ring.half..ring.half {
                    for x in -ring.half..ring.half {
                        let p = center + IVec2::new(x, z) * step;
                        if ring.carved(p) {
                            continue;
                        }
                        let direct = sample_with_footprint(&geo, false, p, Some(step));
                        assert_eq!(
                            seeds.get(step, p, || {
                                misses += 1;
                                direct
                            }),
                            direct
                        );
                    }
                }
            }
            assert_eq!(misses, expected);
            assert_eq!(seeds.0.iter().map(|p| p.cells.len()).sum::<usize>(), 166400);
        }
        assert_eq!(size_of::<Option<Sample>>(), size_of::<Sample>());
    }

    #[test]
    fn switches_and_live_priority() {
        let geo = Geography::new(1, default());
        let p = IVec2::ZERO;
        let key = TileKey::at(p, 4);
        let mut tiles = Tiles::from([(key, tile(key, 1, 180))]);
        let mut seeds = Seeds::default().aligned(&sources(true, true).rings(Vec2::ZERO, 0));
        let mut read = |seed, live, tiles: &Tiles| {
            let plan = sources(seed, live).rings(Vec2::ZERO, 0);
            let grid = plan.first()?.grid;
            let column = surface(&geo, tiles).at(grid, p, &mut seeds)?;
            column.layers().next().map(|l| l.2)
        };
        assert!(read(false, false, &tiles).is_none());
        let seed = read(true, false, &tiles).unwrap();
        assert_ne!(seed.height, 180);
        let live = tiles[&key].samples.top(0).unwrap();
        assert_eq!(read(false, true, &tiles), Some(live));
        assert_eq!(read(true, true, &tiles), Some(live));
        let partial = Arc::get_mut(tiles.get_mut(&key).unwrap()).unwrap();
        partial.samples = Samples::default();
        assert_eq!(read(true, true, &tiles), Some(seed));
        Arc::get_mut(tiles.get_mut(&key).unwrap())
            .unwrap()
            .samples
            .insert(0, 0, &[]);
        assert_eq!(read(true, true, &tiles), None);
        tiles.clear();
        assert_eq!(read(true, true, &tiles), Some(seed));
        assert_eq!(read(false, true, &tiles), None);
        let near = sources(true, true).rings(Vec2::ZERO, 64)[0];
        assert!(!near.carved(IVec2::ZERO));
        assert!(!near.carved(IVec2::splat(64)));
    }

    #[test]
    fn residents_override_live_then_history_and_known_air_stops_seed() {
        let geo = Geography::new(1, default());
        let p = IVec2::ZERO;
        let plan = sources(true, true).rings(Vec2::ZERO, 0);
        let grid = plan[0].grid;
        let mut seeds = Seeds::default().aligned(&plan);
        let mut sample = |a: &Tiles, b: &Tiles, c: &Tiles| {
            let mut sampler = surface(&geo, b);
            sampler.tiles = [a, b, c];
            sampler
                .at(grid, p, &mut seeds)?
                .layers()
                .next()
                .map(|x| x.2.height)
        };
        let key = TileKey::at(p, 1);
        let current = Tiles::from([(key, tile(key, 1, 100))]);
        let key = TileKey::at(p, 4);
        let mut live = Tiles::from([(key, tile(key, 1, 90))]);
        let mut local = Tiles::from([(key, tile(key, 1, 80))]);
        let empty = Tiles::new();
        assert_eq!(sample(&current, &live, &local), Some(100));
        assert_eq!(sample(&empty, &live, &local), Some(90));
        Arc::get_mut(live.get_mut(&key).unwrap()).unwrap().samples = Samples::default();
        assert_eq!(sample(&empty, &live, &local), Some(80));
        let mut air = Samples::default();
        air.insert(0, 0, &[]);
        Arc::get_mut(live.get_mut(&key).unwrap()).unwrap().samples = air.clone();
        assert_eq!(sample(&empty, &live, &local), None);
        Arc::get_mut(local.get_mut(&key).unwrap()).unwrap().samples = air;
        assert_eq!(sample(&empty, &empty, &local), None);
        assert!(sample(&empty, &empty, &empty).is_some());
    }

    #[test]
    fn local_history_extends_beyond_live_without_seed() {
        let mut s = sources(false, true);
        assert_eq!(s.distance(), 9728);
        s.options.seed_fill = true;
        assert_eq!(s.distance(), 9728);
        for fill in [false, true] {
            s.options.seed_fill = fill;
            s.options.distance = HorizonDistance::M512;
            assert_eq!(s.distance(), 512);
            s.options.distance = HorizonDistance::Off;
            assert!(s.rings(Vec2::ZERO, 64).is_empty());
        }
    }

    #[test]
    fn requests_match_grids_and_full_footprints() {
        for quality in HorizonQuality::ALL {
            let mut src = sources(true, true);
            src.options.apply_quality(quality);
            let center = IVec2::new(-32, 17);
            let plan = src.rings((center * 16).as_vec2(), 64);
            let keys = Ring::requests(&plan, center, 1024);
            assert!(!keys.is_empty());
            assert!(keys.iter().all(|k| k.allowed(center, 1024)));
            for ring in plan {
                let g = ring.grid;
                for z in -ring.half..ring.half {
                    for x in -ring.half..ring.half {
                        let p = g.center + IVec2::new(x, z) * g.step;
                        let k = TileKey::at(p, g.step as u16);
                        if !ring.carved(p) && k.allowed(center, 1024) {
                            assert!(keys.contains(&k));
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn revisions_and_missing_neighbors_invalidate_pending_meshes() {
        let geo = Geography::new(1, default());
        let p = IVec2::new(-4, 0);
        let left = TileKey::at(p, 4);
        let right = TileKey::at(IVec2::ZERO, 4);
        let mut tiles = Tiles::from([(left, tile(left, 1, 100))]);
        let plan = &sources(true, true).rings(Vec2::ZERO, 0)[..3];
        let build = |tiles: &Tiles| {
            let sampler = surface(&geo, tiles);
            let mut seeds = Seeds::default().aligned(plan);
            let mut scratch = Scratch::default();
            plan.iter()
                .map(|r| r.mesh(&sampler, &mut seeds, &mut scratch))
                .collect::<Batch>()
        };
        let remaining = |batch: &[(Coverage, Option<Mesh>)], tiles: &Tiles| {
            let mut missing = plan.to_vec();
            for (coverage, _) in batch {
                coverage.claim(&mut missing, live_only(tiles));
            }
            missing
        };
        let old = build(&tiles);
        assert!(remaining(&old[..1], &tiles) == plan[1..]);
        assert!(remaining(&old, &tiles).is_empty());
        tiles.insert(right, tile(right, 2, 200));
        assert!(remaining(&old, &tiles) == plan[..1]);
        let v = surface(&geo, &tiles)
            .at(plan[0].grid, p, &mut Seeds::default().aligned(plan))
            .unwrap();
        assert_eq!(v.layers().next().unwrap().2.height, 100);
        assert_eq!(old[0].0.revisions.len(), 1);
        let old = build(&tiles);
        let outside = TileKey::at(IVec2::splat(4096), 8);
        tiles.insert(outside, tile(outside, 3, 250));
        assert!(remaining(&old, &tiles).is_empty());
        tiles.insert(right, tile(right, 4, 220));
        assert!(remaining(&old, &tiles) == plan[..1]);
        tiles.clear();
        assert!(remaining(&old, &tiles) == plan[..1]);
    }

    #[test]
    fn repair_only_published_rings_before_extending() {
        let s = sources(true, true);
        let plan = s.rings(Vec2::ZERO, 0);
        let moved = s.rings(Vec2::X * 5., 0);
        let mut h = Horizon::default();
        let mut tiles = Tiles::new();
        for &ring in &plan[..3] {
            assert!(h.pending(&plan, live_only(&tiles)).1 == [ring]);
            h.visible.push((
                Coverage {
                    ring,
                    revisions: default(),
                    cells: default(),
                },
                None,
            ));
        }
        assert!(h.pending(&moved, live_only(&tiles)).1 == moved[..2]);
        let key = TileKey::at(IVec2::ZERO, 4);
        tiles.insert(key, tile(key, 1, 80));
        assert!(h.pending(&plan, live_only(&tiles)).1 == plan[..1]);
        h.drop_visible(&mut World::new().commands());
        assert!(h.pending(&plan, live_only(&tiles)).1 == plan[..1]);
    }

    #[test]
    fn pending_rings_follow_snapped_edges_and_source_settings() {
        let geo = Geography::new(1, default());
        let tiles = Tiles::new();
        let sampler = surface(&geo, &tiles);
        let s = sources(true, true);
        let plan = s.rings(Vec2::ZERO, 0);
        let mut moved = s.rings(Vec2::X * 5., 0);
        let mut scratch = Scratch::default();
        let (mut shifted, _) = moved[0].mesh(
            &sampler,
            &mut Seeds::default().aligned(&moved),
            &mut scratch,
        );
        let mut seed = sources(true, false).rings(Vec2::ZERO, 0);
        for (i, ring) in plan[..3].iter().enumerate() {
            let (coverage, _) =
                ring.mesh(&sampler, &mut Seeds::default().aligned(&plan), &mut scratch);
            if i == 0 {
                assert!(coverage.shifted_to(&shifted));
                let key = TileKey::at(IVec2::ZERO, ring.grid.step as u16);
                shifted.revisions.insert((Source::Live, key), 1);
                assert!(!coverage.shifted_to(&shifted));
                assert!(!shifted.shifted_to(&coverage));
            }
            assert_eq!(coverage.claim(&mut moved, live_only(&tiles)), i == 2);
            assert!(!coverage.claim(&mut seed, live_only(&tiles)));
        }
    }

    #[test]
    fn seed_lifetime_follows_world_and_sampling_not_materials() {
        let mut app = World::new();
        let mut commands = app.commands();
        let mut h = Horizon::default();
        let mut s = sources(true, false);
        s.options.apply_quality(Ultra);
        let plan = s.rings(Vec2::ZERO, 64);
        h.update_inputs(&mut commands, (0, 0), false, false, s.options);
        for (id, seed, flat, temperature) in [
            (1, 1, false, 0.),
            (2, 1, false, 0.),
            (2, 2, false, 0.),
            (2, 2, true, 0.),
            (2, 2, true, 1.),
        ] {
            let world = Terrain::with_continent(
                seed,
                flat,
                Continent {
                    temperature,
                    ..default()
                },
            );
            h.bind_world(&mut commands, [id; 16], &world);
            assert!(h.seeds.0.is_empty());
            h.seeds = h.seeds.aligned(&plan);
            h.seeds.get(1, IVec2::ZERO, || layer(42, 8));
            h.bind_world(&mut commands, [id; 16], &world);
            h.update_inputs(&mut commands, (id as i32, 0), true, false, s.options);
            assert_eq!(h.seeds.get(1, IVec2::ZERO, || panic!()).height, 42);
        }
        s.options.apply_quality(High);
        h.update_inputs(&mut commands, (2, 0), false, false, s.options);
        assert!(h.seeds.0.is_empty());
        h.seeds = h.seeds.aligned(&plan);
        h.clear(&mut commands);
        assert!(h.seeds.0.is_empty());
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn input_changes_drop_visible_rings_and_preserve_in_flight_seeds() {
        let executor = bevy::tasks::TaskPool::new();
        let make_task = |task| InFlight {
            abort: Arc::new(AtomicBool::new(false)),
            task,
        };
        let mut world = World::new();
        let mut h = Horizon {
            distance: 512.,
            ..default()
        };
        let settings = HorizonOptions::default();
        let plan = sources(true, false).rings(Vec2::ZERO, 64);
        let vis = world.spawn_empty().id();
        let old = world.spawn_empty().id();
        h.visible.push((
            Coverage {
                ring: plan[0],
                revisions: default(),
                cells: vec![1; 8],
            },
            Some(vis),
        ));
        h.fade = Some(Fade {
            old: vec![old],
            from: 256.,
            blend: 0.5,
        });
        h.task = Some(make_task(executor.spawn(std::future::pending())));
        assert!(h.take_ready().is_none() && h.task.is_some());

        let mut inflight_seeds = Seeds::default().aligned(&plan);
        inflight_seeds.get(plan[0].grid.step, plan[0].grid.center, || layer(77, 8));
        h.task = Some(make_task(executor.spawn(std::future::ready((
            vec![(
                Coverage {
                    ring: plan[0],
                    revisions: default(),
                    cells: default(),
                },
                None,
            )],
            inflight_seeds,
        )))));
        h.update_inputs(&mut world.commands(), (0, 0), false, false, settings);
        assert!(h.task.as_ref().is_some_and(|t| !t.abort.load(Ordering::Relaxed)));
        h.update_inputs(&mut world.commands(), (0, 0), true, false, settings);
        world.flush();
        assert!(world.get_entity(vis).is_err() && world.get_entity(old).is_err());
        assert!(h.visible.is_empty() && h.fade.is_none() && h.distance == 0.);
        assert!(h.task.as_ref().is_some_and(|t| t.abort.load(Ordering::Relaxed)));
        assert!(h.pending(&plan, live_only(&Tiles::new())).1 == plan[..1]);

        let batch = loop {
            if let Some(batch) = h.take_ready() {
                break batch;
            }
            std::thread::yield_now();
        };
        assert!(batch.is_empty() && h.task.is_none());
        assert_eq!(
            h.seeds.get(plan[0].grid.step, plan[0].grid.center, || panic!()).height,
            77
        );

        let mut changed_settings = settings;
        for quality in [High, Low] {
            changed_settings.quality = quality;
            h.task = Some(make_task(executor.spawn(std::future::pending())));
            h.update_inputs(&mut world.commands(), (1, 0), false, true, changed_settings);
            assert!(h.task.is_none() && h.seeds.0.is_empty());
        }
        h.visible.push((
            Coverage {
                ring: plan[0],
                revisions: default(),
                cells: vec![1; 16],
            },
            None,
        ));
        h.task = Some(make_task(executor.spawn(std::future::pending())));
        h.clear(&mut world.commands());
        assert!(h.task.is_none() && h.spare_cells.is_empty());
    }

    #[test]
    fn only_replaced_rings_retire_and_shutdown_releases_the_last_generation() {
        let mut world = World::new();
        let mut h = Horizon {
            distance: 2048.,
            ..default()
        };
        let plan = sources(true, false).rings(Vec2::ZERO, 0);
        for &ring in &plan[..2] {
            let entity = world.spawn(MeshTag::default()).id();
            h.visible.push((
                Coverage {
                    ring,
                    revisions: default(),
                    cells: default(),
                },
                Some(entity),
            ));
        }
        let kept = h.visible[0].1.unwrap();
        let old = h.visible[1].1.unwrap();
        h.replace(&mut world.commands(), &plan[..1], true);
        world.flush();
        assert_eq!(world.get::<MeshTag>(kept).unwrap().value, 0);
        assert_eq!(world.get::<MeshTag>(old).unwrap().value, 1);
        h.advance(&mut world.commands(), super::super::FADE_SECONDS, true);
        world.flush();
        assert!(world.get_entity(old).is_err());
        h.stop(&mut world.commands());
        assert_eq!(h.fade.as_ref().unwrap().from, 2048.);
        assert_eq!(h.distance, 0.);
        h.advance(&mut world.commands(), super::super::FADE_SECONDS, false);
        world.flush();
        assert!(world.get_entity(kept).is_err() && h.fade.is_none());
    }

    #[test]
    fn fog_range_requires_contiguous_rings_but_allows_local_gaps() {
        let geo = Geography::new(1, default());
        let mut h = Horizon::default();
        let ready = |h: &Horizon, d| h.ready_distance(Vec2::ZERO, d);
        assert_eq!(ready(&h, 9728), 0.);
        let build = |s: Sources, tiles: &Tiles, near| {
            let sampler = surface(&geo, tiles);
            let plan = s.rings(Vec2::ZERO, near);
            let mut seeds = Seeds::default().aligned(&plan);
            let mut scratch = Scratch::default();
            plan.iter()
                .map(|ring| {
                    let (coverage, mesh) = ring.mesh(&sampler, &mut seeds, &mut scratch);
                    (coverage, mesh.map(|_| Entity::PLACEHOLDER))
                })
                .collect()
        };
        let mut tiles = Tiles::new();
        let live = sources(false, true);
        h.visible = build(live, &tiles, 0);
        assert_eq!(ready(&h, 2048), 0.);
        for key in Ring::requests(&live.rings(Vec2::ZERO, 0), IVec2::ZERO, 4096) {
            tiles.insert(key, tile(key, 1, 90));
        }
        h.visible = build(live, &tiles, 0);
        assert_eq!(ready(&h, 2048), 2048.);
        tiles.remove(&TileKey::at(IVec2::ZERO, 4));
        h.visible = build(live, &tiles, 0);
        assert_eq!(ready(&h, 2048), 2048.);
        assert!(
            h.visible
                .iter()
                .all(|(c, _)| c.covered_area(IVec2::ZERO) == 0)
        );
        h.visible = build(sources(true, true), &tiles, 0);
        assert_eq!(ready(&h, 19456), 10752.);
        assert_eq!(ready(&h, 2432), 2432.);
        assert_eq!(h.ready_distance(Vec2::splat(12000.), 9728), 0.);

        let mut ultra = sources(true, false);
        ultra.options.apply_quality(Ultra);
        ultra.options.distance = HorizonDistance::M19456;
        h.visible = build(ultra, &tiles, 64);
        h.visible.reverse();
        assert_eq!(ready(&h, 19456), 19456.);
        h.visible.remove(1);
        let inner = h.visible[1].0.ring;
        assert_eq!(ready(&h, 19456), (inner.radius() - inner.grid.step) as f32);
        h.visible.pop();
        assert_eq!(ready(&h, 19456), 0.);

        h.visible = build(sources(true, false), &tiles, 64);
        h.visible.reverse();
        for x in [4., 5.] {
            assert_eq!(h.ready_distance(Vec2::splat(x), 9728), 9728.);
        }
        assert_eq!(
            h.visible
                .iter()
                .map(|(c, _)| c.covered_area(IVec2::ZERO))
                .sum::<i32>(),
            256
        );

        let mut low = sources(true, false);
        low.options.apply_quality(Low);
        h.visible = build(low, &tiles, 32);
        assert_eq!(ready(&h, 9728), 9728.);
    }
}
