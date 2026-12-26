#[path = "landform.rs"]
mod landform;
use landform::CompiledLandform;
pub use landform::{
    FieldInput, FieldOp, HeightProgram, LANDFORM_SEMANTICS_VERSION, MAX_LANDFORM_NODES,
};
use std::sync::Arc;

const PERM: [u8; 256] = [
    151, 160, 137, 91, 90, 15, 131, 13, 201, 95, 96, 53, 194, 233, 7, 225, 140, 36, 103, 30, 69,
    142, 8, 99, 37, 240, 21, 10, 23, 190, 6, 148, 247, 120, 234, 75, 0, 26, 197, 62, 94, 252, 219,
    203, 117, 35, 11, 32, 57, 177, 33, 88, 237, 149, 56, 87, 174, 20, 125, 136, 171, 168, 68, 175,
    74, 165, 71, 134, 139, 48, 27, 166, 77, 146, 158, 231, 83, 111, 229, 122, 60, 211, 133, 230,
    220, 105, 92, 41, 55, 46, 245, 40, 244, 102, 143, 54, 65, 25, 63, 161, 1, 216, 80, 73, 209, 76,
    132, 187, 208, 89, 18, 169, 200, 196, 135, 130, 116, 188, 159, 86, 164, 100, 109, 198, 173,
    186, 3, 64, 52, 217, 226, 250, 124, 123, 5, 202, 38, 147, 118, 126, 255, 82, 85, 212, 207, 206,
    59, 227, 47, 16, 58, 17, 182, 189, 28, 42, 223, 183, 170, 213, 119, 248, 152, 2, 44, 154, 163,
    70, 221, 153, 101, 155, 167, 43, 172, 9, 129, 22, 39, 253, 19, 98, 108, 110, 79, 113, 224, 232,
    178, 185, 112, 104, 218, 246, 97, 228, 251, 34, 242, 193, 238, 210, 144, 12, 191, 179, 162,
    241, 81, 51, 145, 235, 249, 14, 239, 107, 49, 192, 214, 31, 181, 199, 106, 157, 184, 84, 204,
    176, 115, 121, 50, 45, 127, 4, 150, 254, 138, 236, 205, 93, 222, 114, 67, 29, 24, 72, 243, 141,
    128, 195, 78, 66, 215, 61, 156, 180,
];
const GRAD: [[f32; 2]; 12] = [
    [1., 1.],
    [-1., 1.],
    [1., -1.],
    [-1., -1.],
    [1., 0.],
    [-1., 0.],
    [1., 0.],
    [-1., 0.],
    [0., 1.],
    [0., -1.],
    [0., 1.],
    [0., -1.],
];

fn corner(i: i32, j: i32, x: f32, y: f32) -> f32 {
    let index = (i + PERM[(j & 255) as usize] as i32) & 255;
    let grad = GRAD[(PERM[index as usize] % 12) as usize];
    let t = (0.5 - x * x - y * y).max(0.);
    let t2 = t * t;
    t2 * t2 * (grad[0] * x + grad[1] * y)
}

fn noise(x: f32, y: f32) -> f32 {
    let skew = (x + y) * 0.36602542;
    let i = (x + skew).floor() as i32;
    let j = (y + skew).floor() as i32;
    let unskew = (i + j) as f32 * 0.21132487;
    let dx = x - (i as f32 - unskew);
    let dy = y - (j as f32 - unskew);
    let (di, dj) = if dx > dy { (1, 0) } else { (0, 1) };
    0.5 + 35.
        * (corner(i, j, dx, dy)
            + corner(
                i + di,
                j + dj,
                dx - di as f32 + 0.21132487,
                dy - dj as f32 + 0.21132487,
            )
            + corner(i + 1, j + 1, dx - 1. + 0.42264974, dy - 1. + 0.42264974))
}

pub fn oct(x: f32, z: f32, freq: f32, n: u8, step: f32, persist: f32) -> f32 {
    octaves(freq, n, step, persist, |f| noise(x * f, z * f))
}

fn octaves(mut freq: f32, n: u8, step: f32, persist: f32, sample: impl Fn(f32) -> f32) -> f32 {
    let (mut value, mut total, mut amp) = (0., 0., 1.);
    for _ in 0..n {
        value += amp * sample(freq);
        total += amp;
        freq *= step;
        amp *= persist;
    }
    value / total
}

pub fn noise1(x: f32) -> f32 {
    let hash = |mut n: i32| {
        n = n.wrapping_shl(13) ^ n;
        (n.wrapping_mul(n.wrapping_mul(n).wrapping_mul(15731).wrapping_add(789221))
            .wrapping_add(1376312589)
            & 0x7fffffff) as f32
            / 2.1474836e9
    };
    let low = x.floor();
    let t = x - low;
    let a = hash(low as i32);
    a + t * t * (3. - 2. * t) * (hash(x.ceil() as i32) - a)
}

pub fn hash(mut x: u32) -> u32 {
    x = (x ^ (x >> 16)).wrapping_mul(2146121005);
    x = (x ^ (x >> 15)).wrapping_mul(2221713035);
    x ^ (x >> 16)
}

pub const BIOME_SIZES: [f32; 9] = [0.25, 0.33, 0.5, 0.75, 1., 1.5, 2., 3., 4.];
pub const ISLAND_SIZES: [f32; 20] = [
    30., 40., 50., 60., 80., 100., 120., 150., 200., 250., 300., 400., 500., 600., 800., 1000.,
    1200., 1500., 2000., 2500.,
];
pub const SURFACE_BLOCKS: [i32; 19] = [
    8, 2, 7, 3, 67, 66, 4, 5, 26, 73, 21, 46, 47, 15, 62, 68, 126, 71, 1,
];
pub const SEA: i32 = 64;

pub fn is_flat_terrain(terrain: u8) -> bool {
    terrain >= 2
}

pub fn is_island_terrain(terrain: u8) -> bool {
    matches!(terrain, 1 | 3)
}

#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Continent {
    pub terrain: u8,
    pub island: [f32; 2],
    pub terrain_level: i32,
    pub shore: f32,
    pub terrain_block: i32,
    pub ocean_block: i32,
    pub temperature: f32,
    pub humidity: f32,
    pub biome: f32,
    pub sea_level: i32,
}

impl Default for Continent {
    fn default() -> Self {
        Self {
            terrain: 0,
            island: [400.; 2],
            terrain_level: SEA,
            shore: 0.5,
            terrain_block: 8,
            ocean_block: 18,
            temperature: 0.,
            humidity: 0.,
            biome: 1.,
            sea_level: 0,
        }
    }
}

impl Continent {
    pub fn flat(&self) -> bool {
        is_flat_terrain(self.terrain)
    }

    pub fn is_island(&self) -> bool {
        is_island_terrain(self.terrain)
    }

    pub fn valid(&self) -> bool {
        (-16.0..=16.0).contains(&self.temperature)
            && (-16.0..=16.0).contains(&self.humidity)
            && BIOME_SIZES.contains(&self.biome)
            && (0..=16).contains(&self.sea_level)
            && self.terrain <= 3
            && self.island.iter().all(|size| ISLAND_SIZES.contains(size))
            && (2..=252).contains(&self.terrain_level)
            && (0.0..=1.0).contains(&self.shore)
            && SURFACE_BLOCKS.contains(&self.terrain_block)
            && matches!(self.ocean_block, 18 | 92)
    }

    pub fn ocean_level(&self) -> i32 {
        let base = if self.flat() { self.terrain_level } else { SEA };
        base + self.sea_level
    }
}

#[derive(Clone)]
pub struct Geography {
    landform: Option<Arc<CompiledLandform>>,
    continent: Continent,
    scale: f32,
    offsets: [[f32; 2]; 4],
}
impl Geography {
    pub fn new(seed: u32, continent: Continent) -> Self {
        Self::with_landform(seed, continent, None)
    }

    pub fn landform(&self) -> Option<&Arc<HeightProgram>> {
        self.landform.as_ref().map(|p| &p.program)
    }

    pub fn with_landform(
        seed: u32,
        continent: Continent,
        landform: Option<Arc<HeightProgram>>,
    ) -> Self {
        let mut random = Random::new(seed);
        let span = if continent.flat() { 2000. } else { 3000. };
        let offsets =
            std::array::from_fn(|_| std::array::from_fn(|_| -span + 2. * span * random.unit()));
        Self {
            landform: landform.map(|p| Arc::new(CompiledLandform::new(seed, p))),
            offsets,
            continent,
            scale: if continent.is_island() { 1. } else { 1.75 } * continent.biome,
        }
    }
    pub fn continent(&self) -> &Continent {
        &self.continent
    }

    fn coast(&self, x: f32, z: f32) -> f32 {
        let [width, depth] = self.continent.island;
        let size = if self.continent.is_island() {
            width.min(depth)
        } else {
            400.
        };
        let amplitude = (2. * size).min(150.);
        let frequency = 0.005 / (0.04 * size).clamp(0.5, 3.);
        -200. + amplitude * oct(x, z, frequency, 4, 1.95, 1.)
    }

    pub fn shore(&self, x: f32, z: f32) -> f32 {
        let distance = (x - self.coast(z, 0.)).min(z - self.coast(0., x));
        if !self.continent.is_island() {
            return distance;
        }
        let [width, depth] = self.continent.island;
        distance
            .min(self.coast(z + 1000., 0.) + width - x)
            .min(self.coast(0., x + 1000.) + depth - z)
    }

    pub fn flat_shore(&self, x: f32, z: f32) -> f32 {
        let settings = &self.continent;
        let axis = |i: usize, pos: f32, along: f32| {
            let size = settings.island[i];
            let roughness = settings.shore;
            let span = if settings.is_island() {
                (4. * size).min(400.)
            } else {
                400.
            };
            let amplitude = roughness * roughness * span;
            let edge = |side: usize| {
                if amplitude == 0. || !settings.flat() {
                    return 0.;
                }
                let freq = (0.5 + 0.5 * roughness) / amplitude;
                let count = ((1. / freq).log2() - 1.).clamp(1., 7.) as u8;
                let t = along + self.offsets[i][side];
                amplitude * octaves(freq, count, 2., 0.6, |f| noise1(t * f))
            };
            let near = pos - (-199. + edge(0));
            if settings.is_island() {
                near.min(-199. + size + edge(1) - pos)
            } else {
                near
            }
        };
        axis(0, x, z).min(axis(1, z, x))
    }

    pub fn flat_spawn(&self) -> (i32, i32) {
        for x in (-599..=201).step_by(10) {
            for z in (-599..=201).step_by(10) {
                if (1.0..=20.0).contains(&self.flat_shore(x as f32, z as f32)) {
                    return (x, z);
                }
            }
        }
        (-199, -199)
    }

    pub fn climate(&self, x: f32, z: f32) -> (u8, u8) {
        let climate = |index: usize, freq: f32, bias: f32, offset: f32| {
            let [ox, oz] = self.offsets[index];
            let noise = oct(x + ox, z + oz, freq / self.scale, 5, 2., 0.6);
            ((3. * noise - bias + offset / 16.) * 16.).clamp(0., 15.) as u8
        };
        (
            climate(0, 0.0015, 1.1, self.continent.temperature),
            climate(1, 0.0012, 0.9, self.continent.humidity),
        )
    }
    pub fn height(&self, x: f32, z: f32, shore: f32) -> f32 {
        self.height_and_ridge(x, z, shore).0
    }
    pub fn height_and_ridge(&self, x: f32, z: f32, shore: f32) -> (f32, f32) {
        if let Some(field) = &self.landform {
            return field.sample(self, x, z, || shore, true);
        }
        let sat = |x: f32| x.clamp(0., 1.);
        let [mx, mz] = self.offsets[2];
        let [rx, rz] = self.offsets[3];
        let slope_noise = 2. * oct(x + mx, z + mz, 0.01, 1, 2., 0.5) - 1.;
        let slope = 0.006 + 0.004 * slope_noise.abs().sqrt().copysign(slope_noise);
        let coastal = sat(2. - 0.05 * shore.abs());
        let islands = sat((0.01 * shore).sin());
        let ocean = sat(sat(-slope * shore) - 0.85 * islands);
        let offshore = sat(sat(0.05 * (-shore - 10.)) - islands);
        let ridge = self.ridge(x, z);
        let broad = (1. - coastal) * oct(x, z, 0.001 / self.scale, 2, 2., 0.5);
        let low = (1. - coastal) * oct(x, z, 0.0017 / self.scale, 2, 4., 0.7);
        let hills = (1. - offshore) * (1. - coastal) * sat((ridge - 0.72) / (0.89 - 0.72));
        let mountains = (1. - offshore) * sat((ridge - 0.89) / (1. - 0.89));
        let detail =
            1.5 * oct(
                x,
                z,
                0.003,
                3,
                1.98,
                0.75 * 0.53 + (1.33 * 0.53 - 0.75 * 0.53) * broad,
            ) - 0.5;
        let river_width = 80. - 45. * sat(mountains + 0.5 * hills + sat(1. - shore / 30.));
        let bed = -2. - 2. * sat(mountains + 0.5 * hills);
        let river =
            sat(1.5 - river_width * (2. * oct(x + rx, z + rz, 0.001, 4, 2., 0.5) - 1.).abs());
        let relief = -50. * ocean + 1. + 8. * broad - 6. * low
            + 220. * mountains * detail
            + 32. * hills * oct(x, z, 0.014, 1, 1.93, 0.5);
        let height = (64. + relief.min(relief + (bed - relief) * river)).clamp(10., 251.);
        (height, ridge)
    }
}
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct Random {
    a: u32,
    b: u32,
}
impl Random {
    pub fn state(&self) -> u64 {
        u64::from(self.a) | (u64::from(self.b) << 32)
    }
    pub fn new(seed: u32) -> Self {
        Self {
            a: hash(seed),
            b: hash(seed.wrapping_add(1)),
        }
    }
    pub fn integer(&mut self) -> u32 {
        let a = self.a;
        self.b ^= a;
        self.a = a.rotate_left(26) ^ self.b ^ (self.b << 9);
        self.b = self.b.rotate_left(13);
        a.wrapping_mul(2654435771).rotate_left(5).wrapping_mul(5) & 0x7fffffff
    }
    pub fn unit(&mut self) -> f32 {
        self.integer() as f32 / 2.147484e9
    }
    pub fn range(&mut self, lo: i32, hi: i32) -> i32 {
        lo + ((self.integer() as i64 * i64::from(hi - lo + 1)) >> 31) as i32
    }
}

pub fn noise3(x: f32, y: f32, z: f32) -> f32 {
    use bevy::math::{IVec3, Vec3};
    let p = Vec3::new(x, y, z);
    let cell = (p + Vec3::splat((x + y + z) * (1. / 3.)))
        .floor()
        .as_ivec3();
    let rel = p - (cell.as_vec3() - Vec3::splat((cell.x + cell.y + cell.z) as f32 * (1. / 6.)));
    let (a, b) = if rel.x >= rel.y {
        if rel.y >= rel.z {
            (IVec3::X, IVec3::Y)
        } else if rel.x >= rel.z {
            (IVec3::X, IVec3::Z)
        } else {
            (IVec3::Z, IVec3::X)
        }
    } else if rel.y < rel.z {
        (IVec3::Z, IVec3::Y)
    } else if rel.x < rel.z {
        (IVec3::Y, IVec3::Z)
    } else {
        (IVec3::Y, IVec3::X)
    };
    let mut sum = 0.;
    for (n, corner) in [IVec3::ZERO, a, a + b, IVec3::ONE].into_iter().enumerate() {
        let d = rel - corner.as_vec3() + Vec3::splat(n as f32 / 6.);
        let q = cell + corner;
        let perm = |v: i32| PERM[(v & 255) as usize] as i32;
        let idx = (perm(q.x + perm(q.y + perm(q.z))) % 12) as usize;
        let gz = [0., 0., 0., 0., 1., 1., -1., -1., 1., 1., -1., -1.][idx];
        // The original subtracts each square in sequence, then squares twice.
        // A vector dot product or t*t*t*t changes boundary voxel classifications.
        let t = (0.6 - d.x * d.x - d.y * d.y - d.z * d.z).max(0.);
        let t2 = t * t;
        sum += t2 * t2 * (GRAD[idx][0] * d.x + GRAD[idx][1] * d.y + gz * d.z);
    }
    0.5 + 16. * sum
}
impl Geography {
    pub fn ridge(&self, x: f32, z: f32) -> f32 {
        if let Some(field) = &self.landform {
            return field.sample(self, x, z, || self.shore(x, z), false).1;
        }
        self.native_ridge(x, z)
    }
    fn native_ridge(&self, x: f32, z: f32) -> f32 {
        let [mx, mz] = self.offsets[2];
        1. - (2. * oct(x + mx, z + mz, 0.0006 / self.scale, 3, 1.91, 0.75) - 1.).abs()
    }
    pub fn spawn(&self) -> (i32, i32) {
        let mut best = f32::NEG_INFINITY;
        let mut point = (0, 0);
        let dist = |v: f32, a: f32, b: f32| (a - v).max(v - b).max(0.);
        let steps = if self.landform.is_some() {
            [10., 30., 90.]
        } else {
            [0., 5., 10.]
        };
        for i in (0..1000).step_by(5) {
            let along = -200. + i as f32;
            for step in steps {
                let sx = self.coast(along, 0.) + step;
                let sz = self.coast(0., along) + step;
                for (x, z) in [(sx.floor(), along), (along, sz.floor())] {
                    let height = |xx, zz| self.height(xx, zz, self.shore(xx, zz));
                    let (h, ridge) = self.height_and_ridge(x, z, self.shore(x, z));
                    if self.landform.is_some() && h < self.continent.ocean_level() as f32 + 2. {
                        continue;
                    }
                    let nearby = height(x - 8., z - 8.)
                        .max(height(x + 8., z - 8.))
                        .max(height(x - 8., z + 8.))
                        .max(height(x + 8., z + 8.));
                    let (temp, humidity) = self.climate(x, z);
                    let mut forest = 0.;
                    for dx in (-4..=4).step_by(2) {
                        for dz in (-4..=4).step_by(2) {
                            let cx = (x as i32 >> 4) + dx;
                            let cz = (z as i32 >> 4) + dz;
                            let bonus = if hash((cx + 1000 * cz) as u32) % 1000 < 300 {
                                0.6
                            } else {
                                0.
                            };
                            forest += ((oct(cx as f32, cz as f32, 0.1, 2, 2., 0.5) - 0.25) / 0.2
                                + bonus)
                                .clamp(0., 1.);
                        }
                    }
                    let score = -0.001 * dist(x.abs().max(z.abs()), 0., 400.)
                        - dist(temp as f32, 5., 15.)
                        - dist(humidity as f32, 4., 15.)
                        - 2. * dist(h, 67., 72.)
                        - 2. * dist((h - nearby).abs(), 0., 4.)
                        - 30. * dist(ridge, 0., 0.75)
                        - 30. * dist(forest / 25., 0.75, 1.);
                    if score > best {
                        best = score;
                        point = (x as i32, z as i32);
                    }
                }
            }
        }
        point
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn simplex_matches_24_reference() {
        for (x, y, z, n2, n3) in [
            (-0.5, 0.3, 1.4, 0.6152679, 0.7909533),
            (0., 0., 0., 0.5, 0.5),
            (0.77, -3.1, 11.25, 0.3884215, 0.271172),
        ] {
            assert!((noise(x, y) - n2).abs() < 1e-5);
            assert!((noise3(x, y, z) - n3).abs() < 1e-5);
        }
    }
}
