//! Bake only the surface and exposed village geometry for the offline viewer.
use super::{Chunk, Geography, HEIGHT, IVec2, MID, Piece, WIDTH, height, index};
use bevy::math::{IVec3, Vec3, ivec2, ivec3, vec3};
use sc_world::{block_properties, chest, generation, shapes};

const FACES: [IVec3; 6] = [
    IVec3::Z,
    IVec3::X,
    IVec3::NEG_Z,
    IVec3::NEG_X,
    IVec3::Y,
    IVec3::NEG_Y,
];

struct Scene {
    chunks: Vec<Chunk>,
    lamps: Vec<IVec3>,
}

fn chunk(p: IVec2) -> usize {
    ((p.x >> 4) + (p.y >> 4) * (WIDTH / 16)) as usize
}

impl Scene {
    // Keep a few compact trees in the gaps between cleared lots.
    fn garden_tree(&mut self, center: IVec2, y: i32) {
        let mut put = |p: IVec2, dy, id| self.chunks[chunk(p)].set(p.x & 15, y + dy, p.y & 15, id);
        for z in -2i32..=2 {
            for x in -2i32..=2 {
                for dy in 3..=6 {
                    let radius = if dy >= 5 { 1 } else { 2 };
                    if x.abs().max(z.abs()) <= radius && x.abs() + z.abs() <= 7 - dy {
                        put(center + ivec2(x, z), dy, 12);
                    }
                }
            }
        }
        for dy in 1..=4 {
            put(center, dy, 9);
        }
    }

    fn set_plot(&mut self, p: Piece, tiles: &[u32]) {
        p.build(tiles, |pos, y, cells| {
            let c = &mut self.chunks[chunk(pos)];
            let (x, z) = (pos.x & 15, pos.y & 15);
            let ground = height(tiles[index(pos)]);
            for i in ground..y {
                c.set(x, i, z, 5);
            }
            let old_top = c.top_y(x, z).unwrap_or(ground);
            for i in y..=old_top {
                c.set(x, i, z, 0);
            }
            for (offset, &value) in cells.iter().enumerate() {
                if value != 0 {
                    let at = y + offset as i32;
                    c.set_value(x, at, z, value);
                    if value == 17 {
                        self.lamps.push(ivec3(pos.x, at, pos.y));
                    }
                }
            }
        });
    }

    fn at(&self, p: IVec3) -> u32 {
        if p.x < 0 || p.x >= WIDTH || p.z < 0 || p.z >= HEIGHT {
            return 0;
        }
        self.chunks[chunk(ivec2(p.x, p.z))].value(p.x & 15, p.y, p.z & 15)
    }

    fn occludes(&self, p: IVec3) -> bool {
        !transparent(self.at(p) & 1023)
    }

    fn ao(&self, p: IVec3, u: IVec3, v: IVec3) -> f32 {
        let a = self.occludes(p + u);
        let b = self.occludes(p + v);
        let count = if a && b {
            3
        } else {
            u8::from(a) + u8::from(b) + u8::from(self.occludes(p + u + v))
        };
        1. - 0.117 * f32::from(count)
    }

    fn emit(&self, out: &mut Vec<f32>, p: IVec3, value: u32, tile: u32) {
        let id = value & 1023;
        let origin = p.as_vec3();
        let humidity = ((tile >> 16) & 15) as f32 / 15.;
        let grass = vec3(1.11 - 0.46 * humidity, 1.05, 0.51);
        let light = if id == 17 {
            1.
        } else if p.y >= height(tile) {
            self.lamps
                .iter()
                .map(|lamp| lamp.distance_squared(p))
                .min()
                .map_or(0., |d| (1. - d as f32 / 28.).max(0.) * 0.42)
        } else {
            0.
        };
        if matches!(id, 19 | 20 | 24 | 25 | 28 | 174 | 204) {
            let (slot, tint) = match id {
                19 => (85, grass),
                20 => (12, Vec3::ONE),
                24 => (13, Vec3::ONE),
                25 => (14, Vec3::ONE),
                204 => (30, grass),
                174 if value >> 14 & 8 != 0 => (87, grass),
                174 => (88 + ((value >> 14) & 7), vec3(1.3, 1.1, 0.74)),
                _ => (55, Vec3::ONE),
            };
            for dx in [-1., 1.] {
                let right = vec3(dx, 0., 1.);
                let base = origin + vec3(0.5, 0., 0.5) - 0.5 * right;
                for (a, b) in QUAD {
                    vertex(
                        out,
                        base + right * a + Vec3::Y * b,
                        uv(slot, a, b),
                        tint * (0.76 + 0.24 * b),
                        0.8,
                    );
                }
            }
            return;
        }
        if matches!(id, 27 | 49 | 54 | 55 | 64 | 76 | 94 | 96)
            && let Some(model) = shapes::variant(value)
        {
            for &i in &model.indices {
                let [x, y, z, u, v, face] = model.vertices[i as usize];
                let n = FACES[(face as usize).min(5)];
                vertex(
                    out,
                    origin + vec3(x, y, z),
                    [u, v],
                    lit(Vec3::ONE, n, light),
                    sun(n),
                );
            }
            return;
        }
        let default = block_properties::profile(id).map_or(1, |b| b.default_slot as u32);
        for (face, n) in FACES.into_iter().enumerate() {
            let next = self.at(p + n) & 1023;
            if !transparent(next)
                || next == id && matches!(id, 15 | 18 | 44 | 12..=14 | 225 | 256 | 263)
            {
                continue;
            }
            let mut tint = Vec3::ONE;
            let slot = match id {
                8 if face == 4 => {
                    tint = grass;
                    0
                }
                8 if face == 5 => 2,
                8 => 3,
                _ if let Some(bark) = block_properties::wood_bark_tile(id as u16) => {
                    let axis = match value >> 14 & 3 {
                        0 => IVec3::Y,
                        1 => IVec3::Z,
                        _ => IVec3::X,
                    };
                    if n.abs() == axis { 21 } else { bark }
                }
                12..=14 | 225 | 256 | 263 => {
                    tint = vec3(0.65, 1.09, 0.41);
                    default
                }
                17 if face == 5 => 4,
                18 => {
                    tint = vec3(0.30, 0.86, 1.07);
                    189
                }
                45 => chest::face_texture(value, face),
                168 if face == 4 => 53,
                208 => {
                    tint = if value >> 14 == 14 {
                        vec3(0.92, 0.25, 0.18)
                    } else {
                        vec3(0.17, 0.64, 0.68)
                    };
                    38
                }
                _ => default,
            };
            let v = if n.y == 0 { IVec3::Y } else { -n.y * IVec3::Z };
            let u = v.cross(n);
            let color = lit(tint, n, light);
            for (a, b) in QUAD {
                let du = u * (2 * a as i32 - 1);
                let dv = v * (2 * b as i32 - 1);
                let mut q = (IVec3::ONE + n + du + dv).as_vec3() * 0.5;
                if id == 208 {
                    q.y *= 0.06;
                }
                if id == 18 {
                    q.y *= 0.9;
                }
                let ao = self.ao(p + n, du, dv);
                vertex(
                    out,
                    origin + q,
                    uv(slot, a, b),
                    color * ao,
                    if id == 17 { -1. } else { sun(n) },
                );
            }
        }
    }
}

fn transparent(id: u32) -> bool {
    matches!(id, 0 | 12..=15 | 18..=20 | 24 | 25 | 27 | 28 | 44 | 49 | 54 | 55 | 64 | 76 | 94 | 96 | 174 | 204 | 208 | 225 | 256 | 263)
}
const QUAD: [(f32, f32); 6] = [(0., 0.), (1., 0.), (1., 1.), (0., 0.), (1., 1.), (0., 1.)];
fn uv(slot: u32, a: f32, b: f32) -> [f32; 2] {
    [
        ((slot % 16) as f32 + 0.015 + a * 0.97) / 16.,
        ((slot / 16) as f32 + 0.985 - b * 0.97) / 16.,
    ]
}
fn sun(n: IVec3) -> f32 {
    n.as_vec3().dot(vec3(-0.56, 0.78, 0.39)).max(0.)
}
fn lit(tint: Vec3, n: IVec3, lamp: f32) -> Vec3 {
    tint * (0.94 + 0.11 * n.y as f32 - 0.065 * n.x.abs() as f32) + lamp * vec3(1., 0.59, 0.20)
}
fn vertex(out: &mut Vec<f32>, p: Vec3, uv: [f32; 2], rgb: Vec3, sun: f32) {
    out.extend_from_slice(&[p.x, p.y, p.z, uv[0], uv[1], rgb.x, rgb.y, rgb.z, sun]);
}

pub(super) fn mesh(seed: u32, center: IVec2, tiles: &[u32], pieces: &[Piece]) -> Vec<f32> {
    let geo = Geography::new(seed, Default::default());
    let mut world = Scene {
        chunks: Vec::new(),
        lamps: Vec::new(),
    };
    for z in 0..HEIGHT / 16 {
        for x in 0..WIDTH / 16 {
            let k = (center - MID) / 16 + ivec2(x, z);
            let mut c = generation::continent(&geo, seed, k);
            // Trees are painted per chunk. Clear entire crowns in the village
            // rather than slicing them vertically along individual lot edges.
            let origin = ivec2(x, z) * 16;
            if pieces.iter().any(|p| {
                let (a, b) = p.bounds();
                a.cmple(origin + IVec2::splat(19)).all() && b.cmpge(origin - IVec2::splat(4)).all()
            }) {
                for j in 0..16 {
                    for i in 0..16 {
                        let ground = height(tiles[index(origin + ivec2(i, j))]);
                        let top = c.top_y(i, j).unwrap_or(ground);
                        if top > ground + 2
                            || block_properties::wood_bark_tile(c.id(i, top, j)).is_some()
                        {
                            for y in ground + 1..=top {
                                c.set(i, y, j, 0);
                            }
                        }
                    }
                }
            }
            world.chunks.push(c);
        }
    }
    if !pieces.is_empty() {
        let mut rng = super::random(seed, center);
        for z in (4..HEIGHT - 11).step_by(9) {
            for x in (4..WIDTH - 11).step_by(9) {
                let p = ivec2(x + rng.range(0, 5), z + rng.range(0, 5));
                let y = height(tiles[index(p)]);
                if world.at(ivec3(p.x, y, p.y)) & 1023 != 8
                    || world.chunks[chunk(p)]
                        .top_y(p.x & 15, p.y & 15)
                        .is_some_and(|top| top > y + 1)
                {
                    continue;
                }
                let distance = pieces
                    .iter()
                    .map(|piece| {
                        let (lo, hi) = piece.bounds();
                        (p - p.clamp(lo, hi)).abs().max_element()
                    })
                    .min();
                if matches!(distance, Some(3..=9)) {
                    world.garden_tree(p, y);
                }
            }
        }
    }
    for p in pieces {
        world.set_plot(*p, tiles);
    }
    let mut vertices = Vec::new();
    for z in 0..HEIGHT {
        for x in 0..WIDTH {
            let pos = ivec2(x, z);
            let tile = tiles[index(pos)];
            let floor = super::AXES
                .iter()
                .map(|&d| pos + d)
                .filter(|q| q.x >= 0 && q.x < WIDTH && q.y >= 0 && q.y < HEIGHT)
                .map(|q| height(tiles[index(q)]))
                .fold(height(tile), i32::min);
            let c = &world.chunks[chunk(pos)];
            let top = c.top_y(x & 15, z & 15).unwrap_or(floor);
            for y in (floor - 3).max(0)..=top {
                let v = c.value(x & 15, y, z & 15);
                if v != 0 {
                    world.emit(&mut vertices, ivec3(x, y, z), v, tile);
                }
            }
        }
    }
    vertices
}
