//! Fixed low sun from the upper left. Work in surface columns, so zooming
//! in preserves the block textures without turning their texels into slopes.
use super::{
    EMPTY_RGBA, RenderInput,
    raster::{Grid, WIDTH, rgb_of},
};
use bevy::math::{Vec3A, Vec4};
use bevy::tasks::{ComputeTaskPool, ParallelSliceMut};
use sc_world::{block_properties, fluids, horizon};

#[derive(Clone, Copy, Default)]
enum Material {
    #[default]
    Ground,
    Snow,
    Water,
    Leaves,
}

#[derive(Clone, Copy, Default)]
pub(super) struct Swatch {
    pub height: u16,
    pub rgb: [u8; 3],
    material: Material,
}

impl Swatch {
    pub fn new(sample: horizon::Sample, rgb: [u8; 3]) -> Self {
        let top = sample.top_value();
        let material = match (top & 1023) as u16 {
            61 => Material::Snow,
            id if id == 62 || fluids::is_water(id) => Material::Water,
            _ if block_properties::is_leaf(top) => Material::Leaves,
            _ => Material::Ground,
        };
        Self {
            height: sample.height,
            rgb,
            material,
        }
    }

    pub fn lit(self, scale: f32) -> Cell {
        Cell {
            swatch: self,
            light: (scale * 255.).round() as u8,
            texture: None,
        }
    }
}

#[derive(Clone, Copy, Default)]
pub(super) struct Cell {
    pub swatch: Swatch,
    light: u8,
    pub texture: Option<(u8, [u8; 3])>,
}

impl Cell {
    pub fn known(self) -> bool {
        self.light != 0
    }

    fn color(self, exposure: f32) -> [u8; 4] {
        if !self.known() {
            return EMPTY_RGBA;
        }
        let warm = exposure.max(0.);
        let cool = (-exposure).max(0.);
        let light = f32::from(self.light) / 255.;
        let [r, g, b] = self.swatch.rgb;
        let base = Vec3A::new(r as f32, g as f32, b as f32);
        let shaded = match self.swatch.material {
            Material::Snow => {
                Vec3A::new(244., 235., 223.) + Vec3A::new(60., 67., 74.) * warm
                    - Vec3A::new(174., 145., 89.) * cool
            }
            Material::Water => base * (1. - cool),
            _ => {
                base * (1. + warm - cool * 0.87)
                    + Vec3A::new(88., 43., 12.) * warm
                    + Vec3A::new(1., 13., 49.) * cool
            }
        };
        let rgb = (base + (shaded.min(Vec3A::splat(255.)) - base) * 0.94) * light;
        [
            rgb.x.round() as u8,
            rgb.y.round() as u8,
            rgb.z.round() as u8,
            255,
        ]
    }
}

pub(super) const REACH: usize = 42;
pub(super) const RISE: usize = (REACH * 53 + 50) / 100;

struct Field {
    width: usize,
    heights: Vec<f32>,
}

impl Field {
    fn new(pixels: &[Cell], width: usize) -> Self {
        let mut heights = Vec::with_capacity(width * (pixels.len() / WIDTH));
        for row in pixels.chunks_exact(WIDTH) {
            for c in &row[..width] {
                heights.push(if c.known() {
                    f32::from(c.swatch.height) + 1.
                } else {
                    0.
                });
            }
        }
        Self { width, heights }
    }
    fn row(&self, y: usize) -> &[f32] {
        let n = self.width;
        &self.heights[y * n..][..n]
    }

    // Sweep each offset across a row so adjacent rays read consecutive heights.
    // Traversing from far to near lets unexplored terrain reset the horizon.
    fn shadows(&self, y: usize, start: usize, shadow: &mut [f32]) {
        let end = start + shadow.len();
        for dx in (1..=REACH.min(end)).rev() {
            let dy = (dx * 53 + 50) / 100;
            if dy > y {
                continue;
            }
            let from = start.max(dx);
            let source = &self.row(y - dy)[from - dx..end - dx];
            let target = &self.row(y)[from..end];
            let d = dx as f32;
            let gain = 0.87 / (1.2 + 0.095 * d);
            let (groups, tail) = shadow[from - start..].as_chunks_mut::<4>();
            let (src, src_tail) = source.as_chunks::<4>();
            let (dst, dst_tail) = target.as_chunks::<4>();
            for ((values, a), b) in groups.iter_mut().zip(src).zip(dst) {
                let a = Vec4::from_array(*a);
                let cast =
                    (a - Vec4::from_array(*b) - Vec4::splat(0.67 * d)) * gain + Vec4::splat(0.348);
                let high = Vec4::from_array(*values).max(cast);
                *values = Vec4::select(a.cmpeq(Vec4::ZERO), Vec4::ZERO, high).to_array();
            }
            for ((value, &a), &b) in tail.iter_mut().zip(src_tail).zip(dst_tail) {
                let cast = (a - b - 0.67 * d) * gain + 0.348;
                *value = if a == 0. { 0. } else { value.max(cast) };
            }
        }
    }

    fn exposure(&self, x: usize, y: usize, material: Material, shadow: f32) -> f32 {
        let shadow = shadow.min(1.);
        if matches!(material, Material::Water) {
            return -0.25 * shadow;
        }
        let h = self.row(y)[x];
        let height = |x: usize, y| {
            let other = self.row(y)[x];
            if other == 0. { h } else { other }
        };
        let left = x.saturating_sub(1);
        let up = y.saturating_sub(1);
        let right = (x + 1).min(self.width - 1);
        let down = (y + 1).min(self.heights.len() / self.width - 1);
        let a = height(left, up);
        let b = height(x, up);
        let c = height(right, up);
        let d = height(left, y);
        let e = height(right, y);
        let f = height(left, down);
        let g = height(x, down);
        let i = height(right, down);
        let slope =
            (c + 2. * e + i - a - 2. * d - f) * 0.14 + (f + 2. * g + i - a - 2. * b - c) * 0.075;
        let bend = h - (a + b + c + d + h + e + f + g + i) / 9.;
        let soft = |v: f32| v / (1. + v * v).sqrt();
        let local = 0.48 * soft(slope) + 0.11 * soft(bend);
        match material {
            Material::Leaves => 0.10 + local * 0.58 - shadow * 0.42,
            _ => 0.10 + local - shadow * 0.53,
        }
    }
}

#[cfg(test)]
#[test]
fn sunlight_is_directional_and_never_crosses_unknown_columns() {
    let ground = Swatch {
        height: 0,
        rgb: [110; 3],
        material: Material::Ground,
    }
    .lit(1.);
    let mut pixels = vec![ground; WIDTH * 32];
    let sample = |pixels: &[Cell], x: usize, y: usize| {
        let field = Field::new(pixels, 64);
        let mut shadow = [0.; 5];
        field.shadows(y, x, &mut shadow);
        for (offset, &value) in shadow.iter().enumerate() {
            let mut scalar = [0.];
            field.shadows(y, x + offset, &mut scalar);
            assert_eq!(scalar[0], value);
        }
        ground.color(field.exposure(x, y, Material::Ground, shadow[0]))
    };
    let sun = sample(&pixels, 44, 24);
    assert!(sun[0] > sun[2] && sun[2] > 110);
    pixels[2 * WIDTH + 2].swatch.height = 300;
    let shade = sample(&pixels, 44, 24);
    assert!(shade[0] < shade[2] && shade[2] < sun[2]);
    assert_eq!(sample(&pixels, 45, 25), sun);
    assert_eq!(sample(&pixels, 0, 0), sun);
    pixels[13 * WIDTH + 23] = Cell::default();
    assert_eq!(sample(&pixels, 44, 24), sun);
    assert_eq!(Cell::default().color(1.), EMPTY_RGBA);
}

pub(super) fn draw(
    cells: &[Cell],
    mut data: &mut [[u8; 4]],
    input: &RenderInput<'_>,
    grid: &Grid,
    (reuse_x, reuse_y): (Vec<bool>, Vec<bool>),
) {
    let field = Field::new(cells, grid.x.coords.len());
    let xs = &grid.x.starts;
    let ys = &grid.y.starts;
    let tile = grid.atlas / 16;
    // Leave a contiguous band of unchanged columns out of the ray sweep.
    let left = reuse_x.iter().position(|&keep| keep).unwrap_or(0);
    let right = left + reuse_x[left..].iter().take_while(|&&keep| keep).count();
    const ROWS: usize = 16;
    let draw_rows = |index: usize, block: &mut [[u8; 4]]| {
        let start = index * ROWS;
        let end = start + block.len() / WIDTH;
        let first = ys.partition_point(|&y| y <= start) - 1;
        for y in first..ys.len() - 1 {
            if ys[y] >= end {
                break;
            }
            let mut shadows = [0.; WIDTH];
            if reuse_y[y] && right > left {
                field.shadows(y, 0, &mut shadows[..left]);
                field.shadows(y, right, &mut shadows[right..field.width]);
            } else {
                field.shadows(y, 0, &mut shadows[..field.width]);
            }
            for x in 0..field.width {
                if reuse_y[y] && reuse_x[x] {
                    continue;
                }
                let mut cell = cells[y * WIDTH + x];
                let light = field.exposure(x, y, cell.swatch.material, shadows[x]);
                let rows = ys[y].max(start)..ys[y + 1].min(end);
                if tile > 0
                    && let Some((slot, tint)) = cell.texture
                {
                    let sx = slot as usize % 16 * tile;
                    let sy = slot as usize / 16 * tile;
                    for row in rows {
                        let base = (sy + grid.y.texels[row]) * grid.atlas + sx;
                        let dst = &mut block[(row - start) * WIDTH..][..WIDTH];
                        let span = xs[x]..xs[x + 1];
                        for (pixel, &tx) in dst[span.clone()].iter_mut().zip(&grid.x.texels[span]) {
                            let p = (base + tx) * 4;
                            let texel = &input.pixels[p..p + 3];
                            cell.swatch.rgb = rgb_of([texel[0], texel[1], texel[2]], tint);
                            *pixel = cell.color(light);
                        }
                    }
                } else {
                    let rgba = cell.color(light);
                    for row in rows {
                        let offset = (row - start) * WIDTH;
                        block[offset + xs[x]..offset + xs[x + 1]].fill(rgba);
                    }
                }
            }
        }
    };
    let chunk = ROWS * WIDTH;
    if let Some(pool) = ComputeTaskPool::try_get() {
        data.par_chunk_map_mut(pool, chunk, draw_rows);
    } else {
        for (i, part) in data.chunks_mut(chunk).enumerate() {
            draw_rows(i, part);
        }
    }
}
