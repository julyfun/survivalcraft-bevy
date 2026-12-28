mod brush;
mod decoration;
pub mod settlement;
mod underground;

pub(crate) use decoration::{supports_snow, validate_metadata as validate_decoration};
pub(crate) use underground::validate_metadata as validate_underground;
use crate::geography::Geography;
use sc_core::noise::{Random, noise3};
use crate::terrain::Chunk;
use bevy::math::IVec2;

// The continent density lattice spans only the original terrain band.
pub(crate) const GENERATION_HEIGHT: i32 = 256;

pub(crate) fn flat_climate(settings: &crate::geography::Continent) -> (u8, u8) {
    let climate = |offset: f32| (12 + offset as i32).clamp(0, 15) as u8;
    (climate(settings.temperature), climate(settings.humidity))
}

pub fn flat(geo: &Geography, k: IVec2) -> Chunk {
    let settings = geo.continent();
    let mut out = Chunk::empty();
    out.climate.fill(flat_climate(settings));
    let surface = settings.terrain_block as u16;
    let fill = if surface == 8 { 2 } else { surface };
    let level = settings.terrain_level;
    let ocean = settings.ocean_level().min(sc_core::WORLD_HEIGHT - 1);
    let fluid = settings.ocean_block as u16;
    for z in 0..16 {
        for x in 0..16 {
            let land = geo.flat_shore((k.x * 16 + x) as f32, (k.y * 16 + z) as f32) >= 0.;
            out.set(x, 0, z, 1);
            out.set(x, 1, z, 1);
            if land {
                for y in 2..level {
                    out.set(x, y, z, fill);
                }
                out.set(x, level, z, surface);
            }
            let bottom = if land { level + 1 } else { 2 };
            if bottom <= ocean {
                for y in bottom..ocean {
                    out.set(x, y, z, fluid);
                }
                out.set_value(x, ocean, z, u32::from(fluid) | (16 << 14));
            }
        }
    }
    out
}

pub fn generate_chunk(geo: &Geography, seed: u32, flat: bool, k: IVec2) -> Chunk {
    if flat {
        self::flat(geo, k)
    } else {
        continent(geo, seed, k)
    }
}

pub fn continent(geo: &Geography, seed: u32, k: IVec2) -> Chunk {
    let mut out = continent_through_pass(geo, seed, k, 3);
    settlement::decorate(geo, seed, k, &mut out);
    out
}

// Shared by gameplay and the headless reference verifier. No rendering/input state.
pub fn continent_through_pass(geo: &Geography, seed: u32, k: IVec2, pass: u8) -> Chunk {
    assert!((1..=4).contains(&pass));
    let mut out = Chunk::empty();
    // Original newly allocated shaft values are zero, including the unprocessed half.
    out.climate.fill((0, 0));
    base_half(geo, k, &mut out, 0);
    if pass >= 2 {
        base_half(geo, k, &mut out, 8);
    }
    if pass >= 3 {
        underground::generate(geo, seed, k, &mut out);
        surface(geo, seed, k, &mut out);
    }
    if pass >= 4 {
        decorate(geo, seed, k, &mut out, false);
    }
    out
}

fn decorate(geo: &Geography, seed: u32, k: IVec2, out: &mut Chunk, clearing: bool) {
    decoration::generate(geo, seed, k, out, clearing);
    for z in 0..16 {
        for x in 0..16 {
            for y in 0..GENERATION_HEIGHT {
                let value = out.value(x, y, z);
                let id = (value & 1023) as u16;
                if crate::fluids::max_level(id).is_some()
                    && !crate::fluids::same_family(id, out.id(x, y + 1, z))
                {
                    out.set_value(x, y, z, value | (16 << 14));
                }
            }
        }
    }
}

pub(crate) fn sandy((temp, humidity): (u8, u8), ridge: f32, shore: impl FnOnce() -> f32) -> bool {
    ridge < 0.97 && ((temp > 8 && humidity < 8) || shore().abs() < 16.)
}

pub(crate) fn density_column(x: f32, z: f32, height: f32, ridge: f32) -> impl Fn(f32) -> f32 {
    let scale = 0.04 + (1. - 0.04) * ((ridge - 0.84) / (1. - 0.84)).clamp(0., 1.);
    move |y| {
        let turbulence = 55.
            * scale
            * (height - y).clamp(0., 1.)
            * (2. * noise3(x * 0.03, y * 0.03, z * 0.03) - 1.);
        height - (y + turbulence) + (4. * (55. - y)).max(0.)
    }
}

pub(crate) fn rock_layer(sandy: bool, ridge: f32, humidity: u8) -> impl Fn(f32) -> u16 {
    let f = ridge - 0.01 * humidity as f32;
    let sand_limit = 100. + (0. - 100.) * f;
    let granite_limit = 300. + (30. - 300.) * f;
    move |density| {
        if sandy && density < sand_limit {
            4
        } else if density < granite_limit {
            3
        } else {
            67
        }
    }
}

// GenerateChunkContentsPass1/2: density on a 4 x 8 x 4 lattice.
// Preserve the original incremental X, then Z, then Y interpolation order;
// independent lerps change rounding and can flip the sign at rock/air boundaries.
fn base_half(geo: &Geography, k: IVec2, out: &mut Chunk, z1: i32) {
    let origin = k * 16;
    let mut density = [[[0.; GENERATION_HEIGHT as usize / 8 + 1]; 3]; 5];
    for (gx, plane) in density.iter_mut().enumerate() {
        for (gz, column) in plane.iter_mut().enumerate() {
            let x = (origin.x + gx as i32 * 4) as f32;
            let z = (origin.y + z1 + gz as i32 * 4) as f32;
            let (height, ridge) = geo.height_and_ridge(x, z, geo.shore(x, z));
            let sample = density_column(x, z, height, ridge);
            for (gy, d) in column.iter_mut().enumerate() {
                *d = sample((gy * 8) as f32);
            }
        }
    }
    let rocks: [_; 128] = std::array::from_fn(|i| {
        let x = i as i32 % 16;
        let z = z1 + i as i32 / 16;
        let wx = (origin.x + x) as f32;
        let wz = (origin.y + z) as f32;
        let climate = geo.climate(wx, wz);
        out.climate[(x + 16 * z) as usize] = climate;
        let ridge = geo.ridge(wx, wz);
        rock_layer(
            sandy(climate, ridge, || geo.shore(wx, wz)),
            ridge,
            climate.1,
        )
    });
    for gx in 0..4 {
        for gz in 0..2 {
            for gy in 0..GENERATION_HEIGHT as usize / 8 {
                let mut a = density[gx][gz][gy];
                let mut b = density[gx][gz][gy + 1];
                let mut c = density[gx][gz + 1][gy];
                let mut d = density[gx][gz + 1][gy + 1];
                let da = (density[gx + 1][gz][gy] - a) / 4.;
                let db = (density[gx + 1][gz][gy + 1] - b) / 4.;
                let dc = (density[gx + 1][gz + 1][gy] - c) / 4.;
                let dd = (density[gx + 1][gz + 1][gy + 1] - d) / 4.;
                for dx in 0..4 {
                    let (mut lo, mut hi) = (a, b);
                    let dz_lo = (c - a) / 4.;
                    let dz_hi = (d - b) / 4.;
                    for dz in 0..4 {
                        let x = gx as i32 * 4 + dx;
                        let z = z1 + gz as i32 * 4 + dz;
                        let rock = &rocks[(x + 16 * (z - z1)) as usize];
                        let mut value = lo;
                        let dy_value = (hi - lo) / 8.;
                        for dy in 0..8 {
                            let y = gy as i32 * 8 + dy;
                            let id = if value < 0. {
                                if y <= geo.continent().ocean_level() { 18 } else { 0 }
                            } else {
                                rock(value)
                            };
                            out.set(x, y, z, id);
                            value += dy_value;
                        }
                        lo += dz_lo;
                        hi += dz_hi;
                    }
                    a += da;
                    b += db;
                    c += dc;
                    d += dd;
                }
            }
        }
    }
}

pub(crate) fn cover_depth(high: i32, ridge: f32, humidity: u8) -> (i32, i32) {
    let thin = (((ridge - 0.9) / 0.1).clamp(0., 1.)
        - ((humidity as f32 - 3.) / 12.).clamp(0., 1.)
        + 2. * ((high as f32 - 100.) * 0.05).clamp(0., 1.))
    .clamp(0., 1.);
    ((4. - 4. * thin) as i32, (7. - 7. * thin) as i32)
}

pub(crate) fn sand_cover(temp: u8) -> u16 {
    if temp > 4 && temp < 7 { 6 } else { 7 }
}

// Pass 3 surface cover and downward fluids, after caves/pockets/minerals.
fn surface(geo: &Geography, seed: u32, k: IVec2, out: &mut Chunk) {
    let origin = k * 16;
    let mut random =
        Random::new(seed.wrapping_add(k.x.wrapping_add(101i32.wrapping_mul(k.y)) as u32));
    for x in 0..16 {
        for z in 0..16 {
            let Some(high) = (0..GENERATION_HEIGHT - 1)
                .rev()
                .find(|&y| !matches!(out.id(x, y, z), 0 | 18))
            else {
                continue;
            };
            let (temp, humidity) = out.climate[(x + 16 * z) as usize];
            let ridge = geo.ridge((origin.x + x) as f32, (origin.y + z) as f32);
            let underwater = out.id(x, high + 1, z) == 18;
            let cover = if out.id(x, high, z) == 4 {
                sand_cover(temp)
            } else if high > 120 && frozen(temp, high) {
                62
            } else if (high < 66
                || high == 84 + i32::from(temp / 4)
                || high == 103 + i32::from(temp / 4))
                && humidity == 9
                && temp % 6 == 1
            {
                66
            } else if underwater && humidity > 8 && humidity % 2 == 0 && temp % 3 == 0 {
                72
            } else {
                2
            };
            let depth = if cover == 62 {
                1
            } else {
                let (min, max) = cover_depth(high, ridge, humidity);
                random.range(min, max).min(high)
            };
            for y in high + 1 - depth..=high {
                if out.id(x, y, z) != 0 {
                    out.set(x, y, z, cover);
                }
            }
            let mut above = 0;
            for y in (0..GENERATION_HEIGHT).rev() {
                let mut id = out.id(x, y, z);
                if id == 0 && matches!(above, 18 | 92) {
                    out.set(x, y, z, above);
                    id = above;
                }
                above = id;
            }
        }
    }
}

pub fn frozen(temp: u8, height: i32) -> bool {
    let adjustment = if height > 64 {
        -0.0008 * ((height - 64) * (height - 64)) as f32
    } else {
        0.1 * (64 - height) as f32
    };
    temp as i32 + adjustment.round_ties_even() as i32 <= 0
}
