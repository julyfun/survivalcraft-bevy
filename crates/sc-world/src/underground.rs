//! Terrain generation pass 3 (underground features), before surface cover and downward fluids.
use crate::brush::{Brushes, paint};
use crate::{
    generation::continent_through_pass,
    terrain::Chunk,
};
use crate::geography::Geography;
use sc_core::noise::{Random, oct};
use bevy::math::{IVec2, IVec3, Vec2, Vec3};
use std::{collections::HashMap, sync::OnceLock};

fn brushes() -> Result<&'static Brushes, &'static str> {
    static BRUSHES: OnceLock<Result<Brushes, String>> = OnceLock::new();
    BRUSHES
        .get_or_init(|| {
            crate::brush::decode(include_bytes!("../../../data/terrain-brushes24.bin.gz"), 23)
                .map_err(|error| format!("Invalid underground brushes: {error}"))
        })
        .as_ref()
        .map_err(String::as_str)
}

pub fn validate_metadata() -> Result<(), &'static str> {
    brushes().map(|_| ())
}

fn seed_for(seed: u32, x: i32, z: i32, multiplier: i32) -> u32 {
    seed.wrapping_add(x.wrapping_add(multiplier.wrapping_mul(z)) as u32)
}

fn norm(v: Vec3) -> Vec3 {
    let length = (v.x * v.x + v.y * v.y + v.z * v.z).sqrt();
    if length > 0. {
        v * (1. / length)
    } else {
        Vec3::X
    }
}
fn direction(random: &mut Random) -> Vec3 {
    loop {
        let x = 2. * random.unit() - 1.;
        let y = 2. * random.unit() - 1.;
        let s = x * x + y * y;
        if s < 1. {
            let f = (1. - s).sqrt();
            return norm(Vec3::new(2. * x * f, 2. * y * f, 1. - 2. * s));
        }
    }
}
fn ring(random: &mut Random) -> Vec2 {
    loop {
        let x = 2. * random.unit() - 1.;
        let y = 2. * random.unit() - 1.;
        let (xx, yy) = (x * x, y * y);
        let s = xx + yy;
        if s < 1. {
            let inv = 1. / s;
            let v = Vec2::new((xx - yy) * inv, 2. * x * y * inv);
            let length = (v.x * v.x + v.y * v.y).sqrt();
            return (if length > 0. {
                v * (1. / length)
            } else {
                Vec2::X
            }) * 7.;
        }
    }
}

pub fn generate(geo: &Geography, seed: u32, k: IVec2, chunk: &mut Chunk) {
    let Ok(table) = brushes() else { return };
    caves(geo, seed, k, chunk, table);
    pockets(geo, seed, k, chunk, table);
    minerals(geo, seed, k, chunk, table);
}

fn scatter(
    random: &mut Random,
    chunk: &mut Chunk,
    k: IVec2,
    source: IVec2,
    deposit: (usize, i32, (i32, i32), u16),
    table: &Brushes,
) {
    let (group, count, y_range, only) = deposit;
    let brushes = &table[group];
    for _ in 0..count {
        let x = source.x * 16 + random.range(0, 15);
        let y = random.range(y_range.0, y_range.1);
        let z = source.y * 16 + random.range(0, 15);
        let brush = &brushes[random.range(0, brushes.len() as i32 - 1) as usize];
        paint(chunk, k, IVec3::new(x, y, z), brush, Some(only));
    }
}

fn minerals(geo: &Geography, seed: u32, k: IVec2, chunk: &mut Chunk, table: &Brushes) {
    for x in k.x - 1..=k.x + 1 {
        for z in k.y - 1..=k.y + 1 {
            let mut random = Random::new(seed_for(seed, x, z, 119));
            for _ in 0..random.range(0, 10) {
                random.range(0, 1);
            }
            let ridge = geo.ridge((x * 16) as f32, (z * 16) as f32);
            for (group, base, scale, ox, oz, lo, hi, only) in [
                (0, 5., 3., 0, 0, 5, 200, 3),
                (1, 6., 2., 1211, 396, 20, 65, 3),
                (2, 5., 2., 713, 211, 2, 40, 67),
                (3, 3., 3., 915, 272, 50, 90, 4),
                (4, 3., 2., 711, 1194, 2, 40, 67),
                (5, 0.5, 2., 432, 907, 2, 15, 67),
                (6, 3., 2., 799, 131, 2, 50, 67),
            ] {
                let count = (base
                    + scale * ridge * oct((x + ox) as f32, (z + oz) as f32, 0.33, 1, 1., 1.))
                    as i32;
                scatter(
                    &mut random,
                    chunk,
                    k,
                    IVec2::new(x, z),
                    (group, count, (lo, hi), only),
                    table,
                );
            }
        }
    }
}

fn pockets(geo: &Geography, seed: u32, k: IVec2, chunk: &mut Chunk, table: &Brushes) {
    for x in k.x - 1..=k.x + 1 {
        for z in k.y - 1..=k.y + 1 {
            let mut random = Random::new(seed_for(seed, x, z, 71));
            for _ in 0..random.range(0, 10) {
                random.range(0, 1);
            }
            let ridge = geo.ridge((x * 16) as f32, (z * 16) as f32);
            for (group, count, lo, hi, only) in [
                (7, 5, 50, 150, 3),
                (8, 20, 20, 120, 3),
                (9, 5, 10, 200, 3),
                (10, 1, 50, 70, 3),
                (11, 20, 20, 120, 4),
                (12, 4, 40, 60, 4),
                (12, 3, 20, 40, 3),
                (13, 6, 4, 50, 67),
                (8, 20, 4, 120, 67),
            ] {
                scatter(
                    &mut random,
                    chunk,
                    k,
                    IVec2::new(x, z),
                    (group, count, (lo, hi), only),
                    table,
                );
            }
            for (group, probability, lo, hi, count_max) in [
                (14, 0.02 + 0.01 * ridge, 40, 60, 3),
                (15, 0.06 + 0.05 * ridge, 15, 42, 2),
            ] {
                if random.unit() < probability {
                    let y = random.range(lo, hi);
                    let count = random.range(1, count_max);
                    for _ in 0..count {
                        let v = ring(&mut random);
                        let dx = 8 + v.x.round_ties_even() as i32;
                        let dy = if group == 15 { random.range(0, 1) } else { 0 };
                        let dz = 8 + v.y.round_ties_even() as i32;
                        let brushes = &table[group];
                        let brush = &brushes[random.range(0, brushes.len() as i32 - 1) as usize];
                        paint(
                            chunk,
                            k,
                            IVec3::new(x * 16 + dx, y + dy, z * 16 + dz),
                            brush,
                            None,
                        );
                    }
                }
            }
        }
    }
}

struct CavePoint {
    position: Vec3,
    direction: Vec3,
    brush_type: usize,
    length: i32,
    steps: i32,
}

fn caves(geo: &Geography, seed: u32, k: IVec2, chunk: &mut Chunk, table: &Brushes) {
    let types = &table[16..];
    // Use an immutable pass-2 halo, independent of streaming/player edits.
    let mut halo = HashMap::<IVec2, Chunk>::new();
    let height = |x: f32, z: f32| geo.height(x, z, geo.shore(x, z));
    for x in k.x - 2..=k.x + 2 {
        for z in k.y - 2..=k.y + 2 {
            let mut random = Random::new(seed_for(seed, x, z, 9973));
            let wx = x * 16 + random.range(0, 15);
            let wz = z * 16 + random.range(0, 15);
            if random.unit() >= 0.5 {
                continue;
            }
            let h = height(wx as f32, wz as f32) as i32;
            let hx = height((wx + 3) as f32, wz as f32) as i32;
            let hz = height(wx as f32, (wz + 3) as f32) as i32;
            let initial_direction =
                norm(Vec3::new(3., (hx - h) as f32, 0.).cross(Vec3::new(0., (hz - h) as f32, 3.)));
            let mut points = Vec::new();
            if initial_direction.y > -0.6 {
                points.push(CavePoint {
                    position: Vec3::new(wx as f32, (h - 1) as f32, wz as f32),
                    direction: initial_direction,
                    brush_type: 0,
                    length: random.range(80, 240),
                    steps: 0,
                });
            }
            let mut index = 0;
            while index < points.len() {
                let count = points.len();
                let point = &mut points[index];
                let brushes = &types[point.brush_type];
                let brush = &brushes[random.range(0, brushes.len() as i32 - 1) as usize];
                let center = point.position.floor().as_ivec3() - IVec3::new(k.x * 16, 0, k.y * 16);
                for cell in brush {
                    let p = center + cell.offset;
                    if !(0..16).contains(&p.x)
                        || !(0..crate::generation::GENERATION_HEIGHT - 1).contains(&p.y)
                        || !(0..16).contains(&p.z)
                    {
                        continue;
                    }
                    let water = [
                        IVec3::ZERO,
                        IVec3::NEG_X,
                        IVec3::X,
                        IVec3::NEG_Z,
                        IVec3::Z,
                        IVec3::Y,
                    ]
                    .into_iter()
                    .any(|offset| {
                        let q = p + offset;
                        if (0..16).contains(&q.x) && (0..16).contains(&q.z) {
                            chunk.id(q.x, q.y, q.z) == 18
                        } else {
                            let nk = k + IVec2::new(q.x >> 4, q.z >> 4);
                            halo.entry(nk)
                                .or_insert_with(|| continent_through_pass(geo, seed, nk, 2))
                                .id(q.x & 15, q.y, q.z & 15)
                                == 18
                        }
                    });
                    if !water {
                        chunk.set_value(p.x, p.y, p.z, cell.value);
                    }
                }
                point.position += 2. * point.direction;
                point.steps += 2;
                let dx = point.position.x - (x * 16 + 8) as f32;
                let dz = point.position.z - (z * 16 + 8) as f32;
                if random.unit() < 0.5 {
                    let mut vector = norm(direction(&mut random));
                    if (dx < -25.5 && vector.x < 0.) || (dx > 25.5 && vector.x > 0.) {
                        vector.x = -vector.x;
                    }
                    if (dz < -25.5 && vector.z < 0.) || (dz > 25.5 && vector.z > 0.) {
                        vector.z = -vector.z;
                    }
                    if (point.direction.y < -0.5 && vector.y < -10.)
                        || (point.direction.y > 0.1 && vector.y > 0.)
                    {
                        vector.y = -vector.y;
                    }
                    point.direction = norm(point.direction + 0.5 * vector);
                }
                if point.steps > 20 && random.unit() < 0.06 {
                    point.direction = norm(direction(&mut random) * Vec3::new(1., 0.33, 1.));
                }
                if point.steps > 20 && random.unit() < 0.05 {
                    point.direction.y = 0.;
                    point.brush_type = (point.brush_type + 2).min(types.len() - 1);
                }
                if point.steps > 30 && random.unit() < 0.03 {
                    point.direction = Vec3::NEG_Y;
                }
                if point.steps > 30 && point.position.y < 30. && random.unit() < 0.02 {
                    point.direction = Vec3::Y;
                }
                if random.unit() < 0.33 {
                    point.brush_type = random_brush_type(&mut random, types.len());
                }
                let branch = if random.unit() < 0.06
                    && count < 12
                    && point.steps > 20
                    && point.position.y < 58.
                {
                    let vector = direction(&mut random);
                    // Vector3(1,1) still consumes a Float() for its length.
                    random.unit();
                    Some(CavePoint {
                        position: point.position,
                        direction: norm(vector * Vec3::new(1., 0.33, 1.)),
                        brush_type: random_brush_type(&mut random, types.len()),
                        length: random.range(40, 180),
                        steps: 0,
                    })
                } else {
                    None
                };
                if point.steps >= point.length
                    || dx.abs() > 34.
                    || dz.abs() > 34.
                    || point.position.y < 5.
                    || point.position.y > 246.
                    || (point.steps % 20 == 0
                        && point.position.y > height(point.position.x, point.position.z) + 1.)
                {
                    index += 1;
                }
                if let Some(branch) = branch {
                    points.push(branch);
                }
            }
        }
    }
}

fn random_brush_type(random: &mut Random, count: usize) -> usize {
    // Power evaluation uses f64 powf followed by conversion to f32.
    (((random.unit() * 0.999) as f64).powf(7.) as f32 * count as f32) as usize
}
