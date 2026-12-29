use super::{
    H, RenderInput, RenderStats, SEED_TILE, SeedCache, SeedTile, W, horizon,
    relief::{self, Cell, Swatch},
    terrain, world_coord,
};
use bevy::{
    prelude::*,
    tasks::{ComputeTaskPool, ParallelSliceMut},
};
use std::ops::Range;

pub(super) const WIDTH: usize = W as usize;
type Bounds = (Range<usize>, Range<usize>);

// One entry per sampled world column. Keep the screen spans separate:
// a pan can change a texel without changing the surface or its shadow.
#[derive(Default)]
pub(super) struct Axis {
    pub coords: Vec<i32>,
    pub starts: Vec<usize>,
    pub texels: Vec<usize>,
}

impl Axis {
    pub fn new(size: u32, center: f32, zoom: f32, tile: usize) -> Self {
        let mut coords = Vec::with_capacity(size as usize);
        let mut starts = Vec::with_capacity(size as usize + 1);
        let mut texels = Vec::with_capacity(size as usize);
        for i in 0..size {
            let p = world_coord(i, center, size, zoom);
            let coord = p.floor() as i32;
            if coords.last() != Some(&coord) {
                starts.push(i as usize);
                coords.push(coord);
            }
            texels.push((((p - p.floor()) * tile as f32) as usize).min(tile - 1));
        }
        starts.push(size as usize);
        Self {
            coords,
            starts,
            texels,
        }
    }

    fn span(&self, lo: i32, span: i32) -> Range<usize> {
        self.coords.partition_point(|&p| p < lo)..self.coords.partition_point(|&p| p < lo + span)
    }

    fn overlap(&self, old: &Axis) -> (Range<usize>, usize) {
        let start = self.coords.partition_point(|&p| p < old.coords[0]);
        let src = old.coords.partition_point(|&p| p < self.coords[0]);
        let n = (self.coords.len() - start).min(old.coords.len() - src);
        if self.coords[start..start + n] == old.coords[src..src + n] {
            (start..start + n, src)
        } else {
            (0..0, 0)
        }
    }

    // Only the cells that have the same pixel footprint and texture samples
    // can reuse the final colors. Terrain reuse is independent of this check.
    fn reusable(
        &self,
        old: &Axis,
        keep: &Range<usize>,
        src: usize,
        delta: i32,
        reach: usize,
    ) -> Vec<bool> {
        let mut reuse = vec![false; self.coords.len()];
        let left = if src == 0 && keep.start == 0 {
            0
        } else {
            reach
        };
        let right =
            usize::from(keep.end != self.coords.len() || src + keep.len() != old.coords.len());
        for i in left..keep.len().saturating_sub(right) {
            let x = keep.start + i;
            let a = self.starts[x]..self.starts[x + 1];
            let b = old.starts[src + i]..old.starts[src + i + 1];
            reuse[x] = a.start as i32 + delta == b.start as i32 && self.texels[a] == old.texels[b];
        }
        reuse
    }
}

#[derive(Default)]
pub(super) struct Grid {
    pub x: Axis,
    pub y: Axis,
    pub atlas: usize,
}

impl Grid {
    fn bounds(&self, origin: IVec2, span: i32, keep: &Bounds) -> Option<Bounds> {
        if origin.x > *self.x.coords.last()?
            || origin.x + span <= self.x.coords[0]
            || origin.y > *self.y.coords.last()?
            || origin.y + span <= self.y.coords[0]
        {
            return None;
        }
        let xs = self.x.span(origin.x, span);
        let ys = self.y.span(origin.y, span);
        (!xs.is_empty()
            && !ys.is_empty()
            && !(xs.start >= keep.0.start
                && xs.end <= keep.0.end
                && ys.start >= keep.1.start
                && ys.end <= keep.1.end))
            .then_some((xs, ys))
    }
}

fn shift_rows<T: Copy>(
    data: &mut [T],
    xs: Range<usize>,
    ys: Range<usize>,
    src_x: usize,
    src_y: usize,
) {
    for i in 0..ys.len() {
        let r = if src_y >= ys.start {
            i
        } else {
            ys.len() - 1 - i
        };
        let src = (src_y + r) * WIDTH + src_x;
        data.copy_within(src..src + xs.len(), (ys.start + r) * WIDTH + xs.start);
    }
}

pub(super) fn render_frame(
    input: &RenderInput<'_>,
    data: &mut [u8],
    cache: &mut SeedCache,
    shift: Option<IVec2>,
) -> (RenderStats, bool) {
    let atlas = if input.zoom < 2. {
        0
    } else {
        (input.pixels.len() / 4).isqrt()
    };
    let tile = (atlas / 16).max(1);
    let grid = Grid {
        x: Axis::new(W, input.center.x, input.zoom, tile),
        y: Axis::new(H, input.center.y, input.zoom, tile),
        atlas,
    };
    let (w, h) = (grid.x.coords.len(), grid.y.coords.len());
    let mut frame = std::mem::take(&mut cache.frame);
    frame.resize((H * W) as usize, Cell::default());
    let rgba = data.as_chunks_mut::<4>().0;
    let mut keep = (0..0, 0..0);
    let mut reuse = (vec![false; w], vec![false; h]);
    if let Some(delta) = shift {
        let old = &cache.grid;
        let (xs, x) = grid.x.overlap(&old.x);
        let (ys, y) = grid.y.overlap(&old.y);
        if !xs.is_empty() && !ys.is_empty() {
            shift_rows(&mut frame, xs.clone(), ys.clone(), x, y);
            reuse = (
                grid.x.reusable(&old.x, &xs, x, delta.x, relief::REACH),
                grid.y.reusable(&old.y, &ys, y, delta.y, relief::RISE),
            );
            shift_rows(
                rgba,
                (-delta.x).max(0) as usize..(W as i32 - delta.x.max(0)) as usize,
                (-delta.y).max(0) as usize..(H as i32 - delta.y.max(0)) as usize,
                delta.x.max(0) as usize,
                delta.y.max(0) as usize,
            );
            keep = (xs, ys);
        }
    }
    let cells = &mut frame[..h * WIDTH];
    for (y, row) in cells.chunks_mut(WIDTH).enumerate() {
        if keep.1.contains(&y) {
            row[..keep.0.start].fill(Cell::default());
            row[keep.0.end..w].fill(Cell::default());
        } else {
            row[..w].fill(Cell::default());
        }
    }
    let remaining = w * h - keep.0.len() * keep.1.len();
    let (tiles_drawn, remaining, chunks_covered_all) =
        render_overlay(input, &grid, cells, &keep, remaining);
    let seed_calls = if remaining > 0 && input.seed_available {
        fill_seed_tiles(input, &grid, cells, cache, &keep)
    } else {
        0
    };
    relief::draw(cells, rgba, input, &grid, reuse);
    cache.frame = frame;
    cache.grid = grid;
    (
        RenderStats {
            tiles_drawn,
            seed_calls,
        },
        chunks_covered_all,
    )
}

#[inline]
fn light_factor(level: u8) -> f32 {
    (level as f32 / 15.).clamp(0.15, 1.)
}

fn shade(input: &RenderInput<'_>, sample: horizon::Sample, light: u8) -> Cell {
    let top = sample.top_value();
    let slot = sc_render::render::face_slot(input.tiles, top, 4) as usize;
    let (t, h) = terrain::unpack_climate(sample.climate);
    let tint = terrain::tint_srgb((top & 1023) as u16, t, h, sample.height as i32, true);
    let base = input.averages.get(slot).map_or([0; 3], |c| {
        [(c.x * 255.) as u8, (c.y * 255.) as u8, (c.z * 255.) as u8]
    });
    let mut cell = Swatch::new(sample, rgb_of(base, tint)).lit(light_factor(light));
    cell.texture = u8::try_from(slot).ok().map(|slot| (slot, tint));
    cell
}

#[inline]
pub(super) fn rgb_of(base: [u8; 3], tint: [u8; 3]) -> [u8; 3] {
    std::array::from_fn(|i| (u16::from(base[i]) * u16::from(tint[i]) / 255) as u8)
}

fn seed_lod(zoom: f32) -> u8 {
    ((1. / zoom).log2().ceil() as i32).clamp(0, 4) as u8
}

fn generate_seed_tile(input: &RenderInput<'_>, tile_xz: IVec2, step: i32) -> SeedTile {
    let mut buf = Vec::with_capacity((SEED_TILE * SEED_TILE) as usize);
    let origin = tile_xz * (SEED_TILE * step);
    for lz in 0..SEED_TILE {
        let cz = origin.y + lz * step;
        for lx in 0..SEED_TILE {
            let cx = origin.x + lx * step;
            let sample = horizon::sample(input.geo, input.flat, IVec2::new(cx, cz));
            buf.push(shade(input, sample, 15).swatch);
        }
    }
    buf.into_boxed_slice()
}

fn blit_seed_tile(
    grid: &Grid,
    data: &mut [Cell],
    origin: IVec2,
    step: i32,
    (xs, ys): Bounds,
    tile: &[Swatch],
    scale: f32,
) {
    for y in ys {
        let row = ((grid.y.coords[y] - origin.y) / step * SEED_TILE) as usize;
        for x in xs.clone() {
            let px = &mut data[y * WIDTH + x];
            if !px.known() {
                let col = ((grid.x.coords[x] - origin.x) / step) as usize;
                *px = tile[row + col].lit(scale);
            }
        }
    }
}

fn fill_seed_tiles(
    input: &RenderInput<'_>,
    grid: &Grid,
    data: &mut [Cell],
    cache: &mut SeedCache,
    keep: &Bounds,
) -> usize {
    let scale = 0.62 * light_factor(input.sky_light);
    let lod = seed_lod(input.zoom);
    let step = 1i32 << lod;
    let span = SEED_TILE * step;
    let range = |axis: &Axis| {
        axis.coords[0].div_euclid(span)..=axis.coords[axis.coords.len() - 1].div_euclid(span)
    };
    let mut missing = Vec::new();
    for tz in range(&grid.y) {
        for tx in range(&grid.x) {
            let tile_xz = IVec2::new(tx, tz);
            let origin = tile_xz * span;
            let Some(bounds) = grid.bounds(origin, span, keep) else {
                continue;
            };
            if !bounds
                .1
                .clone()
                .any(|y| bounds.0.clone().any(|x| !data[y * WIDTH + x].known()))
            {
                continue;
            }
            if let Some(tile) = cache.touch((tile_xz, lod)) {
                blit_seed_tile(grid, data, origin, step, bounds, tile, scale);
            } else {
                missing.push((tile_xz, origin, bounds));
            }
        }
    }
    if missing.is_empty() {
        return 0;
    }
    let seed_calls = missing.len() * (SEED_TILE * SEED_TILE) as usize;
    let generated: Vec<_> = if missing.len() > 1
        && let Some(pool) = bevy::tasks::ComputeTaskPool::try_get()
    {
        use bevy::tasks::ParallelSlice;
        missing
            .par_splat_map(pool, None, |_, chunk| {
                chunk
                    .iter()
                    .map(|&(tile_xz, _, _)| {
                        ((tile_xz, lod), generate_seed_tile(input, tile_xz, step))
                    })
                    .collect::<Vec<_>>()
            })
            .into_iter()
            .flatten()
            .collect()
    } else {
        missing
            .iter()
            .map(|&(tile_xz, _, _)| ((tile_xz, lod), generate_seed_tile(input, tile_xz, step)))
            .collect()
    };
    for ((_, origin, bounds), (_, tile)) in missing.iter().zip(&generated) {
        blit_seed_tile(grid, data, *origin, step, bounds.clone(), tile, scale);
    }
    cache.insert_and_evict(generated);
    seed_calls
}

#[derive(Clone, Copy)]
enum Layer<'a> {
    Chunk(&'a [Option<crate::Surface>; 256]),
    Visit(&'a horizon::Tile),
}

struct Tile<'a> {
    layer: Layer<'a>,
    origin: IVec2,
    step: i32,
    bounds: Bounds,
}

fn render_tiles(
    input: &RenderInput<'_>,
    grid: &Grid,
    data: &mut [Cell],
    tiles: &[Tile<'_>],
) -> usize {
    const ROWS: usize = 16;
    let paint = |batch: usize, rows: &mut [Cell]| {
        let start = batch * ROWS;
        let end = start + rows.len() / WIDTH;
        let mut count = 0;
        for tile in tiles {
            let (xs, ys) = &tile.bounds;
            for y in ys.start.max(start)..ys.end.min(end) {
                let row = &mut rows[(y - start) * WIDTH..][..WIDTH];
                let iz = (grid.y.coords[y] - tile.origin.y) / tile.step;
                for x in xs.clone() {
                    if row[x].known() {
                        continue;
                    }
                    let ix = (grid.x.coords[x] - tile.origin.x) / tile.step;
                    let i = (iz * 16 + ix) as usize;
                    let surface = match tile.layer {
                        Layer::Chunk(c) => c[i],
                        Layer::Visit(t) => t.samples.top(i).map(|sample| crate::Surface {
                            sample,
                            light: None,
                        }),
                    };
                    if let Some(surface) = surface {
                        row[x] = shade(
                            input,
                            surface.sample,
                            surface.light.unwrap_or(input.sky_light),
                        );
                        count += 1;
                    }
                }
            }
        }
        count
    };
    let mut data = data;
    if let Some(pool) = ComputeTaskPool::try_get() {
        data.par_chunk_map_mut(pool, ROWS * WIDTH, paint)
            .into_iter()
            .sum()
    } else {
        data.chunks_mut(ROWS * WIDTH)
            .enumerate()
            .map(|(i, d)| paint(i, d))
            .sum()
    }
}

fn render_overlay(
    input: &RenderInput<'_>,
    grid: &Grid,
    data: &mut [Cell],
    keep: &Bounds,
    mut remaining: usize,
) -> (usize, usize, bool) {
    if remaining == 0 {
        return (0, 0, true);
    }
    let mut tiles = Vec::new();
    for (&key, columns) in input.chunks {
        let origin = key * 16;
        if let Some(bounds) = grid.bounds(origin, 16, keep) {
            tiles.push(Tile {
                layer: Layer::Chunk(columns),
                origin,
                step: 1,
                bounds,
            });
        }
    }
    let drawn = tiles.len();
    if !tiles.is_empty() {
        remaining -= render_tiles(input, grid, data, &tiles);
    }
    if remaining == 0 {
        return (drawn, 0, true);
    }

    tiles.clear();
    let visit = |tile: &'_ horizon::Tile| {
        let origin = tile.key.origin();
        let step = i32::from(tile.key.step);
        grid.bounds(origin, 16 * step, keep)
            .map(|bounds| (origin, step, bounds))
    };
    for tile in input.current.values() {
        if let Some((origin, step, bounds)) = visit(tile) {
            tiles.push(Tile {
                layer: Layer::Visit(tile),
                origin,
                step,
                bounds,
            });
        }
    }
    let first = tiles.len();
    for tile in input.server.values().chain(input.visible.values()) {
        if let Some((origin, step, bounds)) = visit(tile) {
            tiles.push(Tile {
                layer: Layer::Visit(tile),
                origin,
                step,
                bounds,
            });
        }
    }
    // At equal resolution shared tiles precede the local overview.
    tiles[first..].sort_by_key(|tile| tile.step);
    if !tiles.is_empty() {
        remaining -= render_tiles(input, grid, data, &tiles);
    }
    (drawn + tiles.len(), remaining, false)
}
