//! North-west hillshade at block and hillside scales, independent of texel detail.
use super::{
    EMPTY_RGBA, RenderInput,
    raster::{Grid, WIDTH, rgb_of},
};
use bevy::math::Vec3A;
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
        let [r, g, b] = self.swatch.rgb;
        let base = Vec3A::new(r as f32, g as f32, b as f32);
        let shade = match self.swatch.material {
            Material::Snow => base * Vec3A::new(0.84, 0.87, 0.91),
            _ => base,
        };
        let rgb = (shade * (1. + exposure) + Vec3A::splat(18. * exposure.max(0.)))
            .min(Vec3A::splat(255.))
            * (f32::from(self.light) / 255.);
        [
            rgb.x.round() as u8,
            rgb.y.round() as u8,
            rgb.z.round() as u8,
            255,
        ]
    }
}

pub(super) const RADIUS: usize = 6;

fn exposure(cells: &[Cell], width: usize, x: usize, y: usize) -> f32 {
    let center = cells[y * WIDTH + x];
    if !center.known() || matches!(center.swatch.material, Material::Water) {
        return 0.;
    }
    let h = f32::from(center.swatch.height);
    let height = |x: usize, y: usize| {
        let c = cells[y * WIDTH + x];
        if c.known() {
            f32::from(c.swatch.height)
        } else {
            h
        }
    };
    let slope = |radius: usize| {
        let l = x.saturating_sub(radius);
        let r = (x + radius).min(width - 1);
        let u = y.saturating_sub(radius);
        let d = (y + radius).min(cells.len() / WIDTH - 1);
        let (west, east, north, south) = (height(l, y), height(r, y), height(x, u), height(x, d));
        let gradient = (east - west) * 0.38 + (south - north) * 0.62;
        let ridge = h - (west + east + north + south) * 0.25;
        if radius == 1 {
            return (gradient, ridge);
        }
        let (nw, ne, sw, se) = (height(l, u), height(r, u), height(l, d), height(r, d));
        let diagonal = se - nw + (sw - ne) * 0.24;
        (
            (gradient + diagonal) * 0.5,
            ridge * 0.5 + (h - (nw + ne + sw + se) * 0.25) * 0.5,
        )
    };
    let soft = |v: f32| v / (1. + v * v).sqrt();
    let (near, edge) = slope(1);
    let (mid, _) = slope(3);
    let (far, relief) = slope(RADIUS);
    // Keep the one-block terraces visible, even on a long, evenly graded slope.
    let detail = 0.20 * soft(near * 1.8) + 0.16 * soft(edge * 1.6);
    let hillside = 0.16 * soft(mid * 0.45) + 0.12 * soft(far * 0.2) + 0.12 * soft(relief * 0.45);
    match center.swatch.material {
        Material::Leaves => detail * 0.58 + hillside * 0.45,
        Material::Snow => {
            let value = detail + hillside;
            value.min(0.) * 0.9 + value.max(0.) * 0.24
        }
        _ => detail + hillside,
    }
}

#[test]
fn relief_distinguishes_aspect_ridges_and_valleys() {
    let ground = Swatch {
        height: 300,
        rgb: [110; 3],
        material: Material::Ground,
    }
    .lit(1.);
    let mut cells = vec![ground; WIDTH * 15];
    let shade = |cells: &[Cell]| exposure(cells, 15, 7, 7);
    assert_eq!(shade(&cells), 0.);
    cells[6 * WIDTH + 7] = Cell::default();
    assert_eq!(shade(&cells), 0.);
    cells[6 * WIDTH + 7] = ground;
    cells[6 * WIDTH + 7].swatch.height -= 1;
    assert!(shade(&cells) > 0.);
    cells[6 * WIDTH + 7].swatch.height += 2;
    assert!(shade(&cells) < 0.);
    cells[6 * WIDTH + 7] = ground;
    cells[7 * WIDTH + 7].swatch.height += 2;
    assert!(shade(&cells) > 0.);
    cells[7 * WIDTH + 7].swatch.height -= 4;
    assert!(shade(&cells) < 0.);
    cells[7 * WIDTH + 7].swatch.material = Material::Water;
    assert_eq!(shade(&cells), 0.);
    assert_eq!(Cell::default().color(1.), EMPTY_RGBA);
}

pub(super) fn draw(
    cells: &[Cell],
    mut data: &mut [[u8; 4]],
    input: &RenderInput<'_>,
    grid: &Grid,
    (reuse_x, reuse_y): (Vec<bool>, Vec<bool>),
) {
    let width = grid.x.coords.len();
    let xs = &grid.x.starts;
    let ys = &grid.y.starts;
    let tile = grid.atlas / 16;
    const ROWS: usize = 16;
    let draw_rows = |index: usize, block: &mut [[u8; 4]]| {
        let start = index * ROWS;
        let end = start + block.len() / WIDTH;
        let first = ys.partition_point(|&y| y <= start) - 1;
        for y in first..ys.len() - 1 {
            if ys[y] >= end {
                break;
            }
            for x in 0..width {
                if reuse_y[y] && reuse_x[x] {
                    continue;
                }
                let mut cell = cells[y * WIDTH + x];
                let light = exposure(cells, width, x, y);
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
