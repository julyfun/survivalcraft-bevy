//! Fixed low sun from the upper left. Work in surface columns, so zooming
//! in preserves the block textures without turning their texels into slopes.
use super::{EMPTY_RGBA, H, RenderInput, W, world_coord};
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
        }
    }
}

#[derive(Clone, Copy, Default)]
pub(super) struct Cell {
    pub swatch: Swatch,
    light: u8,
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
        let mut rgb = [255; 4];
        for (i, v) in self.swatch.rgb.into_iter().enumerate() {
            let base = f32::from(v);
            let shaded = match self.swatch.material {
                Material::Snow => {
                    [244., 235., 223.][i] + warm * [60., 67., 74.][i] - cool * [174., 145., 89.][i]
                }
                Material::Water => base * (1. - cool),
                _ => {
                    base * (1. + warm - cool * 0.87)
                        + warm * [88., 43., 12.][i]
                        + cool * [1., 13., 49.][i]
                }
            };
            rgb[i] = ((base + (shaded.min(255.) - base) * 0.94) * light).round() as u8;
        }
        rgb
    }
}

fn axis(size: u32, center: f32, zoom: f32) -> Vec<usize> {
    let mut starts = Vec::with_capacity(size as usize + 1);
    let mut last = None;
    for px in 0..size {
        let coord = world_coord(px, center, size, zoom).floor() as i32;
        if last != Some(coord) {
            starts.push(px as usize);
            last = Some(coord);
        }
    }
    starts.push(size as usize);
    starts
}

const WIDTH: usize = W as usize;
const REACH: usize = 42;

// Only reuse pixels whose entire lighting neighborhood moved with them.
// A moving edge can both introduce a new caster and uncover an old shadow.
fn interior(starts: &[usize], lo: u32, hi: u32, reach: usize) -> std::ops::Range<usize> {
    let n = starts.len() - 1;
    if lo == 0 && hi as usize == starts[n] {
        return 0..n;
    }
    let start = starts.partition_point(|&p| p < lo as usize) + reach;
    let end = starts
        .partition_point(|&p| p <= hi as usize)
        .saturating_sub(2);
    start.min(end)..end
}

struct Field {
    xs: Vec<usize>,
    ys: Vec<usize>,
    heights: Vec<f32>,
}

impl Field {
    fn new(pixels: &[Cell], xs: Vec<usize>, ys: Vec<usize>) -> Self {
        // Reserve zero for unexplored cells, including on maps with sea level at zero.
        let mut heights = Vec::with_capacity((xs.len() - 1) * (ys.len() - 1));
        for &y in &ys[..ys.len() - 1] {
            let row = &pixels[y * WIDTH..][..WIDTH];
            for &x in &xs[..xs.len() - 1] {
                let c = row[x];
                heights.push(if c.known() {
                    f32::from(c.swatch.height) + 1.
                } else {
                    0.
                });
            }
        }
        Self { xs, ys, heights }
    }

    fn row(&self, y: usize) -> &[f32] {
        let n = self.xs.len() - 1;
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
            for ((value, &a), &b) in shadow[from - start..].iter_mut().zip(source).zip(target) {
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
        let right = (x + 1).min(self.xs.len() - 2);
        let down = (y + 1).min(self.ys.len() - 2);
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
        let field = Field::new(pixels, (0..=64).collect(), (0..=32).collect());
        let mut shadow = [0.];
        field.shadows(y, x, &mut shadow);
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
    pixels: &[Cell],
    mut data: &mut [[u8; 4]],
    input: &RenderInput<'_>,
    (left, top, right, bottom): (u32, u32, u32, u32),
) {
    let field = Field::new(
        pixels,
        axis(W, input.center.x, input.zoom),
        axis(H, input.center.y, input.zoom),
    );
    let safe_x = interior(&field.xs, left, right, REACH);
    let safe_y = interior(&field.ys, top, bottom, (REACH * 53 + 50) / 100);
    const ROWS: usize = 16;
    let draw_rows = |index: usize, block: &mut [[u8; 4]]| {
        let start = index * ROWS;
        let end = start + block.len() / WIDTH;
        let first = field.ys.partition_point(|&y| y <= start) - 1;
        for y in first..field.ys.len() - 1 {
            if field.ys[y] >= end {
                break;
            }
            let skip = if safe_y.contains(&y) {
                safe_x.clone()
            } else {
                0..0
            };
            let mut shadows = [0.; WIDTH];
            for cols in [0..skip.start, skip.end..field.xs.len() - 1] {
                if cols.is_empty() {
                    continue;
                }
                field.shadows(y, cols.start, &mut shadows[cols.clone()]);
                for x in cols {
                    let material = pixels[field.ys[y] * WIDTH + field.xs[x]].swatch.material;
                    let light = field.exposure(x, y, material, shadows[x]);
                    for row in field.ys[y].max(start)..field.ys[y + 1].min(end) {
                        for col in field.xs[x]..field.xs[x + 1] {
                            block[(row - start) * WIDTH + col] =
                                pixels[row * WIDTH + col].color(light);
                        }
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
