//! Ordered terrain generation pass 4 (surface decoration). RNG streams are separate per step.
use super::{GENERATION_HEIGHT, brush::{Brushes, paint}, frozen};
use crate::{geography::Geography, terrain::Chunk};
use sc_core::noise::{Random, hash, oct};
use bevy::math::{IVec2, IVec3};
use std::sync::OnceLock;

const RULES: &[u8; 1024] = include_bytes!("../../../../data/generation-blocks24.bin");
const FACES: [IVec3; 6] = [
    IVec3::Z,
    IVec3::X,
    IVec3::NEG_Z,
    IVec3::NEG_X,
    IVec3::Y,
    IVec3::NEG_Y,
];
const OPPOSITE: [usize; 6] = [2, 3, 0, 1, 5, 4];
fn collidable(id: u16) -> bool {
    RULES[id as usize] & 1 != 0
}
fn transparent(id: u16) -> bool {
    RULES[id as usize] & 2 != 0
}
pub(crate) fn supports_snow(id: u16) -> bool {
    RULES[id as usize] & 4 != 0
}
fn fluid(id: u16) -> bool {
    RULES[id as usize] & 8 != 0
}
fn water(id: u16) -> bool {
    RULES[id as usize] & 16 != 0
}
fn random(seed: u32, k: IVec2, multiplier: i32) -> Random {
    Random::new(seed.wrapping_add(k.x.wrapping_add(multiplier.wrapping_mul(k.y)) as u32))
}
fn top(c: &Chunk, x: i32, z: i32) -> i32 {
    c.top_y(x, z).unwrap_or(0)
}
fn adjustment(y: i32) -> i32 {
    (if y > 64 {
        -0.0008 * ((y - 64) * (y - 64)) as f32
    } else {
        0.1 * (64 - y) as f32
    })
    .round_ties_even() as i32
}
fn range_probability(v: f32, a: f32, b: f32, c: f32, d: f32) -> f32 {
    if v < a {
        0.
    } else if v < b {
        (v - a) / (b - a)
    } else if v <= c {
        1.
    } else if v <= d {
        1. - (v - c) / (d - c)
    } else {
        0.
    }
}
fn tree_type(
    rng: &mut Random,
    temperature: i32,
    humidity: u8,
    y: i32,
    density: f32,
) -> Option<usize> {
    let (t, h, y) = (temperature as f32, humidity as f32, y as f32);
    let r = range_probability;
    let probabilities = [
        r(t, 4., 10., 15., 15.) * r(h, 6., 8., 15., 15.) * r(y, 0., 0., 82., 87.),
        r(t, 5., 9., 11., 15.) * r(h, 3., 15., 15., 15.) * r(y, 0., 0., 82., 87.),
        r(t, 0., 0., 6., 10.) * r(h, 3., 10., 11., 12.),
        0.25 * r(t, 0., 0., 6., 10.) * r(h, 9., 11., 15., 15.) * r(y, 0., 0., 95., 100.),
        r(t, 2., 4., 12., 15.) * r(h, 0., 0., 4., 6.),
        r(t, 4., 8., 12., 15.) * r(h, 3., 15., 15., 15.) * r(y, 0., 0., 85., 92.),
    ];
    let scores = probabilities.map(|p| rng.unit() * p);
    let maximum = scores.into_iter().fold(0f32, f32::max);
    // Original uses independent equality checks: the last equal score wins.
    let kind = (0..6)
        .rev()
        .find(|&i| maximum > 0. && scores[i] == maximum)?;
    let chance = if kind == 4 {
        0.04
    } else {
        r(h, 4., 15., 15., 15.)
    };
    (rng.unit() < density * chance).then_some(kind)
}
fn trees_table() -> Result<&'static Brushes, &'static str> {
    static TREES: OnceLock<Result<Brushes, String>> = OnceLock::new();
    TREES
        .get_or_init(|| {
            super::brush::decode(include_bytes!("../../../../data/tree-brushes24.bin.gz"), 6)
                .map_err(|error| format!("Invalid tree brushes: {error}"))
        })
        .as_ref()
        .map_err(String::as_str)
}

pub(crate) fn validate_metadata() -> Result<(), &'static str> {
    trees_table().map(|_| ())
}

pub(super) fn generate(geo: &Geography, seed: u32, k: IVec2, c: &mut Chunk, clearing: bool) {
    grass(seed, k, c);
    if !clearing {
        logs(seed, k, c);
        trees(seed, k, c);
    }
    cacti(seed, k, c);
    pumpkins(seed, k, c);
    kelp(geo, seed, k, c);
    seagrass(geo, seed, k, c);
    bottom_suckers(geo, seed, k, c);
    traps(geo, seed, k, c);
    ivy(seed, k, c);
    graves(geo, seed, k, c);
    cairns(c);
    snow(geo, k, c);
    finish(k, c);
}

fn logs(seed: u32, k: IVec2, c: &mut Chunk) {
    let mut rng = random(seed, k, 3943);
    let (temp, hum) = c.climate[0];
    let forest = ((oct(k.x as f32, k.y as f32, 0.1, 2, 2., 0.5) - 0.25) / 0.2
        + if rng.unit() < 0.25 { 0.5 } else { 0. })
    .clamp(0., 1.);
    let desired = if forest > 0.9 {
        rng.range(1, 2)
    } else if forest > 0.5 {
        rng.range(0, 1)
    } else {
        0
    };
    let mut placed = 0;
    for _ in 0..16 {
        if placed >= desired {
            break;
        }
        let x = rng.range(0, 15);
        let z = rng.range(0, 15);
        let mut y = top(c, x, z);
        if y < 66 || !matches!(c.id(x, y, z), 2 | 8) {
            continue;
        }
        y += 1;
        let length = rng.range(3, 7);
        let mut direction = FACES[rng.range(0, 3) as usize];
        let wx = k.x * 16 + x;
        let wz = k.y * 16 + z;
        // Preserve the original's world-coordinate comparisons against 0..15.
        if direction.x < 0 && wx - length + 1 < 0 {
            direction.x *= -1;
        }
        if direction.x > 0 && wx + length - 1 > 15 {
            direction.x *= -1;
        }
        if direction.z < 0 && wz - length + 1 < 0 {
            direction.z *= -1;
        }
        if direction.z > 0 && wz + length - 1 > 15 {
            direction.z *= -1;
        }
        let (mut valid, mut near, mut far) = (true, false, false);
        for step in 0..length {
            let px = x + direction.x * step;
            let pz = z + direction.z * step;
            if !(1..15).contains(&px) || !(1..15).contains(&pz) || collidable(c.id(px, y, pz)) {
                valid = false;
                break;
            }
            if collidable(c.id(px, y - 1, pz)) {
                if step <= length / 2 {
                    near = true;
                }
                if step >= (length / 2 + 1).min(length - 1) {
                    far = true;
                }
            }
        }
        if !(valid && near && far) {
            continue;
        }
        if let Some(kind) = tree_type(&mut rng, temp as i32 + adjustment(y), hum, y, 2.) {
            let trunk =
                [9, 10, 11, 11, 255, 262][kind] | ((if direction.x != 0 { 2 } else { 1 }) << 14);
            let leaf = [
                12 | (24 << 14),
                13 | (24 << 14),
                14,
                225,
                256 | (24 << 14),
                263 | (24 << 14),
            ][kind];
            let side = if direction.x != 0 { IVec3::Z } else { IVec3::X };
            for step in 0..length {
                let px = x + direction.x * step;
                let pz = z + direction.z * step;
                c.set_value(px, y, pz, trunk);
                if step > length / 2 {
                    for (offset, chance, value) in [
                        (side, 0.5, leaf),
                        (side, 0.05, trunk),
                        (-side, 0.5, leaf),
                        (-side, 0.05, trunk),
                        (IVec3::Y, 0.5, leaf),
                    ] {
                        if rng.unit() < chance
                            && !collidable(c.id(px + offset.x, y + offset.y, pz + offset.z))
                        {
                            c.set_value(px + offset.x, y + offset.y, pz + offset.z, value);
                        }
                    }
                }
            }
        }
        placed += 1;
    }
}

fn trees(seed: u32, k: IVec2, c: &mut Chunk) {
    let Ok(table) = trees_table() else { return };
    let mut rng = random(seed, k, 3943);
    let (temp, hum) = c.climate[0];
    let bonus = if hash(k.x.wrapping_add(1000i32.wrapping_mul(k.y)) as u32) % 1000 < 300 {
        0.6
    } else {
        0.
    };
    let forest =
        ((oct(k.x as f32, k.y as f32, 0.1, 2, 2., 0.5) - 0.25) / 0.2 + bonus).clamp(0., 1.);
    let desired = (6. * forest) as i32;
    let mut placed = 0;
    for _ in 0..36 {
        if placed >= desired {
            break;
        }
        let x = rng.range(2, 13);
        let z = rng.range(2, 13);
        let mut y = top(c, x, z);
        if y < 66 || !matches!(c.id(x, y, z), 2 | 8) {
            continue;
        }
        y += 1;
        if [IVec3::X, IVec3::NEG_X, IVec3::Z, IVec3::NEG_Z]
            .into_iter()
            .any(|d| collidable(c.id(x + d.x, y, z + d.z)))
        {
            continue;
        }
        if let Some(kind) = tree_type(&mut rng, temp as i32 + adjustment(y), hum, y, 1.) {
            let group = &table[kind];
            let index = rng.range(0, group.len() as i32 - 1) as usize;
            paint(
                c,
                k,
                IVec3::new(k.x * 16 + x, y, k.y * 16 + z),
                &group[index],
                None,
            );
        }
        placed += 1;
    }
}

fn cacti(seed: u32, k: IVec2, c: &mut Chunk) {
    let mut rng = random(seed, k, 1991);
    if rng.unit() >= 0.5 {
        return;
    }
    for _ in 0..rng.range(0, 1) {
        let x = rng.range(3, 12);
        let z = rng.range(3, 12);
        let (temp, hum) = c.climate[(x + 16 * z) as usize];
        if hum >= 6 || temp <= 8 {
            continue;
        }
        for _ in 0..8 {
            let px = x + rng.range(-2, 2);
            let pz = z + rng.range(-2, 2);
            let y = (0..252).rev().find(|&y| c.id(px, y, pz) != 0).unwrap_or(0);
            if c.id(px, y, pz) == 7 {
                for py in y + 1..=y + 3 {
                    if [IVec3::X, IVec3::NEG_X, IVec3::Z, IVec3::NEG_Z]
                        .into_iter()
                        .any(|d| c.id(px + d.x, py, pz + d.z) != 0)
                    {
                        break;
                    }
                    c.set(px, py, pz, 127);
                }
            }
        }
    }
}

fn pumpkins(seed: u32, k: IVec2, c: &mut Chunk) {
    let mut rng = random(seed, k, 1495);
    if rng.unit() >= 0.2 {
        return;
    }
    for _ in 0..rng.range(0, 1) {
        let x = rng.range(1, 14);
        let z = rng.range(1, 14);
        let (temp, hum) = c.climate[(x + 16 * z) as usize];
        if hum < 10 || temp <= 6 {
            continue;
        }
        for _ in 0..5 {
            let px = x + rng.range(-1, 1);
            let pz = z + rng.range(-1, 1);
            let y = top(c, px, pz);
            if c.id(px, y, pz) == 8 {
                c.set(px, y + 1, pz, if rng.unit() < 0.25 { 244 } else { 131 });
            }
        }
    }
}

fn kelp(geo: &Geography, seed: u32, k: IVec2, c: &mut Chunk) {
    let mut chance = 0f32;
    for i in 0..9 {
        let nk = k + IVec2::new(i % 3 - 1, i / 3 - 1);
        let mut rng = random(seed, nk, 850);
        if rng.unit() < 0.2 {
            chance = chance.max(0.025);
            if i == 4 {
                chance = chance.max(0.1);
            }
        }
    }
    if chance == 0. {
        return;
    }
    let mut rng = random(seed, k, 850);
    for _ in 0..rng.range(0, (256. * chance) as i32) {
        let x = rng.range(2, 13);
        let z = rng.range(2, 13);
        let coastal = geo.shore((k.x * 16 + x) as f32, (k.y * 16 + z) as f32) <= 5.;
        let count = rng.range(10, 26);
        let limit = if coastal { 6 } else { 4 };
        for _ in 0..count {
            let px = x + rng.range(-2, 2);
            let pz = z + rng.range(-2, 2);
            let mut depth = 0;
            for y in (0..GENERATION_HEIGHT - 1).rev() {
                let id = c.id(px, y, pz);
                if id == 0 {
                    continue;
                }
                if water(id) {
                    depth += 1;
                    if depth > limit {
                        break;
                    }
                    continue;
                }
                if matches!(id, 2 | 7 | 72) && depth >= 2 {
                    let height = if coastal {
                        rng.range(depth - 2, depth - 1)
                    } else {
                        rng.range(depth - 1, depth)
                    };
                    for d in 0..height {
                        c.set(px, y + 1 + d, pz, 232);
                    }
                }
                break;
            }
        }
    }
}

fn seagrass(geo: &Geography, seed: u32, k: IVec2, c: &mut Chunk) {
    let mut rng = random(seed, k, 378);
    for _ in 0..6 {
        let x = rng.range(1, 14);
        let z = rng.range(1, 14);
        let coastal = geo.shore((k.x * 16 + x) as f32, (k.y * 16 + z) as f32) < 10.;
        for _ in 0..rng.range(1, 3) {
            let px = x + rng.range(-1, 1);
            let pz = z + rng.range(-1, 1);
            let mut depth = 0;
            for y in (0..GENERATION_HEIGHT - 1).rev() {
                let id = c.id(px, y, pz);
                if id == 0 {
                    continue;
                }
                if id == 18 {
                    depth += 1;
                    if depth <= 16 {
                        continue;
                    }
                    break;
                }
                if depth > 1 && matches!(id, 2 | 7 | 72 | 3) {
                    let height = (if rng.unit() < 0.1 { 2 } else { 1 }).min(if coastal {
                        depth - 1
                    } else {
                        depth
                    });
                    for d in 0..height {
                        c.set(px, y + 1 + d, pz, 233);
                    }
                }
                break;
            }
        }
    }
}

fn bottom_suckers(geo: &Geography, seed: u32, k: IVec2, c: &mut Chunk) {
    let mut rng = random(seed, k, 2210);
    for x in 0..16 {
        for z in 0..16 {
            if rng.unit() >= 0.2 {
                continue;
            }
            let temp = c.climate[(x + 16 * z) as usize].0;
            if geo.shore((k.x * 16 + x) as f32, (k.y * 16 + z) as f32) > 10. {
                continue;
            }
            let mut depth = 0;
            for y in (0..GENERATION_HEIGHT - 1).rev() {
                if c.id(x, y, z) != 18 {
                    depth = 0;
                    continue;
                }
                depth += 1;
                let face = rng.range(0, 5) as usize;
                let q = IVec3::new(x, y, z) + FACES[face];
                if !(0..16).contains(&q.x)
                    || !(0..GENERATION_HEIGHT - 2).contains(&q.y)
                    || !(0..16).contains(&q.z)
                {
                    continue;
                }
                let id = c.id(q.x, q.y, q.z);
                if !collidable(id) || transparent(id) {
                    continue;
                }
                let (mut starfish, mut urchin) = if temp < 8 { (0.9, 0.1) } else { (0.6, 0.4) };
                if depth > 6 {
                    starfish *= 0.25;
                }
                if depth > 12 {
                    urchin *= 0.5;
                }
                if depth < 4 {
                    urchin *= 0.5;
                }
                if y < 45 {
                    starfish *= 0.1;
                    urchin *= 0.1;
                }
                let value = rng.unit() - starfish;
                let id = if value < 0. {
                    226
                } else if value - urchin < 0. {
                    229
                } else {
                    continue;
                };
                let variant = rng.range(0, 3) as u32;
                let data = (variant << 11) | ((OPPOSITE[face] as u32) << 8);
                c.set_value(x, y, z, id | (data << 14));
            }
        }
    }
}

fn traps(geo: &Geography, seed: u32, k: IVec2, c: &mut Chunk) {
    let mut rng = random(seed, k, 2113);
    if rng.unit() >= 0.15 || geo.shore((k.x * 16) as f32, (k.y * 16) as f32) <= 50. {
        return;
    }
    for _ in 0..rng.range(0, 2) {
        let width = rng.range(2, 5);
        let depth = rng.range(2, 5);
        let x = rng.range(1, 16 - width - 2);
        let z = rng.range(1, 16 - depth - 2);
        let spikes = rng.unit() < 0.5;
        let height = rng.range(3, 5);
        let mut floor = None;
        let mut valid = true;
        'area: for px in x - 1..x + width + 1 {
            for pz in z - 1..z + depth + 1 {
                let mut y = top(c, px, pz);
                let low = (y - 20).max(5);
                while y >= low && c.id(px, y, pz) != 8 {
                    y -= 1;
                }
                if floor.is_some_and(|f| f != y) || c.id(px, y, pz) != 8 {
                    valid = false;
                    break 'area;
                }
                floor = Some(y);
            }
        }
        let Some(y) = floor.filter(|&y| valid && y - height >= 5) else {
            continue;
        };
        for px in x..x + width {
            for pz in z..z + depth {
                for py in (y - height + 1..=y - 1).rev() {
                    c.set(px, py, pz, 0);
                }
                c.set(px, y, pz, 87);
                if spikes {
                    let data = u32::from(rng.unit() >= 0.33);
                    c.set_value(px, y - height + 1, pz, 86 | (data << 14));
                }
            }
        }
    }
}

fn ivy(seed: u32, k: IVec2, c: &mut Chunk) {
    let mut rng = random(seed, k, 2191);
    for _ in 0..rng.range(0, 12) {
        let x = rng.range(4, 11);
        let z = rng.range(4, 11);
        let (temp, hum) = c.climate[(x + 16 * z) as usize];
        if hum < 10 || temp < 10 {
            continue;
        }
        let height = top(c, x, z);
        for _ in 0..100 {
            let px = x + rng.range(-3, 3);
            let y = (height + rng.range(-12, 1)).clamp(1, GENERATION_HEIGHT - 1);
            let pz = z + rng.range(-3, 3);
            if !matches!(c.id(px, y, pz), 2 | 3 | 8 | 9 | 12 | 66 | 67) {
                continue;
            }
            let start = rng.range(0, 3) as usize;
            for i in 0..4 {
                let face = (start + i) % 4;
                let d = FACES[face];
                let qx = px + d.x;
                let qz = pz + d.z;
                if c.id(qx, y, qz) != 0 {
                    continue;
                }
                let mut py = y - 1;
                while py >= 1 && c.id(qx, py, qz) == 0 && c.id(px, py, pz) != 0 {
                    py -= 1;
                }
                if c.id(qx, py, qz) != 0 {
                    break;
                }
                py += 1;
                while py >= 1 && c.id(qx, py, qz) == 0 {
                    c.set_value(qx, py, qz, 197 | ((OPPOSITE[face] as u32) << 14));
                    // This helper receives chunk-local X/Z coordinates, not world X/Z.
                    if hash(
                        qx.wrapping_add(py.wrapping_mul(451))
                            .wrapping_add(qz.wrapping_mul(77437)) as u32,
                    )
                    .is_multiple_of(5)
                    {
                        break;
                    }
                    py -= 1;
                }
                break;
            }
        }
    }
}

fn graves(geo: &Geography, seed: u32, k: IVec2, c: &mut Chunk) {
    let state = seed.wrapping_add(k.x.wrapping_add(10323i32.wrapping_mul(k.y)) as u32);
    let mut rng = Random::new(hash(state));
    if rng.unit() >= 0.033 || geo.shore((k.x * 16) as f32, (k.y * 16) as f32) <= 10. {
        return;
    }
    for _ in 0..rng.range(0, 1) {
        let x = rng.range(6, 9);
        let z = rng.range(6, 9);
        let count = if rng.unit() < 0.2 {
            rng.range(6, 20)
        } else {
            rng.range(1, 5)
        };
        let plain = rng.unit() < 0.5;
        for _ in 0..count {
            let px = x + rng.range(-4, 4);
            let pz = z + rng.range(-4, 4);
            let y = top(c, px, pz);
            if !(10..=246).contains(&y) {
                continue;
            }
            let start = rng.range(0, 3) as usize;
            for i in 0..4 {
                let face = (start + i) % 4;
                let p = FACES[face];
                let side_face = (face + 3) % 4;
                let side = FACES[side_face];
                let x1 = if p.x < 0 { px - 2 } else { px - 1 };
                let x2 = if p.x > 0 { px + 2 } else { px + 1 };
                let z1 = if p.z < 0 { pz - 2 } else { pz - 1 };
                let z2 = if p.z > 0 { pz + 2 } else { pz + 1 };
                let mut valid = true;
                'area: for bx in x1..=x2 {
                    for by in y - 2..=y + 2 {
                        for bz in z1..=z2 {
                            let id = c.id(bx, by, bz);
                            if if by > y {
                                collidable(id)
                            } else {
                                !matches!(id, 8 | 2 | 7 | 3 | 4)
                            } {
                                valid = false;
                                break 'area;
                            }
                        }
                    }
                }
                if !valid {
                    continue;
                }
                let variant = rng.range(0, 7) as u32;
                let data = (((face % 2) as u32) << 3) | variant;
                let mut floor = None;
                let (mut stair, mut slab) = (217u32, 136u32);
                if variant >= 4 && !plain {
                    if matches!(c.id(px, y, pz), 7 | 4) {
                        floor = Some(4);
                        stair = 51;
                        slab = 52;
                    } else if rng.unit() < 0.5 {
                        floor = Some(3);
                    } else {
                        floor = Some(67);
                        stair = 96;
                        slab = 95;
                    }
                }
                let raised = floor.is_some() && rng.unit() < 0.33;
                let border = rng.unit();
                let offer = rng.unit();
                let first = rng.range(-1, 0);
                let last = rng.range(1, 2);
                let height = if raised { y + 2 } else { y + 1 };
                c.set_value(px, height, pz, 189 | (data << 14));
                for step in first..=last {
                    let bx = px + p.x * step;
                    let bz = pz + p.z * step;
                    if step == 0 || step == 1 {
                        c.set(bx, height - 2, bz, crate::treasure::GENERATOR);
                        if let Some(id) = floor {
                            c.set(bx, height - 1, bz, id);
                            if step == 1 {
                                let value = if offer < 0.2 {
                                    20
                                } else if offer < 0.3 {
                                    24
                                } else if offer < 0.4 {
                                    25
                                } else if offer < 0.5 {
                                    31 | (4 << 14)
                                } else if offer < 0.6 {
                                    132 | ((OPPOSITE[face] as u32) << 14)
                                } else {
                                    0
                                };
                                if value != 0 {
                                    c.set_value(bx, height, bz, value);
                                }
                            }
                        }
                    }
                    if !raised {
                        continue;
                    }
                    if border < 0.3 {
                        c.set_value(
                            bx + side.x,
                            height - 1,
                            bz + side.z,
                            stair | ((side_face as u32) << 14),
                        );
                        c.set_value(
                            bx - side.x,
                            height - 1,
                            bz - side.z,
                            stair | ((OPPOSITE[side_face] as u32) << 14),
                        );
                        if step == -1 {
                            c.set_value(
                                bx,
                                height - 1,
                                bz,
                                stair | ((OPPOSITE[face] as u32) << 14),
                            );
                        }
                        if step == 2 {
                            c.set_value(bx, height - 1, bz, stair | ((face as u32) << 14));
                        }
                    } else if border < 0.4 {
                        c.set_value(bx + side.x, height - 1, bz + side.z, slab);
                        c.set_value(bx - side.x, height - 1, bz - side.z, slab);
                        if step == -1 || step == 2 {
                            c.set_value(bx, height - 1, bz, slab);
                        }
                    } else if border < 0.6 {
                        if step == 0 || step == 1 {
                            c.set_value(
                                bx + side.x,
                                height - 1,
                                bz + side.z,
                                31 | ((side_face as u32) << 14),
                            );
                            c.set_value(
                                bx - side.x,
                                height - 1,
                                bz - side.z,
                                31 | ((OPPOSITE[side_face] as u32) << 14),
                            );
                        }
                        if step == -1 {
                            c.set_value(bx, height - 1, bz, 31 | ((OPPOSITE[face] as u32) << 14));
                        }
                        if step == 2 {
                            c.set_value(bx, height - 1, bz, 31 | ((face as u32) << 14));
                        }
                    }
                }
                break;
            }
        }
    }
}

#[test]
fn natural_grave_has_two_buried_generators() {
    let mut chunk = Chunk::empty();
    for x in 0..16 {
        for z in 0..16 {
            for y in 62..=64 {
                chunk.set(x, y, z, 2);
            }
        }
    }
    let geo = Geography::new(29, Default::default());
    graves(&geo, 29, IVec2::splat(64), &mut chunk);
    let stones = chunk.positions_of(189);
    let markers = chunk.positions_of(190);
    assert!(!stones.is_empty());
    assert_eq!(markers.len(), 2 * stones.len());
    for stone in stones {
        let base = stone - 2 * IVec3::Y;
        assert!(markers.contains(&base));
        assert!(FACES[..4].iter().any(|d| markers.contains(&(base + *d))));
    }
}

fn cairns(c: &mut Chunk) {
    let mut height = 190;
    let (mut px, mut pz) = (0, 0);
    for x in 0..16 {
        for z in 0..16 {
            if c.id(x, height, z) == 0 {
                continue;
            }
            if let Some(y) = (height + 1..GENERATION_HEIGHT).find(|&y| c.id(x, y, z) == 0) {
                height = y;
                px = x;
                pz = z;
            }
        }
    }
    if (190..GENERATION_HEIGHT).contains(&height) && (1..15).contains(&px) && (1..15).contains(&pz)
    {
        let data = (4. * ((height - 190) as f32 / 66.).clamp(0., 1.)) as u32;
        c.set_value(px, height, pz, 258 | (data.min(3) << 14));
    }
}

fn snow(geo: &Geography, k: IVec2, c: &mut Chunk) {
    for x in 0..16 {
        for z in 0..16 {
            let Some(y) = (0..GENERATION_HEIGHT - 1)
                .rev()
                .find(|&y| c.id(x, y, z) != 0)
            else {
                continue;
            };
            let id = c.id(x, y, z);
            if !frozen(c.climate[(x + 16 * z) as usize].0, y) {
                continue;
            }
            if water(id) {
                let wx = (k.x * 16 + x) as f32;
                let wz = (k.y * 16 + z) as f32;
                if geo.shore(wx, wz) > -20. {
                    let noise = oct(wx, wz, 0.2, 1, 2., 1.);
                    let thickness = 1 + (2. * (noise * noise)) as i32;
                    for d in 0..thickness {
                        if y - d > 0 {
                            if !water(c.id(x, y - d, z)) {
                                break;
                            }
                            c.set(x, y - d, z, 62);
                        }
                    }
                    if hash(((k.x * 16 + x) as u32 & 0xffff) | (((k.y * 16 + z) as u32) << 16))
                        > 429496729
                    {
                        c.set(x, y + 1, z, 61);
                    }
                }
            } else if supports_snow(id) {
                c.set(x, y + 1, z, 61);
            }
            if id == 8 {
                c.set_value(x, y, z, 8 | (1 << 14));
            }
        }
    }
}

fn grass(seed: u32, k: IVec2, c: &mut Chunk) {
    let mut rng = random(seed, k, 3943);
    for x in 0..16 {
        for z in 0..16 {
            let Some(y) = (0..GENERATION_HEIGHT - 1)
                .rev()
                .find(|&y| c.id(x, y, z) != 0)
            else {
                continue;
            };
            let ground = c.id(x, y, z);
            if fluid(ground) {
                continue;
            }
            let (temp, hum) = c.climate[(x + 16 * z) as usize];
            let plant = match ground {
                2 | 8 => {
                    if hum < 6 {
                        if rng.unit() < 0.025 {
                            if rng.unit() < 0.2 { 99 } else { 28 }
                        } else {
                            0
                        }
                    } else if rng.unit() >= hum as f32 / 60. {
                        0
                    } else {
                        let choice = if frozen(temp, y + 1) { 1. } else { rng.unit() };
                        if choice < 0.04 {
                            20
                        } else if choice < 0.07 {
                            24
                        } else if choice < 0.09 {
                            25
                        } else if choice < 0.17 {
                            174 | (15 << 14)
                        } else if choice < 0.19 {
                            204 | (10 << 14)
                        } else {
                            19
                        }
                    }
                }
                7 if hum < 8 && rng.unit() < 0.01 => {
                    if rng.unit() < 0.05 {
                        99
                    } else {
                        28
                    }
                }
                _ => 0,
            };
            if plant != 0 {
                c.set_value(x, y + 1, z, plant);
            }
            if ground == 2 {
                c.set(x, y, z, 8);
            }
        }
    }
}

fn finish(k: IVec2, c: &mut Chunk) {
    let origin = k * 16;
    for x in 0..16 {
        for z in 0..16 {
            let wx = (origin.x + x) as f32;
            let wz = (origin.y + z) as f32;
            let depth = 2 + (4. * oct(wx, wz, 0.1, 1, 1., 1.)) as i32;
            for y in 0..depth {
                c.set(x, y, z, 1);
            }
            c.set(x, GENERATION_HEIGHT - 1, z, 0);
            let mut above = 0;
            for y in (0..=top(c, x, z)).rev() {
                let id = c.id(x, y, z);
                if id != above && fluid(id) && !fluid(above) {
                    c.set_value(x, y, z, u32::from(id) | ((c.data(x, y, z) | 16) << 14));
                }
                above = id;
            }
        }
    }
}
